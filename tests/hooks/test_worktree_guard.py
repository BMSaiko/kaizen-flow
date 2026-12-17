"""Testes de .claude/hooks/worktree-guard.js (repos temporários em WORKTREE_GUARD_ROOTS)."""
import json
import os
import shutil
import subprocess
from pathlib import Path

import pytest

HOOK = Path(__file__).resolve().parents[2] / "core" / "hooks" / "worktree-guard.js"
pytestmark = pytest.mark.skipif(shutil.which("node") is None, reason="node em falta")


def git(repo, *a):
    return subprocess.run(["git", "-C", str(repo), *a], capture_output=True, text=True, check=True).stdout.strip()


@pytest.fixture
def repo(tmp_path):
    r = tmp_path / "proj"
    r.mkdir()
    git(r, "init", "-b", "main")
    git(r, "config", "user.email", "t@t")
    git(r, "config", "user.name", "t")
    (r / "a.txt").write_text("a\n")
    (r / ".claude").mkdir()
    shutil.copy(Path(__file__).parent / "worktree-excecoes.json", r / ".claude" / "worktree-excecoes.json")
    git(r, "add", ".")
    git(r, "commit", "-m", "init")
    git(r, "worktree", "add", "-b", "agent/x", str(tmp_path / "wt-x"))
    return r


def run(tmp_path, tool_input, cwd, tool="Write", **env):
    e = {**os.environ, "WORKTREE_GUARD_ROOTS": str(tmp_path), **env}
    e["CLAUDE_PROJECT_DIR"] = env.get("CLAUDE_PROJECT_DIR", str(cwd))
    e.pop("HEIMDALL_WORKTREE_GUARD", None) if "HEIMDALL_WORKTREE_GUARD" not in env else None
    r = subprocess.run(["node", str(HOOK)], input=json.dumps({"tool_name": tool, "tool_input": tool_input, "cwd": str(cwd)}),
                       capture_output=True, text=True, env=e)
    return r.returncode, r.stderr


def test_escrita_no_checkout_principal_bloqueada_com_remedio(tmp_path, repo):
    rc, err = run(tmp_path, {"file_path": str(repo / "a.txt"), "content": "x"}, repo)
    assert rc == 2 and "kf sb-worktree ensure" in err


def test_escrita_na_worktree_permitida(tmp_path, repo):
    assert run(tmp_path, {"file_path": str(tmp_path / "wt-x" / "a.txt"), "content": "x"}, repo)[0] == 0


def test_ficheiro_novo_em_pasta_inexistente_no_root_bloqueado(tmp_path, repo):
    assert run(tmp_path, {"file_path": str(repo / "novo" / "dir" / "f.txt"), "content": "x"}, repo)[0] == 2


def test_fora_de_repos_cobertos_permitido(tmp_path, repo):
    outro = tmp_path.parent / "fora-do-guard"
    outro.mkdir(exist_ok=True)
    assert run(tmp_path, {"file_path": str(outro / "f.txt"), "content": "x"}, repo)[0] == 0


def test_excecoes_notas_e_commit_md(tmp_path, repo):
    for rel in ("knowledge/periodic/daily/2026/10/W4/2026-10-27.md", "COMMIT_x.md", "INDEX.md"):
        assert run(tmp_path, {"file_path": str(repo / rel), "content": "x"}, repo)[0] == 0, rel


def test_excecao_temas_de_estudo(tmp_path, repo):
    for rel in (
        "knowledge/references/academic/calc/cartas/c001.md",
        "knowledge/references/technical/ai/sessoes/2026-12-04.md",
        "knowledge/references/technical/ai/index.md",
    ):
        assert run(tmp_path, {"file_path": str(repo / rel), "content": "x"}, repo)[0] == 0, rel
    outro = repo / "knowledge/references/technical/heimdall/IDENTITY.md"
    assert run(tmp_path, {"file_path": str(outro), "content": "x"}, repo)[0] == 2


def test_variavel_desliga_o_guard(tmp_path, repo):
    assert run(tmp_path, {"file_path": str(repo / "a.txt"), "content": "x"}, repo, HEIMDALL_WORKTREE_GUARD="off")[0] == 0


def test_git_commit_no_root_com_staged_bloqueado(tmp_path, repo):
    (repo / "a.txt").write_text("b\n")
    git(repo, "add", "a.txt")
    assert run(tmp_path, {"command": "git commit -m x"}, repo, tool="Bash")[0] == 2


def test_git_commit_no_root_so_com_excecoes_permitido(tmp_path, repo):
    f = repo / "knowledge" / "periodic" / "daily" / "n.md"
    f.parent.mkdir(parents=True)
    f.write_text("n\n")
    git(repo, "add", ".")
    assert run(tmp_path, {"command": "git commit -m x"}, repo, tool="Bash")[0] == 0


def test_git_commit_na_worktree_permitido(tmp_path, repo):
    wt = tmp_path / "wt-x"
    (wt / "a.txt").write_text("b\n")
    git(wt, "add", "a.txt")
    assert run(tmp_path, {"command": "git commit -m x"}, wt, tool="Bash")[0] == 0


