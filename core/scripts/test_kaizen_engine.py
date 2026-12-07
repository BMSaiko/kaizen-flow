"""Motor único do SP: parse/rewrite do frontmatter e carregamento dos scripts com hífen."""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kaizen_engine as ke  # noqa: E402

RAW = "---\nstatus: TODO\nupdated: 2026-01-01T00:00:00Z\nslug: x  # c\ndepends_on: [a, b]\n---\ncorpo\nstatus: fica\n"
LEITURA = "---\nslug: x\nmodo: 'auto'  # nota\ngates:\n  - cmd: pytest\n---\n# T\n\n## 4. Criterios\n- a\n\n## Progresso\nfeito\n"
LEITURA_CRLF = LEITURA.replace("\n", "\r\n")


def test_parse_frontmatter_strips_comments_and_quotes():
    fm = ke.parse_frontmatter(RAW)
    assert fm["slug"] == "x" and fm["status"] == "TODO"
    assert ke.parse_list(fm["depends_on"]) == ["a", "b"]


def test_parse_frontmatter_without_block():
    assert ke.parse_frontmatter("sem fm") == {}


def test_frontmatter_lines_stops_at_close():
    assert ke.frontmatter_lines(RAW)[-1] == "depends_on: [a, b]"
    assert ke.frontmatter_lines("x") == []


def test_frontmatter_lf_e_crlf_iguais():
    esperado = {"slug": "x", "modo": "auto", "gates": "", "- cmd": "pytest"}
    assert ke.frontmatter(LEITURA) == esperado
    assert ke.frontmatter(LEITURA_CRLF) == esperado


def test_campos_so_topo_sem_limpar_aspas_nem_comentarios():
    for t in (LEITURA, LEITURA_CRLF):
        c = ke.campos(t)
        assert c["slug"] == "x"
        assert c["modo"] == "'auto'  # nota"
        assert "- cmd" not in c and "cmd" not in c


def test_sem_frontmatter():
    assert ke.frontmatter("# so corpo\n") == {}
    assert ke.campos("# so corpo\n") == {}
    assert ke.bloco("# so corpo\n") == ""


def test_frontmatter_por_fechar():
    t = "---\nslug: x\nmodo: auto\n"
    assert ke.frontmatter(t) == {"slug": "x", "modo": "auto"}
    assert ke.campos(t) == {}
    assert ke.bloco(t) == ""


def test_frontmatter_invalido_ignora_linhas_sem_chave():
    assert ke.frontmatter("---\nsem-dois-pontos\n: vazio\nok: 1\n---\n") == {"ok": "1"}


def test_bloco_crlf():
    assert ke.bloco(LEITURA_CRLF).splitlines()[0] == "slug: x"


def test_seccao_meio_e_fim_do_ficheiro():
    for t in (LEITURA, LEITURA_CRLF):
        assert ke.seccao(t, "4.").strip() == "- a"
        assert ke.seccao(t, "Progresso").strip() == "feito"


def test_seccao_inexistente():
    assert ke.seccao(LEITURA, "Reflect") == ""


def test_seccao_caixa():
    assert ke.seccao(LEITURA, "progresso") == ""
    assert ke.seccao(LEITURA, "progresso", maiusculas=False).strip() == "feito"


def test_ler(tmp_path):
    p = tmp_path / "sp.md"
    p.write_bytes(LEITURA_CRLF.encode())
    fm, texto = ke.ler(p)
    assert fm["slug"] == "x"
    assert texto == LEITURA


def test_rewrite_fields_only_touches_frontmatter_and_keeps_eol():
    out = ke.rewrite_fields(RAW.replace("\n", "\r\n").encode(), {"status": "Done", "updated": "T"}, ValueError)
    text = out.decode()
    assert "status: Done\r\nupdated: T\r\n" in text
    assert text.endswith("status: fica\r\n")


