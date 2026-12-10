"""Carregador partilhado: `load`/`load_path` dos scripts irmãos (repo ligado vs motor)."""
import re
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kaizen_loader as kl  # noqa: E402


def test_pastas_irmaos_tem_argv0_sys_path_e_here(tmp_path, monkeypatch):
    monkeypatch.syspath_prepend(str(tmp_path))
    monkeypatch.setattr(sys, "argv", [str(tmp_path / "script-ligado")])
    pastas = kl._pastas_irmaos()
    assert pastas[0] == tmp_path
    assert tmp_path in pastas
    assert pastas[-1] == kl.HERE


def test_load_procura_irmao_no_sys_path(tmp_path, monkeypatch):
    """Peça só do repo ligado (sb-agent.py) não está ao lado do carregador (symlink): load acha-a no sys.path."""
    (tmp_path / "so_do_repo.py").write_text("VALOR = 7\n", encoding="utf-8")
    monkeypatch.syspath_prepend(str(tmp_path))
    assert kl.load("so_do_repo").VALOR == 7
    with pytest.raises(FileNotFoundError):
        kl.load("nao_existe_em_lado_nenhum")


def test_load_usa_pasta_do_argv0(tmp_path, monkeypatch):
    """Com `-I` o sys.path não tem a pasta do script ligado: sys.argv[0] (sem resolver) serve."""
    (tmp_path / "so_do_argv.py").write_text("VALOR = 9\n", encoding="utf-8")
    monkeypatch.setattr(sys, "argv", [str(tmp_path / "script-ligado")])
    assert kl.load("so_do_argv").VALOR == 9


def test_load_prefere_o_irmao_de_quem_chama(tmp_path, monkeypatch):
    """Repo ligado por symlink: o irmão do chamador ganha do do carregador — a `DEFAULT_ROOT` dele é a do projeto."""
    motor, chamador = tmp_path / "motor", tmp_path / "repo" / "scripts"
    chamador.mkdir(parents=True)
    motor.mkdir()
    (motor / "irmao_do_motor.py").write_text("ORIGEM = \"motor\"\n", encoding="utf-8")
    (chamador / "irmao_do_motor.py").write_text("ORIGEM = \"chamador\"\n", encoding="utf-8")
    monkeypatch.setattr(kl, "HERE", motor)
    monkeypatch.setattr(sys, "argv", [str(chamador / "script-ligado")])
    assert kl.load("irmao_do_motor").ORIGEM == "chamador"


def test_load_irmao_so_no_motor_continua_a_carregar_do_motor(tmp_path, monkeypatch):
    """Sem irmão no chamador (clone a correr os seus próprios testes), o carregador serve na mesma."""
    motor = tmp_path / "motor"
    motor.mkdir()
    (motor / "so_do_motor.py").write_text("VALOR = 11\n", encoding="utf-8")
    monkeypatch.setattr(kl, "HERE", motor)
    monkeypatch.setattr(sys, "argv", [str(tmp_path / "repo" / "scripts" / "script-ligado")])
    assert kl.load("so_do_motor").VALOR == 11


def test_load_e_identico_entre_chamadas(tmp_path, monkeypatch):
    (tmp_path / "mesmo_modulo.py").write_text("VALOR = 1\n", encoding="utf-8")
    monkeypatch.syspath_prepend(str(tmp_path))
    try:
        assert kl.load("mesmo_modulo") is kl.load("mesmo_modulo")
    finally:
        sys.modules.pop("mesmo_modulo", None)


def _script_file(tmp_path, nome="meu-script.py", corpo="VALOR = 1\n"):
    p = tmp_path / nome
    p.write_text(corpo, encoding="utf-8")
    return p


def test_carrega_script_com_hifen_e_regista(tmp_path):
    p = _script_file(tmp_path)
    try:
        m = kl.load_path(p)
        assert m.VALOR == 1
        assert sys.modules["meu_script"] is m
    finally:
        sys.modules.pop("meu_script", None)


def test_segunda_chamada_devolve_o_mesmo_objeto(tmp_path):
    p = _script_file(tmp_path)
    try:
        assert kl.load_path(p) is kl.load_path(p)
    finally:
        sys.modules.pop("meu_script", None)


def test_nome_explicito(tmp_path):
    p = _script_file(tmp_path)
    try:
        m = kl.load_path(p, "outro_nome")
        assert sys.modules["outro_nome"] is m
    finally:
        sys.modules.pop("outro_nome", None)


def test_sem_registar_nao_toca_em_sys_modules(tmp_path):
    p = _script_file(tmp_path)
    m = kl.load_path(p, register=False)
    assert m.VALOR == 1
    assert "meu_script" not in sys.modules


def test_fresco_reexecuta(tmp_path):
    p = _script_file(tmp_path)
    try:
        a = kl.load_path(p)
        b = kl.load_path(p, fresh=True)
        assert a is not b
        assert sys.modules["meu_script"] is b
    finally:
        sys.modules.pop("meu_script", None)


def test_caminho_inexistente_da_mensagem_clara(tmp_path):
    with pytest.raises(FileNotFoundError, match="nao-existe.py"):
        kl.load_path(tmp_path / "nao-existe.py")


def test_erro_no_modulo_nao_deixa_nome_registado(tmp_path):
    p = _script_file(tmp_path, "parte-se.py", "raise RuntimeError('x')\n")
    with pytest.raises(RuntimeError):
        kl.load_path(p)
    assert "parte_se" not in sys.modules


IMPORTA_MOTOR = re.compile(r"(?:^\s*(?:from|import)\s+kaizen_engine\b)|(?:\bload(?:_path)?\(\s*['\"]kaizen_engine)")


def test_motor_apagado_sem_importadores():
    """O `kaizen_engine` foi apagado (ADR 0013): o carregador só vive no `kaizen_loader` e ninguém o importa."""
    aqui = Path(__file__).resolve()
    importadores = [p.name for p in sorted(kl.HERE.glob("*.py"))
                    if p.resolve() != aqui and IMPORTA_MOTOR.search(p.read_text(encoding="utf-8"))]
    assert importadores == []
    assert "kaizen_engine" not in {p.stem for p in kl.HERE.glob("*.py")}
    assert hasattr(kl, "load") and hasattr(kl, "load_path")
