'use strict';
// PreToolUse (Write, Edit, Bash, PowerShell): escrita num repo gerido só dentro de uma worktree.
// Repos geridos: o vault e os repos sob ~/Documents/code (ou WORKTREE_GUARD_ROOTS, separado por ';').
// Bloqueia Write/Edit e `git commit` com alterações no checkout principal; o remédio é
// `kf sb-worktree ensure <slug> --repo <repo>`.
// Exceções (worktree-excecoes.json, globs relativos ao repo): notas periódicas, INDEX, COMMIT_*.md.
// «Só criar» (CREATE_ONLY): SP novo em sp/TODO — Write de ficheiro inexistente, Write/Edit enquanto não está no git (sub-agente sp-autor preenche), ou commit com status A; SP já no git nunca.
// Leitura livre. Recuperação: HEIMDALL_WORKTREE_GUARD=off. Fora de repos geridos, ou erro interno: permite.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { execFileSync } = require('child_process');
const { readInput, tokenize, program } = require('./lib');

const norm = (p) =>
  p
    .replace(/\\/g, '/')
    .replace(/^\/([a-zA-Z])\//, (_, d) => d.toUpperCase() + ':/')
    .replace(/\/+$/, '')
    .toLowerCase();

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

function globRe(g) {
  let s = '';
  for (let i = 0; i < g.length; i++) {
    const c = g[i];
    if (c === '*') {
      if (g[i + 1] === '*') {
        s += '.*';
        i++;
        if (g[i + 1] === '/') i++;
      } else s += '[^/]*';
    } else if (c === '?') s += '[^/]';
    else s += c.replace(/[.+^${}()|[\]\\]/g, '\\$&');
  }
  return new RegExp('^' + s + '$');
}

const PROJECT_DIR = process.env.CLAUDE_PROJECT_DIR || path.resolve(__dirname, '..', '..');
const EXC = (() => {
  try {
    const own = path.join(PROJECT_DIR, '.claude', 'worktree-excecoes.json');
    const file = fs.existsSync(own) ? own : path.join(__dirname, 'worktree-excecoes.json');
    return JSON.parse(fs.readFileSync(file, 'utf8')).map((g) => globRe(g.toLowerCase()));
  } catch {
    return [];
  }
})();
const excepted = (rel) => EXC.some((re) => re.test(rel.toLowerCase()) || re.test(rel.toLowerCase() + '/'));
const CREATE_ONLY = ['knowledge/projects/*/*/sp/TODO/*.md'].map((g) => globRe(g.toLowerCase()));
const createOnly = (rel) => CREATE_ONLY.some((re) => re.test(rel.toLowerCase()));

function rootOf(dir) {
  const common = git(dir, ['rev-parse', '--path-format=absolute', '--git-common-dir']);
  return common ? path.dirname(common) : null;
}

const VAULT = rootOf(PROJECT_DIR) || PROJECT_DIR;
const CODE_ROOTS = (process.env.WORKTREE_GUARD_ROOTS || path.join(os.homedir(), 'Documents', 'code'))
  .split(';')
  .filter(Boolean)
  .map(norm);

// Repo gerido? Devolve { main, top } se `dir` está no checkout principal de um repo gerido.
function mainCheckout(dir) {
  let d = path.resolve(dir);
  while (!fs.existsSync(d)) {
    const up = path.dirname(d);
    if (up === d) return null;
    d = up;
  }
  const top = git(d, ['rev-parse', '--show-toplevel']);
  const main = rootOf(d);
  if (!top || !main || norm(top) !== norm(main)) return null;
  const managed = norm(main) === norm(VAULT) || CODE_ROOTS.some((r) => norm(main).startsWith(r + '/'));
  return managed ? { main, top } : null;
}

const toWin = (p) => p.replace(/^\/([a-zA-Z])\//, (_, d) => d.toUpperCase() + ':/');

const ASSIGN = /^([A-Za-z_][A-Za-z0-9_]*)=(.*)$/s;

// Expande $NOME e ${NOME} com as atribuições conhecidas; null se sobrar `$` (não resolvido)
// ou se o token veio de aspas simples com `$` (a shell não expande). Valor vazio conta como
// não resolvido (`W=$(pwd)` chega como `W=` porque o tokenizer parte em `$(`).
function expand(tok, vars, literal) {
  if (!tok.includes('$')) return tok;
  if (literal) return null;
  const out = tok.replace(/\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))/g, (m, a, b) => {
    const v = vars[a || b];
    return typeof v === 'string' && v !== '' ? v : m;
  });
  return out.includes('$') ? null : out;
}

