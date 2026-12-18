#!/usr/bin/env node
"use strict";
const { ADAPTERS } = require("./commands/adapters.js");
const { init } = require("./commands/init.js");
const { doctor } = require("./commands/doctor.js");

const argv = process.argv.slice(2);
const hi = argv.indexOf("--harness");
let harness = "claude";
if (hi >= 0) {
  harness = argv.splice(hi, 2)[1];
  if (!ADAPTERS[harness]) { console.error(`erro: --harness requer um de ${Object.keys(ADAPTERS).join("|")} (recebido: ${harness === undefined ? "nada" : harness})`); process.exit(1); }
}
const fi = argv.indexOf("--fix");
const fix = fi >= 0 && !!argv.splice(fi, 1);
const ci = argv.indexOf("--codex-config");
const codexConfig = ci >= 0 ? argv.splice(ci, 2)[1] : undefined;
const mi = argv.indexOf("--metodo");
const metodo = mi >= 0 ? argv.splice(mi, 2)[1] : undefined;
if (mi >= 0 && !metodo) { console.error("erro: --metodo requer um de worktree-pr|worktree-merge|direto"); process.exit(1); }
const [cmd, arg] = argv;
const cmds = {
  init: () => init(arg, harness, metodo),
  usage: () => process.exit(require("./kf-dispatch.js").dispatchRust("usage", argv.slice(1))),
  report: () => process.exit(require("./kf-dispatch.js").dispatchRust("report", argv.slice(1))),
  doctor: () => process.exit(doctor(arg, harness, fix, codexConfig)),
  status: () => process.exit(require("./commands/status.js").status(arg)),
  audit: () => require("./commands/audit.js").run(arg),
  catalog: () => process.exit(require("./kf-dispatch.js").dispatchRust("catalog", argv.slice(1))),
  demo: () => require("./commands/demo.js").demo(argv.slice(1)),
  term: () => process.exit(require("./commands/term.js").run(argv.slice(1))),
  resume: () => process.exit(require("./kf-dispatch.js").dispatchRust("sp-resume", argv.slice(1))),
  ds: () => process.exit(require("./commands/ds.js").run(argv.slice(1))),
  quality: () => process.exit(require("./kf-dispatch.js").dispatchRust("quality", argv.slice(1))),
  version: () => process.exit(require("./kf-dispatch.js").dispatch("version", argv.slice(1))),
  preflight: () => process.exit(require("./kf-dispatch.js").dispatchRust("sp-preflight", [...argv.slice(1), ...(fix ? ["--fix"] : [])])),
  "docs-check": () => process.exit(require("./kf-dispatch.js").dispatchRust("docs-check", argv.slice(1))),
  "docs-init": () => process.exit(require("./kf-dispatch.js").dispatchRust("docs-init", argv.slice(1))),
  "feature-map": () => process.exit(require("./kf-dispatch.js").dispatchRust("feature-map", argv.slice(1))),
};
if (!Object.hasOwn(cmds, cmd)) {
  console.log(`kaizen <init [repo] [--metodo worktree-pr|worktree-merge|direto] [--harness ${Object.keys(ADAPTERS).join("|")}] | doctor [repo] [--harness h] [--fix] | status [repo] | usage [flags] | report [--week YYYY-WNN] [flags] | audit [dir] | catalog [render|--check|--json|--no-run] | term <ls|michi|limpar|retomar> | resume [slug] [--from <passo>] [--restart] | quality [--base REF] [--so etapa...] [--lista] | version | preflight [slug] [--repo dir] [--fix] [--json] | ds <init|validate|export> | demo [--keep] | docs-check [repo] [--json] | docs-init [repo] [--json] | feature-map check [repo] [--json]>`);
  process.exit(cmd ? 1 : 0);
}
try {
  cmds[cmd]();
} catch (e) {
  console.error(`erro: ${e.message}`);
  process.exit(1);
}
