"use strict";
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");
const NATIVE = ["rust"];

const ROOT = path.join(__dirname, "..");
const pkg = require("../package.json");

test("as peças nativas existem e estão em package.json files", () => {
  assert.deepStrictEqual(NATIVE, ["rust"]);
  for (const d of NATIVE) {
    assert.ok(fs.existsSync(path.join(ROOT, d, "Cargo.toml")), `${d}/Cargo.toml`);
    assert.ok(pkg.files.includes(d), `${d} em files`);
  }
  assert.ok(pkg.files.includes("!rust/target"), "target fora do pacote");
});

test("npm pack inclui rust/ (fontes e Cargo.lock) e exclui rust/target", () => {
  const r = spawnSync("npm", ["pack", "--dry-run", "--json", "--ignore-scripts"], { cwd: ROOT, encoding: "utf8", shell: process.platform === "win32" });
  assert.strictEqual(r.status, 0, r.stderr);
  const list = JSON.parse(r.stdout)[0].files.map((f) => f.path);
  for (const f of ["rust/Cargo.toml", "rust/Cargo.lock", "rust/kf/src/main.rs", "rust/kf-core/src/lib.rs", "bin/kf-dispatch.js"]) assert.ok(list.includes(f), f);
  assert.ok(!list.some((f) => f.startsWith("rust/target/")), "rust/target no pacote");
});
