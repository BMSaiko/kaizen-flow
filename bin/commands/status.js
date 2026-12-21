"use strict";
// `kaizen status [repo]`: lista os SPs do projeto alvo. Sem --root o sp-list sobe ao .git do cwd e
// responde vazio num alvo sem git; sem validar o alvo respondia vazio também num diretório sem init.
const fs = require("fs");
const path = require("path");
const { dispatchRust } = require("../kf-dispatch.js");
const { formatar } = require("./erros.js");
const { configDir } = require("./init.js");

function status(target) {
  const dir = path.resolve(target || ".");
  if (!fs.existsSync(path.join(dir, configDir(dir, "spRoot", "knowledge/projects/kaizen")))) {
    console.error(formatar("EC-057", `${dir} não tem o kaizen instalado`, "o status lista os SPs do projeto onde `kaizen init` foi corrido",
      "nada alterado", `\`kaizen init ${target || "."}\` instala o kaizen nessa pasta`));
    return 1;
  }
  return dispatchRust("sp-list", ["--all", "--root", dir], process.env, dir);
}

module.exports = { status };
