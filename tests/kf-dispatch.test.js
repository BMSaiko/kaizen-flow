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

test("binário presente -> rust por defeito", () => {
  assert.deepStrictEqual(resolve("version", { KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
  assert.strictEqual(resolve("version", { KF_BIN: BIN }, sempre).via, "rust");
});

test("version sem binário -> missing, sem Python", () => {
  assert.deepStrictEqual(resolve("version", { KF_BIN: BIN }, nunca), { via: "missing" });
  assert.strictEqual(resolve("version", {}, nunca).via, "missing");
  assert.strictEqual(findBinary({}, nunca), null);
});

test("comando sem equivalente -> null", () => {
  assert.strictEqual(resolve("nao-existe", { KF_BIN: BIN }, sempre), null);
});

test("kaizen version sem binário falha com erro explícito", () => {
  const r = spawnSync(process.execPath, [KAIZEN, "version"], { encoding: "utf8", env: { ...process.env, KF_BIN: path.join(__dirname, "nao-existe") } });
  if (findBinary({ ...process.env, KF_BIN: undefined })) return;
  assert.strictEqual(r.status, 1);
  assert.match(r.stderr, /precisa do binário kf/);
});

test("context-budget e da-stop: só Rust", () => {
  for (const c of ["context-budget", "da-stop"]) {
    assert.deepStrictEqual(resolve(c, { KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
    assert.strictEqual(resolve(c, { KF_BIN: BIN }, nunca).via, "missing");
  }
});

test("sp-list corre sempre no kf", () => {
  assert.deepStrictEqual(resolve("sp-list", { KF_BIN: BIN }, sempre), { via: "rust", bin: BIN });
  assert.strictEqual(resolve("sp-list", { KF_BIN: BIN }, nunca).via, "missing");
});