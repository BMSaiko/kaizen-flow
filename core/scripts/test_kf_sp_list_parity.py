"""Casos congelados (golden) vs `kf sp-list` sobre os casos de fixtures com golden."""
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures"

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def _casos_golden():
    return [c for c in parity.load_cases([FIX / "parity-sp-list"]) if "golden" in c]


def test_casos_golden_suficientes():
    assert len(_casos_golden()) >= 2


def test_golden_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in _casos_golden():
        assert parity.run_golden(c, [kf, "sp-list"]) == "", c["name"]


def test_cwd_em_subdiretorio_da_mesma_saida_que_sem_cwd():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    casos = {c["name"]: c for c in _casos_golden()}
    sem = {k: v for k, v in casos["017-sem-root-marcador"].items() if k != "golden"}
    com = {k: v for k, v in casos["018-cwd-subdir"].items() if k != "golden"}
    assert parity._run([kf, "sp-list"], sem) == parity._run([kf, "sp-list"], com)
