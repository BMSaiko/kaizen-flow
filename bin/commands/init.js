"use strict";
const fs = require("fs");
const path = require("path");

// pasta (relativa a dest) vinda de kaizen.config.json; chave em falta, tipo errado ou caminho fora de dest -> defeito
function configDir(dest, key, fallback) {
  let cfg = {};
  try { cfg = JSON.parse(fs.readFileSync(path.join(dest, "kaizen.config.json"), "utf8").replace(/^\uFEFF/, "")); } catch { /* sem config válida: defeitos */ }
  const v = cfg && typeof cfg === "object" ? cfg[key] : undefined;
  if (typeof v !== "string" || !v || path.isAbsolute(v)) return fallback;
  const rel = path.relative(dest, path.resolve(dest, v));
  return rel.startsWith("..") || path.isAbsolute(rel) ? fallback : v;
}

// comando de testes do projeto-alvo, só a partir de ficheiros de manifesto (nunca executa nada); sem testes -> null
function detectTestCmd(dest) {
  const read = (f) => { try { return fs.readFileSync(path.join(dest, f), "utf8").replace(/^\uFEFF/, ""); } catch { return null; } };
  const pkg = read("package.json");
  if (pkg !== null) {
    try {
      const t = JSON.parse(pkg).scripts?.test;
      if (typeof t === "string" && t.trim() && !/no test specified/.test(t)) return "npm test";
    } catch { /* package.json inválido: ignora */ }
  }
  if (read("pytest.ini") !== null) return "pytest";
  const pyproject = read("pyproject.toml");
  if (pyproject !== null && /^[ \t]*\[tool\.pytest/m.test(pyproject)) return "pytest";
  if (read("Cargo.toml") !== null) return "cargo test";
  if (read("go.mod") !== null) return "go test ./...";
  return null;
}

// grava test.cmd em kaizen.config.json: nunca sobrescreve um valor existente nem uma config ilegível
function writeTestCmd(dest) {
  const file = path.join(dest, "kaizen.config.json");
  let cfg = {};
  if (fs.existsSync(file)) {
    try { cfg = JSON.parse(fs.readFileSync(file, "utf8").replace(/^\uFEFF/, "")); } catch { return null; }
    if (!cfg || typeof cfg !== "object" || Array.isArray(cfg)) return null;
  }
  const cur = cfg.test;
  if (cur !== undefined && (!cur || typeof cur !== "object" || Array.isArray(cur))) return null;
  if (typeof cur?.cmd === "string" && cur.cmd.trim()) return null;
  const cmd = detectTestCmd(dest);
  if (!cmd) return null;
  cfg.test = { ...cur, cmd };
  fs.writeFileSync(file, JSON.stringify(cfg, null, 2) + "\n");
  return cmd;
}

const METODOS = ["worktree-pr", "worktree-merge", "direto"];

// grava desenvolvimento.metodo em kaizen.config.json: nunca sobrescreve um método existente nem uma config ilegível
function writeMetodo(dest, metodo) {
  const file = path.join(dest, "kaizen.config.json");
  let cfg = {};
  if (fs.existsSync(file)) {
    try { cfg = JSON.parse(fs.readFileSync(file, "utf8").replace(/^\uFEFF/, "")); } catch { return null; }
    if (!cfg || typeof cfg !== "object" || Array.isArray(cfg)) return null;
  }
  const cur = cfg.desenvolvimento;
  if (cur !== undefined && (!cur || typeof cur !== "object" || Array.isArray(cur))) return null;
  if (cur?.metodo !== undefined) return null;
  cfg.desenvolvimento = { ...cur, metodo };
  fs.writeFileSync(file, JSON.stringify(cfg, null, 2) + "\n");
  return metodo;
}

function init(target, metodo) {
  if (metodo !== undefined && !METODOS.includes(metodo)) throw new Error(`método desconhecido: ${metodo} (${METODOS.join("|")})`);
  const dest = path.resolve(target || ".");
  if (fs.existsSync(dest) && !fs.statSync(dest).isDirectory()) throw new Error(`${dest} não é um diretório`);
  fs.mkdirSync(dest, { recursive: true });
  const spRoot = path.join(dest, configDir(dest, "spRoot", "knowledge/projects/kaizen"));
  // DR/DP seguem docsRoot só se a config o define; sem ele ficam ao lado dos SPs (comportamento anterior)
  const docsRel = configDir(dest, "docsRoot", "");
  const docsRoot = docsRel ? path.join(dest, docsRel) : spRoot;
  for (const d of ["sp", "dr", "dp"]) for (const s of ["TODO", "Doing", "Done"]) fs.mkdirSync(path.join(d === "sp" ? spRoot : docsRoot, "_default", d, s), { recursive: true });
  const testCmd = writeTestCmd(dest);
  if (testCmd) console.log(`test.cmd detetado: ${testCmd} (editável em kaizen.config.json)`);
  if (metodo) {
    if (writeMetodo(dest, metodo)) console.log(`desenvolvimento.metodo: ${metodo} (kaizen.config.json)`);
    else console.log("desenvolvimento.metodo mantido: já definido ou kaizen.config.json ilegível");
  }
  console.log(`init: pastas de SP, DR e DP criadas em ${dest}`);
  return 0;
}

module.exports = { init, configDir };