def test_comando_que_nao_e_commit_passa(tmp_path, repo):
    assert run(tmp_path, {"command": "git status"}, repo, tool="Bash")[0] == 0


SP_NOVO = "knowledge/projects/heimdall/infra/sp/TODO/novo-2026-10-28.md"
SP_DOING = "knowledge/projects/heimdall/infra/sp/Doing/novo-2026-10-28.md"


def test_sp_novo_em_todo_permitido_no_checkout_principal(tmp_path, repo):
    assert run(tmp_path, {"file_path": str(repo / SP_NOVO), "content": "x"}, repo)[0] == 0


def test_sp_existente_em_todo_bloqueado_no_write(tmp_path, repo):
    f = _sp_fora_do_git(repo)
    git(repo, "add", ".")
    git(repo, "commit", "-qm", "sp")
    assert run(tmp_path, {"file_path": str(f), "content": "b"}, repo)[0] == 2


def _sp_fora_do_git(repo):
    f = repo / SP_NOVO
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text("a\n")
    return f


def test_edit_em_sp_novo_fora_do_git_permitido(tmp_path, repo):
    f = _sp_fora_do_git(repo)
    assert run(tmp_path, {"file_path": str(f), "old_string": "a", "new_string": "b"}, repo, tool="Edit")[0] == 0


def test_write_em_sp_novo_fora_do_git_permitido(tmp_path, repo):
    assert run(tmp_path, {"file_path": str(_sp_fora_do_git(repo)), "content": "b"}, repo)[0] == 0


def test_edit_em_sp_de_todo_ja_no_git_bloqueado(tmp_path, repo):
    f = _sp_fora_do_git(repo)
    git(repo, "add", ".")
    git(repo, "commit", "-qm", "sp")
    assert run(tmp_path, {"file_path": str(f), "old_string": "a", "new_string": "b"}, repo, tool="Edit")[0] == 2


def test_edit_em_sp_de_todo_bloqueado(tmp_path, repo):
    assert run(tmp_path, {"file_path": str(repo / SP_NOVO), "old_string": "a", "new_string": "b"}, repo, tool="Edit")[0] == 2


def test_sp_novo_em_doing_bloqueado(tmp_path, repo):
    assert run(tmp_path, {"file_path": str(repo / SP_DOING), "content": "x"}, repo)[0] == 2


def _commit_sp(tmp_path, repo, rel, **kw):
    f = repo / rel
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text("n\n")
    git(repo, "add", ".")
    return run(tmp_path, {"command": "git commit -m x"}, repo, tool="Bash", **kw)[0]


def test_commit_so_com_sp_novo_em_todo_permitido(tmp_path, repo):
    assert _commit_sp(tmp_path, repo, SP_NOVO) == 0


def test_commit_com_sp_novo_em_doing_bloqueado(tmp_path, repo):
    assert _commit_sp(tmp_path, repo, SP_DOING) == 2


def test_commit_com_sp_de_todo_modificado_bloqueado(tmp_path, repo):
    f = repo / SP_NOVO
    f.parent.mkdir(parents=True)
    f.write_text("a\n")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "sp")
    f.write_text("b\n")
    git(repo, "add", ".")
    assert run(tmp_path, {"command": "git commit -m x"}, repo, tool="Bash")[0] == 2


def test_commit_com_sp_de_todo_movido_bloqueado(tmp_path, repo):
    f = repo / SP_NOVO
    f.parent.mkdir(parents=True)
    f.write_text("a\n")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "sp")
    dest = repo / SP_DOING
    dest.parent.mkdir(parents=True)
    git(repo, "mv", SP_NOVO, SP_DOING)
    assert run(tmp_path, {"command": "git commit -m x"}, repo, tool="Bash")[0] == 2


def test_commit_a_nao_conta_sp_modificado_como_novo(tmp_path, repo):
    f = repo / SP_NOVO
    f.parent.mkdir(parents=True)
    f.write_text("a\n")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "sp")
    f.write_text("b\n")
    assert run(tmp_path, {"command": "git commit -a -m x"}, repo, tool="Bash")[0] == 2


def test_git_merge_no_root_bloqueado_e_na_worktree_permitido(tmp_path, repo):
    assert run(tmp_path, {"command": "git merge agent/x"}, repo, tool="Bash")[0] == 2
    assert run(tmp_path, {"command": "git merge main"}, tmp_path / "wt-x", tool="Bash")[0] == 0


def test_mensagem_traz_ensure_pronto_com_slug_derivado(tmp_path, repo):
    rc, err = run(tmp_path, {"file_path": str(repo / SP_NOVO), "old_string": "a", "new_string": "b"}, repo, tool="Edit")
    assert rc == 2 and "ensure novo --map" in err and "<slug>" not in err


def _composto(tmp_path, repo, rel, cmd):
    f = repo / rel
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text("a\n")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "base")
    f.write_text("b\n")
    return run(tmp_path, {"command": cmd}, repo, tool="Bash")[0]


def test_add_e_commit_compostos_com_sp_existente_bloqueado(tmp_path, repo):
    assert _composto(tmp_path, repo, SP_NOVO, f'git add "{SP_NOVO}" && git commit -m x') == 2


