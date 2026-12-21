"use strict";
const fs = require("fs");
const path = require("path");
const { detectMode } = require("../mode.js");
const { init, configDir } = require("./init.js");
const { homedir } = require("../env.js");
const { formatar } = require("./erros.js");
const { findBinary } = require("../kf-dispatch.js");
const { spawnSync } = require("child_process");

function checkInstall(dir) {
  const root = path.join(dir, configDir(dir, "spRoot", "knowledge/projects/kaizen"));
  return fs.existsSync(root) ? [] : [`falta: ${path.relative(dir, root)}`];
}

function doctor(target, fix = false) {
  const dir = path.resolve(target || ".");
  if (!fs.existsSync(dir) || !fs.statSync(dir).isDirectory()) {
    console.error(formatar("EC-046", `${dir} não é um diretório`, "o doctor verifica a instalação dentro de uma pasta de projeto", "nada alterado", "`kaizen doctor <pasta do projeto>`"));
    return 1;
  }
  let problems = checkInstall(dir);
  if (problems.length && fix) {
    console.log(`doctor --fix: a repor ${problems.length} problema(s) (nada existente é sobrescrito)`);
    init(dir);
    problems = checkInstall(dir);
  }
  if (problems.length) {
    const lista = problems.slice(0, 5).join("; ") + (problems.length > 5 ? ` (+${problems.length - 5})` : "");
    console.error(formatar("EC-047", `faltam ${problems.length} peça(s) do kaizen: ${lista}`, "instalação parcial, apagada ou de uma versão anterior",
      fix ? "o --fix repôs o que pôde; nada existente foi sobrescrito" : "nada alterado", fix ? "rever as peças acima à mão" : `\`kaizen doctor ${target || "."} --fix\` repõe as que faltam`));
  }
  let rc = problems.length ? 1 : 0;
  const root = path.join(dir, configDir(dir, "spRoot", "knowledge/projects/kaizen"));
  const sps = [];
  (function walk(d) {
    if (!fs.existsSync(d)) return;
    for (const e of fs.readdirSync(d, { withFileTypes: true })) {
      const p = path.join(d, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.name.endsWith(".md") && /\/sp\/(TODO|Doing|Done)\//.test(p.replace(/\\/g, "/")) && !e.name.startsWith("_")) sps.push(p);
    }
  })(root);
  if (sps.length) {
    const kf = findBinary();
    if (!kf) { console.error("falta: binário kf (KF_BIN ou rust/target/release/kf) para validar os SPs"); rc = 1; }
    else rc = (spawnSync(kf, ["sp-validate", ...sps], { cwd: dir, stdio: "inherit" }).status || 0) || rc;
  }
  const m = detectMode();
  console.log(`handoff: ${m.mode} (${m.backend})`);
  console.log(rc === 0 ? `doctor: ok (${sps.length} SPs)` : "doctor: problemas");
  return rc;
}

module.exports = { doctor };
