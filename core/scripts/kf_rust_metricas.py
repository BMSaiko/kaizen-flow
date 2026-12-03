#!/usr/bin/env python3
"""Métricas da migração Python -> Rust: loc, subprocess, refs, teste e lado por script/crate.

Uso: python -I core/scripts/kf_rust_metricas.py [--scripts DIR] [--rust DIR] [--doc FILE]
Stdout: JSON `{"resumo": {...}, "scripts": [{script, loc, subprocess, refs, tem_teste, lado}]}`.
`lado`: estado da tabela de `docs/rust-migracao.md` (python|em-migração|rust) para os `.py`; `rust` para cada crate.
rc: 0 medido, 2 pasta inexistente
"""
import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

SUBPROCESS = re.compile(r"\bsubprocess\b")  # menções à palavra, como no baseline de 2026-11-27
RUST_SUBPROCESS = re.compile(r"\bCommand::new\s*\(")
RUST_TESTE = re.compile(r"#\[(?:cfg\(test\)|test)\]")
MIGRADOS = {"em-migração", "rust"}


def _ler(p: Path) -> str:
    return p.read_text(encoding="utf-8", errors="replace")


def _e_teste(p: Path) -> bool:
    return p.name.startswith("test_") or p.name == "conftest.py"


def _padrao(nome: str) -> re.Pattern[str]:
    """Nome do script (stem) com `-` e `_` equivalentes, sem colar a outros identificadores."""
    stem = Path(nome).stem
    alt = re.escape(stem).replace(r"\-", "[-_]").replace("_", "[-_]")
    return re.compile(rf"(?<![A-Za-z0-9_-]){alt}(?![A-Za-z0-9_-])")


def estados(doc: Path | None) -> dict[str, str]:
    """`| script | estado | ...` da tabela de coexistência -> {script: estado}."""
    if doc is None or not doc.exists():
        return {}
    out: dict[str, str] = {}
    for linha in _ler(doc).splitlines():
        if not linha.startswith("|"):
            continue
        c = [x.strip().strip("`") for x in linha.strip().strip("|").split("|")]
        if len(c) >= 2 and c[0].endswith(".py"):
            out[c[0]] = c[1]
    return out


def _python(scripts: Path, doc: Path | None) -> list[dict[str, Any]]:
    todos = sorted(scripts.glob("*.py"))
    prod = [p for p in todos if not _e_teste(p)]
    testes = [p for p in todos if p.name.startswith("test_")]
    textos = {p: _ler(p) for p in todos}
    est = estados(doc)
    out = []
    for p in prod:
        pad = _padrao(p.name)
        txt = textos[p]
        out.append({
            "script": p.name,
            "loc": len(txt.splitlines()),
            "subprocess": len(SUBPROCESS.findall(txt)),
            "refs": sum(1 for o in prod if o != p and pad.search(textos[o])),
            "tem_teste": any(pad.search(textos[t]) or pad.search(t.stem) for t in testes),
            "lado": est.get(p.name, "python"),
        })
    return out


def _rust(rust: Path) -> list[dict[str, Any]]:
    out = []
    for crate in sorted(d for d in rust.iterdir() if d.is_dir() and d.name != "target"):
        fontes = sorted(f for f in crate.rglob("*.rs") if "target" not in f.relative_to(crate).parts)
        if not fontes:
            continue
        txt = [_ler(f) for f in fontes]
        out.append({
            "script": crate.name,
            "loc": sum(len(t.splitlines()) for t in txt),
            "subprocess": sum(len(RUST_SUBPROCESS.findall(t)) for t in txt),
            "refs": 0,
            "tem_teste": any(RUST_TESTE.search(t) for t in txt),
            "lado": "rust",
        })
    return out


def metricas(scripts: Path, rust: Path | None, doc: Path | None) -> list[dict[str, Any]]:
    return _python(Path(scripts), doc) + (_rust(Path(rust)) if rust and Path(rust).is_dir() else [])


def resumo(linhas: list[dict[str, Any]]) -> dict[str, Any]:
    py = [x for x in linhas if x["lado"] != "rust"]
    rs = [x for x in linhas if x["lado"] == "rust"]
    mig = [x for x in py if x["lado"] in MIGRADOS]
    loc_py = sum(x["loc"] for x in py)
    loc_mig = sum(x["loc"] for x in mig)
    return {
        "scripts_total": len(py),
        "scripts_migrados": len(mig),
        "pct_scripts": round(100 * len(mig) / len(py), 1) if py else 0.0,
        "loc_python": loc_py,
        "loc_migradas": loc_mig,
        "pct_loc": round(100 * loc_mig / loc_py, 1) if loc_py else 0.0,
        "loc_rust": sum(x["loc"] for x in rs),
        "crates": len(rs),
        "subprocess_python": sum(x["subprocess"] for x in py),
        "subprocess_restante": sum(x["subprocess"] for x in py if x["lado"] not in MIGRADOS),
    }


def main(argv: list[str] | None = None) -> int:
    raiz = Path(__import__("os").path.abspath(__file__)).parents[2]
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--scripts", default=str(raiz / "core" / "scripts"))
    ap.add_argument("--rust", default=str(raiz / "rust"))
    ap.add_argument("--doc", default=str(raiz / "docs" / "rust-migracao.md"))
    a = ap.parse_args(argv)
    if not Path(a.scripts).is_dir():
        print(f"erro: pasta de scripts inexistente: {a.scripts}", file=sys.stderr)
        return 2
    linhas = metricas(Path(a.scripts), Path(a.rust), Path(a.doc))
    print(json.dumps({"resumo": resumo(linhas), "scripts": linhas}, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
