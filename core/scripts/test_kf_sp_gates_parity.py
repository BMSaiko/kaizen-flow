"""Paridade `sp-gates.py` vs `kf sp-gates`: rc, stdout, stderr e ficheiros tocados sobre SPs e repos em tmp."""
import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "sp-gates.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

SECS = re.compile(r"\(\d+\.\d s\)")
STAMP = re.compile(r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}")


def sp(gates, extra="", body="body\n", crlf=False):
    fm = ["---", "status: Doing", "slug: x", *extra.splitlines(), "gates:"]
    for g in gates:
        fm.append(f"  - cmd: {g[0]}")
        fm += [f"    {k}: {v}" for k, v in g[1].items()]
    text = "\n".join(fm) + "\n---\n" + body
    return text.replace("\n", "\r\n") if crlf else text


def cfg(test_cmd=None, quality=None):
    d = {}
    if test_cmd is not None:
        d["test"] = {"cmd": test_cmd}
    if quality is not None:
        d["qualidade"] = quality
    return json.dumps(d)


TENT = "\n## Testes\n- tentativa 1: `x` rc=1 VERMELHO (0.0 s) — 2026-01-01 00:00\n"

CASES = {
    "01-green": ({"sp.md": sp([("echo ok", {})])}, ["sp.md", "--full"]),
    "02-red-then-not-run": ({"sp.md": sp([("echo a", {}), ("echo b; exit 3", {}), ("echo c", {})])}, ["sp.md", "--full"]),
    "03-stderr-and-tail": ({"sp.md": sp([("echo out; echo err >&2", {})])}, ["sp.md", "--full"]),
    "04-long-tail": ({"sp.md": sp([("seq 1 30; exit 1", {})])}, ["sp.md", "--full"]),
    "05-timeout": ({"sp.md": sp([("echo start; sleep 3", {"timeout": 1})])}, ["sp.md", "--full"]),
    "06-no-gates": ({"sp.md": "---\nstatus: Doing\n---\nbody\n"}, ["sp.md", "--full"]),
    "07-forbidden": ({"sp.md": sp([("git reset --hard", {})])}, ["sp.md", "--full"]),
    "08-duplicate": ({"sp.md": sp([("echo a", {}), ("echo a", {})])}, ["sp.md", "--full"]),
    "09-empty-cmd": ({"sp.md": sp([("", {})])}, ["sp.md", "--full"]),
    "10-full-suite-warning": ({"sp.md": sp([("echo pytest scripts -q", {})])}, ["sp.md", "--full"]),
    "11-suite-with-timeout": ({"sp.md": sp([("echo pytest scripts -q", {"timeout": 9})])}, ["sp.md", "--full"]),
    "12-suite-subdir": ({"sp.md": sp([("echo pytest scripts/x -q", {})])}, ["sp.md", "--full"]),
    "13-missing-file": ({}, ["nope.md", "--full"]),
    "14-no-args": ({}, []),
    "15-bad-option": ({}, ["--zzz"]),
    "16-cwd-attribute": ({"sub/f.txt": "a", "sp.md": sp([("cat f.txt", {"cwd": "sub"})])}, ["sp.md", "--full"]),
    "17-unicode-output": ({"sp.md": sp([("echo 'ação ✓'", {})])}, ["sp.md", "--full"]),
    "18-crlf-sp": ({"sp.md": sp([("echo a", {})], crlf=True)}, ["sp.md", "--full"]),
    "19-suggest-node": ({"r/package.json": json.dumps({"scripts": {"lint": "x", "test": "y"}}), "r/tsconfig.json": "{}"}, ["--sugerir", "r"]),
    "20-suggest-unknown": ({"r/a.txt": "x"}, ["--sugerir", "r"]),
    "21-suggest-python": ({"r/pyproject.toml": "", "r/ruff.toml": "", "r/mypy.ini": ""}, ["--sugerir", "r"]),
    "22-suggest-fast": ({"r/scripts/test-fast.py": ""}, ["--sugerir", "r"]),
    "23-profile": ({"r/package.json": json.dumps({"scripts": {"build": "x"}})}, ["--perfil", "r"]),
    "24-profile-ratchet": ({"r/scripts/test-fast.py": "", "r/quality-baseline.json": "{}", "r/rust/kf-quality/x": ""}, ["--perfil", "r"]),
    "25-profile-unknown": ({"r/a": "x"}, ["--perfil", "r"]),
    "26-tests-green": ({"r/kaizen.config.json": cfg("echo t-ok"), "sp.md": sp([])}, ["--testes", "r"]),
    "27-tests-green-register": ({"r/kaizen.config.json": cfg("echo t-ok"), "sp.md": sp([], body="x\n## Testes\n- tentativa 1: `a` rc=0 verde (0.0 s) — 2026-01-01 00:00\n\n## Fim\n")}, ["--testes", "r", "--sp", "sp.md"]),
    "28-tests-red-register": ({"r/kaizen.config.json": cfg("exit 4"), "sp.md": sp([])}, ["--testes", "r", "--sp", "sp.md"]),
    "29-tests-register-crlf": ({"r/kaizen.config.json": cfg("echo t"), "sp.md": sp([], crlf=True)}, ["--testes", "r", "--sp", "sp.md"]),
    "30-tests-no-cmd": ({"r/kaizen.config.json": cfg(), "sp.md": sp([])}, ["--testes", "r", "--sp", "sp.md"]),
    "31-tests-no-cmd-no-sp": ({"r/a": "x"}, ["--testes", "r"]),
    "32-tests-forbidden": ({"r/kaizen.config.json": cfg("git push --force")}, ["--testes", "r"]),
    "33-tests-limit": ({"r/kaizen.config.json": cfg("echo t"), "sp.md": sp([], extra="max_tentativas: 1\nparar_se: [gate-falha]", body=TENT)}, ["--testes", "r", "--sp", "sp.md"]),
    "34-tests-below-limit": ({"r/kaizen.config.json": cfg("echo t"), "sp.md": sp([], extra="max_tentativas: 3", body=TENT)}, ["--testes", "r", "--sp", "sp.md"]),
    "35-tests-sp-missing": ({"r/kaizen.config.json": cfg("echo t")}, ["--testes", "r", "--sp", "nope.md"]),
    "36-tests-timeout-arg": ({"r/kaizen.config.json": cfg("sleep 3; echo late"), "sp.md": sp([])}, ["--testes", "r", "--sp", "sp.md", "--timeout", "1"]),
    "37-repo-profile": ({"r/kaizen.config.json": cfg(quality={"bloqueantes": ["echo b1"], "consultivos": ["echo c1; exit 2", "echo b1"]}), "sp.md": sp([("echo own", {})])}, ["sp.md", "--repo", "r", "--full"]),
    "38-repo-profile-only": ({"r/kaizen.config.json": cfg(quality={"bloqueantes": [], "consultivos": ["echo only"]}), "sp.md": sp([])}, ["sp.md", "--repo", "r", "--full"]),
    "39-repo-profile-dup-with-sp": ({"r/kaizen.config.json": cfg(quality={"bloqueantes": ["echo own"], "consultivos": []}), "sp.md": sp([("echo own", {})])}, ["sp.md", "--repo", "r", "--full"]),
    "40-repo-no-quality": ({"r/kaizen.config.json": cfg(), "sp.md": sp([])}, ["sp.md", "--repo", "r", "--full"]),
    "41-bad-timeout-arg": ({"sp.md": sp([])}, ["sp.md", "--timeout", "abc"]),
    "42-inputs-no-cache": ({"a.txt": "x", "sp.md": sp([("echo i", {"inputs": "*.txt"})])}, ["sp.md", "--full"]),
    "43-quoted-attrs": ({"sub/f.txt": "a", "sp.md": sp([("cat f.txt", {"cwd": "'sub'", "timeout": "30", "inputs": "'*.txt', x"})])}, ["sp.md", "--full"]),
}


