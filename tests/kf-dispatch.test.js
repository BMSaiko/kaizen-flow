"use strict";
const test = require("node:test");
const assert = require("node:assert");
const path = require("path");
const { spawnSync } = require("child_process");
const { resolve, findBinary } = require("../bin/kf-dispatch.js");

const KAIZEN = path.join(__dirname, "..", "bin", "kaizen.js");
const BIN = "/fake/kf";
const sempre = () => true;
const nunca = () => false;

test("KF_RS com o comando e binário presente -> rust", () => {
  assert.deepStrictEqual(resolve("version", { KF_RS: "version", KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
  assert.strictEqual(resolve("version", { KF_RS: "outro, version", KF_BIN: BIN }, sempre).via, "rust");
});

test("sem KF_RS (ou sem o comando) -> .py", () => {
  for (const env of [{}, { KF_RS: "" }, { KF_RS: "outro" }, { KF_BIN: BIN }]) {
    const r = resolve("version", env, sempre);
    assert.strictEqual(r.via, "py");
    assert.match(r.script, /core[\\/]scripts[\\/]kf_version\.py$/);
  }
});

test("KF_RS mas binário ausente -> .py", () => {
  assert.strictEqual(resolve("version", { KF_RS: "version", KF_BIN: BIN }, nunca).via, "py");
  assert.strictEqual(findBinary({}, nunca), null);
});

test("comando sem equivalente -> null", () => {
  assert.strictEqual(resolve("nao-existe", { KF_RS: "nao-existe", KF_BIN: BIN }, sempre), null);
});

test("kaizen version sem KF_RS corre o .py e imprime a versão do pacote", () => {
  const env = { ...process.env };
  delete env.KF_RS;
  const r = spawnSync(process.execPath, [KAIZEN, "version"], { encoding: "utf8", env });
  assert.strictEqual(r.status, 0, r.stderr);
  assert.strictEqual(r.stdout.replace(/\r\n/g, "\n"), `{"version": "${require("../package.json").version}"}\n`);
});

test("kaizen version com KF_RS e binário ausente cai no .py", () => {
  const r = spawnSync(process.execPath, [KAIZEN, "version"], { encoding: "utf8", env: { ...process.env, KF_RS: "version", KF_BIN: path.join(__dirname, "nao-existe") } });
  assert.strictEqual(r.status, 0, r.stderr);
  assert.strictEqual(r.stdout.replace(/\r\n/g, "\n"), `{"version": "${require("../package.json").version}"}\n`);
});

test("context-budget: com KF_RS chama o Rust, sem KF_RS o .py", () => {
  assert.deepStrictEqual(resolve("context-budget", { KF_RS: "context-budget", KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
  const r = resolve("context-budget", { KF_BIN: BIN }, sempre);
  assert.strictEqual(r.via, "py");
  assert.match(r.script, /core[\\/]scripts[\\/]context-budget\.py$/);
});

test("da-stop: com KF_RS chama o Rust, sem KF_RS o .py", () => {
  assert.deepStrictEqual(resolve("da-stop", { KF_RS: "da-stop", KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
  const r = resolve("da-stop", { KF_BIN: BIN }, sempre);
  assert.strictEqual(r.via, "py");
  assert.match(r.script, /core[\\/]scripts[\\/]da-stop\.py$/);
});
