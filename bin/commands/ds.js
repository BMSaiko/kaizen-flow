"use strict";
// `kaizen ds init|validate|export|lint|verify`: design system do projeto atual; tudo corre no binário `kf` (`kf ds-<sub>`).
const { spawnSync } = require("child_process");
const { findBinary } = require("../kf-dispatch.js");

const KF = ["init", "validate", "export", "lint", "verify"];

function run(args) {
  const [sub, ...rest] = args;
  if (!KF.includes(sub)) {
    console.error("uso: kaizen ds <init <projeto> [--primaria #hex] [--neutra #hex] [--force] | validate [--dir D] | export [--dir D] [--out D] | lint [--dir D] | verify [--dir D] [--atualizar-baselines]>");
    return sub ? 1 : 0;
  }
  const bin = findBinary();
  if (!bin) { console.error("erro: binário kf ausente (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)"); return 1; }
  const r = spawnSync(bin, [`ds-${sub}`, ...rest], { stdio: "inherit", cwd: process.cwd() });
  return r.status === null ? 1 : r.status;
}

module.exports = { run };
