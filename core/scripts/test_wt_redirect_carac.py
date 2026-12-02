"""Caracterização de `wt_redirect.redirect`: quando devolve None e com que cwd corre o script da worktree."""
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import wt_redirect as wr  # noqa: E402


def _script(tmp_path: Path) -> Path:
    s = tmp_path / "repo" / "scripts" / "alvo"
    s.parent.mkdir(parents=True)
    s.write_text("", encoding="utf-8")
    return s


def test_sem_worktree_devolve_none(tmp_path, monkeypatch):
    monkeypatch.setattr(wr, "_worktree_of", lambda repo, slug: (None, False))
    assert wr.redirect(str(_script(tmp_path)), "s", []) is None


# --- sem `sb-agent.py` (o pacote instalado noutro repo): nada de worktrees, nada de traceback ---
@pytest.fixture
def sem_agente(tmp_path, monkeypatch):
    monkeypatch.setattr(wr, "AGENT", tmp_path / "sb-agent.py")


def test_sem_agente_redirect_devolve_none(tmp_path, sem_agente):
    assert wr.redirect(str(_script(tmp_path)), "s", ["--start"]) is None


def test_sem_agente_worktree_do_sp_devolve_none(tmp_path, sem_agente):
    assert wr.worktree_do_sp(tmp_path, "s") is None


def test_sem_agente_doing_em_master_devolve_none(tmp_path, sem_agente):
    assert wr.doing_em_master(str(_script(tmp_path)), "s", ["--start"], lambda *a: None) is None


def test_worktree_sem_o_script_devolve_none(tmp_path, monkeypatch):
    wt = tmp_path / "wt"
    wt.mkdir()
    monkeypatch.setattr(wr, "_worktree_of", lambda repo, slug: (wt, False))
    assert wr.redirect(str(_script(tmp_path)), "s", []) is None


@pytest.mark.parametrize("declarado, cwd_esperado", [(True, None), (False, "wt")])
def test_corre_o_script_da_worktree_com_o_cwd_certo(tmp_path, monkeypatch, declarado, cwd_esperado):
    wt = tmp_path / "wt"
    (wt / "scripts").mkdir(parents=True)
    (wt / "scripts" / "alvo").write_text("", encoding="utf-8")
    chamadas = []
    monkeypatch.setattr(wr, "_worktree_of", lambda repo, slug: (wt, False))
    monkeypatch.setattr(wr, "_repo_declarado", lambda w, slug: declarado)
    monkeypatch.setattr(wr, "run_visivel", lambda cmd, cwd=None: chamadas.append((cmd, cwd)) or SimpleNamespace(returncode=7))
    assert wr.redirect(str(_script(tmp_path)), "s", ["--a"]) == 7
    cmd, cwd = chamadas[0]
    assert cmd == [sys.executable, "-I", str(wt / "scripts" / "alvo"), "--a"]
    assert cwd == (wt if cwd_esperado == "wt" else None)


# --- doing_em_master: o SP passa a Doing em master (commit + push) antes de a worktree existir ---
import subprocess  # noqa: E402

from conftest import criar_sp  # noqa: E402


def _git(cwd, *a):
    return subprocess.run(["git", "-C", str(cwd), *a], capture_output=True, text=True, check=True).stdout.strip()


def _repo_com_remoto(tmp_path):
    remoto = tmp_path / "remoto.git"
    subprocess.run(["git", "init", "-q", "--bare", str(remoto)], check=True)
    repo = tmp_path / "repo"
    repo.mkdir()
    _git(repo, "init", "-q", "-b", "master")
    _git(repo, "config", "user.email", "t@t")
    _git(repo, "config", "user.name", "t")
    _git(repo, "remote", "add", "origin", str(remoto))
    criar_sp(repo, "atlas/sp/TODO", "abc", project="atlas")
    (repo / "outro.txt").write_text("x", encoding="utf-8")
    _git(repo, "add", "atlas", "outro.txt")
    _git(repo, "commit", "-q", "-m", "base")
    _git(repo, "push", "-q", "-u", "origin", "master")
    return repo, remoto