def test_add_ponto_e_commit_compostos_bloqueado(tmp_path, repo):
    assert _composto(tmp_path, repo, SP_NOVO, "git add . && git commit -m x") == 2


def test_add_e_commit_compostos_so_com_excecao_permitido(tmp_path, repo):
    n = repo / "COMMIT_x.md"
    n.write_text("x\n")
    assert run(tmp_path, {"command": "git add COMMIT_x.md && git commit -m x"}, repo, tool="Bash")[0] == 0


SP_PASTA = "knowledge/projects/heimdall/infra/sp/TODO"


def _novos_sps(repo, *nomes):
    for n in nomes:
        f = repo / SP_PASTA / n
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text("a\n")


def test_add_de_pasta_com_sps_novos_e_commit_compostos_permitido(tmp_path, repo):
    _novos_sps(repo, "a-2026-12-12.md", "b-2026-12-12.md")
    assert run(tmp_path, {"command": f"git add {SP_PASTA} && git commit -m x"}, repo, tool="Bash")[0] == 0


def test_add_de_pasta_com_sp_novo_e_ficheiro_nao_permitido_bloqueado(tmp_path, repo):
    _novos_sps(repo, "a-2026-12-12.md")
    (repo / SP_PASTA / "notas.txt").write_text("x\n")
    assert run(tmp_path, {"command": f"git add {SP_PASTA} && git commit -m x"}, repo, tool="Bash")[0] == 2


def test_add_de_pasta_com_sp_existente_modificado_bloqueado(tmp_path, repo):
    _novos_sps(repo, "a-2026-12-12.md")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "base")
    (repo / SP_PASTA / "a-2026-12-12.md").write_text("b\n")
    _novos_sps(repo, "b-2026-12-12.md")
    assert run(tmp_path, {"command": f"git add {SP_PASTA} && git commit -m x"}, repo, tool="Bash")[0] == 2


# --- variáveis de shell (SP infra-worktree-guard-vars-git-c) ---

@pytest.mark.parametrize("cmd", [
    'W={wt}; cd $W && git merge master',
    'W={wt}; cd "$W" && git merge master',
    'W={wt}; cd ${{W}} && git merge master',
    'W={wt}; git -C $W merge master',
    'W="{wt}"\ngit -C "${{W}}" merge master',
    'export W={wt}; git -C $W merge master',
    'git -C "{wt}" merge master',
])
def test_variavel_resolvida_para_worktree_permitida(tmp_path, repo, cmd):
    wt = tmp_path / "wt-x"
    assert run(tmp_path, {"command": cmd.format(wt=wt)}, repo, tool="Bash")[0] == 0


def test_git_c_literal_com_espaco_permitido(tmp_path, repo):
    wt = tmp_path / "wt y"
    git(repo, "worktree", "add", "-b", "agent/y", str(wt))
    assert run(tmp_path, {"command": f'git -C "{wt}" merge master'}, repo, tool="Bash")[0] == 0
    assert run(tmp_path, {"command": f'W="{wt}"; cd "$W" && git merge master'}, repo, tool="Bash")[0] == 0


def test_variavel_para_o_principal_bloqueada(tmp_path, repo):
    assert run(tmp_path, {"command": f"W={repo}; cd $W && git merge x"}, tmp_path / "wt-x", tool="Bash")[0] == 2


@pytest.mark.parametrize("cmd", [
    "cd $NAO_DEFINIDA && git merge x",
    "git -C $X merge x",
    "W=$(pwd); git -C $W merge x",
    "W=x git -C $W merge x",
])
def test_variavel_nao_resolvida_bloqueia_com_sugestao(tmp_path, repo, cmd):
    rc, err = run(tmp_path, {"command": cmd}, repo, tool="Bash")
    assert rc == 2 and "caminho literal" in err


def test_aspas_simples_sao_literais(tmp_path, repo):
    wt = tmp_path / "wt-x"
    assert run(tmp_path, {"command": "cd '$W' && git merge x"}, repo, tool="Bash")[0] == 2
    assert run(tmp_path, {"command": f"W={wt}; cd '$W'; git merge x"}, repo, tool="Bash")[0] == 2
    assert run(tmp_path, {"command": f"W='{wt}'; cd $W && git merge x"}, repo, tool="Bash")[0] == 0


def test_caminhos_windows_na_atribuicao():
    js = ("const p=require('path');const t=(x)=>x.replace(/^\\/([a-zA-Z])\\//,(_,d)=>d.toUpperCase()+':/');"
          "console.log(t('/c/x/wt'))")
    out = subprocess.run(["node", "-e", js], capture_output=True, text=True).stdout.strip()
    assert out == "C:/x/wt"


def test_variavel_em_commit_na_worktree_permitida(tmp_path, repo):
    wt = tmp_path / "wt-x"
    (wt / "a.txt").write_text("b\n")
    git(wt, "add", "a.txt")
    assert run(tmp_path, {"command": f'W={wt}; git -C "$W" commit -m x'}, repo, tool="Bash")[0] == 0
