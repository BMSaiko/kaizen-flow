"use strict";
// Formato único das mensagens de erro (espelho de rust/kf-sp/src/kf_errors.rs `formatar`):
// EC-NNN O quê / Porquê / Estado guardado / Próximo, uma linha por parte, código do docs/catalogo.json.
const EC_RE = /^EC-\d{3}$/;
const LINE_BREAKS = new RegExp("\\r\\n|[\\r\\n\\v\\f" + String.fromCharCode(0x1c, 0x1d, 0x1e) + "\\x85\\u2028\\u2029]");
const umaLinha = (t) => String(t).split(LINE_BREAKS).join(" ").trim(); // mesmas quebras que str.splitlines

function formatar(ec, oque, porque, estado, proximo) {
  if (!EC_RE.test(String(ec))) throw new Error(`código EC inválido: ${ec} (forma EC-NNN)`);
  const partes = [oque, porque, estado, proximo].map((p) => (p === null || p === undefined ? "" : umaLinha(p)));
  if (partes.some((p) => !p)) throw new Error(`parte vazia na mensagem ${ec}`);
  const [o, p, e, n] = partes;
  return `${ec} O quê: ${o}\n  Porquê: ${p}\n  Estado guardado: ${e}\n  Próximo: ${n}`;
}

module.exports = { formatar };
