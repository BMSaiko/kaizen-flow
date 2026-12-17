"""Testes de .claude/hooks/guard-branch.js (repo git temporário com cópia do hook, como no vault)."""
import json
import os
import shutil
import subprocess
from pathlib import Path

import pytest

HOOKS = Path(__file__).resolve().parents[2] / "core" / "hooks"
ENV = {
    **os.environ,
    "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t",
    "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t",
}

pytestmark = pytest.mark.skipif(shutil.which("node") is None, reason="node em falta")


def g(cwd, *args):
    return subprocess.run(["git", "-C", str(cwd), *args], check=True, capture_output=True, text=True, env=ENV).stdout.strip()


@pytest.fixture
def vault(tmp_path):
    root = tmp_path / "vault"
    (root / ".claude").mkdir(parents=True)
    (root / "README.md").write_text("vault\n")
    g(root, "init", "-b", "master")
    g(root, "add", ".")
    g(root, "commit", "-m", "base")
    return root


def run_guard(session_root, cwd, command="git commit -m x"):
    payload = json.dumps({"tool_input": {"command": command}, "cwd": str(cwd)})
    r = subprocess.run(
        ["node", str(HOOKS / "guard-branch.js")],
        input=payload, capture_output=True, text=True, env={**ENV, "CLAUDE_PROJECT_DIR": str(session_root)},
    )
    return r.returncode


def worktree(vault, name, branch=None):
    wt = vault.parent / f"wt-{name}"
    g(vault, "worktree", "add", "-b", branch or f"agent/{name}", str(wt), "master")
    return wt


def test_root_em_master_passa(vault):
    assert run_guard(vault, vault) == 0


def test_root_em_agent_branch_bloqueia(vault):
    g(vault, "checkout", "-b", "agent/x")
    assert run_guard(vault, vault) == 2


def test_root_noutra_branch_bloqueia_mas_checkout_master_passa(vault):
    g(vault, "checkout", "-b", "feature")
    assert run_guard(vault, vault) == 2
    assert run_guard(vault, vault, "git checkout master") == 0


def test_worktree_em_agent_branch_passa(vault):
    wt = worktree(vault, "alfa")
    assert run_guard(wt, wt) == 0


def test_worktree_noutra_branch_bloqueia(vault):
    wt = worktree(vault, "alfa", branch="feature")
    assert run_guard(wt, wt) == 2


def test_sessao_de_worktree_continua_a_guardar_o_root(vault):
    wt = worktree(vault, "alfa")
    g(vault, "checkout", "-b", "agent/x")
    assert run_guard(wt, vault) == 2
    g(vault, "checkout", "master")
    assert run_guard(wt, vault) == 0


def test_sessao_do_root_guarda_worktree_noutra_branch(vault):
    wt = worktree(vault, "alfa", branch="feature")
    assert run_guard(vault, wt) == 2


def test_sessao_do_root_deixa_worktree_agent(vault):
    wt = worktree(vault, "alfa")
    assert run_guard(vault, wt) == 0


def test_git_C_para_o_root_a_partir_de_worktree(vault):
    wt = worktree(vault, "alfa")
    g(vault, "checkout", "-q", "-b", "feature")
    assert run_guard(wt, wt, f'git -C "{vault}" commit -m x') == 2


def test_cd_para_o_root_e_commit(vault):
    wt = worktree(vault, "alfa")
    g(vault, "checkout", "-q", "-b", "feature")
    assert run_guard(wt, wt, f'cd "{vault}" && git add x') == 2


def test_repo_externo_nao_e_afetado(vault, tmp_path):
    ext = tmp_path / "ext"
    ext.mkdir()
    g(ext, "init", "-b", "feature")
    assert run_guard(vault, ext) == 0


def test_rebase_com_conflito_no_worktree_permite_add_e_commit(vault):
    wt = worktree(vault, "alfa")
    (wt / "f.md").write_text("alfa\n")
    g(wt, "add", "f.md")
    g(wt, "commit", "-qm", "a")
    (vault / "f.md").write_text("master\n")
    g(vault, "add", "f.md")
    g(vault, "commit", "-qm", "m")
    subprocess.run(["git", "-C", str(wt), "rebase", "master"], capture_output=True, env=ENV)
    assert g(wt, "rev-parse", "--abbrev-ref", "HEAD") == "HEAD"
    assert run_guard(wt, wt, "git add f.md") == 0


def test_head_destacada_normal_continua_bloqueada(vault):
    g(vault, "checkout", "-q", "--detach")
    assert run_guard(vault, vault) == 2
