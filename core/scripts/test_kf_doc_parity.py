"""Casos congelados (golden) vs `kf doc-list` / `kf doc-move` sobre os casos de fixtures."""
import subprocess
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
def test_golden_vs_kf_real(script, cmd):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([FIX / cmd]):
        assert parity.run_golden(c, [kf, script]) == "", c["name"]


def test_fora_de_repo_isola_quando_tmpdir_aponta_para_dentro_de_um_repo(tmp_path, monkeypatch):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    repo = tmp_path / "repo"
    repo.mkdir()
    subprocess.run(["git", "init", "-q"], cwd=repo, check=True)
    monkeypatch.setenv("TMPDIR", str(repo))
    for nome in ("12-sem-root-fora-de-repo", "16-sem-root-rc2"):
        c = parity.load_cases([FIX / "parity-doc-list" / f"{nome}.json"])[0]
        assert parity.run_golden(c, [kf, "doc-list"]) == "", nome
    c = parity.load_cases([FIX / "parity-doc-move" / "18-sem-root-rc2.json"])[0]
    assert parity.run_golden(c, [kf, "doc-move"]) == ""
