"""Paridade `doc-list.py` e `doc-move.py` vs `kf doc-list` / `kf doc-move` sobre os casos de fixtures."""
import subprocess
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
        if "--root" not in c["args"]:  # sem --root o Python ancora a raiz em __file__ (repo), não em cwd; coberto por test_default_root_real
            continue
        assert parity.run_parity(c, [sys.executable, str(HERE / f"{script}.py")], [kf, script]) == "", c["name"]


@pytest.mark.parametrize("script", ["doc-list", "doc-move"])
def test_default_root_real(script):
    """Sem --root, .py e kf resolvem a raiz por omissão (cwd + docsRoot) e dão o mesmo contrato, no repo real."""
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    args = ["dr"] if script == "doc-list" else ["dr", "__slug_inexistente__", "doing"]
    py = subprocess.run([sys.executable, str(HERE / f"{script}.py"), *args], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    rs = subprocess.run([kf, script, *args], cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    assert (rs.returncode, rs.stdout, rs.stderr) == (py.returncode, py.stdout, py.stderr), script
