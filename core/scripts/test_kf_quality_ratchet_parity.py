"""Paridade `quality-ratchet.py` vs `kf quality-ratchet` (ruff por subprocess; mypy/eslint/tsc fora dos casos)."""
import sys
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures" / "parity-quality-ratchet"

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def test_casos_suficientes():
    assert len(parity.load_cases([FIX])) >= 15


def test_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([FIX]):
        c = {**c, "env": {**c.get("env", {}), "KF_PYTHON": sys.executable}}
        assert parity.run_golden_conteudo(c, [kf, "quality-ratchet"]) == "", c["name"]
