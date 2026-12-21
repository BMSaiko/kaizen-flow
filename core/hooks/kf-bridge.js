'use strict';
const fs = require('fs');
const { spawnSync } = require('child_process');

function run(only, defaultRoot) {
  let input = '';
  try {
    input = fs.readFileSync(0, 'utf8');
  } catch {}
  const bin = process.env.KF_BIN || 'kf';
  const r = spawnSync(bin, ['guard', 'check', '--only', only], {
    input,
    encoding: 'utf8',
    env: { ...process.env, CLAUDE_PROJECT_DIR: process.env.CLAUDE_PROJECT_DIR || defaultRoot },
  });
  if (r.error || r.status === null) process.exit(0);
  if (r.stderr) process.stderr.write(r.stderr);
  process.exit(r.status === 2 ? 2 : 0);
}

module.exports = { run };
