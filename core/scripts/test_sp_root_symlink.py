"""Regressão: sp-* ligados por symlink têm a raiz no vault/worktree onde correm, não no clone."""
import subprocess
import sys
from pathlib import Path

import pytest
from conftest import criar_sp

SCRIPTS = Path(__file__).resolve().parent


def _vault_com_symlinks(tmp_path):
    vault = tmp_path / "vault"
    pasta = vault / "scripts"
    pasta.mkdir(parents=True)
    for alvo in SCRIPTS.iterdir():
        if alvo.suffix == ".py" and not alvo.name.startswith("test_"):
            (pasta / alvo.name).symlink_to(alvo)
    criar_sp(vault, "knowledge/projects/kaizen/p/sp/TODO", "meu-sp", project="p")
    return vault


@pytest.mark.parametrize("script", ["sp-estado.py", "sp-list.py"])
def test_symlink_root_is_the_vault(tmp_path, script):
    vault = _vault_com_symlinks(tmp_path)
    args = ["meu-sp"] if script == "sp-estado.py" else []
    r = subprocess.run([sys.executable, "-I", str(vault / "scripts" / script), *args], cwd=vault, capture_output=True, text=True)
    assert "meu-sp" in r.stdout and "não encontrado" not in r.stdout, r.stdout + r.stderr


def test_symlink_root_sp_handoff_resolve(tmp_path):
    vault = _vault_com_symlinks(tmp_path)
    criar_sp(vault, "knowledge/projects/kaizen/p/sp/Doing", "em-curso", status="Doing", project="p")
    r = subprocess.run([sys.executable, "-I", str(vault / "scripts" / "sp-handoff.py"), "--resolve"], cwd=vault, capture_output=True, text=True)
    assert "em-curso" in r.stdout and r.returncode == 0, r.stdout + r.stderr
