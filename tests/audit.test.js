"use strict";
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const path = require("path");
const { mkTmp } = require("./helpers/tmpdirs");
const { audit, PATTERNS } = require("../bin/audit.js");

function tmp() {
  return mkTmp("kaizen-audit-");
}

test("repo limpo passa", () => {
  const d = tmp();
  fs.writeFileSync(path.join(d, "a.md"), "# Hello\nplain text\n");
  assert.deepStrictEqual(audit(d), []);
});

test("cada padrão proibido plantado é detetado", () => {
  for (const [name, sample] of [
    ["bruno", "owner: Bruno"],
    ["heimdall", "HEIMDALL guard"],
    ["windows-user-path", "C:\\Users\\someone\\x"],
    ["wikilink", "see [[note]]"],
    ["verbose-guard", "verbose-guard.txt"],
    ["email", "contact: someone@example.com"],
    ["token", "key = sk-abcdefghijklmnop1234"],
    ["token", "ghp_abcdefghijklmnopqrstuvwx"],
    ["private-key", "-----BEGIN RSA PRIVATE KEY-----"],
  ]) {
    const d = tmp();
    fs.writeFileSync(path.join(d, "f.md"), sample);
    const hits = audit(d);
    assert.ok(hits.some((h) => h.pattern === name), `não detetou ${name}`);
  }
  assert.strictEqual(PATTERNS.length, 8);
});

test("ignora node_modules, target e coverage", () => {
  const d = tmp();
  for (const dir of ["node_modules", "target", "coverage"]) {
    fs.mkdirSync(path.join(d, dir), { recursive: true });
    fs.writeFileSync(path.join(d, dir, "x.md"), "bruno");
    fs.writeFileSync(path.join(d, dir, "y.txt"), "[[bin]] nota [[nota]]");
  }
  assert.deepStrictEqual(audit(d), []);
});

test("cabeçalho TOML [[bin]] não é wikilink, mas [[nota]] num .toml sim", () => {
  const d = tmp();
  fs.writeFileSync(path.join(d, "Cargo.toml"), "[[bin]]\nname = \"x\"\n");
  assert.deepStrictEqual(audit(d), []);
  fs.writeFileSync(path.join(d, "Cargo.toml"), "note = \"see [[note]]\"\n");
  assert.deepStrictEqual(audit(d).map((h) => h.pattern), ["wikilink"]);
});
