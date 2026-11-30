"""kf_shim.delegar: rc do kf; None sem binário, com KF_RS=0, fora do `so_se` ou em OSError.

Uso: python -m pytest core/scripts/test_kf_shim.py -q
rc: pytest
"""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kf_shim  # noqa: E402


class R:
    def __init__(self, rc):
        self.returncode = rc


@pytest.fixture
def com_bin(monkeypatch, tmp_path):
    exe = tmp_path / "kf"
    exe.write_text("", encoding="utf-8")
    monkeypatch.setenv("KF_BIN", str(exe))
    monkeypatch.delenv("KF_RS", raising=False)
    return exe


def test_delega_e_devolve_rc(com_bin):
    visto = []
    rc = kf_shim.delegar("da-stop", ["a"], run=lambda cmd: visto.append(cmd) or R(3))
    assert rc == 3 and visto == [[str(com_bin), "da-stop", "a"]]


def test_sem_binario_devolve_none(monkeypatch, tmp_path):
    monkeypatch.setenv("KF_BIN", str(tmp_path / "nao-existe"))
    monkeypatch.setattr(kf_shim, "ROOT", tmp_path)
    assert kf_shim.delegar("da-stop", [], run=lambda cmd: R(0)) is None


@pytest.mark.parametrize("valor", ["0", "off", " OFF "])
def test_kf_rs_desligado(com_bin, monkeypatch, valor):
    monkeypatch.setenv("KF_RS", valor)
    assert kf_shim.delegar("da-stop", [], run=lambda cmd: R(0)) is None


def test_so_se_recusa(com_bin):
    assert kf_shim.delegar("sp-list", ["--tipo", "dr"], so_se=lambda a: "--root" in a, run=lambda cmd: R(0)) is None


def test_oserror_devolve_none(com_bin):
    def falha(cmd):
        raise OSError("sem exec")
    assert kf_shim.delegar("da-stop", [], run=falha) is None


@pytest.mark.parametrize("args,esperado", [
    (["--root", "x"], True),
    ([], False),
    (["--root", "x", "--tipo", "dr"], False),
    (["--root", "x", "--tipo=sp"], True),
    (["--root", "x", "--tree-closed"], False),
    (["--root", "x", "--tree-closed", "--repo", "r"], True),
])
def test_sp_list_cobre(args, esperado):
    assert kf_shim.sp_list_cobre(args) is esperado


def test_sem_args():
    assert kf_shim.sem_args([]) is True
    assert kf_shim.sem_args(["--local"]) is False


class RC:
    def __init__(self, rc, out=b"", err=b""):
        self.returncode, self.stdout, self.stderr = rc, out, err


def test_recuar_se_erro_rc_zero_emite_saida(com_bin, capfdbinary):
    assert kf_shim.delegar("sp-validate", [], run=lambda cmd, **kw: RC(0, b"ok\n", b"w\n"), recuar_se_erro=True) == 0
    out, err = capfdbinary.readouterr()
    assert out == b"ok\n" and err == b"w\n"


def test_recuar_se_erro_rc_nao_zero_devolve_none(com_bin, capfdbinary):
    assert kf_shim.delegar("sp-validate", [], run=lambda cmd, **kw: RC(2, b"x", b"y"), recuar_se_erro=True) is None
    assert capfdbinary.readouterr() == (b"", b"")


SHIMS = ["context-budget", "context-guard", "da-stop", "doc-list", "doc-move", "dr-check", "kaizen_hooks",
         "kf_guard", "kf_release", "michi-checkpoint", "plan-validate", "pr_corpo", "pr_fechar", "pr_watch",
         "sp-escalao", "sp-list", "sp-prova", "sp-resumo", "sp-validate-hook", "sp-validate", "sp-visao"]


@pytest.mark.parametrize("nome", SHIMS)
def test_main_do_script_sai_com_o_rc_do_kf(nome, monkeypatch):
    import runpy
    monkeypatch.setattr(kf_shim, "delegar", lambda *a, **k: 7)
    monkeypatch.setattr(sys, "argv", [nome])
    with pytest.raises(SystemExit) as e:
        runpy.run_path(str(Path(__file__).resolve().parent / f"{nome}.py"), run_name="__main__")
    assert e.value.code == 7


def test_main_do_kf_shim_nao_executa(capsys):
    import runpy
    with pytest.raises(SystemExit) as e:
        runpy.run_path(str(Path(__file__).resolve().parent / "kf_shim.py"), run_name="__main__")
    assert e.value.code == 2
    assert "sem execução direta" in capsys.readouterr().err
