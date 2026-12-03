"""kf_link: o vault usa as peças do kaizen-flow por symlink (fase 1: walking skeleton de um ficheiro)."""
import subprocess
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
_U = "{{" + "userName}}"  # sem literal: o vault renderizaria este ficheiro
_A = "{{" + "agentName}}"
sys.path.insert(0, str(SCRIPTS))
import kf_link  # noqa: E402


def _cenario(tmp_path):
    core = tmp_path / "pkg" / "core"
    (core / "scripts").mkdir(parents=True)
    (core / "scripts" / "ola.py").write_text("print('ola do clone')\n", encoding="utf-8")
    vault = tmp_path / "vault"
    (vault / "scripts").mkdir(parents=True)
    return core, vault


def test_ligar_cria_symlink_e_o_script_corre(tmp_path):
    core, vault = _cenario(tmp_path)
    kf_link.ligar(core / "scripts" / "ola.py", vault / "scripts" / "ola.py")
    destino = vault / "scripts" / "ola.py"
    assert destino.is_symlink()
    assert destino.resolve() == (core / "scripts" / "ola.py").resolve()
    r = subprocess.run([sys.executable, "-I", str(destino)], capture_output=True, text=True)
    assert r.returncode == 0 and "ola do clone" in r.stdout


def test_ligar_e_idempotente_e_verificar_ok(tmp_path):
    core, vault = _cenario(tmp_path)
    kf_link.ligar(core / "scripts" / "ola.py", vault / "scripts" / "ola.py")
    kf_link.ligar(core / "scripts" / "ola.py", vault / "scripts" / "ola.py")
    assert kf_link.verificar(core / "scripts" / "ola.py", vault / "scripts" / "ola.py") == "ok"


def test_ligar_recusa_ficheiro_divergente(tmp_path):
    core, vault = _cenario(tmp_path)
    (vault / "scripts" / "ola.py").write_text("print('editado no vault')\n", encoding="utf-8")
    assert kf_link.verificar(core / "scripts" / "ola.py", vault / "scripts" / "ola.py") == "divergente"
    try:
        kf_link.ligar(core / "scripts" / "ola.py", vault / "scripts" / "ola.py")
    except kf_link.Divergente:
        pass
    else:
        raise AssertionError("devia recusar")
    assert not (vault / "scripts" / "ola.py").is_symlink()


def test_import_de_modulo_so_do_vault_via_link(tmp_path):
    """Risco do spike: sys.path[0] resolve para o clone; o script tem de achar o irmão do vault por __file__."""
    core, vault = _cenario(tmp_path)
    (core / "scripts" / "mix.py").write_text(
        "import sys, pathlib\nsys.path.insert(0, str(pathlib.Path(__file__).parent))\nimport so_vault\nprint(so_vault.X)\n",
        encoding="utf-8")
    (vault / "scripts" / "so_vault.py").write_text("X = 'irmao'\n", encoding="utf-8")
    kf_link.ligar(core / "scripts" / "mix.py", vault / "scripts" / "mix.py")
    r = subprocess.run([sys.executable, "-I", str(vault / "scripts" / "mix.py")], capture_output=True, text=True)
    assert r.returncode == 0 and "irmao" in r.stdout, r.stderr


# ---- fase 2: plano completo, render dos ficheiros com marcadores, CLI ----

import json  # noqa: E402


def _vault_completo(tmp_path):
    core = tmp_path / "pkg" / "core"
    for rel, txt in {
        "scripts/a.py": "A\n",
        "scripts/__pycache__/x.pyc": "lixo",
        "commands/sp.md": "Olá " + _U + ", sou " + _A + "\n",
        "skills/michi/SKILL.md": "michi\n",
        "pi/ext.ts": "ext\n",
        ".claude/modelos.json": "{}\n",
        "knowledge/projects/x.md": "template\n",
    }.items():
        f = core / rel
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(txt, encoding="utf-8")
    vault = tmp_path / "vault"
    (vault / "scripts").mkdir(parents=True)
    (vault / "scripts" / "so_vault.py").write_text("V\n", encoding="utf-8")
    (vault / "kaizen.config.json").write_text(json.dumps({"userName": "Ana", "agentName": "Atlas"}), encoding="utf-8")
    return core, vault


