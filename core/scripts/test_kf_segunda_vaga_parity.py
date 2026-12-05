"""Paridade `.py` vs `kf <nome>` dos scripts da segunda vaga (casos em fixtures/parity-<nome>/*.json).

Cada comando migrado é uma linha de COMANDOS; sem a pasta de casos ou sem o binário o teste salta.
Comandos sem `.py` (valor None) correm só contra o golden congelado.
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
    "dr-check": None,
    "sp-escalao": None,
    "plan-validate": None,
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
def test_golden_e_py_vs_kf_real(nome, caso):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    if "golden" in caso:
        assert parity.run_golden(caso, [kf, nome]) == "", caso["name"]
    else:
        assert parity.run_parity(caso, [sys.executable, str(HERE / COMANDOS[nome])], [kf, nome]) == "", caso["name"]
