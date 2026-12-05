"""Casos congelados (golden, gerados do `kf context-budget` antes da sua remoção) vs `kf context-budget` sobre os casos de fixtures/parity-context-budget."""
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
CASOS = HERE / "fixtures" / "parity-context-budget"

# só no repo kaizen-flow (package.json + rust/); no vault, sincronizado, não há este layout
pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def test_casos_cobrem_dentro_total_ficheiro_e_skills_especiais():
    nomes = [c["name"] for c in parity.load_cases([CASOS])]
    assert nomes == sorted(nomes) and len(nomes) >= 7
    assert all(c["env"]["KF_BUDGET_ROOT"] == "{root}" for c in parity.load_cases([CASOS]))


def test_context_budget_kf_vs_golden():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([CASOS]):
        assert parity.run_golden(c, [kf, "context-budget"]) == "", c["name"]
