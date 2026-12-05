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

test("binário presente -> rust por defeito, com ou sem KF_RS", () => {
  assert.deepStrictEqual(resolve("version", { KF_RS: "version", KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
  assert.strictEqual(resolve("version", { KF_BIN: BIN }, sempre).via, "rust");
});

test("version sem binário (ou KF_RS=0) -> missing, sem .py", () => {
  assert.deepStrictEqual(resolve("version", { KF_BIN: BIN }, nunca), { via: "missing" });
  assert.deepStrictEqual(resolve("version", { KF_RS: "0", KF_BIN: BIN }, sempre), { via: "missing" });
  assert.strictEqual(findBinary({}, nunca), null);
});

test("comando sem equivalente -> null", () => {
  assert.strictEqual(resolve("nao-existe", { KF_RS: "nao-existe", KF_BIN: BIN }, sempre), null);
});

test("kaizen version sem binário falha com erro explícito", () => {
  const r = spawnSync(process.execPath, [KAIZEN, "version"], { encoding: "utf8", env: { ...process.env, KF_BIN: path.join(__dirname, "nao-existe") } });
  if (findBinary({ ...process.env, KF_BIN: undefined })) return;
  assert.strictEqual(r.status, 1);
  assert.match(r.stderr, /precisa do binário kf/);
});

test("context-budget: com KF_RS chama o Rust, sem KF_RS o .py", () => {
  assert.deepStrictEqual(resolve("context-budget", { KF_RS: "context-budget", KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
  const r = resolve("context-budget", { KF_RS: "0", KF_BIN: BIN }, sempre);
  assert.strictEqual(r.via, "py");
  assert.match(r.script, /core[\\/]scripts[\\/]context-budget\.py$/);
});

test("da-stop: com KF_RS chama o Rust, sem KF_RS o .py", () => {
  assert.deepStrictEqual(resolve("da-stop", { KF_RS: "da-stop", KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
  const r = resolve("da-stop", { KF_RS: "0", KF_BIN: BIN }, sempre);
  assert.strictEqual(r.via, "py");
  assert.match(r.script, /core[\\/]scripts[\\/]da-stop\.py$/);
});

test("sp-list: o kf só com --root, --tipo sp e --repo para --tree-closed", () => {
  const env = { KF_RS: "sp-list", KF_BIN: BIN };
  const via = (args) => resolve("sp-list", env, sempre, args).via;
  assert.strictEqual(via(["--root", "x"]), "rust");
  assert.strictEqual(via(["--root=x", "--tipo=sp"]), "rust");
  assert.strictEqual(via([]), "py");
  assert.strictEqual(via(["--root", "x", "--tipo", "dr"]), "py");
  assert.strictEqual(via(["--root", "x", "--tree-closed", "a"]), "py");
  assert.strictEqual(via(["--root", "x", "--tree-closed", "a", "--repo", "r"]), "rust");
  assert.strictEqual(resolve("sp-list", { KF_RS: "0", KF_BIN: BIN }, sempre, ["--root", "x"]).via, "py");
});
