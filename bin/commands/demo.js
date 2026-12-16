"use strict";
const fs = require("fs");
const os = require("os");
const path = require("path");
const { spawnSync } = require("child_process");
const { init } = require("./init.js");
const { findBinary } = require("../kf-dispatch.js");

const PROJECT = "demo";

// corre um comando no projeto de exemplo; falha (exceção) se o rc não for 0
function run(cmd, args, cwd, label, okRcs = [0]) {
  const r = spawnSync(cmd, args, { cwd, encoding: "utf8", env: { ...process.env, KF_BIN: findBinary() || "", KF_SP_ROOT: path.join(cwd, "_sp_root") } });
  if (!okRcs.includes(r.status)) throw new Error(`${label} falhou (rc ${r.status}): ${(r.stderr || r.stdout || "").trim()}`);
  for (const line of (r.stdout || "").split(/\r?\n/).filter(Boolean)) console.log(`    ${line}`);
  return r.stdout || "";
}

// `kaizen demo [--keep]`: cria um repo temporário, instala o kaizen-flow e percorre um SP sem rede nem agente
function demo(args) {
  const unknown = args.filter((a) => a !== "--keep");
  if (unknown.length) throw new Error(`argumentos desconhecidos: ${unknown.join(" ")} (uso: kaizen demo [--keep])`);
  const keep = args.includes("--keep");
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "kaizen-demo-"));
  console.log(`demo: ${dir}`);
  const kf = findBinary();
  if (!kf) throw new Error("falta: binário kf (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)");
  const kfRun = (rest, label, okRcs) => run(kf, rest, dir, label, okRcs);
  try {
    console.log("[init] repo git novo e peças do kaizen-flow (skills, comandos, scripts)");
    run("git", ["init", "-q"], dir, "git init");
    init(dir, "claude");
    const sps = path.join(dir, "knowledge", "projects", "kaizen", PROJECT, "sp");
    for (const s of ["TODO", "Doing", "Done"]) fs.mkdirSync(path.join(sps, s), { recursive: true });
    for (const s of ["TODO", "Doing", "Done"]) fs.mkdirSync(path.join(dir, "_sp_root", PROJECT, s), { recursive: true });

    console.log("[sp-new] um SP (super prompt = user story) nasce em TODO com um gate verificável");
    const out = kfRun(["sp-new", "--project", PROJECT, "--slug", "ola", "--priority", "P3", "--gate", "node --version"], "sp-new");
    const slug = path.basename(out.trim().split(/\r?\n/).pop().trim(), ".md");
    if (!slug) throw new Error("sp-new não devolveu o SP criado");

    console.log("[doing] o SP passa a Doing: o trabalho começa");
    kfRun(["sp-move", slug, "doing"], "sp-move doing");

    console.log("[gates] os gates do SP correm e cada comando mostra o seu RC");
    kfRun(["sp-gates", slug], "sp-gates");

    console.log("[done] gates verdes: o SP fecha em Done");
    kfRun(["sp-move", slug, "done"], "sp-move done");

    console.log("[report] o report resume o que foi alterado, verificado e provado (rc 3 = «Dificuldades» vazia: o /reflect preenche-a num ciclo real)");
    kfRun(["sp-report", slug], "sp-report", [0, 3]);

    console.log(`demo concluída: o ciclo SP -> gates -> Done correu em ${dir}${keep ? "" : " (apagado no fim; usa --keep para o guardar)"}`);
  } finally {
    if (!keep) fs.rmSync(dir, { recursive: true, force: true });
  }
}

module.exports = { demo };
