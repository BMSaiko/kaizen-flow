"""Golden vs `kf sp-autor` sobre os fixtures parity-sp-autor (congelados do par py↔Rust da fase 5).

O `.py` foi removido na fase 6; os fixtures sobrevivem como golden só-do-`kf`. Os casos
neutralizam HERDR/WEZTERM/TMUX pane vars para os dois lados escolherem backend None.
"""
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures" / "parity-sp-autor"

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def test_casos_suficientes():
    assert len(parity.load_cases([FIX])) >= 8


def test_golden_vs_kf():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([FIX]):
        if "golden" not in c:
            continue
        assert parity.run_golden(c, [kf, "sp-autor"]) == "", c["name"]
