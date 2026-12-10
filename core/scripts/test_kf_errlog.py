"""Testes de scripts/kf_errlog.py (log JSONL das falhas dos scripts do kf)."""
import json
import sys
from pathlib import Path

import pytest
from kaizen_loader import load_path  # noqa: E402

kf_errlog = load_path(Path(__file__).with_name("kf_errlog.py"), "kf_errlog", fresh=True)


@pytest.fixture
def log(tmp_path, monkeypatch):
    p = tmp_path / "sub" / "errors.jsonl"
    monkeypatch.setenv("KF_ERRLOG", str(p))
    return p


def linhas(p):
    return [json.loads(l) for l in p.read_text(encoding="utf-8").splitlines()]


def test_registar_grava_campos(log):
    assert kf_errlog.registar("sp-x", ValueError("falhou"), contexto="ctx", rc=1, args=["slug"])
    (l,) = linhas(log)
    assert l["script"] == "sp-x" and l["tipo"] == "ValueError" and l["mensagem"] == "falhou"
    assert l["rc"] == 1 and l["args"] == ["slug"] and l["contexto"] == "ctx"
    assert {"ts", "branch"} <= set(l)


def test_registar_mensagem_simples(log):
    kf_errlog.registar("sp-x", "erro: sem SP", rc=2, args=[])
    assert linhas(log)[0]["tipo"] == "mensagem"


FLAG = "--to" + "ken"
FLAG2 = "GH_TO" + "KEN"
CHAVE = "sk-" + "ABCDEFGH12345678"


def test_filtra_segredos_nos_args(log):
    kf_errlog.registar(
        "sp-x",
        "boom",
        args=[FLAG, "abc123", "--api-key=zzz", CHAVE, FLAG2 + "=xyz", "C:\\p\\.env", "ok"],
    )
    texto = log.read_text(encoding="utf-8")
    for segredo in ("abc123", "zzz", CHAVE, "xyz", ".env"):
        assert segredo not in texto
    assert linhas(log)[0]["args"][-1] == "ok"


def test_filtra_segredos_na_mensagem(log):
    kf_errlog.registar("sp-x", "falhou com ghp_" + "a" * 20 + " e PASSWORD=hunter2", args=[])
    texto = log.read_text(encoding="utf-8")
    assert "hunter2" not in texto and "ghp_" + "a" * 20 not in texto


def test_falha_de_escrita_e_silenciosa(tmp_path, monkeypatch):
    ficheiro = tmp_path / "ocupado"
    ficheiro.write_text("x")
    monkeypatch.setenv("KF_ERRLOG", str(ficheiro / "errors.jsonl"))  # pasta pai é um ficheiro
    assert kf_errlog.registar("sp-x", "boom", args=[]) is False


def test_rotacao(log, monkeypatch):
    monkeypatch.setattr(kf_errlog, "MAX_BYTES", 50)
    kf_errlog.registar("a", "um", args=[])
    kf_errlog.registar("b", "dois", args=[])
    assert log.with_name("errors.jsonl.1").exists()
    assert len(linhas(log)) == 1


def test_local_por_defeito_sem_env(monkeypatch, tmp_path):
    monkeypatch.delenv("KF_ERRLOG", raising=False)
    monkeypatch.setenv("LOCALAPPDATA", str(tmp_path))
    assert kf_errlog.caminho_log() == tmp_path / "kaizen-flow" / "errors.jsonl"


# --- wrapper -----------------------------------------------------------------


def test_wrapper_rc_zero_nao_regista(log):
    assert kf_errlog.executar("s", lambda: 0, argv=[]) == 0
    assert not log.exists()


def test_wrapper_rc_nao_zero_regista_e_mantem_rc_e_stderr(log, capsys):
    def main():
        print("erro: coisa", file=sys.stderr)
        return 3

    assert kf_errlog.executar("s", main, argv=["x"]) == 3
    assert "erro: coisa" in capsys.readouterr().err
    (l,) = linhas(log)
    assert l["rc"] == 3 and l["mensagem"] == "erro: coisa" and l["args"] == ["x"]


def test_wrapper_excecao_regista_e_sai_no_formato_ec010(log, capsys, monkeypatch):
    monkeypatch.delenv("KF_DEBUG", raising=False)

    def main():
        raise KeyError("k")

    with pytest.raises(SystemExit) as e:
        kf_errlog.executar("s", main, argv=[])
    assert e.value.code == 1
    err = capsys.readouterr().err
    assert err.startswith("EC-009 O quê: s falhou com um erro inesperado (KeyError: 'k')")
    assert "Porquê:" in err and "Estado guardado:" in err and "Próximo:" in err and "Traceback" not in err
    (l,) = linhas(log)
    assert l["tipo"] == "KeyError" and l["rc"] == 1 and l["ec"] == "EC-009"


