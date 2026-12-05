"use strict";
// Dispatcher: cada comando corre no binário Rust `kf` por defeito se o binário existir; senão corre o .py.
// KF_RS=0|off força o .py (reversão); outros valores de KF_RS são ignorados (já não é preciso listar comandos).
const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");

const PKG = path.resolve(__dirname, "..");
// comando -> script Python equivalente (relativo a core/scripts); um nome novo = uma linha aqui
const RUST_ONLY = new Set(["version", "sp-validate-hook"]);
const PY_SCRIPTS = { "context-budget": "context-budget.py", "da-stop": "da-stop.py", "sp-list": "sp-list.py" };

// comandos que o `kf` só cobre para certos argv; sem predicado = sempre
const RUST_SO_SE = {
  // sem --root a raiz por omissão e o aviso do sp-envelhecer ficam no Python; --tipo dr|dp e --tree-closed sem --repo também
  "sp-list": (args) => {
    const tem = (f) => args.some((a) => a === f || a.startsWith(`${f}=`));
    const tipo = args.findIndex((a) => a === "--tipo" || a.startsWith("--tipo="));
    const valor = tipo < 0 ? "sp" : args[tipo].includes("=") ? args[tipo].split("=")[1] : args[tipo + 1];
    return tem("--root") && valor === "sp" && (!tem("--tree-closed") || tem("--repo"));
  },
};

function rustEnabled(cmd, env) {
  void cmd;
  return !["0", "off"].includes(String(env.KF_RS || "").trim().toLowerCase());
}

// KF_BIN (caminho explícito) ou rust/target/{release,debug}/kf; null se não existir
function findBinary(env = process.env, exists = fs.existsSync) {
  const exe = process.platform === "win32" ? "kf.exe" : "kf";
  const cands = [env.KF_BIN, path.join(PKG, "rust", "target", "release", exe), path.join(PKG, "rust", "target", "debug", exe)].filter(Boolean);
  return cands.find((c) => exists(c)) || null;
}

// { via: "rust", bin } | { via: "py", script } | null (comando desconhecido)
function resolve(cmd, env = process.env, exists = fs.existsSync, args = []) {
  if (RUST_ONLY.has(cmd)) {
    const bin = rustEnabled(cmd, env) ? findBinary(env, exists) : null;
    return bin ? { via: "rust", bin } : { via: "missing" };
  }
  if (!Object.hasOwn(PY_SCRIPTS, cmd)) return null;
  if (rustEnabled(cmd, env) && (RUST_SO_SE[cmd] || (() => true))(args)) {
    const bin = findBinary(env, exists);
    if (bin) return { via: "rust", bin };
  }
  return { via: "py", script: path.join(PKG, "core", "scripts", PY_SCRIPTS[cmd]) };
}

// corre o comando e devolve o rc
function dispatch(cmd, args = [], env = process.env) {
  const r = resolve(cmd, env, fs.existsSync, args);
  if (!r) { console.error(`erro: comando sem equivalente: ${cmd}`); return 1; }
  if (r.via === "missing") { console.error(`erro: ${cmd} precisa do binário kf (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)`); return 1; }
  if (r.via === "rust") {
    const out = spawnSync(r.bin, [cmd, ...args], { stdio: "inherit", env });
    return out.status === null ? 1 : out.status;
  }
  const { py } = require("./commands/python.js");
  return py([r.script, ...args], process.cwd());
}

function dispatchRust(cmd, args = [], env = process.env, cwd = process.cwd()) {
  const bin = findBinary(env);
  if (!bin) { console.error("erro: falta o binário kf (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)"); return 1; }
  const out = spawnSync(bin, [cmd, ...args], { stdio: "inherit", env, cwd });
  return out.status === null ? 1 : out.status;
}

module.exports = { PY_SCRIPTS, RUST_ONLY, rustEnabled, findBinary, resolve, dispatch, dispatchRust };
