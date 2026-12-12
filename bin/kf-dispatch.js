"use strict";
// Dispatcher: cada comando corre no binário Rust `kf` se o binário existir; senão falha com erro explícito.
const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");

const PKG = path.resolve(__dirname, "..");
// comandos que só correm no binário Rust; um nome novo = uma linha aqui
const RUST_ONLY = new Set(["version", "sp-validate-hook", "context-budget", "da-stop", "sp-list"]);

// KF_BIN (caminho explícito) ou rust/target/{release,debug}/kf; null se não existir
function findBinary(env = process.env, exists = fs.existsSync) {
  const exe = process.platform === "win32" ? "kf.exe" : "kf";
  const cands = [env.KF_BIN, path.join(PKG, "rust", "target", "release", exe), path.join(PKG, "rust", "target", "debug", exe)].filter(Boolean);
  return cands.find((c) => exists(c)) || null;
}

// { via: "rust", bin } | { via: "missing" } | null (comando desconhecido)
function resolve(cmd, env = process.env, exists = fs.existsSync) {
  if (!RUST_ONLY.has(cmd)) return null;
  const bin = findBinary(env, exists);
  return bin ? { via: "rust", bin } : { via: "missing" };
}

// corre o comando e devolve o rc
function dispatch(cmd, args = [], env = process.env) {
  const r = resolve(cmd, env, fs.existsSync);
  if (!r) { console.error(`erro: comando sem equivalente: ${cmd}`); return 1; }
  if (r.via === "missing") { console.error(`erro: ${cmd} precisa do binário kf (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)`); return 1; }
  const out = spawnSync(r.bin, [cmd, ...args], { stdio: "inherit", env });
  return out.status === null ? 1 : out.status;
}

function dispatchRust(cmd, args = [], env = process.env, cwd = process.cwd()) {
  const bin = findBinary(env);
  if (!bin) { console.error("erro: falta o binário kf (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)"); return 1; }
  const out = spawnSync(bin, [cmd, ...args], { stdio: "inherit", env, cwd });
  return out.status === null ? 1 : out.status;
}

module.exports = { RUST_ONLY, findBinary, resolve, dispatch, dispatchRust };