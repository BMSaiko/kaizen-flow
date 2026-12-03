#!/usr/bin/env python3
"""Ponte para o `kf pr-fechar` (Rust): expõe por CLI o que `pr_fechar.py` chama em Python.

Uso: python -I scripts/pr_fechar_ponte.py gates <repo>          # imprime o 1.º comando vermelho (vazio = verde)
     python -I scripts/pr_fechar_ponte.py bloquear <slug> <motivo>   # SP -> bloqueado com o motivo
rc: 0 ok, 64 uso.
"""
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any

HERE = Path(__import__("os").path.abspath(__file__)).parent
sys.path.insert(0, str(HERE))
import kaizen_config  # noqa: E402
import pr_fechar  # noqa: E402

_cfg: Any = kaizen_config  # módulos sem tipos: acesso dinâmico
_pf: Any = pr_fechar


def main(argv: Sequence[str] | None = None) -> int:
    a = list(sys.argv[1:] if argv is None else argv)
    if len(a) == 2 and a[0] == "gates":
        perfil = _cfg.qualidade(a[1])
        print((_pf._gates_bloqueantes(a[1], perfil) if perfil else "") or "")
        return 0
    if len(a) == 3 and a[0] == "bloquear":
        _pf._bloquear(a[1], a[2])
        return 0
    print(__doc__, file=sys.stderr)
    return 64


if __name__ == "__main__":  # pragma: no cover
    sys.exit(main())
