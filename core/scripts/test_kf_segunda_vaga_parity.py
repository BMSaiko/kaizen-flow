"""Paridade `.py` vs `kf <nome>` dos scripts da segunda vaga (casos em fixtures/parity-<nome>/*.json).

Cada comando migrado é uma linha de COMANDOS; sem a pasta de casos ou sem o binário o teste salta.
Remover uma linha (e o nome de `KF_RS`) volta ao `.py` sem outra alteração.
"""
import sys
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIXTURES = HERE / "fixtures"

# nome do subcomando `kf` -> script Python equivalente
COMANDOS = {
    "dr-check": "dr-check.py",
    "sp-escalao": "sp-escalao.py",
    "sp-prova": "sp-prova.py",
    "plan-validate": "plan-validate.py",
    "sp-list": "sp-list.py",  # sem golden: o kf só cobre --root; o .py serve a raiz por omissão
}

# só no repo kaizen-flow (package.json + rust/); no vault, sincronizado, não há este layout
pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def _casos():
    return [(nome, c) for nome in COMANDOS for c in parity.load_cases([FIXTURES / f"parity-{nome}"])]


@pytest.mark.parametrize("nome", sorted(COMANDOS))
def test_casos_existem_e_estao_ordenados(nome):
    nomes = [c["name"] for c in parity.load_cases([FIXTURES / f"parity-{nome}"])]
    assert nomes == sorted(nomes) and len(nomes) >= 8


@pytest.mark.parametrize(("nome", "caso"), _casos(), ids=lambda v: v if isinstance(v, str) else v["name"])
def test_py_vs_kf_real(nome, caso):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    if "golden" in caso:
        assert parity.run_golden(caso, [kf, nome]) == "", caso["name"]
    else:
        assert parity.run_parity(caso, [sys.executable, str(HERE / COMANDOS[nome])], [kf, nome]) == "", caso["name"]
