"""kf_ponte.chamar: canário, binário ausente, rc≠0, JSON inválido, versão errada e timeout caem para None (fallback Python).

Uso: python -m pytest core/scripts/test_kf_ponte.py -q
rc: pytest
"""
import json
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kf_ponte  # noqa: E402


class R:
    def __init__(self, rc=0, out=""):
        self.returncode, self.stdout, self.stderr = rc, out, ""


@pytest.fixture
def com_bin(monkeypatch, tmp_path):
    exe = tmp_path / "kf"
    exe.write_text("", encoding="utf-8")
    monkeypatch.setenv("KF_BIN", str(exe))
    monkeypatch.setenv("KF_RS", "sp-fila")
    return exe


def test_sem_canario_nao_chama(monkeypatch, com_bin):
    monkeypatch.setenv("KF_RS", "outro,sp-validate")
    assert kf_ponte.chamar(["sp-fila", "plano"], {}, run=lambda *a, **k: pytest.fail("chamou")) is None


def test_canario_aceita_lista_com_espacos(monkeypatch, com_bin):
    monkeypatch.setenv("KF_RS", "outro, sp-fila")
    assert kf_ponte.chamar(["sp-fila", "x"], {}, run=lambda *a, **k: R(0, '{"v": 1, "ok": 1}')) == {"v": 1, "ok": 1}


def test_binario_ausente(monkeypatch, tmp_path):
    monkeypatch.setenv("KF_RS", "sp-fila")
    monkeypatch.setenv("KF_BIN", str(tmp_path / "nao-existe"))
    monkeypatch.setattr(kf_ponte, "ROOT", tmp_path)
    assert kf_ponte.chamar(["sp-fila", "x"], {}, run=lambda *a, **k: pytest.fail("chamou")) is None


def test_envia_json_com_versao(com_bin):
    vistos = {}

    def run(argv, **kw):
        vistos.update(argv=argv, input=kw["input"])
        return R(0, '{"v": 1}')
    assert kf_ponte.chamar(["sp-fila", "plano"], {"a": "ç"}, run=run) == {"v": 1}
    assert vistos["argv"][1:] == ["sp-fila", "plano"]
    assert json.loads(vistos["input"]) == {"v": 1, "a": "ç"}


@pytest.mark.parametrize("resp", [R(2, ""), R(0, "não é json"), R(0, '{"v": 2}'), R(0, "[1]"), R(0, '{"x": 1}')])
def test_falhas_voltam_a_none(com_bin, resp):
    assert kf_ponte.chamar(["sp-fila", "x"], {}, run=lambda *a, **k: resp) is None


@pytest.mark.parametrize("exc", [OSError("x"), subprocess.TimeoutExpired("kf", 1)])
def test_excecoes_voltam_a_none(com_bin, exc):
    def run(*a, **k):
        raise exc
    assert kf_ponte.chamar(["sp-fila", "x"], {}, run=run) is None