def _mover(root, slug):
    import sp_carregar
    sp_move = sp_carregar.carregar(Path(__file__).with_name("sp-move.py"), "sp_move", fresco=True)
    return sp_move.start(root, slug)


def _chamar(repo, argv=("--start",), mover=_mover):
    script = repo / "scripts" / "sp-move.py"
    script.parent.mkdir(exist_ok=True)
    script.write_text("", encoding="utf-8")
    return wr.doing_em_master(str(script), "abc", list(argv), mover, root=repo)


def test_doing_em_master_move_comita_e_faz_push(tmp_path, monkeypatch):
    repo, remoto = _repo_com_remoto(tmp_path)
    monkeypatch.setattr(wr, "_worktree_of", lambda r, s: (None, True))
    assert _chamar(repo) is None
    assert (repo / "atlas/sp/Doing/abc.md").exists() and not (repo / "atlas/sp/TODO/abc.md").exists()
    assert _git(repo, "show", "--stat", "--format=%s", "HEAD").count("atlas/sp/") >= 1
    assert "scripts/sp-move.py" not in _git(repo, "show", "--name-only", "--format=", "HEAD")
    assert _git(repo, "rev-parse", "HEAD") == _git(remoto, "rev-parse", "master")


def test_doing_em_master_so_comita_o_sp(tmp_path, monkeypatch):
    repo, _ = _repo_com_remoto(tmp_path)
    (repo / "outro.txt").write_text("sujo", encoding="utf-8")
    monkeypatch.setattr(wr, "_worktree_of", lambda r, s: (None, True))
    _chamar(repo)
    assert "M outro.txt" in _git(repo, "status", "--short")


def test_doing_em_master_sp_ja_em_doing_e_no_op(tmp_path, monkeypatch):
    repo, _ = _repo_com_remoto(tmp_path)
    monkeypatch.setattr(wr, "_worktree_of", lambda r, s: (None, True))
    _chamar(repo)
    antes = _git(repo, "rev-parse", "HEAD")
    assert _chamar(repo) is None
    assert _git(repo, "rev-parse", "HEAD") == antes


@pytest.mark.parametrize("principal, argv", [(False, ["--start"]), (True, ["doing"])])
def test_doing_em_master_fora_do_principal_ou_sem_start_nao_toca(tmp_path, monkeypatch, principal, argv):
    repo, _ = _repo_com_remoto(tmp_path)
    monkeypatch.setattr(wr, "_worktree_of", lambda r, s: (None, principal))
    assert _chamar(repo, argv) is None
    assert (repo / "atlas/sp/TODO/abc.md").exists()


def test_doing_em_master_push_falhado_bloqueia(tmp_path, monkeypatch, capsys):
    repo, remoto = _repo_com_remoto(tmp_path)
    _git(repo, "remote", "set-url", "origin", str(tmp_path / "inexistente.git"))
    monkeypatch.setattr(wr, "_worktree_of", lambda r, s: (None, True))
    assert _chamar(repo) == 2
    assert "push" in capsys.readouterr().err


def test_doing_em_master_mover_falhado_bloqueia_sem_escrever(tmp_path, monkeypatch, capsys):
    repo, _ = _repo_com_remoto(tmp_path)
    monkeypatch.setattr(wr, "_worktree_of", lambda r, s: (None, True))

    def falha(root, slug):
        raise RuntimeError("boom")

    assert _chamar(repo, mover=falha) == 2
    assert "boom" in capsys.readouterr().err
    assert (repo / "atlas/sp/TODO/abc.md").exists()


def test_doing_em_master_commit_falhado_bloqueia(tmp_path, monkeypatch, capsys):
    repo, _ = _repo_com_remoto(tmp_path)
    monkeypatch.setattr(wr, "_worktree_of", lambda r, s: (None, True))
    hook = repo / ".git" / "hooks" / "pre-commit"
    hook.write_text("#!/bin/sh\nexit 1\n", encoding="utf-8")
    hook.chmod(0o755)
    assert _chamar(repo) == 2
    assert "commit" in capsys.readouterr().err
