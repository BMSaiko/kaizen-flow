"""Paridade `herdr-spike-agent.py` vs `kf herdr-spike-agent`: dry-run idêntico (mesmo stdout, rc 0)."""

import subprocess
import sys
from pathlib import Path

import pytest

from test_parity import _kf_bin

AQUI = Path(__file__).resolve().parent


def test_dry_run_igual_com_model():
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    args = ["--dry-run", "--session", "x", "--model", "haiku"]
    py = subprocess.run([sys.executable, "-I", str(AQUI / "herdr-spike-agent.py"), *args],
                        capture_output=True, text=True)
    rs = subprocess.run([kf, "herdr-spike-agent", *args], capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (0, 0)
    assert py.stdout == rs.stdout
    assert py.stdout.count("herdr --session x") == 8
    assert "-- --model haiku" in py.stdout


def test_dry_run_igual_com_defeitos():
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    args = ["--dry-run", "--session", "y"]
    py = subprocess.run([sys.executable, "-I", str(AQUI / "herdr-spike-agent.py"), *args],
                        capture_output=True, text=True)
    rs = subprocess.run([kf, "herdr-spike-agent", *args], capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (0, 0)
    assert py.stdout == rs.stdout
    assert "Responde apenas: OK" in py.stdout
    assert "--model" not in py.stdout


def test_arg_desconhecido_rc_2():
    kf = _kf_bin()
    if kf is None:
        pytest.skip("sem binário kf")
    py = subprocess.run([sys.executable, "-I", str(AQUI / "herdr-spike-agent.py"), "--bogus"],
                        capture_output=True, text=True)
    rs = subprocess.run([kf, "herdr-spike-agent", "--bogus"], capture_output=True, text=True)
    assert (py.returncode, rs.returncode) == (2, 2)