@pytest.mark.parametrize("raw,msg", [
    ("sem fm\n", "SP sem frontmatter"),
    ("---\nstatus: a\n", "frontmatter sem fecho"),
    ("---\nstatus: a\n---\n", "frontmatter sem status/updated"),
])
def test_rewrite_fields_errors(raw, msg):
    with pytest.raises(ValueError, match=msg):
        ke.rewrite_fields(raw.encode(), {"status": "x", "updated": "y"}, ValueError)


def test_precisa_perguntar_acoes_seguem_o_frontmatter():
    assert ke.precisa_perguntar({"commit": "auto"}, "commit") is False
    assert ke.precisa_perguntar({"commit": "pergunta"}, "commit") is True
    assert ke.precisa_perguntar({}, "push") is True
    assert ke.precisa_perguntar({"pr": "nunca"}, "pr") is True


def test_precisa_perguntar_comando_so_se_na_allowlist():
    fm = {"permitir": "npm test; python -I scripts/x.py"}
    assert ke.precisa_perguntar(fm, "npm test") is False
    assert ke.precisa_perguntar(fm, "  python -I scripts/x.py ") is False
    assert ke.precisa_perguntar(fm, "npm publish") is True
    assert ke.precisa_perguntar({}, "npm test") is True


def test_precisa_perguntar_irreversivel_pergunta_sempre():
    fm = {"permitir": "git push --force", "push": "auto"}
    assert ke.precisa_perguntar(fm, "git push --force") is True
    assert ke.precisa_perguntar(fm, "git reset --hard") is True


def test_parse_permitir_separa_por_ponto_e_virgula():
    assert ke.parse_permitir("a b; c ;;d") == ["a b", "c", "d"]
    assert ke.parse_permitir(None) == []


def _git(cwd, *args):
    import subprocess
    return subprocess.run(["git", "-C", str(cwd), *args], capture_output=True, text=True, check=True)


def test_relocate_untracked_renames_and_creates_parent(tmp_path):
    src = tmp_path / "a.md"
    src.write_text("x\r\ny\r\n", encoding="utf-8", newline="")
    dst = tmp_path / "novo" / "dir" / "a.md"
    ke.relocate(src, dst)
    assert not src.exists() and dst.read_bytes() == b"x\r\ny\r\n"


def test_relocate_tracked_uses_git_mv(tmp_path):
    _git(tmp_path, "init", "-q")
    src = tmp_path / "TODO" / "a.md"
    src.parent.mkdir()
    src.write_text("x\n", encoding="utf-8")
    _git(tmp_path, "add", "TODO/a.md")
    ke.relocate(src, tmp_path / "Doing" / "a.md")
    status = _git(tmp_path, "status", "--porcelain").stdout
    assert status.strip() == "A  Doing/a.md"  # git mv deixa o destino em stage; rename simples dava «??»


def test_precedencia_sp_metodo_pergunta(tmp_path):
    import json
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"desenvolvimento": {"metodo": "worktree-pr"}}))
    assert ke.precisa_perguntar({}, "commit", tmp_path, "agent/x") is False
    assert ke.precisa_perguntar({"push": "pergunta"}, "push", tmp_path, "agent/x") is True
    assert ke.precisa_perguntar({}, "pr", tmp_path, "main") is True
    assert ke.precisa_perguntar({"pr": "auto"}, "pr", tmp_path, "main") is False
    assert ke.precisa_perguntar({}, "commit") is True
    assert ke.precisa_perguntar({}, "merge", tmp_path, "agent/x") is True


def test_load_procura_irmao_no_sys_path(tmp_path, monkeypatch):
    """Peça só do repo ligado (sb-agent.py) não está ao lado do motor (symlink): load acha-a no sys.path."""
    (tmp_path / "so_do_repo.py").write_text("VALOR = 7\n", encoding="utf-8")
    monkeypatch.syspath_prepend(str(tmp_path))
    assert ke.load("so_do_repo").VALOR == 7
    with pytest.raises(FileNotFoundError):
        ke.load("nao_existe_em_lado_nenhum")


