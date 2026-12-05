#!/usr/bin/env python3
"""Benchmark de latência de comandos: p50/p95 (ms) de N execuções com o mesmo stdin.

Serve para comparar o `.py` com o `kf` (direto e via dispatcher) antes de ligar um hook por `KF_RS`.
Uso: python -I core/scripts/kf-bench.py [-n 50] [--warmup 3] [--stdin FICHEIRO] [--cwd DIR] [--json] "py=python -I x.py a" "kf=kf da-stop a"
rc: 0 medido, 2 comando inválido ou que falhou a arrancar
"""
import argparse
import json
import math
import shlex
import statistics
import os as _os  # noqa: E402
import sys as _sys  # noqa: E402
_sys.path.insert(0, _os.path.dirname(_os.path.abspath(__file__)))
from painel_backend import run_hidden  # noqa: E402
import sys
import time
from collections.abc import Sequence
from pathlib import Path


def percentil(valores: Sequence[float], p: float) -> float:
    """Percentil `p` (0-100) por rank mais próximo; lista vazia = erro."""
    if not valores:
        raise ValueError("sem valores")
    ordenados = sorted(valores)
    return ordenados[max(0, math.ceil(p / 100 * len(ordenados)) - 1)]


def medir(cmd: Sequence[str], n: int, stdin: str = "", warmup: int = 3, cwd: str | None = None) -> list[float]:
    """Tempos de parede (ms) de `n` execuções depois de `warmup` descartadas; o rc não conta, só o arranque."""
    tempos: list[float] = []
    for i in range(warmup + n):
        t0 = time.perf_counter()
        run_hidden(cmd, input=stdin, capture_output=True, text=True, cwd=cwd)
        dt = (time.perf_counter() - t0) * 1000
        if i >= warmup:
            tempos.append(dt)
    return tempos


def resumo(tempos: Sequence[float]) -> dict[str, float]:
    return {"n": len(tempos), "p50": round(statistics.median(tempos), 2), "p95": round(percentil(tempos, 95), 2), "min": round(min(tempos), 2)}


def main(argv: Sequence[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("cmds", nargs="+", help='"rótulo=comando args"')
    ap.add_argument("-n", type=int, default=50)
    ap.add_argument("--warmup", type=int, default=3)
    ap.add_argument("--stdin", help="ficheiro enviado no stdin de cada execução")
    ap.add_argument("--cwd")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args(argv)
    stdin = Path(a.stdin).read_text(encoding="utf-8") if a.stdin else ""
    out: dict[str, dict[str, float]] = {}
    for item in a.cmds:
        rotulo, sep, cmd = item.partition("=")
        if not sep or not cmd.strip():
            print(f"comando inválido (rótulo=comando): {item}", file=sys.stderr)
            return 2
        try:
            out[rotulo] = resumo(medir(shlex.split(cmd), a.n, stdin, a.warmup, a.cwd))
        except OSError as e:
            print(f"{rotulo}: não arrancou: {e}", file=sys.stderr)
            return 2
    if a.json:
        print(json.dumps(out, indent=1))
    else:
        print(f"{'comando':<14}{'n':>5}{'p50 ms':>10}{'p95 ms':>10}{'min ms':>10}")
        for k, v in out.items():
            print(f"{k:<14}{v['n']:>5}{v['p50']:>10}{v['p95']:>10}{v['min']:>10}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
