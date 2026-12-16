"use strict";
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const path = require("path");
const { mkTmp } = require("./helpers/tmpdirs");
const { spawnSync } = require("child_process");

const { BIN, kaizen } = require("./helpers/sandbox");
const run = (...a) => kaizen(a);
const PY = "py";

test("term --help lista ls|michi|limpar|retomar", () => {
  const r = run("term", "--help");
  assert.strictEqual(r.status, 0);
  for (const s of ["ls", "michi", "limpar", "retomar"]) assert.match(r.stdout, new RegExp(`^  ${s}\\b`, "m"));
  assert.doesNotMatch(r.stdout, new RegExp("^ {2}orq\\b", "m"));
});

test("term sem argumentos mostra a ajuda; subcomando desconhecido falha", () => {
  assert.strictEqual(run("term").status, 0);
  const r = run("term", "xx");
  assert.strictEqual(r.status, 1);
  assert.match(r.stderr, /desconhecido/);
});

test("init instala os recursos de term (wez-layouts, driver) e nenhum ficheiro Python", () => {
  const d = mkTmp("kaizen-term-");
  assert.strictEqual(run("init", d, "--harness", "claude").status, 0);
  for (const f of ["wez-layouts/dev.json", "ds_verify_driver.js"]) {
    assert.ok(fs.existsSync(path.join(d, "scripts", f)), f);
  }
  const pys = fs.readdirSync(path.join(d, "scripts")).filter((f) => f.endsWith(`.${PY}`));
  assert.deepStrictEqual(pys, []);
});

test("term ls num projeto limpo: rc 0, sem SPs, --json devolve []", () => {
  const d = mkTmp("kaizen-ls-");
  assert.strictEqual(run("init", d, "--harness", "claude").status, 0);
  const vazio = mkTmp("kaizen-ls-estado-");
  const env = { ...process.env, HERDR_PANE_ID: "", WEZTERM_PANE: "", TMUX_PANE: "", SP_FILA_ROOT: vazio };
  const t = spawnSync("node", [BIN, "term", "ls"], { encoding: "utf8", env, cwd: d });
  assert.strictEqual(t.status, 0, t.stderr);
  assert.match(t.stdout, /sem SPs/);
  assert.match(t.stderr, /aviso/);
  const j = spawnSync("node", [BIN, "term", "ls", "--json"], { encoding: "utf8", env, cwd: d });
  assert.strictEqual(j.status, 0);
  assert.deepStrictEqual(JSON.parse(j.stdout), []);
});

test("term michi num projeto limpo: sem elegíveis rc 0; SP inexistente rc 2 sem lançar nada", () => {
  const d = mkTmp("kaizen-arranque-");
  assert.strictEqual(run("init", d, "--harness", "claude").status, 0);
  const env = { ...process.env, HERDR_PANE_ID: "", WEZTERM_PANE: "", TMUX_PANE: "" };
  const t = (...a) => spawnSync("node", [BIN, "term", ...a], { encoding: "utf8", env, cwd: d, input: "" });
  const m = t("michi");
  assert.strictEqual(m.status, 0, m.stderr);
  assert.match(m.stdout, /sem SPs elegíveis/);
  const x = t("michi", "--slug", "nao-existe", "--sim");
  assert.strictEqual(x.status, 2);
  assert.match(x.stderr, /não elegível/);
});
