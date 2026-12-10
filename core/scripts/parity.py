#!/usr/bin/env python3
"""Harness de paridade Python/Rust: o mesmo caso corre contra o .py e contra o `kf`.

Contrato comparado: rc, stdout e ficheiros tocados (criados/alterados/apagados) numa cópia
temporária do diretório do caso. Caso = {"name", "args", "files": {rel: texto}, "files_bytes": {rel: hex}, "stdin", "env": {VAR: valor}, "compare_stderr": bool, "cwd": rel, "isolar": bool}
(`compare_stderr: true` compara também o stderr; omitido, só rc, stdout e ficheiros)
(`cwd`: corre o comando num subdiretório do caso em vez da raiz; `isolar: true` cria a pasta temporária fora de qualquer repo git e sem marcador acima)
(`{root}` nos valores de `env` e em `args` = a pasta temporária do caso; fundido sobre o ambiente atual).
Uso:
  python -I core/scripts/parity.py --py "<cmd>" --rs "<cmd>" <caso.json|pasta>...
rc: 0 todos iguais, 1 algum diverge (com o diff)
"""
import argparse
import difflib
import hashlib
import json
import os
import shlex
import os as _os  # noqa: E402
import subprocess
import sys as _sys  # noqa: E402
_sys.path.insert(0, _os.path.dirname(_os.path.abspath(__file__)))
from painel_backend import run_hidden  # noqa: E402
import sys
import tempfile
from collections.abc import Iterable, Sequence
from pathlib import Path
from typing import Any


def _snapshot(root: Path) -> dict[str, str]:
    return {p.relative_to(root).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(root.rglob("*")) if p.is_file()}


def _base_isolada() -> str | None:
    """Base para casos `isolar`: fora de um repo git e sem marcador (AGENTS.md+.claude) acima."""
    for cand in ("/tmp", "/var/tmp", tempfile.gettempdir()):
        p = Path(cand)
        if not p.is_dir():
            continue
        r = subprocess.run(["git", "rev-parse", "--show-toplevel"], cwd=p, capture_output=True)
        if r.returncode == 0:
            continue
        if any((a / "AGENTS.md").is_file() and (a / ".claude").is_dir() for a in (p, *p.parents)):
            continue
        return str(p)
    return None


def _tmp_dir(case: dict[str, Any], prefix: str) -> tempfile.TemporaryDirectory:
    if case.get("isolar"):
        base = _base_isolada()
        if base is None:
            raise RuntimeError(
                f"caso '{case.get('name', '?')}' com isolar:true sem base isolada "
                "(candidatas /tmp, /var/tmp, gettempdir: todas em repo git ou com marcador acima)"
            )
        return tempfile.TemporaryDirectory(prefix=prefix, dir=base)
    return tempfile.TemporaryDirectory(prefix=prefix)


def _cwd_do_caso(root: Path, case: dict[str, Any]) -> Path:
    rel = case.get("cwd")
    if not rel:
        return root
    p = Path(rel)
    if p.is_absolute() or ".." in p.parts:
        raise ValueError(f"cwd inválido no caso '{case.get('name', '?')}': {rel}")
    cwd = root / rel
    cwd.mkdir(parents=True, exist_ok=True)
    return cwd


def _run(cmd: Sequence[str], case: dict[str, Any], forca_python: bool = False) -> dict[str, Any]:
    with _tmp_dir(case, "kf-parity-") as tmp:
        root = Path(tmp)
        for rel, text in case.get("files", {}).items():
            f = root / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text(text, encoding="utf-8")
        for rel, hexa in case.get("files_bytes", {}).items():
            (root / rel).write_bytes(bytes.fromhex(hexa.replace(" ", "")))
        before = _snapshot(root)
        base = {**os.environ}
        if forca_python:
            base["KF_RS"] = "0"
        env = {**base, **{k: v.replace("{root}", str(root)) for k, v in case.get("env", {}).items()}}
        args = [a.replace("{root}", str(root)) for a in case.get("args", [])]
        r = run_hidden([*cmd, *args], cwd=_cwd_do_caso(root, case), input=case.get("stdin", ""), capture_output=True, text=True, encoding="utf-8", env=env)
        after = _snapshot(root)
    touched = sorted(k for k in {*before, *after} if before.get(k) != after.get(k))
    res = {"rc": r.returncode, "stdout": r.stdout.replace(str(root), "<root>"), "touched": touched}
    if case.get("compare_stderr"):
        res["stderr"] = r.stderr.replace(str(root), "<root>")
    return res


def _lines(res: dict[str, Any]) -> list[str]:
    return [f"rc: {res['rc']}", "touched: " + ", ".join(res["touched"]), "stdout:", *res["stdout"].splitlines(),
            *(["stderr:", *res["stderr"].splitlines()] if "stderr" in res else [])]


