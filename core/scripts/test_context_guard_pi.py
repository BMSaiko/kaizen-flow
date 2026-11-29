"""context-guard.py para o pi: `--tokens N` (sem transcript) e limite efetivo de `modelos.json` (`--local`)."""
import json
from pathlib import Path

import pytest

from sp_carregar import carregar

cg = carregar(Path(__file__).with_name("context-guard.py"), "context_guard_pi", fresco=True)


@pytest.fixture
def cfg(tmp_path, monkeypatch):
    p = tmp_path / "modelos.json"
    p.write_text(json.dumps({"papeis": {}, "pi": {"contexto_efetivo": 100000}}), encoding="utf-8")
    monkeypatch.setenv("KF_MODELOS_JSON", str(p))
    return p


@pytest.mark.parametrize("tokens,esperado", [(10_000, "ok"), (85_000, "aviso"), (100_000, "limite")])
def test_tokens_com_limit_explicito(capsys, tokens, esperado):
    assert cg.main(["--tokens", str(tokens), "--limit", "100000"]) == 0
    assert capsys.readouterr().out.strip() == f"{tokens} {esperado}"


def test_local_usa_contexto_efetivo_do_modelos_json(capsys, cfg, monkeypatch):
    monkeypatch.setenv("CLAUDE_CONTEXT_LIMIT", "1000000")
    assert cg.main(["--tokens", "90000", "--local"]) == 0
    assert capsys.readouterr().out.strip() == "90000 aviso"


def test_local_sem_contexto_efetivo_cai_no_limite_normal(capsys, tmp_path, monkeypatch):
    p = tmp_path / "m.json"
    p.write_text(json.dumps({"papeis": {}}), encoding="utf-8")
    monkeypatch.setenv("KF_MODELOS_JSON", str(p))
    monkeypatch.delenv("CLAUDE_CONTEXT_LIMIT", raising=False)
    assert cg.main(["--tokens", "50000", "--local"]) == 0
    assert capsys.readouterr().out.strip() == "50000 ok"


def test_local_com_contexto_efetivo_invalido_falha(capsys, tmp_path, monkeypatch):
    p = tmp_path / "m.json"
    p.write_text(json.dumps({"papeis": {}, "pi": {"contexto_efetivo": "x"}}), encoding="utf-8")
    monkeypatch.setenv("KF_MODELOS_JSON", str(p))
    assert cg.main(["--tokens", "1", "--local"]) == 2
    assert "contexto_efetivo" in capsys.readouterr().err


def test_local_corre_com_python_isolado(tmp_path):
    """`python -I` (como a extensão do pi) não tem a pasta do script no path: o import de `modelos` tem de ser explícito."""
    import os
    import subprocess
    import sys

    p = tmp_path / "m.json"
    p.write_text(json.dumps({"papeis": {}, "pi": {"contexto_efetivo": 100000}}), encoding="utf-8")
    r = subprocess.run([sys.executable, "-I", str(Path(__file__).with_name("context-guard.py")), "--tokens", "90000", "--local"],
                       capture_output=True, text=True, env={**os.environ, "KF_MODELOS_JSON": str(p)})
    assert r.returncode == 0 and r.stdout.strip() == "90000 aviso", r.stderr


@pytest.mark.parametrize("tokens,esperado", [(72_499, "ok"), (72_500, "handoff"), (95_000, "handoff")])
def test_handoff_a_72_5_por_cento(tokens, esperado, capsys):
    assert cg.main(["--tokens", str(tokens), "--limit", "100000", "--handoff"]) == 0
    assert capsys.readouterr().out.strip() == f"{tokens} {esperado}"
