'use strict';
// PreToolUse (Bash, PowerShell): bloqueia git commit|push|add|checkout|switch|merge
// no repo do vault quando a branch atual não é `master`.
// `git checkout master` / `git switch master` passam sempre (é o remédio).
// Worktree de agente (branch `agent/*`, fora do root): permitido; o root exige sempre `master`.
// Repos fora do vault (ex.: a raiz dos repos de código, `code_root()`) não são afetados.
const path = require('path');
const { execFileSync } = require('child_process');
const { readInput, tokenize, program } = require('./lib');

const GUARDED = new Set(['commit', 'push', 'add', 'checkout', 'switch', 'merge']);
const SWITCHERS = new Set(['checkout', 'switch']);

function norm(p) {
  const out = p
    .replace(/\\/g, '/')
    .replace(/^\/([a-zA-Z])\//, (_, d) => d.toUpperCase() + ':/')
    .replace(/\/+$/, '');
  // só o Windows ignora maiúsculas; no Linux/macOS minúsculas apontariam para outra pasta
  return process.platform === 'win32' ? out.toLowerCase() : out;
}

function toWin(p) {
  return p.replace(/^\/([a-zA-Z])\//, (_, d) => d.toUpperCase() + ':/');
}

const ROOT_DIR = process.env.CLAUDE_PROJECT_DIR || path.resolve(__dirname, '..', '..');
const ROOT = norm(ROOT_DIR);

function git(dir, args) {
  try {
    return execFileSync('git', ['-C', dir, ...args], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
      timeout: 5000,
      windowsHide: true,
      env: { ...process.env, GIT_OPTIONAL_LOCKS: '0' },
    }).trim();
  } catch {
    return null;
  }
}

// Procura um comando git guardado; devolve { sub, dir } ou null.
function check(command, cwd) {
  let base = cwd;
  for (const toks of tokenize(command)) {
    const p = program(toks);
    if (!p) continue;
    if (p.name === 'cd' || p.name === 'set-location') {
      const target = p.rest.find((t) => !t.startsWith('-'));
      if (target && !target.startsWith('~')) base = path.resolve(base, toWin(target));
      continue;
    }
    if (p.name !== 'git') continue;

    let dir = base;
    let i = 0;
    const r = p.rest;
    while (i < r.length && r[i].startsWith('-')) {
      if (r[i] === '-C' && r[i + 1]) {
        dir = path.resolve(dir, toWin(r[i + 1]));
        i += 2;
      } else if (r[i] === '-c' && r[i + 1]) {
        i += 2;
      } else {
        i++;
      }
    }
    const sub = r[i];
    if (!sub || !GUARDED.has(sub)) continue;

    const args = r.slice(i + 1).filter((t) => !t.startsWith('-'));
    if (SWITCHERS.has(sub) && args[0] === 'master') continue;
    return { sub, dir };
  }
  return null;
}

try {
  const input = readInput();
  const command = input && input.tool_input && input.tool_input.command;
  if (typeof command === 'string') {
    const hit = check(command, input.cwd || process.cwd());
    if (hit) {
      const top = git(hit.dir, ['rev-parse', '--show-toplevel']);
      // root do vault = pai do git-common-dir; um worktree de agente partilha o mesmo .git
      const common = git(hit.dir, ['rev-parse', '--path-format=absolute', '--git-common-dir']);
      const rootCommon = git(ROOT_DIR, ['rev-parse', '--path-format=absolute', '--git-common-dir']);
      const mainRoot = rootCommon ? norm(path.dirname(rootCommon)) : ROOT;
      const sameVault = common && rootCommon && norm(common) === norm(rootCommon);
      if (top && (norm(top) === ROOT || norm(top) === mainRoot || sameVault)) {
        let branch = git(hit.dir, ['rev-parse', '--abbrev-ref', 'HEAD']);
        // durante um rebase a HEAD está destacada: usar a branch original (resolver conflitos exige `git add`)
        if (branch === 'HEAD') {
          for (const d of ['rebase-merge', 'rebase-apply']) {
            const f = git(hit.dir, ['rev-parse', '--path-format=absolute', '--git-path', `${d}/head-name`]);
            try {
              branch = require('fs').readFileSync(f, 'utf8').trim().replace(/^refs\/heads\//, '');
              break;
            } catch {}
          }
        }
        const agentWorktree = branch && branch.startsWith('agent/') && norm(top) !== mainRoot;
        if (branch && branch !== 'master' && !agentWorktree) {
          process.stderr.write(
            `HEIMDALL: "git ${hit.sub}" bloqueado — o vault está na branch "${branch}", não em master. ` +
              `Corre primeiro: git checkout master\n`
          );
          process.exit(2);
        }
      }
    }
  }
} catch {
  // falha aberta: um erro do hook nunca deve bloquear a sessão
}
process.exit(0);
