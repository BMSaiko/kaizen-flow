"""Golden vs `kf sp-metricas` sobre os fixtures parity-metricas (congelados do par py↔Rust da fase 4).

O `.py` foi removido na fase 6; os fixtures sobrevivem como golden só-do-`kf`. O errlog vai
para fora do caso para não sujar o snapshot de ficheiros tocados.
"""
import tempfile
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures" / "parity-metricas"

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

ERRLOG = str(Path(tempfile.gettempdir()) / "kf-parity-metricas-errlog.jsonl")


def _casos() -> list[dict]:
    out = []
    for c in parity.load_cases([FIX]):
        c = dict(c)
        env = dict(c.get("env", {}))
        env["KF_ERRLOG"] = ERRLOG
        c["env"] = env
        out.append(c)
    return out


def test_casos_suficientes():
    assert len(parity.load_cases([FIX])) >= 8


def test_golden_vs_kf():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in _casos():
        if "golden" not in c:
            continue
        assert parity.run_golden(c, [kf, "sp-metricas"]) == "", c["name"]
