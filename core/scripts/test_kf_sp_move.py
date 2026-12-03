"""`kf sp-move` pela CLI: cópia em TODO, hooks `sp.moved` e raiz pela worktree (binário compilado)."""
import json
import subprocess
import sys
from pathlib import Path

from conftest import criar_sp, kf_sp_move

sys.path.insert(0, str(Path(__file__).resolve().parent))


def _repo(tmp_path):
    repo = tmp_path / "repo"
    repo.mkdir()
    subprocess.run(["git", "init", "-q", str(repo)], check=True)
    return repo


def _hook(repo, **hook):
    (repo / "kaizen-hooks.json").write_text(json.dumps({"hooks": [hook]}), encoding="utf-8")


def _py(code):
    return f'"{sys.executable}" -c "{code}"'


def test_copia_em_todo_e_removida_ao_fechar(tmp_path):
    todo = criar_sp(tmp_path, "atlas/sp/TODO", "mae", project="atlas")
    criar_sp(tmp_path, "atlas/sp/Doing", "mae", status="Doing", project="atlas")
    rc, out, err = kf_sp_move("--root", str(tmp_path), "mae", "done")
    assert rc == 0, out + err
    assert not todo.exists() and (tmp_path / "atlas/sp/Done/mae.md").exists()


def test_hook_bloqueante_impede_o_movimento(tmp_path):
    repo = _repo(tmp_path)
    src = criar_sp(repo / "sps", "atlas/sp/TODO", "abc", project="atlas")
    _hook(repo, event="sp.moved", cmd=_py("import sys;sys.exit(1)"), modo="bloqueante", **{"if": {"para": "Doing"}})
    rc, out, err = kf_sp_move("--root", str(repo / "sps"), "abc", "doing", cwd=repo)
    assert rc == 1 and "hook" in err
    assert src.exists()


def test_hook_informativo_corre_depois_de_mover(tmp_path):
    repo = _repo(tmp_path)
    criar_sp(repo / "sps", "atlas/sp/TODO", "abc", project="atlas")
    marca = tmp_path / "o.txt"
    _hook(repo, event="sp.moved", cmd=_py("import os;open(r'%s','w').write(os.environ['KAIZEN_DE']+os.environ['KAIZEN_PARA'])" % marca))
    rc, out, err = kf_sp_move("--root", str(repo / "sps"), "abc", "doing", cwd=repo)
    assert rc == 0, out + err
    assert marca.read_text() == "TODODoing"


def test_raiz_por_omissao_e_o_toplevel_do_cwd(tmp_path):
    repo = _repo(tmp_path)
    sp = criar_sp(repo, "knowledge/projects/kaizen/atlas/sp/TODO", "abc", project="atlas")
    (repo / "sub").mkdir()
    rc, out, err = kf_sp_move("abc", "doing", cwd=repo / "sub")
    assert rc == 0, out + err
    assert not sp.exists() and (repo / "knowledge/projects/kaizen/atlas/sp/Doing/abc.md").exists()
