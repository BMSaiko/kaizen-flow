"use strict";
// Dispatcher strangler: cada comando corre no binário Rust `kf` só se estiver em KF_RS
// (lista separada por vírgulas) e o binário existir; senão corre o .py. Reverter = tirar o nome de KF_RS.
const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");

const PKG = path.resolve(__dirname, "..");
// comando -> script Python equivalente (relativo a core/scripts); um nome novo = uma linha aqui
const PY_SCRIPTS = { version: "kf_version.py", "context-budget": "context-budget.py", "da-stop": "da-stop.py", "sp-validate": "sp-validate.py", "sp-validate-hook": "sp-validate-hook.py" };

function rustEnabled(cmd, env) {
  return String(env.KF_RS || "").split(",").map((s) => s.trim()).filter(Boolean).includes(cmd);
}

// KF_BIN (caminho explícito) ou rust/target/{release,debug}/kf; null se não existir
function findBinary(env = process.env, exists = fs.existsSync) {
  const exe = process.platform === "win32" ? "kf.exe" : "kf";
  const cands = [env.KF_BIN, path.join(PKG, "rust", "target", "release", exe), path.join(PKG, "rust", "target", "debug", exe)].filter(Boolean);
  return cands.find((c) => exists(c)) || null;
}

// { via: "rust", bin } | { via: "py", script } | null (comando desconhecido)
function resolve(cmd, env = process.env, exists = fs.existsSync) {
  if (!Object.hasOwn(PY_SCRIPTS, cmd)) return null;
  if (rustEnabled(cmd, env)) {
    const bin = findBinary(env, exists);
    if (bin) return { via: "rust", bin };
  }
  return { via: "py", script: path.join(PKG, "core", "scripts", PY_SCRIPTS[cmd]) };
}

// corre o comando e devolve o rc
function dispatch(cmd, args = [], env = process.env) {
  const r = resolve(cmd, env);
  if (!r) { console.error(`erro: comando sem equivalente: ${cmd}`); return 1; }
  if (r.via === "rust") {
    const out = spawnSync(r.bin, [cmd, ...args], { stdio: "inherit", env });
    return out.status === null ? 1 : out.status;
  }
  const { py } = require("./commands/python.js");
  return py([r.script, ...args], process.cwd());
}

module.exports = { PY_SCRIPTS, rustEnabled, findBinary, resolve, dispatch };
