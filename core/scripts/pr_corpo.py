#!/usr/bin/env python3
"""Fase final: corpo do PR a partir do SP, do pen test e do review; abre o PR se a política deixar.

Uso: pr_corpo.py <SP.md> --review <estado.json> [--auditoria <relatorio>] [--repo R] [--titulo T] [--base B] [--criar] [--dry-run]
Sem --criar (ou com --dry-run) só imprime o corpo e a base detetada; nunca cria PR. Com --criar: exige review APROVADO e respeita `pr:` do SP
(auto cria; pergunta sai com rc 3 para o agente pedir confirmação; nunca recusa).
rc 0 ok, 1 `kaizen audit` com hits (só repos com bin/kaizen.js), 2 review não aprovado, 3 pedir confirmação, 4 política `nunca`/em falta, 5 corpo incompleto,
6 base ambígua (main/master/dev): pedir ao user ou passar --base.
Nunca acrescenta atribuição a agentes.
rc: 0 ok, 2 review não aprovado, 3 política `pergunta`, 4 política não é `auto`, 5 corpo sem feito/prova, 6 base ambígua
"""
import os
import argparse
import json
import re
from pathlib import Path as _P
import sys as _s
_s.path.insert(0, str(_P(__file__).resolve().parent))
from painel_backend import run_hidden, run_visivel  # noqa: E402
import sys
from pathlib import Path

import kf_git  # noqa: E402
import sp_leitura  # noqa: E402

RAIZ = Path(os.path.abspath(__file__)).parent.parent
TEMPLATE = next((p for p in (RAIZ / ".claude" / "skills" / "pr-fase" / "PR_TEMPLATE.md", RAIZ / "skills" / "pr-fase" / "PR_TEMPLATE.md") if p.exists()), None)
TEMPLATE_FALLBACK = "## O que foi feito\n{feito}\n\n## Decisões tomadas\n{decisoes}\n\n## O que ficou por fazer\n{por_fazer}\n\n## Prova\n{prova}\n"


def seccao(texto, *titulos):
    """Conteúdo da primeira secção `## <titulo>` (prefixo, sem distinguir maiúsculas) até ao próximo `## `."""
    for t in titulos:
        corpo = sp_leitura.seccao(texto, t, maiusculas=False).strip()
        if corpo:
            return corpo
    return ""


def frontmatter(texto, chave):
    return (sp_leitura.frontmatter(texto).get(chave, "").split() or [""])[0]


ATRIBUICAO = re.compile(r"^.*(co-authored-by|generated with).*\n?", re.I | re.M)


def provas_e_gates(sp_texto):
    """Linhas extra para a Prova: paths `proofs/...` citados no SP e comandos das gates do frontmatter."""
    linhas = []
    caminhos = sorted(set(re.findall(r"[\w./\\-]*proofs[/\\][\w./\-]+", sp_texto)))
    if caminhos:
        linhas.append("Provas: " + ", ".join(f"`{c}`" for c in caminhos))
    cmds = re.findall(r"cmd:\s*(.+)", sp_leitura.bloco(sp_texto))
    if cmds:
        linhas.append("Gates: " + "; ".join(f"`{c.strip()}`" for c in cmds))
    return linhas


def detetar_base(repo):
    """(base, candidatos): ramos remotos main/master/dev; base só se houver exatamente um."""
    r = kf_git.run(repo, "branch", "-r", run=run_hidden)
    nomes = {l.strip().split("/", 1)[1] for l in r.stdout.splitlines() if "/" in l and "->" not in l}
    cand = [b for b in ("main", "master", "dev") if b in nomes]
    return (cand[0] if len(cand) == 1 else None), cand


def audit_kaizen(repo):
    """None se limpo ou repo sem `bin/kaizen.js`; senão o output do `kaizen audit` falhado."""
    if not (Path(repo) / "bin" / "kaizen.js").is_file():
        return None
    r = run_hidden(["node", "bin/kaizen.js", "audit", "."], cwd=repo, capture_output=True, text=True, encoding="utf-8", errors="replace")
    return None if r.returncode == 0 else ((r.stdout or "") + (r.stderr or "")).strip() or f"rc {r.returncode}"


def bloco_provas(pasta, url_base=""):
    """Markdown com «Como validar», «Como reverter» e as imagens do pacote `provas.json` (vazio sem pacote).

    Imagens em repo privado: `<url_base>/<ficheiro>?raw=true` com `url_base` = `https://github.com/<o>/<r>/blob/<sha>/<pasta>`."""
    f = Path(pasta) / "provas.json"
    if not f.is_file():
        return ""
    d = json.loads(f.read_text(encoding="utf-8"))
    out = ["## Como validar", *[f"- `{c}`" for c in d.get("experimentar", [])], "", "## Como reverter",
           *[f"- `{c}`" for c in d.get("reverter", [])], ""]
    imgs = d.get("imagens", [])
    if imgs:
        out.append("## Imagens")
        for im in imgs:
            alvo = f"{url_base.rstrip('/')}/{im['ficheiro']}?raw=true" if url_base else im["ficheiro"]
            out.append(f"**{im['legenda']}** ({im['tipo']})\n\n![{im['legenda']}]({alvo})\n")
    return "\n".join(out)


