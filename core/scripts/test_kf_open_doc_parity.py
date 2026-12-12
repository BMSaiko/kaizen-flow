"""Paridade `open-doc.py` vs `kf open-doc`: mesma árvore, mesmo stdout (rótulo<TAB>caminho)."""

import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

from test_parity import _kf_bin

AQUI = Path(__file__).resolve().parent


def _arvore(tmp_path):
    (tmp_path / "scripts").mkdir()
    shutil.copy(AQUI / "open-doc.py", tmp_path / "scripts" / "open-doc.py")
    for rel in ("p/sp/Doing/d.md", "p/sp/TODO/t.md", "p/sp/Done/feito.md", "novo.md", "velho.md", "node_modules/x.md"):
        p = tmp_path / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text("x", encoding="utf-8")
    (tmp_path / "nota.txt").write_text("x", encoding="utf-8")
    for rel, mt in (("p/sp/Doing/d.md", 100), ("p/sp/TODO/t.md", 300), ("p/sp/Done/feito.md", 50), ("novo.md", 200), ("velho.md", 10)):
        os.utime(tmp_path / rel, (mt, mt))


def test_mesma_arvore_mesma_saida(tmp_path):
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    _arvore(tmp_path)
    py = subprocess.run(
        [sys.executable, "-I", str(tmp_path / "scripts" / "open-doc.py")],
        capture_output=True, text=True, cwd=tmp_path,
    )
    rs = subprocess.run([kf, "open-doc", "--root", str(tmp_path)], capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (0, 0)
    assert py.stdout == rs.stdout
    assert py.stdout.count("\n") >= 5


def test_limit_igual(tmp_path):
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    _arvore(tmp_path)
    py = subprocess.run(
        [sys.executable, "-I", str(tmp_path / "scripts" / "open-doc.py"), "--limit", "1"],
        capture_output=True, text=True, cwd=tmp_path,
    )
    rs = subprocess.run([kf, "open-doc", "--root", str(tmp_path), "--limit", "1"], capture_output=True, text=True)
    assert py.stdout == rs.stdout
