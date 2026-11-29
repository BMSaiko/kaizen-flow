"""Paridade `sp-visao.py` vs `kf sp-visao`: rc, stdout, stderr e ficheiros criados (cwd = pasta temporária)."""
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "sp-visao.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

OK = """---
projeto: demo
ui: nao
stack: python
design_system: nenhum
orcamento: 5 USD por SP, 20 USD por dia
---
# demo: visão

## Goal
Entregar a coisa.

## Users
- devs

## Success criteria
- [ ] `pytest -q` verde
- [x] Observação: o painel abre

## Constraints
- sem rede

## Non-goals
- mobile

## Milestones
1. M1
2. M2
"""


def sub(a, b, texto=OK):
    return texto.replace(a, b)


V = ["validate", "v.md"]
R = ["resumo", "v.md"]
# nome: (ficheiros {rel: texto}, args)
CASOS = {
    "01-validate-ok": ({"v.md": OK}, V),
    "02-resumo-ok": ({"v.md": OK}, R),
    "03-validate-inexistente": ({}, V),
    "04-resumo-inexistente": ({}, R),
    "05-sem-frontmatter": ({"v.md": "# x\n## Goal\nA\n"}, V),
    "06-placeholders": ({"v.md": sub("Entregar a coisa.", "TBD", sub("python", "TBD"))}, V),
    "07-ui-sim-sem-ds": ({"v.md": sub("ui: nao", "ui: sim")}, V),
    "08-ui-invalido": ({"v.md": sub("ui: nao", "ui: talvez")}, V),
    "09-orcamento-sem-numero": ({"v.md": sub("5 USD por SP, 20 USD por dia", "barato")}, V),
    "10-seccao-em-falta": ({"v.md": sub("## Users\n- devs\n\n", "")}, V),
    "11-criterio-sem-comando": ({"v.md": sub("- [ ] `pytest -q` verde", "- [ ] ficar bom")}, V),
    "12-criterios-sem-lista": ({"v.md": sub("- [ ] `pytest -q` verde\n- [x] Observação: o painel abre", "ficar bom")}, V),
    "13-crlf": ({"v.md": OK.replace("\n", "\r\n")}, R),
    "14-bom-unicode": ({"v.md": "﻿" + sub("Entregar a coisa.", "Ação ÇÃO ü ✓")}, R),
    "15-resumo-invalido": ({"v.md": sub("Entregar a coisa.", "TBD")}, R),
    "16-uso-sem-args": ({}, []),
    "17-uso-subcomando": ({}, ["x"]),
    "18-validate-sem-ficheiro": ({}, ["validate"]),
    "19-init": ({}, ["init", "proj"]),
    "20-init-existe": ({"proj/VISION.md": "x"}, ["init", "proj"]),
    "21-init-force": ({"proj/VISION.md": "x"}, ["init", "proj", "--force"]),
    "22-init-dir": ({}, ["init", "proj", "--dir", "base/sub"]),
    "23-init-nome-invalido": ({}, ["init", "../x"]),
    "24-init-sem-nome": ({}, ["init"]),
    "25-init-dois-nomes": ({}, ["init", "a", "b"]),
    "26-init-dir-sem-valor": ({}, ["init", "--dir"]),
    "27-observacao-maiusculas": ({"v.md": sub("Observação: o painel abre", "OBSERVAÇÃO : ok")}, R),
    "28-placeholder-parenteses": ({"v.md": sub("- sem rede", "- (preencher)")}, V),
}


def _correr(cmd, ficheiros, args):
    with tempfile.TemporaryDirectory(prefix="kf-visao-") as tmp:
        d = Path(tmp)
        for rel, texto in ficheiros.items():
            f = d / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(texto.encode("utf-8"))
        r = subprocess.run([*cmd, *args], capture_output=True, cwd=d)
        norm = lambda b: b.decode("utf-8", "replace").replace(str(d), "<raiz>")  # noqa: E731
        final = {p.relative_to(d).as_posix(): p.read_bytes() for p in sorted(d.rglob("*")) if p.is_file()}
        return r.returncode, norm(r.stdout), norm(r.stderr), final


def test_casos_suficientes():
    assert len(CASOS) >= 15


def test_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for nome, (ficheiros, args) in CASOS.items():
        assert _correr(PY, ficheiros, args) == _correr([kf, "sp-visao"], ficheiros, args), nome