def run_case(cmd, files, args):
    with tempfile.TemporaryDirectory(prefix="kf-gates-par-") as tmp:
        d = Path(tmp)
        for rel, text in files.items():
            f = d / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(text.encode("utf-8"))
        env = {**os.environ, "KF_RS": "0", "KF_ROOT": str(d)}
        r = subprocess.run([*cmd, *args], cwd=d, capture_output=True, env=env, timeout=60)

        def norm(b):
            return STAMP.sub("<stamp>", SECS.sub("(<s> s)", b.decode("utf-8", "replace").replace(str(d), "<root>")))

        after = {p.relative_to(d).as_posix(): norm(p.read_bytes()) for p in sorted(d.rglob("*")) if p.is_file()}
        return r.returncode, norm(r.stdout), norm(r.stderr), after


def test_enough_cases():
    assert len(CASES) >= 40


@pytest.mark.parametrize("name", sorted(CASES))
def test_py_vs_kf(name):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    files, args = CASES[name]
    py = run_case(PY, files, args)
    rs = run_case([kf, "sp-gates"], files, args)
    assert py == rs, name


def load_py():
    spec = importlib.util.spec_from_file_location("sp_gates_par", HERE / "sp-gates.py")
    mod = importlib.util.module_from_spec(spec)
    sys.path.insert(0, str(HERE))
    spec.loader.exec_module(mod)
    return mod


def test_cache_shared_py_then_kf(tmp_path):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado")
    (tmp_path / "a.txt").write_text("x")
    spf = tmp_path / "sp.md"
    spf.write_text(sp([("echo cached", {"inputs": "*.txt"})]))
    mod = load_py()
    gates = mod.parse_gates(spf.read_text())
    gates[0]["cwd"] = str(tmp_path)
    cache = tmp_path / ".sp-gates-cache.json"
    assert mod.run(gates, cache_path=cache)[0]["rc"] == 0
    spf.write_text(sp([("echo cached", {"inputs": "*.txt", "cwd": str(tmp_path)})]))
    r = subprocess.run([kf, "sp-gates", str(spf)], capture_output=True, text=True, cwd=tmp_path, env={**os.environ, "KF_ROOT": str(tmp_path)})
    assert "(cache)" in r.stdout and "| cache |" in r.stdout, r.stdout


def test_cache_shared_kf_then_py(tmp_path):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado")
    (tmp_path / "a.txt").write_text("x")
    spf = tmp_path / "sp.md"
    spf.write_text(sp([("echo cached", {"inputs": "*.txt", "cwd": str(tmp_path)})]))
    r = subprocess.run([kf, "sp-gates", str(spf)], capture_output=True, text=True, cwd=tmp_path, env={**os.environ, "KF_ROOT": str(tmp_path)})
    assert r.returncode == 0, r.stdout
    cache = tmp_path / ".sp-gates-cache.json"
    mod = load_py()
    gates = mod.parse_gates(spf.read_text())
    assert mod.run(gates, cache_path=cache)[0].get("cached") is True
    before = cache.read_bytes()
    mod.run(gates, cache_path=cache)
    assert cache.read_bytes() == before
