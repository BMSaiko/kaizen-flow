"use strict";
const { spawnSync } = require("child_process");
const { findBinary } = require("../kf-dispatch.js");

const SUBS = {
  ls: { ajuda: "painéis com SP, fase, estado e fila (--json, --fila X)", argv: ["term-ls"] },
  michi: { ajuda: "escolher um SP (preview) e lançar o michi num painel", argv: ["term", "michi"] },
  limpar: { ajuda: "limpar painéis e estado órfãos (dry-run; --apply executa)", argv: ["term", "limpar"] },
  retomar: { ajuda: "reabrir o painel de um SP em Doing sem painel", argv: ["term", "retomar"] },
};

function help() {
  const linhas = Object.entries(SUBS).map(([n, s]) => `  ${n.padEnd(8)}${s.ajuda}${s.pendente ? " (por implementar)" : ""}`);
  return `kaizen term <${Object.keys(SUBS).join("|")}> [args...]\n${linhas.join("\n")}`;
}

function run(argv, cwd = process.cwd()) {
  const [sub, ...rest] = argv;
  if (!sub || sub === "--help" || sub === "-h" || sub === "help") { console.log(help()); return 0; }
  if (!Object.hasOwn(SUBS, sub)) { console.error(`erro: subcomando desconhecido: ${sub}\n${help()}`); return 1; }
  const s = SUBS[sub];
  if (s.pendente) { console.error(`kaizen term ${sub}: por implementar (${s.pendente})`); return 2; }
  const bin = findBinary();
  if (!bin) { console.error("erro: binário kf ausente (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)"); return 1; }
  const r = spawnSync(bin, [...s.argv, ...rest], { stdio: "inherit", cwd });
  return r.status ?? 1;
}

module.exports = { run };
