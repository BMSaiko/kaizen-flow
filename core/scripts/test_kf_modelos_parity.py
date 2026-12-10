"""Paridade `.py` vs `kf modelos` dos subcomandos CLI (casos em fixtures/parity-modelos/*.json).

O mesmo caso corre contra `modelos.py` e contra `kf modelos`: rc, stdout, stderr e ficheiros tocados.
Sem a pasta de casos ou sem o binário o teste salta.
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
    "modelos": HERE / "modelos.py",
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
    assert parity.run_parity(caso, [sys.executable, str(COMANDOS[nome])], [kf, nome]) == "", caso["name"]