def corpo(sp_texto, review, auditoria_txt, pacote="", url_base=""):
    feito = seccao(sp_texto, "3. Objective", "Objective") or seccao(sp_texto, "Progresso")
    progresso = seccao(sp_texto, "Progresso")
    if progresso and progresso not in feito:
        feito = f"{feito}\n\n{progresso}".strip()
    decisoes = seccao(sp_texto, "Decisões", "Decisoes")
    por_fazer = seccao(sp_texto, "Por fazer") or "Nada em aberto."
    prova = seccao(sp_texto, "Prova de done", "Prova")
    extra = []
    if auditoria_txt is not None:
        extra.append(f"Auditoria: {auditoria_txt.strip() or 'sem achados'}")
    if review:
        extra.append(f"Review: {review.get('veredicto')} ao fim de {review.get('iteracao')} iteração(ões)")
    prova = "\n".join([p for p in [prova, *provas_e_gates(sp_texto), *extra] if p])
    tpl = TEMPLATE.read_text(encoding="utf-8") if TEMPLATE else TEMPLATE_FALLBACK
    for k, v in {"feito": feito, "decisoes": decisoes or "Sem decisões registadas.", "por_fazer": por_fazer, "prova": prova}.items():
        tpl = tpl.replace("{" + k + "}", v)
    tpl = tpl.replace("{provas_visuais}", bloco_provas(pacote, url_base) if pacote else "") if "{provas_visuais}" in tpl else \
        tpl.rstrip() + "\n\n" + (bloco_provas(pacote, url_base) if pacote else "")
    return ATRIBUICAO.sub("", tpl).rstrip() + "\n", bool(feito and prova)


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("sp")
    ap.add_argument("--review", required=True)
    ap.add_argument("--auditoria")
    ap.add_argument("--repo", default=".")
    ap.add_argument("--titulo")
    ap.add_argument("--base")
    ap.add_argument("--pacote", help="pasta sp/proofs/<slug> com provas.json (validar, reverter e imagens no corpo)")
    ap.add_argument("--url-base", default="", help="URL base das imagens: https://github.com/<o>/<r>/blob/<sha>/<pasta>")
    ap.add_argument("--criar", action="store_true")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args(argv)
    for s in (sys.stdout, sys.stderr):
        if hasattr(s, "reconfigure"):
            s.reconfigure(encoding="utf-8")
    sp = Path(a.sp).read_text(encoding="utf-8")
    review = json.loads(Path(a.review).read_text(encoding="utf-8"))
    pent = Path(a.auditoria).read_text(encoding="utf-8") if a.auditoria else None
    texto, completo = corpo(sp, review, pent, a.pacote or "", a.url_base)
    print(texto)
    base, cand = (a.base, [a.base]) if a.base else detetar_base(a.repo)
    print(f"Base: {base or 'ambígua ' + str(cand)}", file=sys.stderr)
    if a.dry_run or not a.criar:
        return 0
    if review.get("veredicto") != "APROVADO":
        print("PR recusado: review não aprovado", file=sys.stderr)
        return 2
    if not completo:
        print("PR recusado: corpo sem 'feito' ou sem 'prova'", file=sys.stderr)
        return 5
    pol = frontmatter(sp, "pr")
    if pol == "pergunta":
        print("PR: política `pergunta`, pedir confirmação ao utilizador", file=sys.stderr)
        return 3
    if pol != "auto":
        print(f"PR não criado: política `{pol or 'em falta'}`", file=sys.stderr)
        return 4
    if not base:
        print(f"PR não criado: base ambígua ou desconhecida {cand}, pedir ao user ou usar --base", file=sys.stderr)
        return 6
    hits = audit_kaizen(a.repo)
    if hits is not None:
        print(f"PR recusado: kaizen audit com hits, corrigir antes de abrir\n{hits}", file=sys.stderr)
        return 1
    titulo = a.titulo or frontmatter(sp, "slug") or "PR"
    r = run_visivel(["gh", "pr", "create", "--base", base, "--title", titulo, "--body", texto], cwd=a.repo, text=True)
    return r.returncode


if __name__ == "__main__":
    sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
    import kf_shim
    _rc = kf_shim.delegar("pr-corpo")
    if _rc is not None:
        sys.exit(_rc)
    sys.exit(main())
