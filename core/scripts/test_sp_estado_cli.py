"""`kf sp-estado` (CLI Rust): aviso de ramo atrás de master (EC-020) e recusas no formato EC (EC-046)."""
import subprocess

from test_parity import _kf_bin

import pytest

SP = """---
status: Doing
slug: alvo
project: demo
priority: P2
modo: manual
---
# Super Prompt

## 7. Steps (numbered, ordered)
1. Primeiro.
"""


@pytest.fixture
def kf():
    caminho = _kf_bin()
    if caminho is None:
        pytest.skip("kf não construído")
    return caminho


def _git(repo, *args):
    subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", *args], cwd=repo, check=True, capture_output=True)


def test_avisa_ramo_atras_de_master(tmp_path, kf):
    repo = tmp_path / "repo"
    pasta = repo / "knowledge" / "projects" / "kaizen" / "demo" / "sp" / "Doing"
    pasta.mkdir(parents=True)
    (pasta / "alvo-2026-10-26.md").write_text(SP, encoding="utf-8")
    _git(repo, "init", "-q", "-b", "master")
    _git(repo, "add", "-A")
    _git(repo, "commit", "-qm", "base")
    _git(repo, "checkout", "-q", "-b", "agent/x")
    _git(repo, "checkout", "-q", "master")
    (repo / "novo.txt").write_text("x", encoding="utf-8")
    _git(repo, "add", "-A")
    _git(repo, "commit", "-qm", "avanca")
    _git(repo, "checkout", "-q", "agent/x")
    r = subprocess.run([kf, "sp-estado", "alvo"], cwd=repo, capture_output=True, text=True)
    assert "atrás de master" in r.stdout and "1 commits" in r.stdout and "git merge master" in r.stdout, r.stdout + r.stderr


def test_recusas_do_estado_no_formato_ec(tmp_path, kf):
    r = subprocess.run([kf, "sp-estado", "nao-existe", "done", "--root", str(tmp_path)], capture_output=True, text=True)
    linhas = r.stderr.rstrip("\n").split("\n")
    assert r.returncode == 1 and len(linhas) == 4 and linhas[0].startswith("EC-046 O quê: "), r.stderr
    assert "slug desconhecido" in linhas[0], r.stderr
