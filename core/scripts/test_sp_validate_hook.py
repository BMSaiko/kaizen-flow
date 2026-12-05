"""Testes de `kf sp-validate-hook` (hook PostToolUse): corre o binário como o harness, com JSON no stdin."""
import json
import subprocess
from pathlib import Path

import pytest
import sp_validate_casos as casos_sp

KF = casos_sp.kf_bin()
pytestmark = pytest.mark.skipif(KF is None, reason="binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")


def _run(payload):
    return subprocess.run([KF, "sp-validate-hook"], input=payload, capture_output=True, text=True, encoding="utf-8", errors="replace")


def _ev(path):
    return json.dumps({"tool_input": {"file_path": str(path)}})


def test_json_invalido_sai_com_zero():
    assert _run("não é json").returncode == 0


def test_ficheiro_fora_de_sp_e_ignorado(tmp_path):
    f = tmp_path / "notas.md"
    f.write_text("qualquer", encoding="utf-8")
    assert _run(_ev(f)).returncode == 0


def test_sp_inexistente_e_ignorado(tmp_path):
    assert _run(_ev(tmp_path / "sp" / "TODO" / "x.md")).returncode == 0


def test_ficheiro_com_prefixo_underscore_e_ignorado(tmp_path):
    f = tmp_path / "sp" / "TODO" / "_modelo.md"
    f.parent.mkdir(parents=True)
    f.write_text("vazio", encoding="utf-8")
    assert _run(_ev(f)).returncode == 0


def test_sp_invalido_devolve_2_com_problemas_no_stderr(tmp_path):
    f = tmp_path / "sp" / "TODO" / "x.md"
    f.parent.mkdir(parents=True)
    f.write_text("sem frontmatter", encoding="utf-8")
    r = _run(_ev(f))
    assert r.returncode == 2
    assert r.stderr.startswith("x.md: ")


@pytest.mark.parametrize("caso", casos_sp.casos("hook"), ids=lambda c: c["name"])
def test_contrato_hook(caso):
    rc, out, err = casos_sp.executar(caso, [KF, "sp-validate-hook"])
    esperado = caso["expect"]
    assert (rc, out, err) == (esperado["rc"], esperado["stdout"], esperado["stderr"])


def test_sem_binario_kf_falha_com_erro_explicito(tmp_path):
    import os
    env = {**os.environ, "KF_BIN": str(tmp_path / "nao-existe")}
    r = subprocess.run(["sh", "-c", '"${KF_BIN:-kf}" sp-validate-hook'], input="{}", capture_output=True, text=True, env=env)
    assert r.returncode != 0 and r.stderr.strip()