function commitDir(command, cwd) {
  let base = cwd;
  let unresolved = false;
  const vars = {};
  const adds = [];
  for (const toks of tokenize(command)) {
    const lit = (k) => !!(toks.literal && toks.literal.has(k));
    const p = program(toks);
    const off = p ? toks.length - p.rest.length : 0;
    const arg = (k) => expand(p.rest[k], vars, lit(off + k));
    // Só atribuições (`W=x`, `export W=x`, `$W = 'x'` não): persistem na shell.
    const soAtrib = !p ? toks : p.name === 'export' ? p.rest : null;
    if (soAtrib) {
      const base0 = !p ? 0 : off;
      soAtrib.forEach((t, k) => {
        const m = ASSIGN.exec(t);
        if (m) vars[m[1]] = expand(m[2], vars, lit(base0 + k));
      });
      continue;
    }
    if (p.name === 'cd' || p.name === 'set-location') {
      const k = p.rest.findIndex((x) => !x.startsWith('-'));
      const t = k < 0 ? null : arg(k);
      if (k >= 0 && t === null) unresolved = true;
      else if (t) base = path.resolve(base, toWin(t === '~' ? os.homedir() : t.startsWith('~/') ? path.join(os.homedir(), t.slice(2)) : t));
      continue;
    }
    if (p.name !== 'git') continue;
    let dir = base;
    let i = 0;
    const r = p.rest;
    while (i < r.length && r[i].startsWith('-')) {
      if (r[i] === '-C' && r[i + 1]) {
        const t = arg(i + 1);
        if (t === null) unresolved = true;
        else dir = path.resolve(dir, toWin(t));
        i += 2;
      } else if (r[i] === '-c' && r[i + 1]) i += 2;
      else i++;
    }
    if (r[i] === 'add') {
      for (const t of r.slice(i + 1)) {
        if (t === '.' || t === '-A' || t === '--all' || t === '-u' || t === '--update') adds.push({ all: true });
        else if (!t.startsWith('-')) adds.push({ dir, file: t });
      }
      continue;
    }
    if (r[i] === 'merge' && !r.slice(i + 1).some((t) => /^--(abort|quit)$/.test(t))) return { dir, all: false, merge: true, adds, unresolved };
    if (r[i] === 'commit') return { dir, all: r.slice(i + 1).some((t) => /^(--all|-[a-zA-Z]*a[a-zA-Z]*)$/.test(t) && !t.startsWith('--m')), adds, unresolved };
  }
  return null;
}

// Slug de um caminho: SP `<projeto>-<nome>-AAAA-MM-DD.md` (ou antigo `<nome>-AAAA-MM-DD.md`) -> slug sem data; senão kebab do nome sem data (espelha slug_of em sb_worktree.rs).
function slugOf(file) {
  const stem = path.basename(String(file).replace(/[\\]/g, '/')).replace(/\.[^.]*$/, '').replace(/-\d{4}-\d{2}-\d{2}$/, '');
  return stem.replace(/[^A-Za-z0-9]+/g, '-').replace(/^-+|-+$/g, '').toLowerCase().slice(0, 31).replace(/-+$/, '') || 'trabalho';
}

