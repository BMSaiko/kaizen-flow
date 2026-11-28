"""Caracterização de `wt_redirect.redirect`: quando devolve None e com que cwd corre o script da worktree."""
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import wt_redirect as wr  # noqa: E402


def _script(tmp_path: Path) -> Path:
    s = tmp_path / "repo" / "scripts" / "sp-x.py"
    s.parent.mkdir(parents=True)
    s.write_text("", encoding="utf-8")
    return s


def test_sem_worktree_devolve_none(tmp_path, monkeypatch):
    monkeypatch.setattr(wr, "_worktree_of", lambda repo, slug: (None, False))
    assert wr.redirect(str(_script(tmp_path)), "s", []) is None


def test_worktree_sem_o_script_devolve_none(tmp_path, monkeypatch):
    wt = tmp_path / "wt"
    wt.mkdir()
    monkeypatch.setattr(wr, "_worktree_of", lambda repo, slug: (wt, False))
    assert wr.redirect(str(_script(tmp_path)), "s", []) is None


@pytest.mark.parametrize("declarado, cwd_esperado", [(True, None), (False, "wt")])
def test_corre_o_script_da_worktree_com_o_cwd_certo(tmp_path, monkeypatch, declarado, cwd_esperado):
    wt = tmp_path / "wt"
    (wt / "scripts").mkdir(parents=True)
    (wt / "scripts" / "sp-x.py").write_text("", encoding="utf-8")
    chamadas = []
    monkeypatch.setattr(wr, "_worktree_of", lambda repo, slug: (wt, False))
    monkeypatch.setattr(wr, "_repo_declarado", lambda w, slug: declarado)
    monkeypatch.setattr(wr, "run_visivel", lambda cmd, cwd=None: chamadas.append((cmd, cwd)) or SimpleNamespace(returncode=7))
    assert wr.redirect(str(_script(tmp_path)), "s", ["--a"]) == 7
    cmd, cwd = chamadas[0]
    assert cmd == [sys.executable, "-I", str(wt / "scripts" / "sp-x.py"), "--a"]
    assert cwd == (wt if cwd_esperado == "wt" else None)
