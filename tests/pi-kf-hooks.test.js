"use strict";
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { pathToFileURL } = require("url");

const EXT = path.join(__dirname, "..", "core", "pi", "extensions", "kf-hooks.ts");
const SUPPORTED = process.platform !== "win32" && Number(process.versions.node.split(".")[0]) >= 24;
const opts = { skip: SUPPORTED ? false : "needs node >= 24 type stripping and a POSIX sh" };

function group(matcher, ...commands) {
  const g = { hooks: commands.map((command) => ({ type: "command", command })) };
  if (matcher !== undefined) g.matcher = matcher;
  return g;
}

function fixture(globalHooks, projectHooks) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "kf-pi-hooks-"));
  const home = path.join(root, "home");
  const project = path.join(root, "project");
  fs.mkdirSync(path.join(home, ".claude"), { recursive: true });
  fs.mkdirSync(path.join(project, ".claude"), { recursive: true });
  fs.writeFileSync(path.join(home, ".claude", "settings.json"), JSON.stringify({ hooks: globalHooks }));
  fs.writeFileSync(path.join(project, ".claude", "settings.json"), JSON.stringify({ hooks: projectHooks }));
  return { root, home, project, log: path.join(root, "calls.log") };
}

async function load(fx) {
  const realHome = process.env.HOME;
  process.env.HOME = fx.home;
  const handlers = {};
  const notices = [];
  const mod = await import(`${pathToFileURL(EXT).href}?${Math.random()}`);
  mod.default({ on: (name, fn) => (handlers[name] = fn) });
  const ctx = {
    cwd: fx.project,
    sessionManager: { getSessionId: () => "sid-1", getSessionFile: () => "/tmp/session.jsonl" },
    ui: { notify: (m, level) => notices.push({ m, level }) },
  };
  return {
    handlers,
    ctx,
    notices,
    restore: () => {
      if (realHome === undefined) delete process.env.HOME;
      else process.env.HOME = realHome;
      fs.rmSync(fx.root, { recursive: true, force: true });
    },
  };
}

const record = (fx, tag) => `cat >> '${fx.log}'; echo "" >> '${fx.log}'; echo ${tag} >> '${fx.log}'`;

test("PreToolUse hook with rc 2 blocks the call and carries stderr", opts, async () => {
  const fx = fixture({}, { PreToolUse: [group("Bash", "echo no-force >&2; exit 2")] });
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    const res = await h.handlers.tool_call({ toolName: "bash", toolCallId: "c1", input: { command: "ls" } }, h.ctx);
    assert.strictEqual(res.block, true);
    assert.match(res.reason, /no-force/);
  } finally {
    h.restore();
  }
});

test("PreToolUse hook with rc 0 or rc 1 lets the call through", opts, async () => {
  const fx = fixture({ PreToolUse: [group("Bash", "exit 0", "exit 1")] }, {});
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    const res = await h.handlers.tool_call({ toolName: "bash", toolCallId: "c1", input: { command: "ls" } }, h.ctx);
    assert.strictEqual(res, undefined);
  } finally {
    h.restore();
  }
});

test("JSON permissionDecision deny blocks the call", opts, async () => {
  const deny = `echo '{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"loop"}}'`;
  const fx = fixture({ PreToolUse: [group("Bash", deny)] }, {});
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    const res = await h.handlers.tool_call({ toolName: "bash", toolCallId: "c1", input: { command: "ls" } }, h.ctx);
    assert.strictEqual(res.block, true);
    assert.match(res.reason, /loop/);
  } finally {
    h.restore();
  }
});

test("pi tool names map to the Claude names the matchers use", opts, async () => {
  const fx = fixture({}, { PreToolUse: [group("Write|Edit", "exit 2")] });
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    const write = await h.handlers.tool_call({ toolName: "write", toolCallId: "c1", input: { path: "a.txt", content: "x" } }, h.ctx);
    const edit = await h.handlers.tool_call({ toolName: "edit", toolCallId: "c2", input: { path: "a.txt", edits: [] } }, h.ctx);
    const bash = await h.handlers.tool_call({ toolName: "bash", toolCallId: "c3", input: { command: "ls" } }, h.ctx);
    assert.strictEqual(write.block, true);
    assert.strictEqual(edit.block, true);
    assert.strictEqual(bash, undefined);
  } finally {
    h.restore();
  }
});

test("payload follows the Claude hook contract", opts, async () => {
  const fx = fixture({}, {});
  fs.writeFileSync(
    path.join(fx.project, ".claude", "settings.json"),
    JSON.stringify({ hooks: { PreToolUse: [group("Edit", record(fx, "pre"))] } }),
  );
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    await h.handlers.tool_call(
      { toolName: "edit", toolCallId: "c9", input: { path: "src/a.rs", edits: [{ oldText: "a", newText: "b" }] } },
      h.ctx,
    );
    const payload = JSON.parse(fs.readFileSync(fx.log, "utf-8").split("\n")[0]);
    assert.strictEqual(payload.hook_event_name, "PreToolUse");
    assert.strictEqual(payload.tool_name, "Edit");
    assert.strictEqual(payload.tool_input.file_path, "src/a.rs");
    assert.strictEqual(payload.tool_input.old_string, "a");
    assert.strictEqual(payload.tool_input.new_string, "b");
    assert.strictEqual(payload.session_id, "sid-1");
    assert.strictEqual(payload.transcript_path, "/tmp/session.jsonl");
    assert.strictEqual(payload.cwd, fx.project);
  } finally {
    h.restore();
  }
});

