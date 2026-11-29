"use strict";
// O próprio harness dos e2e: a limpeza nunca pode falhar um teste nem mascarar a causa dele, e um filho morto
// pelo `timeout` tem de se anunciar. Motivo: UC-022 no CI windows-node18 (run 46209576336) falhou com `EBUSY`
// do `rmSync` do `finally`, e por baixo ia um `assert` que dizia só `null` porque o `spawnSync` estourou a verba.
const test = require("node:test");
const assert = require("node:assert");
const fs = require("fs");
const { sandbox, correr } = require("./helpers/sandbox.js");

/** Troca o `fs.rmSync` pelo tempo do teste, registando as chamadas. Devolve o que foi tentado. */
function comRmSyncSimulado(erro, fn) {
  const real = fs.rmSync;
  const chamadas = [];
  fs.rmSync = (p, opts) => {
    chamadas.push(opts);
    if (erro) throw Object.assign(new Error(`${erro}: rmdir ${p}`), { code: erro });
    return real(p, opts);
  };
  try {
    return fn(chamadas);
  } finally {
    fs.rmSync = real;
  }
}

/** Troca o `console.warn` por um colector. */
function comAvisoCapturado(fn) {
  const real = console.warn;
  const avisos = [];
  console.warn = (m) => avisos.push(String(m));
  try {
    return fn(avisos);
  } finally {
    console.warn = real;
  }
}

test("harness: limpar engole o bloqueio transitório e avisa, sem lançar pelo teste", () => {
  const sb = sandbox({ init: false });
  try {
    const { chamadas, avisos } = comAvisoCapturado((avisos) =>
      comRmSyncSimulado("EBUSY", (chamadas) => {
        sb.limpar(); // não pode lançar: o `finally` não tem o direito de esconder a falha verdadeira
        return { chamadas, avisos };
      }));
    assert.ok(chamadas.length >= 3, `desistiu ao fim de ${chamadas.length} tentativas`);
    assert.ok(chamadas.every((o) => o.recursive && o.force), "o rmSync tem de ser recursivo e tolerante");
    assert.ok(chamadas[0].maxRetries >= 10 && chamadas[0].retryDelay > 0, `sem retries: ${JSON.stringify(chamadas[0])}`);
    assert.strictEqual(avisos.length, 1, `avisos: ${avisos}`);
    assert.match(avisos[0], /EBUSY/);
    assert.match(avisos[0], new RegExp(sb.base.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")));
  } finally {
    sb.limpar();
  }
});

test("harness: limpar relança o que não é bloqueio transitório", () => {
  const sb = sandbox({ init: false });
  try {
    assert.throws(() => comRmSyncSimulado("EIO", () => sb.limpar()), /EIO/);
  } finally {
    sb.limpar();
  }
});

test("harness: correr anuncia TIMEOUT e o comando quando o filho é morto", () => {
  const r = correr(process.execPath, ["-e", "setTimeout(() => {}, 30_000)"], process.cwd(), { ...process.env }, { timeout: 500 });
  assert.strictEqual(r.status, null, `o filho deveria ser morto: ${r.out}`);
  assert.match(r.out, /^TIMEOUT 500ms: /);
  assert.ok(r.out.includes("setTimeout"), `sem o comando na mensagem: ${r.out}`);
});
