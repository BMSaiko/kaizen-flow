"""Paridade `kf_quality.py` vs `kf quality` e `kf_ship_testes_guard.py` vs `kf ship-testes-guard`."""

import os
import subprocess
import sys
from pathlib import Path

import pytest

from test_parity import _kf_bin

AQUI = Path(__file__).resolve().parent
NOME = "test_a" + ".py"


def _git(repo, *args):
    subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True,
                   env={"GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t",
                        "GIT_COMMITTER_EMAIL": "t@t", "PATH": os.environ["PATH"], "HOME": str(repo)})


@pytest.fixture
def repo_enfraquecido(tmp_path):
    _git(tmp_path, "init", "-q", "-b", "main")
    (tmp_path / "tests").mkdir()
    (tmp_path / "tests" / NOME).write_text("def test_a():\n    assert 1\n    assert 2\n")
    _git(tmp_path, "add", ".")
    _git(tmp_path, "commit", "-qm", "base")
    _git(tmp_path, "checkout", "-qb", "feat")
    (tmp_path / "tests" / NOME).write_text("def test_a():\n    assert 1\n")
    _git(tmp_path, "commit", "-qam", "enfraquece")
    return tmp_path


def test_lista_igual():
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    py = subprocess.run([sys.executable, "-I", str(AQUI / "kf_quality.py"), "--lista"],
                        capture_output=True, text=True)
    rs = subprocess.run([kf, "quality", "--lista"], capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (0, 0)
    assert py.stdout == rs.stdout
    assert len(py.stdout.split()) == 7


def test_so_invalido_rc_2():
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    py = subprocess.run([sys.executable, "-I", str(AQUI / "kf_quality.py"), "--so", "bogus"],
                        capture_output=True, text=True)
    rs = subprocess.run([kf, "quality", "--so", "bogus"], capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (2, 2)


def test_diff_saltada_sem_base_igual(tmp_path):
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    _git(tmp_path, "init", "-q", "-b", "outro")
    py = subprocess.run([sys.executable, "-I", str(AQUI / "kf_quality.py"),
                         "--repo", str(tmp_path), "--so", "protegidos"],
                        capture_output=True, text=True)
    rs = subprocess.run([kf, "quality", "--repo", str(tmp_path), "--so", "protegidos"],
                        capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (0, 0)
    assert py.stdout == rs.stdout
    assert "saltada" in py.stdout


def test_protegidos_falha_igual(repo_enfraquecido):
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    repo = str(repo_enfraquecido)
    py = subprocess.run([sys.executable, "-I", str(AQUI / "kf_quality.py"),
                         "--repo", repo, "--so", "protegidos"],
                        capture_output=True, text=True)
    rs = subprocess.run([kf, "quality", "--repo", repo, "--so", "protegidos"],
                        capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (1, 1)
    assert py.stdout == rs.stdout
    assert "FALHOU em protegidos" in py.stderr
    assert "FALHOU em protegidos" in rs.stderr


def test_guard_parity(repo_enfraquecido):
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    repo = str(repo_enfraquecido)
    py = subprocess.run([sys.executable, "-I", str(AQUI / "kf_ship_testes_guard.py"),
                         "main..HEAD", "--repo", repo], capture_output=True, text=True)
    rs = subprocess.run([kf, "ship-testes-guard", "main..HEAD", "--repo", repo],
                        capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (1, 1)
    assert py.stdout == rs.stdout
    assert NOME in py.stdout


def test_guard_sem_testes_no_head_rc_3(tmp_path):
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    _git(tmp_path, "init", "-q", "-b", "main")
    (tmp_path / "a.txt").write_text("x", encoding="utf-8")
    _git(tmp_path, "add", ".")
    _git(tmp_path, "commit", "-qm", "base")
    _git(tmp_path, "checkout", "-qb", "feat")
    (tmp_path / "a.txt").write_text("y", encoding="utf-8")
    _git(tmp_path, "commit", "-qam", "muda")
    repo = str(tmp_path)
    py = subprocess.run([sys.executable, "-I", str(AQUI / "kf_ship_testes_guard.py"),
                         "main..HEAD", "--repo", repo], capture_output=True, text=True)
    rs = subprocess.run([kf, "ship-testes-guard", "main..HEAD", "--repo", repo],
                        capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (3, 3)
    assert py.stdout == rs.stdout
