"use strict";
const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { loadCore } = require("../bin/core.js");

const core = loadCore();
const scripts = new Set(core.filter((f) => f.rel.startsWith("scripts/")).map((f) => f.rel.slice("scripts/".length)));
// scripts fora de core/scripts que o core/ cita como opcionais (test-fast.py do vault; o orçamento ignora-os se faltarem)
const OPTIONAL = new Set(["test-fast.py", "skill-fase-aviso.py"]);

test("todo o script .py referido em core/ existe em core/scripts", () => {
  const missing = [];
  for (const f of core) {
    if (!/\.(md|py)$/.test(f.rel)) continue;
    for (const m of f.data.toString("utf8").matchAll(/(?:scripts\/)?(?<![\w-])((?:sp|doc|handoff|context|skill|kaizen|test)[a-z0-9_-]*\.py)\b/g)) {
      if (!scripts.has(m[1]) && !OPTIONAL.has(m[1])) missing.push(`${f.rel}: ${m[1]}`);
    }
  }
  assert.deepStrictEqual([...new Set(missing)], []);
});

// Referências pendentes: todo o `scripts/<nome>.py` e toda a skill/comando `/<nome>` citados nas
// skills e comandos do pacote existem em core/, salvo as exceções abaixo (cada uma é citada com
// formulação condicional «se existir» / «só no vault» nos ficheiros de origem).
const docs = core.filter((f) => /^(skills|commands)\//.test(f.rel) && /\.md$/.test(f.rel));
const skillNames = new Set(core.filter((f) => /^skills\/[^/]+\/SKILL\.md$/.test(f.rel)).map((f) => f.rel.split("/")[1]));
const commandNames = new Set(core.filter((f) => /^commands\/[^/]+\.md$/.test(f.rel)).map((f) => f.rel.slice("commands/".length, -3)));

// scripts do vault, fora do pacote (o sb.py e o guard de worktree são específicos do vault)
const VAULT_SCRIPTS = new Set(["sb.py", "test-fast.py"]);
// skills e comandos do vault, opcionais no pacote (o michi diz o que fazer sem eles)
// reflect, report, commit-msg e commit (fases 10-12 do workflow) passaram para core/.
const VAULT_SKILLS = new Set([]);
// comandos do harness (Claude Code) e do vault que o pacote cita sem os trazer
const HARNESS = new Set(["clear", "new", "usage", "compact", "model", "kaizen-sync", "quit", "help", "stop", "rename", "resume", "push"]);
// falsos positivos: caminhos e exemplos em prosa, não comandos
const NOT_COMMANDS = new Set(["ausente", "reflog", "tmp", "login"]);

test("todo o scripts/<nome>.py citado em skills e comandos existe em core/scripts ou é do vault", () => {
  const missing = [];
  for (const f of docs) {
    for (const m of f.data.toString("utf8").matchAll(/scripts\/([A-Za-z0-9_-]+\.py)\b/g)) {
      if (!scripts.has(m[1]) && !VAULT_SCRIPTS.has(m[1])) missing.push(`${f.rel}: ${m[1]}`);
    }
  }
  assert.deepStrictEqual([...new Set(missing)], []);
});

test("toda a skill ou comando /<nome> citado existe em core/ ou é do vault/harness", () => {
  const missing = [];
  for (const f of docs) {
    for (const m of f.data.toString("utf8").matchAll(/(?:^|[\s`(|])\/([a-z][a-z0-9-]+)(?=[\s`)|:,.;]|$)/gm)) {
      const n = m[1];
      if (!skillNames.has(n) && !commandNames.has(n) && !VAULT_SKILLS.has(n) && !HARNESS.has(n) && !NOT_COMMANDS.has(n)) missing.push(`${f.rel}: /${n}`);
    }
  }
  assert.deepStrictEqual([...new Set(missing)], []);
});

test("as exceções do vault não escondem scripts que o pacote já traz", () => {
  for (const s of VAULT_SCRIPTS) if (s !== "test-fast.py") assert.ok(!scripts.has(s), `${s} já está em core/scripts`);
  for (const s of VAULT_SKILLS) assert.ok(!skillNames.has(s) && !commandNames.has(s), `/${s} já está em core/`);
});

test("dogfood: regra canónica no michi e referências em gates e da", () => {
  const texto = (rel) => {
    const f = core.find((f) => f.rel === rel);
    assert.ok(f, `falta ${rel}`);
    return f.data.toString("utf8");
  };
  assert.match(texto("skills/michi/SKILL.md"), /\*\*Dogfood\*\*/);
  assert.match(texto("skills/michi/references/michi-gates.md"), /[Dd]ogfood/);
  assert.match(texto("skills/da/SKILL.md"), /[Dd]ogfood/);
});

test("comandos documentados em docs/commands.md são todos despachados por bin/kaizen.js", () => {
  const raiz = path.join(__dirname, "..");
  const doc = fs.readFileSync(path.join(raiz, "docs", "commands.md"), "utf8");
  const bloco = doc.match(/```sh\n([\s\S]*?)```/)[1];
  const documentados = new Set([...bloco.matchAll(/^kaizen ([a-z][a-z0-9-]*)/gm)].map((m) => m[1]));
  const src = fs.readFileSync(path.join(raiz, "bin", "kaizen.js"), "utf8");
  const cmds = src.match(/const cmds = \{([\s\S]*?)\n\};/)[1];
  const despachados = new Set([...cmds.matchAll(/^\s{2}"?([a-z][a-z0-9-]*)"?:/gm)].map((m) => m[1]));
  assert.deepStrictEqual([...documentados].sort(), [...despachados].sort());
});

test("loadCore não recolhe caches de ferramentas", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "kf-core-cache-"));
  try {
    fs.mkdirSync(path.join(dir, "scripts"), { recursive: true });
    fs.writeFileSync(path.join(dir, "scripts", "sp-real.py"), "ok");
    const caches = {
      ".mypy_cache/3.10/cache.0.db": "lixo",
      ".mypy_cache/CACHEDIR.TAG": "lixo",
      ".pytest_cache/v/cache/lastfailed": "{}",
      ".ruff_cache/0.9.0/x": "lixo",
      ".hypothesis/examples/x": "lixo",
      "__pycache__/sp-real.pyc": "lixo",
    };
    for (const [rel, data] of Object.entries(caches)) {
      const p = path.join(dir, rel);
      fs.mkdirSync(path.dirname(p), { recursive: true });
      fs.writeFileSync(p, data);
    }
    assert.deepStrictEqual(loadCore(dir).map((f) => f.rel), ["scripts/sp-real.py"]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("michi e kf-ship mandam resumir logs e gravar checkpoint por fase", () => {
  const text = (rel) => core.find((f) => f.rel === rel).data.toString("utf8");
  const michi = text("skills/michi/SKILL.md");
  assert.match(michi, /kf michi-checkpoint save --slug <slug>.*fim de cada fase/);
  assert.match(michi, /kf log-resumo/);
  assert.match(text("skills/kf-ship/SKILL.md"), /kf log-resumo/);
});
