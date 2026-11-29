"""Paridade `ds-validate|lint|export|init.py` vs `kf ds-*`: rc, stdout e CONTEÚDO dos ficheiros (o `parity.py` só compara nomes)."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

import parity
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures"
SCRIPTS = ["validate", "lint", "export", "init"]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def _correr(cmd, case):
    with tempfile.TemporaryDirectory(prefix="kf-ds-") as tmp:
        raiz = Path(tmp)
        for rel, texto in case.get("files", {}).items():
            f = raiz / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(texto.encode("utf-8"))
        env = {**os.environ, **case.get("env", {})}
        r = subprocess.run([*cmd, *case["args"]], cwd=raiz, capture_output=True, env=env)
        ficheiros = {p.relative_to(raiz).as_posix(): p.read_bytes() for p in sorted(raiz.rglob("*")) if p.is_file()}
        norm = lambda b: b.decode("utf-8", "replace").replace(str(raiz), "<raiz>")  # noqa: E731
        return r.returncode, norm(r.stdout), ficheiros


@pytest.mark.parametrize("script", SCRIPTS)
def test_casos_suficientes(script):
    assert len(parity.load_cases([FIX / f"parity-ds-{script}"])) >= 15


@pytest.mark.parametrize("script", SCRIPTS)
def test_py_vs_kf_real(script):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for c in parity.load_cases([FIX / f"parity-ds-{script}"]):
        py = _correr([sys.executable, "-I", str(HERE / f"ds-{script}.py")], c)
        rs = _correr([kf, f"ds-{script}"], c)
        assert py == rs, c["name"]
