import re
import subprocess
import sys
from pathlib import Path

import pytest

import kf_version

ROOT = Path(__file__).resolve().parents[2]

# só no repo kaizen-flow (package.json + rust/); no vault, sincronizado, não há este layout
pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def test_imprime_json_da_versao_do_pacote():
    r = subprocess.run([sys.executable, str(Path(kf_version.__file__))], capture_output=True, text=True)
    assert r.returncode == 0
    assert r.stdout == '{"version": "%s"}\n' % kf_version.read_version(ROOT)


def test_cargo_e_package_json_com_a_mesma_versao():
    cargo = (ROOT / "rust" / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'^version = "([^"]+)"', cargo, re.M)
    assert m and m.group(1) == kf_version.read_version(ROOT)


def test_main_in_process(capsys):
    assert kf_version.main() == 0
    assert capsys.readouterr().out == '{"version": "%s"}\n' % kf_version.read_version(ROOT)


def test_entrypoint_script(monkeypatch):
    import runpy
    monkeypatch.setattr(sys, "argv", ["kf_version.py"])
    with __import__("pytest").raises(SystemExit) as e:
        runpy.run_path(str(Path(kf_version.__file__)), run_name="__main__")
    assert e.value.code == 0
