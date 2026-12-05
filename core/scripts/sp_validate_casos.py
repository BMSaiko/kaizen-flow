"""Casos de contrato de `sp-validate` e `sp-validate-hook` (fixtures partilhadas .py / kf).

Cada caso em `fixtures/parity-sp-validate/*.json` leva argv, ficheiros, stdin e o `expect` (rc, stdout, stderr)
gravado a partir do .py; o hook corre-o contra o .py (shim) e o binário `kf`; o CLI `validate` corre em Rust (`kf-sp/tests/sp_validate_casos.rs`).

Uso: módulo importado pelos testes (`casos(kind)`, `executar(caso, impl)`, `kf_bin()`)
rc: n/a
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

import parity

HERE = Path(__import__("os").path.abspath(__file__)).parent
ROOT = HERE.parents[1]
CASOS = HERE / "fixtures" / "parity-sp-validate"
SCRIPTS = {"hook": "sp-validate-hook.py"}
KF_CMD = {"validate": "sp-validate", "hook": "sp-validate-hook"}
IMPLS = ("py", "kf")


def casos(kind: str) -> list[dict[str, Any]]:
    """Casos do tipo `validate` (CLI sobre ficheiros) ou `hook` (stdin JSON), por ordem de nome."""
    return [c for c in parity.load_cases([CASOS]) if c.get("kind", "validate") == kind]


def kf_bin() -> str | None:
    exe = "kf.exe" if os.name == "nt" else "kf"
    cands = [os.environ.get("KF_BIN", ""), *(str(ROOT / "rust" / "target" / t / exe) for t in ("release", "debug"))]
    return next((c for c in cands if c and Path(c).is_file()), None)


def comando(kind: str, impl: str) -> list[str] | None:
    """Argv base da implementação, ou None se o binário `kf` não existe."""
    if impl == "py":
        return [sys.executable, "-X", "utf8", "-I", str(HERE / SCRIPTS[kind])]
    kf = kf_bin()
    return [kf, KF_CMD[kind]] if kf else None


def executar(caso: dict[str, Any], cmd: list[str]) -> tuple[int, str, str]:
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
        r = subprocess.run([*cmd, *caso.get("args", [])], cwd=root, input=caso.get("stdin", ""), capture_output=True, text=True,
                           encoding="utf-8", env=env)
    err = r.stderr
    if os.name == "nt":  # o .py imprime o caminho com `\` ao falhar a leitura; o contrato usa `/`
        err = "".join(ln.replace("\\", "/") if "erro de leitura" in ln else ln for ln in err.splitlines(keepends=True))
    return r.returncode, r.stdout, err
