"""Paridade py↔Rust de sp-metricas: fixtures parity-metricas (run_parity + golden).

O `.py` precisa do binário `kf` para `_frontmatter` (KF_BIN); o errlog vai para fora do caso
para não sujar o snapshot de ficheiros tocados.
"""
import sys
import tempfile
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures" / "parity-metricas"

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

ERRLOG = str(Path(tempfile.gettempdir()) / "kf-parity-metricas-errlog.jsonl")


def _casos(kf: str | None = None) -> list[dict]:
    out = []
    for c in parity.load_cases([FIX]):
        c = dict(c)
        env = dict(c.get("env", {}))
        env["KF_ERRLOG"] = ERRLOG
        if kf:
            env["KF_BIN"] = kf
        c["env"] = env
        out.append(c)
    return out


def test_casos_suficientes():
    assert len(parity.load_cases([FIX])) >= 8


def test_parity_py_vs_kf():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    py = [sys.executable, "-I", str(HERE / "sp-metricas.py")]
    rs = [kf, "sp-metricas"]
    for c in _casos(kf):
        assert parity.run_parity(c, py, rs) == "", c["name"]


def test_golden_vs_kf():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in _casos(kf):
        if "golden" not in c:
            continue
        assert parity.run_golden(c, [kf, "sp-metricas"]) == "", c["name"]
