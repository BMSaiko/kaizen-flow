"""Testes do kf-bench (percentis, medição e CLI)."""
import importlib.util
import json
import sys
from pathlib import Path
from types import ModuleType

import pytest

def _carregar() -> ModuleType:
    spec = importlib.util.spec_from_file_location("kf_bench", Path(__file__).with_name("kf-bench.py"))
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


kb = _carregar()


def test_percentil_por_rank() -> None:
    v = list(range(1, 101))
    assert kb.percentil(v, 50) == 50 and kb.percentil(v, 95) == 95 and kb.percentil([7], 95) == 7
    with pytest.raises(ValueError):
        kb.percentil([], 50)


def test_medir_descarta_warmup_e_devolve_n() -> None:
    t = kb.medir([sys.executable, "-c", "pass"], n=3, warmup=1)
    assert len(t) == 3 and all(x > 0 for x in t)


def test_medir_envia_stdin() -> None:
    t = kb.medir([sys.executable, "-c", "import sys; sys.exit(0 if sys.stdin.read()=='x' else 1)"], n=1, stdin="x", warmup=0)
    assert len(t) == 1


def test_main_json_e_erros(capsys: pytest.CaptureFixture[str]) -> None:
    cmd = f"py={Path(sys.executable).as_posix()} -c pass"
    assert kb.main(["-n", "2", "--warmup", "0", "--json", cmd]) == 0
    r = json.loads(capsys.readouterr().out)
    assert r["py"]["n"] == 2 and r["py"]["p95"] >= r["py"]["p50"] > 0
    assert kb.main(["-n", "1", "--warmup", "0", cmd]) == 0 and "p50 ms" in capsys.readouterr().out
    assert kb.main(["semrotulo"]) == 2
    assert kb.main(["x=/nao/existe/mesmo"]) == 2