def _itens(core, vault):
    return {i.rel: i for i in kf_link.plano(core, vault)}


def test_plano_classifica_link_render_e_ignora_o_resto(tmp_path):
    core, vault = _vault_completo(tmp_path)
    it = _itens(core, vault)
    assert it["scripts/a.py"].tipo == "link"
    assert it[".claude/commands/sp.md"].tipo == "render"
    assert it[".claude/skills/michi/SKILL.md"].tipo == "link"
    assert it["pi/ext.ts"].tipo == "link" and it[".claude/modelos.json"].tipo == "link"
    assert not any("pycache" in r or r.startswith("knowledge/") or "so_vault" in r for r in it)


def test_aplicar_liga_renderiza_e_preserva_so_vault(tmp_path):
    core, vault = _vault_completo(tmp_path)
    r = kf_link.aplicar(core, vault)
    assert r.divergentes == []
    assert (vault / "scripts" / "a.py").is_symlink()
    sp = vault / ".claude" / "commands" / "sp.md"
    assert not sp.is_symlink() and sp.read_text(encoding="utf-8") == "Olá Ana, sou Atlas\n"
    assert (vault / "scripts" / "so_vault.py").read_text(encoding="utf-8") == "V\n"
    assert kf_link.estado(core, vault) == {}


def test_render_regenera_depois_do_pull_mas_nao_pisa_edicao_do_vault(tmp_path):
    core, vault = _vault_completo(tmp_path)
    kf_link.aplicar(core, vault)
    (core / "commands" / "sp.md").write_text("v2 " + _U + "\n", encoding="utf-8")
    assert kf_link.estado(core, vault) == {".claude/commands/sp.md": "desatualizado"}
    assert kf_link.aplicar(core, vault).divergentes == []
    sp = vault / ".claude" / "commands" / "sp.md"
    assert sp.read_text(encoding="utf-8") == "v2 Ana\n"
    sp.write_text("editado à mão\n", encoding="utf-8")
    (core / "commands" / "sp.md").write_text("v3\n", encoding="utf-8")
    assert kf_link.aplicar(core, vault).divergentes == [".claude/commands/sp.md"]
    assert sp.read_text(encoding="utf-8") == "editado à mão\n"


def test_copia_identica_ao_clone_vira_link_e_divergente_fica(tmp_path):
    core, vault = _vault_completo(tmp_path)
    (vault / "scripts" / "a.py").write_text("A\n", encoding="utf-8")
    (vault / ".claude" / "skills" / "michi").mkdir(parents=True)
    (vault / ".claude" / "skills" / "michi" / "SKILL.md").write_text("mexido\n", encoding="utf-8")
    r = kf_link.aplicar(core, vault)
    assert (vault / "scripts" / "a.py").is_symlink()
    assert r.divergentes == [".claude/skills/michi/SKILL.md"]


def test_copia_antiga_do_manifesto_legado_e_substituida(tmp_path):
    import hashlib
    core, vault = _vault_completo(tmp_path)
    (vault / "scripts" / "a.py").write_bytes(b"A antigo\n")
    h = hashlib.sha256(b"A antigo\n").hexdigest()
    (vault / ".kaizen-sync.json").write_text(json.dumps({"scripts/a.py": h}), encoding="utf-8")
    assert kf_link.aplicar(core, vault).divergentes == []
    assert (vault / "scripts" / "a.py").is_symlink()


def test_link_orfao_e_removido(tmp_path):
    core, vault = _vault_completo(tmp_path)
    kf_link.aplicar(core, vault)
    (core / "scripts" / "a.py").unlink()
    assert kf_link.estado(core, vault) == {"scripts/a.py": "orfao"}
    kf_link.aplicar(core, vault)
    assert not (vault / "scripts" / "a.py").exists() and not (vault / "scripts" / "a.py").is_symlink()


