"""Paridade `pr_corpo.py` vs `kf pr-corpo`: corpo, rc, stderr e `gh`/`node` falsos no PATH (sem rede nem PR reais)."""
import json
import os
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "pr_corpo.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

SP = """---
slug: demo
pr: {pol}
gates:
  - cmd: python -I x.py
  - cmd: cargo test
---
# Super Prompt

## 3. Objective (single sentence)

Fazer a coisa.

## Decisões

- Usar X.

## Progresso

- feito Y. Ver proofs/a.txt e proofs\\b.txt

## Por fazer

- Z

## Prova de done

- teste 4/4.
"""
MIN = "---\nslug: m\npr: auto\n---\n## Progresso\n\nso isto\n\n## Prova\n\nok\n"
SEM_PROVA = "---\nslug: p\npr: auto\n---\n## 3. Objective\n\nobj\n"
CRLF = SP.format(pol="auto").replace("\n", "\r\n")
ATRIB = SP.format(pol="auto") + "\nCo-Authored-By: bot\nGenerated with tool\nok\n"
UNI = SP.format(pol="auto").replace("Fazer a coisa", "Ação ÇÃO ü").replace("## Decisões", "## DECISÕES")
APR = {"veredicto": "APROVADO", "iteracao": 2}


def _pacote(d):
    (d / "pac").mkdir()
    (d / "pac" / "provas.json").write_text(json.dumps({
        "experimentar": ["a b", "c"], "reverter": ["git revert x"],
        "imagens": [{"ficheiro": "i.png", "legenda": "Leg", "tipo": "ui"}]}), encoding="utf-8")
    return ["--pacote", str(d / "pac"), "--url-base", "https://github.com/o/r/blob/abc/p/"]


# nome: (sp, review, extras(d), auditoria)
CASOS = {
    "01-dry-auto": (SP.format(pol="auto"), APR, lambda d: ["--base", "main"], None),
    "02-sem-base-flag": (SP.format(pol="auto"), APR, lambda d: [], None),
    "03-minimo": (MIN, APR, lambda d: ["--base", "main"], None),
    "04-sem-prova": (SEM_PROVA, APR, lambda d: ["--base", "main"], None),
    "05-crlf": (CRLF, APR, lambda d: ["--base", "main"], None),
    "06-atribuicao": (ATRIB, APR, lambda d: ["--base", "main"], None),
    "07-unicode-maiusculas": (UNI, APR, lambda d: ["--base", "main"], None),
    "08-auditoria": (SP.format(pol="auto"), APR, lambda d: ["--base", "main"], "achado 1\n"),
    "09-auditoria-vazia": (SP.format(pol="auto"), APR, lambda d: ["--base", "main"], "  \n"),
    "10-review-vazio": (SP.format(pol="auto"), {}, lambda d: ["--base", "main"], None),
    "11-review-sem-campos": (SP.format(pol="auto"), {"x": 1}, lambda d: ["--base", "main"], None),
    "12-pacote": (SP.format(pol="auto"), APR, lambda d: ["--base", "main", *_pacote(d)], None),
    "13-pacote-sem-url": (SP.format(pol="auto"), APR, lambda d: ["--base", "main", "--pacote", str(_pacote(d) and d / "pac")], None),
    "14-criar-pergunta": (SP.format(pol="pergunta"), APR, lambda d: ["--criar", "--base", "main"], None),
    "15-criar-nunca": (SP.format(pol="nunca"), APR, lambda d: ["--criar", "--base", "main"], None),
    "16-criar-sem-politica": (SP.format(pol="auto").replace("pr: auto\n", ""), APR, lambda d: ["--criar", "--base", "main"], None),
    "17-criar-review-reprovado": (SP.format(pol="auto"), {"veredicto": "ESCALAR", "iteracao": 3}, lambda d: ["--criar", "--base", "main"], None),
    "18-criar-sem-prova": (SEM_PROVA, APR, lambda d: ["--criar", "--base", "main"], None),
    "19-criar-base-ambigua": (SP.format(pol="auto"), APR, lambda d: ["--criar"], None),
    "20-criar-gh-falso": (SP.format(pol="auto"), APR, lambda d: ["--criar", "--base", "main", "--titulo", "T"], None),
    "21-criar-titulo-do-slug": (SP.format(pol="auto"), APR, lambda d: ["--criar", "--base", "dev"], None),
    "22-dry-run-vence-criar": (SP.format(pol="auto"), APR, lambda d: ["--criar", "--dry-run", "--base", "main"], None),
    "23-criar-audit-hits": (SP.format(pol="auto"), APR, lambda d: ["--criar", "--base", "main", "--repo", str(d / "kz")], None),
}


def _mundo(d, sp, review, extras, auditoria):
    (d / "sp.md").write_bytes(sp.encode("utf-8"))
    (d / "r.json").write_text(json.dumps(review), encoding="utf-8")
    bin_ = d / "bin"
    bin_.mkdir()
    for nome, corpo in (("gh", 'printf "gh:%s\\n" "$@"'), ("node", 'echo "hits aqui"; exit 1')):
        f = bin_ / nome
        f.write_text("#!/bin/sh\n" + corpo + "\n")
        f.chmod(f.stat().st_mode | stat.S_IEXEC)
    (d / "kz" / "bin").mkdir(parents=True)
    (d / "kz" / "bin" / "kaizen.js").write_text("")
    args = [str(d / "sp.md"), "--review", str(d / "r.json"), "--repo", str(d), *extras(d)]
    if auditoria is not None:
        (d / "aud.txt").write_text(auditoria, encoding="utf-8")
        args += ["--auditoria", str(d / "aud.txt")]
    return args


def _correr(cmd, d, args):
    env = {**os.environ, "PATH": f"{d / 'bin'}{os.pathsep}{os.environ['PATH']}"}
    r = subprocess.run([*cmd, *args], capture_output=True, env=env)
    norm = lambda b: b.decode("utf-8", "replace").replace(str(d), "<raiz>")  # noqa: E731
    return r.returncode, norm(r.stdout), norm(r.stderr)


def test_casos_suficientes():
    assert len(CASOS) >= 15


def test_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for nome, (sp, review, extras, aud) in CASOS.items():
        res = []
        for cmd in (PY, [kf, "pr-corpo"]):
            with tempfile.TemporaryDirectory(prefix="kf-pr-") as tmp:
                d = Path(tmp)
                res.append(_correr(cmd, d, _mundo(d, sp, review, extras, aud)))
        assert res[0] == res[1], nome
