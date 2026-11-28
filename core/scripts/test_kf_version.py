import re
import subprocess
import sys
from pathlib import Path

import kf_version

ROOT = Path(__file__).resolve().parents[2]


def test_imprime_json_da_versao_do_pacote():
    r = subprocess.run([sys.executable, str(Path(kf_version.__file__))], capture_output=True, text=True)
    assert r.returncode == 0
    assert r.stdout == '{"version": "%s"}\n' % kf_version.read_version(ROOT)


def test_cargo_e_package_json_com_a_mesma_versao():
    cargo = (ROOT / "rust" / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'^version = "([^"]+)"', cargo, re.M)
    assert m and m.group(1) == kf_version.read_version(ROOT)
