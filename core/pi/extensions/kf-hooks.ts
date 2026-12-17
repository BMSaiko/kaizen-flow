// @ts-nocheck
import { spawnSync } from "node:child_process";
import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { homedir } from "node:os";

const SKIP = /pane-state\.js|herdr-agent-state|kf-painel-hook|ask-guard|ask-timeout|ask-loop-block|kf handoff-resume|context-guard/;
const TOOL_NAMES = { bash: "Bash", read: "Read", write: "Write", edit: "Edit", grep: "Grep", find: "Glob", ls: "Glob" };
const MAX_STOP_ROUNDS = 3;
const TIMEOUT_MS = 15000;

const trace = (line) => {
  const file = process.env.KF_PI_HOOKS_LOG;
  if (file) appendFileSync(file, `${line}\n`);
};

const projectRoot = (cwd) => {
  let dir = cwd;
  for (;;) {
    if (existsSync(join(dir, ".claude", "settings.json"))) return dir;
    const up = dirname(dir);
    if (up === dir) return cwd;
    dir = up;
  }
};

const loadHooks = (cwd) => {
  const root = projectRoot(cwd);
  const files = [join(homedir(), ".claude", "settings.json"), join(root, ".claude", "settings.json")];
  const seen = new Set();
  const out = [];
  for (const file of files) {
    let data;
    try {
      data = JSON.parse(readFileSync(file, "utf-8"));
    } catch {
      continue;
    }
    for (const [event, groups] of Object.entries(data.hooks ?? {})) {
      for (const group of groups) {
        for (const hook of group.hooks ?? []) {
          if (hook.type !== "command" || !hook.command || SKIP.test(hook.command)) continue;
          const key = `${event}|${group.matcher ?? ""}|${hook.command}`;
          if (seen.has(key)) continue;
          seen.add(key);
          out.push({ event, matcher: group.matcher ?? "", command: hook.command });
        }
      }
    }
  }
  return { root, hooks: out };
};

const matches = (matcher, tool) => {
  if (!matcher || matcher === "*") return true;
  try {
    return new RegExp(`^(?:${matcher})$`).test(tool);
  } catch {
    return false;
  }
};

const toClaudeTool = (name, input) => {
  const tool = TOOL_NAMES[name] ?? name;
  const body = { ...input };
  if (input && typeof input.path === "string") body.file_path = input.path;
  if (name === "edit" && Array.isArray(input?.edits) && input.edits[0]) {
    body.old_string = input.edits[0].oldText;
    body.new_string = input.edits[0].newText;
  }
  return { tool, body };
};

const runHook = (hook, payload, root) => {
  const res = spawnSync("sh", ["-c", hook.command], {
    input: JSON.stringify(payload),
    encoding: "utf-8",
    timeout: TIMEOUT_MS,
    cwd: payload.cwd,
    env: { ...process.env, CLAUDE_PROJECT_DIR: root, KF_HARNESS: "pi" },
  });
  const rc = res.status ?? (res.error ? 127 : 1);
  const stdout = (res.stdout ?? "").trim();
  const stderr = (res.stderr ?? "").trim();
  trace(`${payload.hook_event_name} ${payload.tool_name ?? "-"} rc=${rc} :: ${hook.command}`);
  let json;
  try {
    json = stdout.startsWith("{") ? JSON.parse(stdout) : undefined;
  } catch {
    json = undefined;
  }
  let blockReason;
  if (rc === 2) blockReason = stderr || stdout || `blocked by ${hook.command}`;
  const out = json?.hookSpecificOutput;
  if (!blockReason && out?.permissionDecision === "deny") blockReason = out.permissionDecisionReason || `denied by ${hook.command}`;
  if (!blockReason && json?.decision === "block") blockReason = json.reason || `blocked by ${hook.command}`;
  const note = [out?.additionalContext, json?.systemMessage, rc === 0 && !json ? stdout : "", rc === 0 ? stderr : ""]
    .filter(Boolean)
    .join("\n");
  return { rc, blockReason, note };
};

export default function (pi) {
  let state = { root: process.cwd(), hooks: [] };
  let stopRounds = 0;

  const base = (event, ctx, extra) => {
    const sm = ctx.sessionManager;
    return {
      session_id: sm?.getSessionId?.() ?? "pi",
      transcript_path: sm?.getSessionFile?.() ?? "",
      cwd: ctx.cwd,
      hook_event_name: event,
      permission_mode: "default",
      ...extra,
    };
  };

  const select = (event, tool) => state.hooks.filter((h) => h.event === event && matches(h.matcher, tool ?? ""));

  pi.on("session_start", async (e, ctx) => {
    state = loadHooks(ctx.cwd);
    stopRounds = 0;
    trace(`loaded ${state.hooks.length} hooks from ${state.root}`);
    const source = e.reason === "new" ? "clear" : e.reason === "startup" ? "startup" : e.reason;
    const notes = [];
    for (const hook of select("SessionStart", source)) {
      const r = runHook(hook, base("SessionStart", ctx, { source }), state.root);
      if (r.note) notes.push(r.note);
    }
    if (notes.length) ctx.ui.notify(notes.join("\n"), "info");
  });

  pi.on("tool_call", async (event, ctx) => {
    const { tool, body } = toClaudeTool(event.toolName, event.input);
    for (const hook of select("PreToolUse", tool)) {
      const r = runHook(hook, base("PreToolUse", ctx, { tool_name: tool, tool_input: body, tool_use_id: event.toolCallId }), state.root);
      if (r.blockReason) return { block: true, reason: `[kf-hooks] ${r.blockReason}` };
    }
  });

  pi.on("tool_result", async (event, ctx) => {
    const { tool, body } = toClaudeTool(event.toolName, event.input);
    const notes = [];
    let failed = false;
    for (const hook of select("PostToolUse", tool)) {
      const r = runHook(
        hook,
        base("PostToolUse", ctx, {
          tool_name: tool,
          tool_input: body,
          tool_response: { content: event.content, is_error: event.isError },
          tool_use_id: event.toolCallId,
        }),
        state.root,
      );
      if (r.blockReason) {
        failed = true;
        notes.push(`[kf-hooks] ${r.blockReason}`);
      } else if (r.note) notes.push(`[kf-hooks] ${r.note}`);
    }
    if (!notes.length) return;
    return {
      content: [...(event.content ?? []), { type: "text", text: `\n${notes.join("\n")}` }],
      isError: failed ? true : event.isError,
    };
  });

  pi.on("input", async () => {
    stopRounds = 0;
  });

  pi.on("session_before_compact", async (_e, ctx) => {
    for (const hook of select("PreCompact", "manual")) runHook(hook, base("PreCompact", ctx, { trigger: "auto" }), state.root);
  });

  pi.on("agent_before_settle", async (event, ctx) => {
    const reasons = [];
    for (const hook of select("Stop", "")) {
      const r = runHook(hook, base("Stop", ctx, { stop_hook_active: stopRounds > 0 }), state.root);
      if (r.blockReason) reasons.push(r.blockReason);
    }
    if (!reasons.length || stopRounds >= MAX_STOP_ROUNDS) return;
    stopRounds += 1;
    return {
      entries: [
        ...event.entries,
        { type: "custom_message", customType: "kf-stop-hook", content: reasons.join("\n"), display: true },
      ],
      continue: true,
    };
  });
}
