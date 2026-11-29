"""Testes da ponte `pr_fechar_ponte` (CLI de `gates` e `bloquear` para o `kf pr-fechar`)."""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kaizen_config  # noqa: E402
import pr_fechar  # noqa: E402
import pr_fechar_ponte  # noqa: E402


def test_gates_sem_perfil_imprime_vazio(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(kaizen_config, "qualidade", lambda repo: None)
    assert pr_fechar_ponte.main(["gates", "/r"]) == 0
    assert capsys.readouterr().out == "\n"


def test_gates_imprime_o_primeiro_vermelho(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(kaizen_config, "qualidade", lambda repo: {"x": 1})
    monkeypatch.setattr(pr_fechar, "_gates_bloqueantes", lambda repo, perfil: "pytest -q")
    assert pr_fechar_ponte.main(["gates", "/r"]) == 0
    assert capsys.readouterr().out == "pytest -q\n"


def test_gates_verde_imprime_vazio(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(kaizen_config, "qualidade", lambda repo: {"x": 1})
    monkeypatch.setattr(pr_fechar, "_gates_bloqueantes", lambda repo, perfil: None)
    assert pr_fechar_ponte.main(["gates", "/r"]) == 0
    assert capsys.readouterr().out == "\n"


def test_bloquear_chama_pr_fechar(monkeypatch: pytest.MonkeyPatch) -> None:
    regs: list[tuple[str, str]] = []
    monkeypatch.setattr(pr_fechar, "_bloquear", lambda slug, motivo: regs.append((slug, motivo)))
    assert pr_fechar_ponte.main(["bloquear", "sp-x", "ci vermelho"]) == 0
    assert regs == [("sp-x", "ci vermelho")]


def test_uso_invalido_rc_64(capsys: pytest.CaptureFixture[str]) -> None:
    assert pr_fechar_ponte.main(["nada"]) == 64
    assert "Ponte para o `kf pr-fechar`" in capsys.readouterr().err


def test_main_sem_argv_usa_sys_argv(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(sys, "argv", ["pr_fechar_ponte.py"])
    assert pr_fechar_ponte.main() == 64
