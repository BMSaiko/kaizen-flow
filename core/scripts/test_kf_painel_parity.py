"""Casos congelados (golden, gerados do `kf_painel_hook.py` antes da sua remoção) vs `kf kf-painel-hook` sobre os casos de fixtures/parity-kf-painel-hook."""
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
CASOS = HERE / "fixtures" / "parity-kf-painel-hook"

# só no repo kaizen-flow (package.json + rust/); no vault, sincronizado, não há este layout
pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def test_casos_cobrem_perfis_stop_notificacao_e_vaga():
    nomes = [c["name"] for c in parity.load_cases([CASOS])]
    assert nomes == sorted(nomes) and len(nomes) >= 17
    assert any("stop" in n for n in nomes) and any("not" in n for n in nomes) and any("vaga" in n for n in nomes)


def test_kf_painel_hook_kf_vs_golden():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([CASOS]):
        assert parity.run_golden_conteudo(c, [kf, "kf-painel-hook"]) == "", c["name"]
