"""Paridade `skill-cut` (golden do antigo .py) vs `kf skill-cut`: rc, stdout e conteúdo dos ficheiros."""
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures" / "parity-skill-cut"

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def test_casos_suficientes():
    assert len(parity.load_cases([FIX])) >= 15


def test_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([FIX]):
        assert parity.run_golden_conteudo(c, [kf, "skill-cut"]) == "", c["name"]
