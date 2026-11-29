"""Paridade `ds-validate|lint|export|init.py` vs `kf ds-*`: rc, stdout e CONTEÚDO dos ficheiros (o `parity.py` só compara nomes)."""
import sys
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures"
SCRIPTS = ["validate", "lint", "export", "init"]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")




@pytest.mark.parametrize("script", SCRIPTS)
def test_casos_suficientes(script):
    assert len(parity.load_cases([FIX / f"parity-ds-{script}"])) >= 15


@pytest.mark.parametrize("script", SCRIPTS)
def test_py_vs_kf_real(script):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([FIX / f"parity-ds-{script}"]):
        py = parity.correr_conteudo([sys.executable, "-I", str(HERE / f"ds-{script}.py")], c)
        rs = parity.correr_conteudo([kf, f"ds-{script}"], c)
        assert py == rs, c["name"]
