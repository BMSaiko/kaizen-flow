"""Paridade py↔Rust de sp-autor: fixtures parity-sp-autor (run_parity + golden).

O host pode ter HERDR_PANE_ID real: os casos neutralizam HERDR/WEZTERM/TMUX pane vars para os
dois lados escolherem backend None. Sem casos dry-run de lançamento: os prompts divergem por
design (kf vs python).
"""
import sys
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures" / "parity-sp-autor"

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def _casos(kf: str | None = None) -> list[dict]:
    out = []
    for c in parity.load_cases([FIX]):
        out.append(dict(c))
    return out


def test_casos_suficientes():
    assert len(parity.load_cases([FIX])) >= 8


def test_parity_py_vs_kf():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    py = [sys.executable, "-I", str(HERE / "sp-autor.py")]
    rs = [kf, "sp-autor"]
    for c in _casos(kf):
        assert parity.run_parity(c, py, rs) == "", c["name"]


def test_golden_vs_kf():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in _casos(kf):
        if "golden" not in c:
            continue
        assert parity.run_golden(c, [kf, "sp-autor"]) == "", c["name"]
