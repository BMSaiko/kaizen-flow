'use strict';
// Utilitários partilhados pelos hooks PreToolUse do HEIMDALL.
// Convenção: exit 0 = permitir, exit 2 = bloquear (stderr é mostrado ao modelo).
const fs = require('fs');
const path = require('path');

function readInput() {
  try {
    return JSON.parse(fs.readFileSync(0, 'utf8'));
  } catch {
    return {};
  }
}

// Parte um comando de shell em comandos simples (arrays de tokens).
// Respeita aspas simples/duplas e ignora o corpo de heredocs.
// Separadores fora de aspas: ; | & ( ) ` $( e nova linha.
function tokenize(cmd) {
  const cmds = [];
  let toks = [];
  let cur = '';
  let has = false;
  let sq = false; // token com '$' dentro de aspas simples (literal na shell)
  const heredocs = [];
  const pushTok = () => {
    if (has) {
      if (sq) (toks.literal || (toks.literal = new Set())).add(toks.length);
      toks.push(cur);
    }
    cur = '';
    has = false;
    sq = false;
  };
  const pushCmd = () => {
    pushTok();
    if (toks.length) cmds.push(toks);
    toks = [];
  };
  const n = cmd.length;
  let i = 0;
  while (i < n) {
    const c = cmd[i];
    if (c === "'") {
      const j = cmd.indexOf("'", i + 1);
      const end = j < 0 ? n : j;
      const lit = cmd.slice(i + 1, end);
      if (lit.includes('$')) sq = true;
      cur += lit;
      has = true;
      i = end + 1;
      continue;
    }
    if (c === '"') {
      let j = i + 1;
      let s = '';
      while (j < n && cmd[j] !== '"') {
        if (cmd[j] === '\\' && j + 1 < n && '"\\$`'.includes(cmd[j + 1])) {
          s += cmd[j + 1];
          j += 2;
        } else {
          s += cmd[j];
          j++;
        }
      }
      cur += s;
      has = true;
      i = j + 1;
      continue;
    }
    if (c === '\\' && cmd[i + 1] === '\n') {
      i += 2;
      continue;
    }
    if (c === '<' && cmd[i + 1] === '<' && cmd[i + 2] !== '<') {
      let j = i + 2;
      if (cmd[j] === '-') j++;
      while (cmd[j] === ' ' || cmd[j] === '\t') j++;
      const q = cmd[j] === "'" || cmd[j] === '"' ? cmd[j] : '';
      if (q) j++;
      let w = '';
      while (j < n && /[A-Za-z0-9_]/.test(cmd[j])) {
        w += cmd[j];
        j++;
      }
      if (q && cmd[j] === q) j++;
      if (w) heredocs.push(w);
      i = j;
      continue;
    }
    if (c === '\n') {
      pushCmd();
      i++;
      while (heredocs.length) {
        const w = heredocs.shift();
        while (i < n) {
          const e = cmd.indexOf('\n', i);
          const line = cmd.slice(i, e < 0 ? n : e);
          i = e < 0 ? n : e + 1;
          if (line.trim() === w) break;
        }
      }
      continue;
    }
    if (c === '$' && cmd[i + 1] === '(') {
      pushCmd();
      i += 2;
      continue;
    }
    if (c === ';' || c === '|' || c === '&' || c === '(' || c === ')' || c === '`') {
      pushCmd();
      i++;
      continue;
    }
    if (c === ' ' || c === '\t' || c === '\r') {
      pushTok();
      i++;
      continue;
    }
    cur += c;
    has = true;
    i++;
  }
  pushCmd();
  return cmds;
}

const WRAPPERS = new Set(['sudo', 'time', 'command', 'env', 'nohup', 'exec', 'xargs', 'nice', 'builtin', '!']);

// Devolve { name, rest } do programa real de um comando simples,
// ignorando atribuições VAR=x e wrappers (sudo, xargs, ...).
function program(toks) {
  let i = 0;
  while (i < toks.length) {
    const t = toks[i];
    if (/^[A-Za-z_][A-Za-z0-9_]*=/.test(t)) {
      i++;
      continue;
    }
    if (WRAPPERS.has(t.toLowerCase())) {
      i++;
      while (i < toks.length && toks[i].startsWith('-')) i++;
      continue;
    }
    break;
  }
  if (i >= toks.length) return null;
  const name = path.basename(toks[i].replace(/\\/g, '/')).replace(/\.exe$/i, '').toLowerCase();
  return { name, rest: toks.slice(i + 1) };
}

module.exports = { readInput, tokenize, program };
