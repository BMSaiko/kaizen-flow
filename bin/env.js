"use strict";
const os = require("os");

// diretório pessoal; um só sítio para o sync e o doctor
const homedir = () => os.homedir();

module.exports = { homedir };