test("identical hooks in the global and project settings run once", opts, async () => {
  const fx = fixture({}, {});
  const cmd = `echo x >> '${fx.log}'; cat >/dev/null`;
  fs.writeFileSync(path.join(fx.home, ".claude", "settings.json"), JSON.stringify({ hooks: { PreToolUse: [group("Bash", cmd)] } }));
  fs.writeFileSync(path.join(fx.project, ".claude", "settings.json"), JSON.stringify({ hooks: { PreToolUse: [group("Bash", cmd)] } }));
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    await h.handlers.tool_call({ toolName: "bash", toolCallId: "c1", input: { command: "ls" } }, h.ctx);
    assert.strictEqual(fs.readFileSync(fx.log, "utf-8").trim().split("\n").length, 1);
  } finally {
    h.restore();
  }
});

test("harness-specific hooks are never run on pi", opts, async () => {
  const fx = fixture({}, {});
  const mk = (name) => `cat >/dev/null; echo ${name} >> '${fx.log}'`;
  const skipped = ["kf ask-guard", "kf ask-timeout pre pre", "kf ask-loop-block", "kf kf-painel-hook", "node pane-state.js working", "kf context-guard"];
  const wrapped = skipped.map((s) => `${mk("ran")} # ${s}`);
  fs.writeFileSync(
    path.join(fx.project, ".claude", "settings.json"),
    JSON.stringify({ hooks: { Stop: [group(undefined, ...wrapped)], PreToolUse: [group("Bash", ...wrapped)] } }),
  );
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    await h.handlers.tool_call({ toolName: "bash", toolCallId: "c1", input: { command: "ls" } }, h.ctx);
    await h.handlers.agent_before_settle({ entries: [] }, h.ctx);
    assert.strictEqual(fs.existsSync(fx.log), false);
  } finally {
    h.restore();
  }
});

test("PostToolUse output is appended to the tool result and rc 2 marks it as an error", opts, async () => {
  const fx = fixture({}, { PostToolUse: [group("Bash", "cat >/dev/null; echo NOTE-A"), group("Bash", "cat >/dev/null; echo bad >&2; exit 2")] });
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    const res = await h.handlers.tool_result(
      { toolName: "bash", toolCallId: "c1", input: { command: "ls" }, content: [{ type: "text", text: "out" }], isError: false },
      h.ctx,
    );
    const text = res.content.map((c) => c.text).join("");
    assert.match(text, /out/);
    assert.match(text, /NOTE-A/);
    assert.match(text, /bad/);
    assert.strictEqual(res.isError, true);
  } finally {
    h.restore();
  }
});

test("PostToolUse without output leaves the result untouched", opts, async () => {
  const fx = fixture({}, { PostToolUse: [group("Bash", "cat >/dev/null")] });
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    const res = await h.handlers.tool_result(
      { toolName: "bash", toolCallId: "c1", input: { command: "ls" }, content: [{ type: "text", text: "out" }], isError: false },
      h.ctx,
    );
    assert.strictEqual(res, undefined);
  } finally {
    h.restore();
  }
});

test("Stop hook with rc 2 continues the turn, flags stop_hook_active and gives up after 3 rounds", opts, async () => {
  const fx = fixture({}, {});
  const cmd = `cat >> '${fx.log}'; echo "" >> '${fx.log}'; echo keep-going >&2; exit 2`;
  fs.writeFileSync(path.join(fx.project, ".claude", "settings.json"), JSON.stringify({ hooks: { Stop: [group(undefined, cmd)] } }));
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    const results = [];
    for (let i = 0; i < 5; i++) results.push(await h.handlers.agent_before_settle({ entries: [] }, h.ctx));
    assert.strictEqual(results.filter((r) => r && r.continue).length, 3);
    assert.strictEqual(results[0].entries.at(-1).content, "keep-going");
    assert.strictEqual(results[3], undefined);
    const payloads = fs.readFileSync(fx.log, "utf-8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
    assert.strictEqual(payloads[0].stop_hook_active, false);
    assert.strictEqual(payloads[1].stop_hook_active, true);
    await h.handlers.input({}, h.ctx);
    const again = await h.handlers.agent_before_settle({ entries: [] }, h.ctx);
    assert.strictEqual(again.continue, true);
  } finally {
    h.restore();
  }
});

test("Stop hook with rc 0 lets the agent settle", opts, async () => {
  const fx = fixture({}, { Stop: [group(undefined, "cat >/dev/null")] });
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    assert.strictEqual(await h.handlers.agent_before_settle({ entries: [] }, h.ctx), undefined);
  } finally {
    h.restore();
  }
});

test("SessionStart output is shown as a notification and the startup matcher is honoured", opts, async () => {
  const fx = fixture({}, {
    SessionStart: [group("^(startup|resume|clear|compact|fork)$", "cat >/dev/null; echo health-ok"), group("compact", "echo never")],
  });
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    assert.deepStrictEqual(h.notices.map((n) => n.m), ["health-ok"]);
  } finally {
    h.restore();
  }
});

test("missing or invalid settings files never break the session", opts, async () => {
  const fx = fixture({}, {});
  fs.writeFileSync(path.join(fx.project, ".claude", "settings.json"), "{not json");
  fs.rmSync(path.join(fx.home, ".claude", "settings.json"));
  const h = await load(fx);
  try {
    await h.handlers.session_start({ reason: "startup" }, h.ctx);
    assert.strictEqual(await h.handlers.tool_call({ toolName: "bash", toolCallId: "c", input: { command: "ls" } }, h.ctx), undefined);
    assert.strictEqual(await h.handlers.agent_before_settle({ entries: [] }, h.ctx), undefined);
  } finally {
    h.restore();
  }
});
