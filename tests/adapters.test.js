"use strict";
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const path = require("path");
const { mkTmp } = require("./helpers/tmpdirs");
const { spawnSync } = require("child_process");
const { loadCore } = require("../bin/core.js");

const KZ = path.join(__dirname, "..", "bin", "kaizen.js");
const tmp = () => mkTmp("kaizen-init-");
const kz = (...a) => spawnSync("node", [KZ, ...a], { encoding: "utf8" });
const tree = (d) => {
  const out = {};
  (function walk(x) {
    for (const e of fs.readdirSync(x, { withFileTypes: true })) {
      const p = path.join(x, e.name);
      if (e.isDirectory()) walk(p);
      else out[path.relative(d, p).replace(/\\/g, "/")] = fs.readFileSync(p).toString("base64");
    }
  })(d);
  return out;
};

test("adaptador claude reproduz o layout .claude/ sem diferenças", () => {
  const core = loadCore().filter((c) => !c.rel.startsWith("hooks/"));
  const { files } = require("../adapters/claude").render(core);
  assert.strictEqual(files.length, core.length);
  for (const f of files) {
    const rel = f.path.replace(/^\.claude\/(skills|commands)\//, "$1/");
    const src = core.find((c) => c.rel === rel);
    assert.ok(src, `sem origem para ${f.path}`);
    assert.ok(src.data.equals(f.data));
  }
  assert.ok(files.some((f) => f.path === ".claude/skills/michi/SKILL.md"));
  assert.ok(files.some((f) => f.path === "scripts/ds_verify_driver.js"));
  assert.ok(files.some((f) => f.path === ".claude/modelos.json"));
});

test("o .claude/ real do repo reproduz o render do adaptador claude", () => {
  const repo = path.join(__dirname, "..");
  const core = loadCore().filter((c) => !c.rel.startsWith("hooks/"));
  const { files } = require("../adapters/claude").render(core);
  const generated = new Map(files.filter((f) => f.path.startsWith(".claude/")).map((f) => [f.path, f.data]));
  const claudeDir = path.join(repo, ".claude");
  const actual = {};
  (function walk(x) {
    for (const e of fs.readdirSync(x, { withFileTypes: true })) {
      const p = path.join(x, e.name);
      if (e.isDirectory()) walk(p);
      else actual[path.relative(repo, p).replace(/\\/g, "/")] = fs.readFileSync(p);
    }
  })(claudeDir);
  for (const [rel, data] of generated) {
    assert.ok(actual[rel] !== undefined, `falta no repo: ${rel}`);
    assert.ok(actual[rel].equals(data), `diferente do render: ${rel}`);
  }
  const permitidos = new Set([".claude/settings.json"]);
  for (const rel of Object.keys(actual)) {
    assert.ok(generated.has(rel) || permitidos.has(rel), `extra em .claude/: ${rel}`);
  }
});

for (const h of ["claude", "codex", "agents-md", "opencode", "cursor", "gemini"]) {
  test(`init --harness ${h}: instala, doctor ok, segunda execução não altera`, () => {
    const d = tmp();
    assert.strictEqual(kz("init", d, "--harness", h).status, 0);
    const before = tree(d);
    assert.ok(Object.keys(before).some((k) => k.endsWith("michi/SKILL.md")));
    assert.strictEqual(kz("doctor", d, "--harness", h).status, 0);
    assert.strictEqual(kz("init", d, "--harness", h).status, 0);
    assert.deepStrictEqual(tree(d), before);
    if (h === "claude") assert.ok(before[".claude/settings.json"]);
    else if (h === "gemini") assert.ok(Buffer.from(before["GEMINI.md"], "base64").toString().includes("Kaizen flow") && !before["AGENTS.md"]);
    else if (h === "cursor") assert.ok(Buffer.from(before[".cursor/rules/kaizen-flow.mdc"], "base64").toString().includes("alwaysApply: true"));
    else assert.ok(Buffer.from(before["AGENTS.md"], "base64").toString().includes("Kaizen flow"));
  });
}

test("AGENTS.md existente é preservado e recebe o bloco", () => {
  const d = tmp();
  fs.writeFileSync(path.join(d, "AGENTS.md"), "# Mine\nkeep me\n");
  kz("init", d, "--harness", "codex");
  const t = fs.readFileSync(path.join(d, "AGENTS.md"), "utf8");
  assert.ok(t.startsWith("# Mine\nkeep me"));
  assert.ok(t.includes("Kaizen flow"));
});

test("doctor falha (rc≠0) quando falta uma peça", () => {
  const d = tmp();
  kz("init", d, "--harness", "codex");
  fs.rmSync(path.join(d, ".agents", "skills", "michi", "SKILL.md"));
  assert.notStrictEqual(kz("doctor", d, "--harness", "codex").status, 0);
});

test("harness desconhecido dá erro", () => {
  assert.notStrictEqual(kz("init", tmp(), "--harness", "nope").status, 0);
});

test("codex e agents-md avisam como fazer handoff sem hook de contexto", () => {
  for (const h of ["codex", "agents-md"]) {
    const { agents } = require(`../adapters/${h}`).render(loadCore());
    assert.ok(agents.includes("sp-handoff --launch"));
  }
});

test("opencode: skills em .opencode/skills, comandos em .opencode/commands, bloco em AGENTS.md", () => {
  const { files, agents } = require("../adapters/opencode").render(loadCore());
  assert.ok(files.some((f) => f.path === ".opencode/skills/michi/SKILL.md"));
  assert.ok(files.some((f) => f.path === ".opencode/commands/sp.md"));
  assert.ok(files.some((f) => f.path === "scripts/ds_verify_driver.js"));
  assert.ok(agents.includes(".opencode/skills/michi/SKILL.md"));
  assert.ok(agents.includes("sp-handoff --launch"));
});

test("cursor: skills em .cursor/skills, regra .mdc sempre aplicada, sem AGENTS.md", () => {
  const { files, agents } = require("../adapters/cursor").render(loadCore());
  assert.ok(files.some((f) => f.path === ".cursor/skills/michi/SKILL.md"));
  assert.ok(files.some((f) => f.path === ".kaizen/commands/sp.md"));
  assert.ok(files.some((f) => f.path === "scripts/ds_verify_driver.js"));
  const rule = files.find((f) => f.path === ".cursor/rules/kaizen-flow.mdc");
  assert.ok(rule);
  const t = rule.data.toString();
  assert.ok(t.startsWith("---" + String.fromCharCode(10)));
  assert.ok(t.includes("alwaysApply: true"));
  assert.ok(t.includes(".cursor/skills/michi/SKILL.md"));
  assert.ok(t.includes("sp-handoff --launch"));
  assert.strictEqual(agents, undefined);
});

test("gemini: skills em .gemini/skills, comandos TOML em .gemini/commands, bloco em GEMINI.md", () => {
  const core = loadCore();
  const { files, agents, agentsFile } = require("../adapters/gemini").render(core);
  assert.strictEqual(agentsFile, "GEMINI.md");
  assert.ok(files.some((f) => f.path === ".gemini/skills/michi/SKILL.md"));
  assert.ok(files.some((f) => f.path === "scripts/ds_verify_driver.js"));
  assert.ok(!files.some((f) => f.path.startsWith(".gemini/commands/") && !f.path.endsWith(".toml")));
  const cmd = files.find((f) => f.path === ".gemini/commands/sp.toml");
  assert.ok(cmd);
  const t = cmd.data.toString();
  assert.match(t, /^description = "/m);
  assert.match(t, /^prompt = "/m);
  assert.ok(t.includes("{{args}}") && !t.includes("$ARGUMENTS"));
  assert.ok(agents.includes(".gemini/skills/michi/SKILL.md"));
});

test("gemini: o prompt TOML preserva o corpo do comando (aspas, quebras e unicode)", () => {
  const src = '---\ndescription: Olá "mundo"\nargument-hint: "[x]"\n---\nLinha 1\nUsa \\ e "aspas" $ARGUMENTS ção\n';
  const core = [{ rel: "commands/x.md", data: Buffer.from(src) }];
  const { files } = require("../adapters/gemini").render(core);
  const t = files.find((f) => f.path === ".gemini/commands/x.toml").data.toString();
  const get = (k) => JSON.parse(t.split("\n").find((l) => l.startsWith(k + " = ")).slice(k.length + 3));
  assert.strictEqual(get("description"), 'Olá "mundo"');
  assert.strictEqual(get("prompt"), 'Linha 1\nUsa \\ e "aspas" {{args}} ção');
});

test("render em processo: cursor, gemini e opencode mapeiam o núcleo", () => {
  const core = loadCore();
  const cur = require("../adapters/cursor").render(core);
  assert.ok(cur.files.some((f) => f.path === ".cursor/rules/kaizen-flow.mdc"));
  assert.ok(cur.files.some((f) => f.path.startsWith(".cursor/skills/")));
  assert.ok(cur.files.some((f) => f.path.startsWith(".kaizen/commands/")));
  const gem = require("../adapters/gemini").render(core);
  assert.strictEqual(gem.agentsFile, "GEMINI.md");
  assert.ok(gem.files.some((f) => /^\.gemini\/commands\/.+\.toml$/.test(f.path)));
  assert.ok(!gem.files.some((f) => /^\.gemini\/commands\/.+\.md$/.test(f.path)));
  const oc = require("../adapters/opencode").render(core);
  assert.ok(oc.files.some((f) => f.path.startsWith(".opencode/skills/")));
  assert.ok(oc.agents.includes("kaizen-flow"));
});

test("gemini: frontmatter com aspas, sem frontmatter e $ARGUMENTS", () => {
  const mk = (text) => ({ rel: "commands/x.md", data: Buffer.from(text) });
  const out = (text) => require("../adapters/gemini").render([mk(text)]).files[0];
  const a = out('---\ndescription: "Faz x"\nname: x\n---\nCorre $ARGUMENTS agora\n');
  assert.strictEqual(a.path, ".gemini/commands/x.toml");
  const ta = a.data.toString("utf8");
  assert.ok(ta.includes('description = "Faz x"'));
  assert.ok(ta.includes("Corre {{args}} agora"));
  const b = out("sem frontmatter $ARGUMENTS").data.toString("utf8");
  assert.ok(!b.includes("description ="));
  assert.ok(b.includes('prompt = "sem frontmatter {{args}}"'));
  const c = out("---\ndescription: 'aspas simples'\nlinha solta\n---\ncorpo\n").data.toString("utf8");
  assert.ok(c.includes('description = "aspas simples"'));
});

test("init instala a skill release em todos os harnesses", () => {
  for (const h of ["claude", "codex", "opencode", "cursor", "gemini"]) {
    const d = tmp();
    assert.strictEqual(kz("init", d, "--harness", h).status, 0);
    const keys = Object.keys(tree(d));
    for (const s of ["release"]) assert.ok(keys.some((k) => k.endsWith(`skills/${s}/SKILL.md`)), `${h}: falta ${s}`);
  }
});

test("init instala as skills resume e preflight em todos os harnesses", () => {
  for (const h of ["claude", "codex", "opencode", "cursor", "gemini"]) {
    const d = tmp();
    assert.strictEqual(kz("init", d, "--harness", h).status, 0);
    const keys = Object.keys(tree(d));
    for (const s of ["resume", "preflight"]) assert.ok(keys.some((k) => k.endsWith(`skills/${s}/SKILL.md`)), `${h}: falta ${s}`);
  }
});

test("init instala a skill cook e os aliases cozinha e cozinhar em todos os harnesses", () => {
  for (const h of ["claude", "codex", "opencode", "cursor", "gemini"]) {
    const d = tmp();
    assert.strictEqual(kz("init", d, "--harness", h).status, 0);
    const keys = Object.keys(tree(d));
    for (const s of ["cook", "cozinha", "cozinhar"]) assert.ok(keys.some((k) => k.endsWith(`skills/${s}/SKILL.md`)), `${h}: falta ${s}`);
  }
});

test("init instala as skills reflect e report e os comandos commit-msg e commit em todos os harnesses", () => {
  for (const h of ["claude", "codex", "opencode", "cursor", "gemini"]) {
    const d = tmp();
    assert.strictEqual(kz("init", d, "--harness", h).status, 0);
    const keys = Object.keys(tree(d));
    for (const p of ["skills/reflect/SKILL", "skills/report/SKILL", "commands/commit-msg", "commands/commit"]) {
      assert.ok(keys.some((k) => k.endsWith(`${p}.md`) || k.endsWith(`${p}.toml`)), `${h}: falta ${p}`);
    }
  }
});
