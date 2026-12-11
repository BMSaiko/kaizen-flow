"""Testes de `kf sp-validate-hook` (hook PostToolUse): corre o binário como o harness, com JSON no stdin."""
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

import pytest
from painel_backend import run_hidden
import parity

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
CASOS = HERE / "fixtures" / "parity-sp-validate"


def kf_bin() -> str | None:
    exe = "kf.exe" if os.name == "nt" else "kf"
    cands = [os.environ.get("KF_BIN", ""), *(str(ROOT / "rust" / "target" / t / exe) for t in ("release", "debug"))]
    return next((c for c in cands if c and Path(c).is_file()), None) or shutil.which(exe)


def casos(kind: str) -> list[dict]:
    """Casos do tipo `validate` (CLI sobre ficheiros) ou `hook` (stdin JSON), por ordem de nome."""
    return [c for c in parity.load_cases([CASOS]) if c.get("kind", "validate") == kind]


def executar(caso: dict, cmd: list[str]) -> tuple[int, str, str]:
    """(rc, stdout, stderr) do caso numa pasta temporária."""
    with tempfile.TemporaryDirectory(prefix="kf-spv-") as tmp:
        root = Path(tmp)
        for rel, texto in caso.get("files", {}).items():
            f = root / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text(texto, encoding="utf-8", newline="")
        for rel, hexa in caso.get("files_bytes", {}).items():
            (root / rel).write_bytes(bytes.fromhex(hexa.replace(" ", "")))
        env = {**os.environ, **{k: v.replace("{root}", str(root)) for k, v in caso.get("env", {}).items()}}
        r = run_hidden([*cmd, *caso.get("args", [])], cwd=root, input=caso.get("stdin", ""), capture_output=True, text=True,
                       encoding="utf-8", env=env)
    err = r.stderr
    if os.name == "nt":  # o .py imprime o caminho com `\` ao falhar a leitura; o contrato usa `/`
        err = "".join(ln.replace("\\", "/") if "erro de leitura" in ln else ln for ln in err.splitlines(keepends=True))
    return r.returncode, r.stdout, err


KF = kf_bin()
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


@pytest.mark.parametrize("caso", casos("hook"), ids=lambda c: c["name"])
def test_contrato_hook(caso):
    rc, out, err = executar(caso, [KF, "sp-validate-hook"])
    esperado = caso["expect"]
    assert (rc, out, err) == (esperado["rc"], esperado["stdout"], esperado["stderr"])


def test_sem_binario_kf_falha_com_erro_explicito(tmp_path):
    env = {**os.environ, "KF_BIN": str(tmp_path / "nao-existe")}
    r = subprocess.run(["sh", "-c", '"${KF_BIN:-kf}" sp-validate-hook'], input="{}", capture_output=True, text=True, env=env)
    assert r.returncode != 0 and r.stderr.strip()