def test_load_usa_pasta_do_argv0(tmp_path, monkeypatch):
    """Com `-I` o sys.path não tem a pasta do script ligado: sys.argv[0] (sem resolver) serve."""
    (tmp_path / "so_do_argv.py").write_text("VALOR = 9\n", encoding="utf-8")
    monkeypatch.setattr(sys, "argv", [str(tmp_path / "script-ligado")])
    assert ke.load("so_do_argv").VALOR == 9


def test_load_prefere_o_irmao_de_quem_chama(tmp_path, monkeypatch):
    """Repo ligado por symlink: o irmão do chamador ganha do do motor — a `DEFAULT_ROOT` dele é a do projeto."""
    motor, chamador = tmp_path / "motor", tmp_path / "repo" / "scripts"
    chamador.mkdir(parents=True)
    motor.mkdir()
    (motor / "irmao_do_motor.py").write_text("ORIGEM = \"motor\"\n", encoding="utf-8")
    (chamador / "irmao_do_motor.py").write_text("ORIGEM = \"chamador\"\n", encoding="utf-8")
    monkeypatch.setattr(ke, "HERE", motor)
    monkeypatch.setattr(sys, "argv", [str(chamador / "script-ligado")])
    assert ke.load("irmao_do_motor").ORIGEM == "chamador"


def test_load_irmao_so_no_motor_continua_a_carregar_do_motor(tmp_path, monkeypatch):
    """Sem irmão no chamador (clone a correr os seus próprios testes), o motor serve na mesma."""
    motor = tmp_path / "motor"
    motor.mkdir()
    (motor / "so_do_motor.py").write_text("VALOR = 11\n", encoding="utf-8")
    monkeypatch.setattr(ke, "HERE", motor)
    monkeypatch.setattr(sys, "argv", [str(tmp_path / "repo" / "scripts" / "script-ligado")])
    assert ke.load("so_do_motor").VALOR == 11


def test_forbidden_delegates_to_kf():
    assert ke.forbidden("git push --force") == "--force"
    assert ke.forbidden("ls") is None



def _script_file(tmp_path, nome="meu-script.py", corpo="VALOR = 1\n"):
    p = tmp_path / nome
    p.write_text(corpo, encoding="utf-8")
    return p


def test_carrega_script_com_hifen_e_regista(tmp_path):
    p = _script_file(tmp_path)
    try:
        m = ke.load_path(p)
        assert m.VALOR == 1
        assert sys.modules["meu_script"] is m
    finally:
        sys.modules.pop("meu_script", None)


def test_segunda_chamada_devolve_o_mesmo_objeto(tmp_path):
    p = _script_file(tmp_path)
    try:
        assert ke.load_path(p) is ke.load_path(p)
    finally:
        sys.modules.pop("meu_script", None)


def test_nome_explicito(tmp_path):
    p = _script_file(tmp_path)
    try:
        m = ke.load_path(p, "outro_nome")
        assert sys.modules["outro_nome"] is m
    finally:
        sys.modules.pop("outro_nome", None)


def test_sem_registar_nao_toca_em_sys_modules(tmp_path):
    p = _script_file(tmp_path)
    m = ke.load_path(p, register=False)
    assert m.VALOR == 1
    assert "meu_script" not in sys.modules


def test_fresco_reexecuta(tmp_path):
    p = _script_file(tmp_path)
    try:
        a = ke.load_path(p)
        b = ke.load_path(p, fresh=True)
        assert a is not b
        assert sys.modules["meu_script"] is b
    finally:
        sys.modules.pop("meu_script", None)


def test_caminho_inexistente_da_mensagem_clara(tmp_path):
    with pytest.raises(FileNotFoundError, match="nao-existe.py"):
        ke.load_path(tmp_path / "nao-existe.py")


def test_erro_no_modulo_nao_deixa_nome_registado(tmp_path):
    p = _script_file(tmp_path, "parte-se.py", "raise RuntimeError('x')\n")
    with pytest.raises(RuntimeError):
        ke.load_path(p)
    assert "parte_se" not in sys.modules