def run_parity(case: dict[str, Any], py_cmd: Sequence[str], rs_cmd: Sequence[str]) -> str:
    """'' se o .py e o kf têm o mesmo contrato; senão um diff unificado legível."""
    py, rs = _run(py_cmd, case, forca_python=True), _run(rs_cmd, case)
    if py == rs:
        return ""
    diff = "\n".join(difflib.unified_diff(_lines(py), _lines(rs), f"py ({case.get('name', '?')})", f"rs ({case.get('name', '?')})", lineterm=""))
    if diff:
        return diff
    return (f"py != rs mas _lines coincide (splitlines apaga o newline final?): "
            f"py={py['stdout']!r} rs={rs['stdout']!r}")


def run_golden(case: dict[str, Any], rs_cmd: Sequence[str]) -> str:
    """'' se o `kf` reproduz o resultado congelado em `case["golden"]`; senão um diff.

    Dois formatos de golden: `{rc, stdout, ficheiros}` (conteúdo em hex, o do `--golden`) compara
    conteúdo; `{rc, stdout, touched}` (nomes dos ficheiros tocados) compara rc/stdout/nomes.
    """
    if "ficheiros" in case.get("golden", {}):
        return run_golden_conteudo(case, rs_cmd)
    rs, exp = _run(rs_cmd, case), case["golden"]
    exp = {k: exp[k] for k in rs}
    if rs == exp:
        return ""
    return "\n".join(difflib.unified_diff(_lines(exp), _lines(rs), f"golden ({case.get('name', '?')})", f"rs ({case.get('name', '?')})", lineterm=""))


def conteudo_golden(cmd: Sequence[str], case: dict[str, Any]) -> dict[str, Any]:
    """Resultado de `correr_conteudo` em forma serializável (ficheiros em hex): o formato de `case["golden"]`."""
    rc, out, ficheiros = correr_conteudo(cmd, case)
    return {"rc": rc, "stdout": out, "ficheiros": {k: v.hex() for k, v in ficheiros.items()}}


def run_golden_conteudo(case: dict[str, Any], rs_cmd: Sequence[str]) -> str:
    """'' se o `kf` reproduz `case["golden"]` ao nível do conteúdo dos ficheiros; senão o nome do caso."""
    return "" if conteudo_golden(rs_cmd, case) == case["golden"] else f"diverge do golden: {case.get('name', '?')}"


def _split(cmd: str) -> list[str]:
    return [t.strip('"') for t in shlex.split(cmd, posix=False)] if os.name == "nt" else shlex.split(cmd)


def load_cases(paths: Iterable[str | Path]) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for p in map(Path, paths):
        out += [json.loads(f.read_text(encoding="utf-8")) for f in (sorted(p.glob("*.json")) if p.is_dir() else [p])]
    return out


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--py", help="comando Python (uma string)")
    ap.add_argument("--rs", required=True, help="comando Rust (uma string)")
    ap.add_argument("--golden", action="store_true", help="compara com o golden congelado em cada caso (sem Python)")
    ap.add_argument("cases", nargs="+", help="ficheiros .json ou pastas de casos")
    a = ap.parse_args(argv)
    if a.golden:
        bad = 0
        for case in load_cases(a.cases):
            d = run_golden_conteudo(case, _split(a.rs))
            print(f"{'OK  ' if not d else 'DIFF'} {case.get('name', '?')}")
            if d:
                bad += 1
                print(d)
        return 1 if bad else 0
    if not a.py:
        ap.error("--py é obrigatório sem --golden")
    bad = 0
    for case in load_cases(a.cases):
        d = run_parity(case, _split(a.py), _split(a.rs))
        print(f"{'OK  ' if not d else 'DIFF'} {case.get('name', '?')}")
        if d:
            bad += 1
            print(d)
    return 1 if bad else 0


def correr_conteudo(cmd: Sequence[str], case: dict[str, Any]) -> tuple[int, str, dict[str, bytes]]:
    """Corre `cmd` no caso e devolve (rc, stdout normalizado, {ficheiro: bytes}): compara conteúdo, não só nomes."""
    with _tmp_dir(case, "kf-par-") as tmp:
        raiz = Path(tmp)
        for rel, texto in case.get("files", {}).items():
            f = raiz / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(texto.encode("utf-8"))
        env = {**os.environ, **{k: v.replace("{root}", str(raiz)) for k, v in case.get("env", {}).items()}}
        args = [a.replace("{root}", str(raiz)) for a in case["args"]]
        stdin = case.get("stdin")
        r = run_hidden([*cmd, *args], cwd=_cwd_do_caso(raiz, case), capture_output=True, env=env,
                           input=stdin.encode("utf-8") if stdin is not None else None)
        ficheiros = {p.relative_to(raiz).as_posix(): p.read_bytes() for p in sorted(raiz.rglob("*")) if p.is_file()}
        saida = r.stdout.decode("utf-8", "replace").replace(str(raiz), "<raiz>")
        return r.returncode, saida, ficheiros


if __name__ == "__main__":
    sys.exit(main())