function block(what, repo, file, unresolved) {
  const slug = file ? slugOf(file) : '<slug>';
  const map = file ? ` --map "${path.resolve(repo, file)}"` : '';
  process.stderr.write(
    `HEIMDALL worktree-guard: bloqueado — ${what} está no checkout principal de ${repo}. ` +
      (unresolved ? 'Variável de shell não resolvida: usa o caminho literal (ex.: git -C "<worktree>" merge ...). ' : '') +
      `Cria a worktree: kf sb-worktree ensure ${slug}${map} --repo "${repo}" (imprime o caminho na worktree) e trabalha lá. ` +
      `Recuperação: HEIMDALL_WORKTREE_GUARD=off.\n`
  );
  process.exit(2);
}

try {
  if (process.env.HEIMDALL_WORKTREE_GUARD === 'off') process.exit(0);
  const input = readInput();
  const ti = input.tool_input || {};
  const cwd = input.cwd || process.cwd();
  if (ti.file_path) {
    const f = path.resolve(cwd, toWin(ti.file_path));
    const hit = mainCheckout(path.dirname(f));
    const rel = hit && path.relative(hit.top, f).replace(/\\/g, '/');
    const existe = fs.existsSync(f);
    const novo =
      createOnly(rel || '') &&
      ((input.tool_name === 'Write' && !existe) ||
        (['Write', 'Edit'].includes(input.tool_name) && existe && git(hit.top, ['ls-files', '--', rel]) === ''));
    if (hit && !excepted(rel) && !novo) block(`"${ti.file_path}"`, hit.main, f);
  } else if (typeof ti.command === 'string') {
    const c = commitDir(ti.command, cwd);
    const hit = c && mainCheckout(c.dir);
    if (hit && c.merge) block('o merge', hit.main, undefined, c.unresolved);
    if (hit) {
      const names = [];
      const staged = git(c.dir, ['-c', 'core.quotepath=off', 'diff', '--cached', '--name-status', '-z']);
      if (staged) {
        const t = staged.split('\0');
        for (let i = 0; i < t.length; ) {
          const st = t[i++];
          if (!st) continue;
          const n = /^[RC]/.test(st) ? 2 : 1;
          const paths = t.slice(i, i + n);
          i += n;
          if (st === 'A' && createOnly(paths[0])) continue;
          names.push(...paths);
        }
      }
      if (c.all) {
        const dirty = git(c.dir, ['-c', 'core.quotepath=off', 'diff', '--name-only', '-z']);
        if (dirty) names.push(...dirty.split('\0'));
      }
      for (const a of c.adds || []) {
        if (a.all) {
          const q = ['-c', 'core.quotepath=off'];
          for (const out of [git(c.dir, [...q, 'diff', '--name-only', '-z']), git(c.dir, [...q, 'ls-files', '--others', '--exclude-standard', '-z'])]) {
            if (out) names.push(...out.split('\0').filter((n) => n && !(createOnly(n) && git(c.dir, ['ls-files', '--error-unmatch', n]) === null)));
          }
        } else {
          const abs = path.resolve(a.dir, toWin(a.file));
          const rel = path.relative(hit.top, abs).replace(/[\\]/g, '/');
          if (rel.startsWith('..')) continue;
          const q = ['-c', 'core.quotepath=off'];
          const mod = git(c.dir, [...q, 'diff', '--name-only', '-z', '--', abs]);
          const novos = git(c.dir, [...q, 'ls-files', '--others', '--exclude-standard', '-z', '--', abs]);
          if (mod) names.push(...mod.split('\0').filter(Boolean));
          if (novos) names.push(...novos.split('\0').filter((n) => n && !createOnly(n)));
        }
      }
      const bad = names.filter((n) => n && !excepted(n));
      if (bad.length) block(`o commit (${bad[0]}${bad.length > 1 ? ` +${bad.length - 1}` : ''})`, hit.main, bad[0], c.unresolved);
    }
  }
} catch {
  // falha aberta: um erro do hook nunca deve bloquear a sessão
}
process.exit(0);
