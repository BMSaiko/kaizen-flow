#!/usr/bin/env python3
"""Grava uma prova/relatório em `sp/proofs/` a partir de um ficheiro, sem heredocs.

Uso: python -I scripts/sp-prova.py <nome> --arquivo <origem> [--project P] [--root R]

O painel escreve o texto com a ferramenta Write (num ficheiro temporário) e chama
este script; assim não há `$` nem crases numa linha de comando que peça aprovação.
Copia bytes (preserva CRLF); recusa nomes com separadores e não sobrescreve sem --forcar.
rc: 0 ok, 1 erro
"""
import os
import argparse
import re
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kaizen_engine  # noqa: E402

_cfg = kaizen_engine.load("kaizen_config")

NOME_OK = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")


def destino(root: str | Path, nome: str, project: str) -> Path:
    project = project.replace("\\", "/").rstrip("/").split("/")[-1]  # «proj/kaizenflow» = «kaizenflow»
    if not NOME_OK.match(nome) or ".." in nome:
        raise ValueError(f"nome inválido: {nome!r}")
    if not nome.endswith(".md"):
        nome += ".md"
    return Path(_cfg.sp_root(root)) / project / "sp" / "proofs" / nome


def gravar(root: str | Path, nome: str, origem: str | Path, project: str = "kaizenflow", forcar: bool = False) -> Path:
    src = Path(origem)
    if not src.is_file():
        raise FileNotFoundError(f"origem não existe: {src}")
    dst = destino(root, nome, project)
    if dst.exists() and not forcar:
        raise FileExistsError(f"já existe: {dst} (usar --forcar)")
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)
    return dst


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("nome")
    ap.add_argument("--arquivo", required=True, help="ficheiro com o texto")
    ap.add_argument("--project", default="kaizenflow")
    ap.add_argument("--root", default=str(Path(os.path.abspath(__file__)).parent.parent))
    ap.add_argument("--forcar", action="store_true")
    args = ap.parse_args(argv)
    try:
        dst = gravar(args.root, args.nome, args.arquivo, args.project, args.forcar)
    except (ValueError, FileNotFoundError, FileExistsError) as e:
        print(f"ERRO: {e}", file=sys.stderr)
        return 1
    print(dst)
    return 0


if __name__ == "__main__":
    sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
    import kf_shim
    _rc = kf_shim.delegar("sp-prova", recuar_se_erro=True)
    if _rc is not None:
        sys.exit(_rc)
    sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
    import kf_errlog
    sys.exit(kf_errlog.executar("sp-prova", main))
