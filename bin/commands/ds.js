"use strict";
// `kaizen ds init|validate|export|lint|verify`: design system do projeto atual.
// init|validate|export|lint correm no binário `kf` (`kf ds-<sub>`); verify (orquestração Playwright) fica em core/scripts/ds-verify.py.
const path = require("path");
const { spawnSync } = require("child_process");
const { py } = require("./python.js");
const { findBinary } = require("../kf-dispatch.js");

const KF = ["init", "validate", "export", "lint"];

function run(args) {
  const [sub, ...rest] = args;
  if (!KF.includes(sub) && sub !== "verify") {
    console.error("uso: kaizen ds <init <projeto> [--primaria #hex] [--neutra #hex] [--force] | validate [--dir D] | export [--dir D] [--out D] | lint [--dir D] | verify [--dir D] [--atualizar-baselines]>");
    return sub ? 1 : 0;
  }
  if (sub === "verify") return py([path.join(__dirname, "..", "..", "core", "scripts", "ds-verify.py"), ...rest], process.cwd());
  const bin = findBinary();
  if (!bin) { console.error("erro: binário kf ausente (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)"); return 1; }
  const r = spawnSync(bin, [`ds-${sub}`, ...rest], { stdio: "inherit", cwd: process.cwd() });
  return r.status === null ? 1 : r.status;
}

module.exports = { run };
