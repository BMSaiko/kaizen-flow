from pathlib import Path

import parity
import pytest
from test_parity import ROOT, _kf_bin

FIX = Path(__file__).resolve().parent / "fixtures"
CMDS = [("amata-sessao", "parity-amata-sessao", 13), ("amata-cas-lint", "parity-amata-cas-lint", 15)]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="kaizen-flow layout missing")


@pytest.mark.parametrize("cmd,fixtures,minimum", CMDS)
def test_enough_cases(cmd, fixtures, minimum):
    assert len(parity.load_cases([FIX / fixtures])) >= minimum


@pytest.mark.parametrize("cmd,fixtures,minimum", CMDS)
def test_golden_vs_kf(cmd, fixtures, minimum):
    kf = _kf_bin()
    if not kf:
        pytest.skip("kf binary not built")
    for c in parity.load_cases([FIX / fixtures]):
        assert parity.run_golden(c, [kf, cmd]) == "", c["name"]