def test_wrapper_excecao_com_kf_debug_repropaga(log, monkeypatch):
    monkeypatch.setenv("KF_DEBUG", "1")

    def main():
        raise KeyError("k")

    with pytest.raises(KeyError):
        kf_errlog.executar("s", main, argv=[])
    (l,) = linhas(log)
    assert l["ec"] == "EC-009"


def test_wrapper_excecao_com_flag_debug_repropaga(log, monkeypatch):
    monkeypatch.delenv("KF_DEBUG", raising=False)
    with pytest.raises(ValueError):
        kf_errlog.executar("s", lambda: (_ for _ in ()).throw(ValueError("v")), argv=["--debug"])


def test_wrapper_excecao_com_log_inacessivel_diz_que_nao_gravou(tmp_path, monkeypatch, capsys):
    monkeypatch.delenv("KF_DEBUG", raising=False)
    ficheiro = tmp_path / "f"
    ficheiro.write_text("x")
    monkeypatch.setenv("KF_ERRLOG", str(ficheiro / "e.jsonl"))
    with pytest.raises(SystemExit):
        kf_errlog.executar("s", lambda: 1 / 0, argv=[])
    assert "log de erros não gravado" in capsys.readouterr().err


def test_registar_grava_ec_dado_ou_tirado_da_mensagem(log):
    kf_errlog.registar("s", "x", ec="EC-016")
    kf_errlog.registar("s", "EC-029 O quê: SP em curso")
    kf_errlog.registar("s", "sem código")
    a, b, c = linhas(log)
    assert a["ec"] == "EC-016" and b["ec"] == "EC-029" and "ec" not in c


def test_wrapper_systemexit_com_mensagem_ec_grava_ec(log):
    with pytest.raises(SystemExit):
        kf_errlog.executar("s", lambda: sys.exit("EC-041 O quê: ramo errado"), argv=[])
    (l,) = linhas(log)
    assert l["ec"] == "EC-041"


def test_wrapper_systemexit_texto_e_codigo(log):
    with pytest.raises(SystemExit) as e:
        kf_errlog.executar("s", lambda: sys.exit("SP não encontrado"), argv=[])
    assert e.value.code == "SP não encontrado"
    with pytest.raises(SystemExit) as e2:
        kf_errlog.executar("s", lambda: sys.exit(0), argv=[])
    assert e2.value.code == 0
    (l,) = linhas(log)
    assert l["mensagem"] == "SP não encontrado"


def test_wrapper_repoe_stderr(log):
    antes = sys.stderr
    kf_errlog.executar("s", lambda: 0, argv=[])
    assert sys.stderr is antes


def test_wrapper_com_log_inacessivel_nao_muda_rc(tmp_path, monkeypatch):
    ficheiro = tmp_path / "f"
    ficheiro.write_text("x")
    monkeypatch.setenv("KF_ERRLOG", str(ficheiro / "e.jsonl"))
    assert kf_errlog.executar("s", lambda: 5, argv=[]) == 5


# --- scripts ligados -----------------------------------------------------------

def _ligados():
    nomes = []
    for p in sorted(Path(__file__).parent.glob("sp-*.py")):
        try:
            if "kf_errlog.executar" in p.read_text(encoding="utf-8"):
                nomes.append(p.name)
        except OSError:
            continue
    return nomes


LIGADOS = _ligados()


def test_ha_scripts_ligados():
    assert len(LIGADOS) >= 1


@pytest.mark.parametrize("nome", LIGADOS)
def test_script_ligado_regista_erro_simulado(nome, log):
    import os
    import subprocess

    env = dict(os.environ, KF_ERRLOG=str(log))
    r = subprocess.run(
        [sys.executable, "-I", str(Path(__file__).with_name(nome)), "--opcao-que-nao-existe-xyz", "--outra-xyz"],
        capture_output=True, text=True, env=env, timeout=60,
    )
    assert r.returncode != 0
    (l,) = linhas(log)
    assert l["script"] == nome[:-3] and l["rc"] == r.returncode
    assert l["args"] == ["--opcao-que-nao-existe-xyz", "--outra-xyz"]
    assert l["mensagem"]


def test_redige_valores_por_nome_de_credencial():
    texto = kf_errlog._limpar_texto("my_api_key=abc other=ok AUTH_TOKEN=zzz plain=1", 500)
    assert "abc" not in texto and "zzz" not in texto
    assert "other=ok" in texto and "plain=1" in texto


def test_limpar_texto_linear_em_palavra_longa():
    import time

    inicio = time.perf_counter()
    kf_errlog._limpar_texto("a" * 200000 + " token", 10**7)
    assert time.perf_counter() - inicio < 2
