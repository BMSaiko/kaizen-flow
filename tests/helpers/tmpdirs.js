"use strict";
const fs = require("fs");
const os = require("os");
const path = require("path");
const { after } = require("node:test");

const created = [];

function mkTmp(prefix) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  created.push(dir);
  return dir;
}

function cleanupTmp() {
  while (created.length) {
    fs.rmSync(created.pop(), { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  }
}

after(cleanupTmp);

module.exports = { mkTmp, cleanupTmp };
