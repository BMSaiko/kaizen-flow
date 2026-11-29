"""Casos congelados (golden, gerados do `da-stop.py` antes da sua remoção) vs `kf da-stop` sobre os casos de fixtures/parity-da-stop."""
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
CASOS = HERE / "fixtures" / "parity-da-stop"

# só no repo kaizen-flow (package.json + rust/); no vault, sincronizado, não há este layout
pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def test_casos_cobrem_perfis_overrides_e_erros():
    nomes = [c["name"] for c in parity.load_cases([CASOS])]
    assert nomes == sorted(nomes) and len(nomes) >= 20
    assert any("parar" in n for n in nomes) and any("tentar" in n for n in nomes)


def test_da_stop_kf_vs_golden():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([CASOS]):
        assert parity.run_golden(c, [kf, "da-stop"]) == "", c["name"]