def test_cli_check_rc(tmp_path):
    core, vault = _vault_completo(tmp_path)
    cmd = [sys.executable, "-I", str(SCRIPTS / "kf_link.py"), "--core", str(core), "--vault", str(vault)]
    assert subprocess.run(cmd + ["--check"], capture_output=True, text=True).returncode == 1
    assert subprocess.run(cmd + ["--apply"], capture_output=True, text=True).returncode == 0
    assert subprocess.run(cmd + ["--check"], capture_output=True, text=True).returncode == 0


def test_plano_ignora_caches_de_teste(tmp_path):
    core, vault = _vault_completo(tmp_path)
    for d in ("scripts/.hypothesis/constants", "scripts/.pytest_cache/v", "scripts/.ruff_cache"):
        (core / d).mkdir(parents=True)
        (core / d / "x").write_text("c", encoding="utf-8")
    assert not any(any(c in r for c in (".hypothesis", ".pytest_cache", ".ruff_cache")) for r in _itens(core, vault))


def test_main_check_apply_e_core_inexistente(tmp_path, capsys):
    core, vault = _vault_completo(tmp_path)
    assert kf_link.main(["--check", "--core", str(core), "--vault", str(vault)]) == 1
    assert "ausente: scripts/a.py" in capsys.readouterr().out
    assert kf_link.main(["--apply", "--core", str(core), "--vault", str(vault)]) == 0
    assert "alterados:" in capsys.readouterr().out
    assert kf_link.main(["--check", "--core", str(core), "--vault", str(vault)]) == 0
    assert kf_link.main(["--check", "--core", str(tmp_path / "nao"), "--vault", str(vault)]) == 2


def test_main_apply_devolve_1_com_divergente(tmp_path, capsys):
    core, vault = _vault_completo(tmp_path)
    (vault / ".claude" / "skills" / "michi").mkdir(parents=True)
    (vault / ".claude" / "skills" / "michi" / "SKILL.md").write_text("mexido\n", encoding="utf-8")
    assert kf_link.main(["--apply", "--core", str(core), "--vault", str(vault)]) == 1
    assert "divergente (editado no vault" in capsys.readouterr().out


def test_render_substituido_por_symlink_e_divergente(tmp_path):
    core, vault = _vault_completo(tmp_path)
    kf_link.aplicar(core, vault)
    d = vault / ".claude" / "commands" / "sp.md"
    d.unlink()
    d.symlink_to(core / "commands" / "sp.md")
    assert kf_link.estado(core, vault)[".claude/commands/sp.md"] == "divergente"


def test_vault_do_script_nao_segue_symlink(tmp_path, monkeypatch):
    """Ligado por symlink ao clone, o script tem de achar o vault pelo caminho do link, não pelo destino."""
    vault = tmp_path / "vault"
    (vault / "scripts").mkdir(parents=True)
    link = vault / "scripts" / "kf_link.py"
    link.symlink_to(SCRIPTS / "kf_link.py")
    monkeypatch.setattr(kf_link, "__file__", str(link))
    assert kf_link._vault_do_script() == vault


def test_com_vault_acrescenta_so_se_faltar(monkeypatch, tmp_path):
    monkeypatch.setattr(kf_link, "_vault_do_cwd", lambda: tmp_path)
    assert kf_link._com_vault(["--check"]) == ["--check", "--vault", str(tmp_path)]
    assert kf_link._com_vault(["--check", "--vault", "x"]) == ["--check", "--vault", "x"]


def test_vault_do_cwd_e_a_raiz_git_da_worktree(tmp_path, monkeypatch):
    """Sem --vault, o alvo é a worktree do cwd, não o checkout principal para onde o script aponta."""
    import subprocess
    wt = tmp_path / "wt"
    (wt / "sub").mkdir(parents=True)
    subprocess.run(["git", "init", "-q", str(wt)], check=True)
    monkeypatch.chdir(wt / "sub")
    assert kf_link._vault_do_cwd().resolve() == wt.resolve()
