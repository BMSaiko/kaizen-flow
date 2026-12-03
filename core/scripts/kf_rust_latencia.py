#!/usr/bin/env python3
"""Latência .py vs `kf` dos comandos migrados: mediana de N corridas sobre o 1.º caso de `fixtures/parity-<cmd>`.

Cada corrida materializa o caso (ficheiros, stdin, env) numa pasta temporária, igual ao harness de paridade.
Uso: python -I core/scripts/kf_rust_latencia.py [-n 20] [--warmup 3] [--json] [cmd ...]
rc: 0 medido, 2 sem binário `kf` (cargo build --release --manifest-path rust/Cargo.toml)
"""
import argparse
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time
from collections.abc import Sequence
from pathlib import Path
from typing import Any

HERE = Path(__import__("os").path.abspath(__file__)).parent
ROOT = HERE.parent.parent
FIXTURES = HERE / "fixtures"
COMANDOS = {
    "context-budget": "context-budget.py",
    "context-guard": "context-guard.py",
    "da-stop": "da-stop.py",
    "dr-check": "dr-check.py",
    "plan-validate": "plan-validate.py",
    "sp-escalao": "sp-escalao.py",
    "sp-list": "sp-list.py",
    "sp-prova": "sp-prova.py",
    "sp-validate": "sp-validate.py",
}


def kf_bin() -> str | None:
    exe = "kf.exe" if os.name == "nt" else "kf"
    cands = [os.environ.get("KF_BIN", ""), *(str(ROOT / "rust" / "target" / t / exe) for t in ("release", "debug"))]
    return next((c for c in cands if c and Path(c).is_file()), None)


def primeiro_caso(pasta: Path) -> dict[str, Any]:
    caso: dict[str, Any] = json.loads(sorted(pasta.glob("*.json"))[0].read_text(encoding="utf-8"))
    return caso


def _corrida(cmd: Sequence[str], caso: dict[str, Any]) -> float:
    with tempfile.TemporaryDirectory(prefix="kf-lat-") as tmp:
        root = Path(tmp)
        for rel, texto in caso.get("files", {}).items():
            f = root / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text(texto, encoding="utf-8")
        for rel, hexa in caso.get("files_bytes", {}).items():
            (root / rel).write_bytes(bytes.fromhex(hexa.replace(" ", "")))
        env = {**os.environ, **{k: v.replace("{root}", str(root)) for k, v in caso.get("env", {}).items()}}
        t0 = time.perf_counter()
        subprocess.run([*cmd, *caso.get("args", [])], cwd=root, input=caso.get("stdin", ""), capture_output=True, text=True, env=env)
        return (time.perf_counter() - t0) * 1000


def _lado(cmd: Sequence[str], caso: dict[str, Any], n: int, warmup: int) -> dict[str, float]:
    tempos = [_corrida(cmd, caso) for _ in range(warmup + n)][warmup:]
    return {"n": len(tempos), "p50": round(statistics.median(tempos), 2), "min": round(min(tempos), 2)}


def medir_caso(caso: dict[str, Any], py_cmd: Sequence[str], kf_cmd: Sequence[str], n: int = 20, warmup: int = 3) -> dict[str, Any]:
    py, kf = _lado(py_cmd, caso, n, warmup), _lado(kf_cmd, caso, n, warmup)
    return {"py": py, "kf": kf, "razao": round(py["p50"] / kf["p50"], 1) if kf["p50"] else 0.0}


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("cmds", nargs="*", help="subcomandos (defeito: todos)")
    ap.add_argument("-n", type=int, default=20)
    ap.add_argument("--warmup", type=int, default=3)
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args(argv)
    kf = kf_bin()
    if not kf:
        print("binário kf em falta: cargo build --release --manifest-path rust/Cargo.toml", file=sys.stderr)
        return 2
    out = {c: medir_caso(primeiro_caso(FIXTURES / f"parity-{c}"), [sys.executable, "-I", str(HERE / COMANDOS[c])], [kf, c], a.n, a.warmup)
           for c in (a.cmds or sorted(COMANDOS))}
    if a.json:
        print(json.dumps({"n": a.n, "warmup": a.warmup, "maquina": os.uname().nodename if hasattr(os, "uname") else "?", "comandos": out}, indent=1))
    else:
        print(f"{'comando':<16}{'py p50 ms':>11}{'kf p50 ms':>11}{'razão':>8}  (n={a.n})")
        for c, r in out.items():
            print(f"{c:<16}{r['py']['p50']:>11}{r['kf']['p50']:>11}{r['razao']:>7}x")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
