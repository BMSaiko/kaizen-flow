"""Paridade `context-guard.py` vs `kf context-guard` sobre os casos de fixtures/parity-context-guard."""
import sys
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
CASOS = HERE / "fixtures" / "parity-context-guard"

# só no repo kaizen-flow (package.json + rust/); no vault, sincronizado, não há este layout
pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def test_casos_cobrem_eventos_e_estados():
    nomes = [c["name"] for c in parity.load_cases([CASOS])]
    assert nomes == sorted(nomes) and len(nomes) >= 28
    assert any("stop" in n for n in nomes) and any("loop" in n for n in nomes) and any("cli" in n for n in nomes)


def test_context_guard_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([CASOS]):
        assert parity.run_parity(c, [sys.executable, str(HERE / "context-guard.py")], [kf, "context-guard"]) == "", c["name"]
