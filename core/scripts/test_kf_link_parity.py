"""Paridade `kf_link.py` vs `kf link`: `--check` e `--apply` sobre o mesmo cenário (rc, stdout, estado em disco)."""
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin
_U = "{{" + "userName}}"  # sem literal: o vault renderizaria este ficheiro
_S = "{{" + "agentSlug}}"

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "kf_link.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def cenario(base: Path) -> tuple[Path, Path]:
    core, vault = base / "core", base / "vault"
    for rel, t in {
        "scripts/a.py": "a", "scripts/b.py": "b", "scripts/c.py": "c",
        "commands/c.md": "olá " + _U + " (" + _S + ")", "skills/s/SKILL.md": "x",
        "scripts/__pycache__/x.pyc": "x",
    }.items():
        (core / rel).parent.mkdir(parents=True, exist_ok=True)
        (core / rel).write_text(t, encoding="utf-8")
    (vault / "scripts").mkdir(parents=True)
    (vault / "kaizen.config.json").write_text(json.dumps({"userName": "Ana"}), encoding="utf-8")
    (vault / "scripts/a.py").write_text("a", encoding="utf-8")  # desatualizado
    (vault / "scripts/b.py").write_text("editado", encoding="utf-8")  # divergente
    return core, vault


def correr(cmd, core, vault, modo):
    env = {**os.environ, "KF_RS": "0"}
    p = subprocess.run([*cmd, modo, "--core", str(core), "--vault", str(vault)], capture_output=True, text=True, env=env)
    return p.returncode, p.stdout


def arvore(vault: Path):
    return sorted((str(p.relative_to(vault)), p.is_symlink(), None if p.is_dir() else p.read_text(encoding="utf-8"))
                  for p in vault.rglob("*"))


@pytest.mark.parametrize("modo", ["--check", "--apply"])
def test_paridade(tmp_path, modo):
    kf = _kf_bin()
    if kf is None:
        pytest.skip("binário kf ausente")
    res = []
    for nome, cmd in (("py", PY), ("rs", [kf, "link"])):
        core, vault = cenario(tmp_path / nome)
        rc, out = correr(cmd, core, vault, modo)
        res.append((rc, out.replace(str(tmp_path / nome), "<T>"), [(r, l, None if l else c) for r, l, c in arvore(vault)]))
    assert res[0] == res[1]
