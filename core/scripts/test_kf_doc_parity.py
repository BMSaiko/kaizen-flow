"""Paridade `doc-list.py` e `doc-move.py` vs `kf doc-list` / `kf doc-move` sobre os casos de fixtures."""
import sys
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures"

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


@pytest.mark.parametrize("script,cmd", [("doc-list", "parity-doc-list"), ("doc-move", "parity-doc-move")])
def test_casos_suficientes(script, cmd):
    assert len(parity.load_cases([FIX / cmd])) >= 15


@pytest.mark.parametrize("script,cmd", [("doc-list", "parity-doc-list"), ("doc-move", "parity-doc-move")])
def test_py_vs_kf_real(script, cmd):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([FIX / cmd]):
        if "--root" not in c["args"]:  # sem --root o kf recusa (rc 2) e o shim volta ao Python
            continue
        assert parity.run_parity(c, [sys.executable, str(HERE / f"{script}.py")], [kf, script]) == "", c["name"]
