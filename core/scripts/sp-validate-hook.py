#!/usr/bin/env python3
"""Hook PostToolUse (Write|Edit): valida o SP acabado de gravar em sp/TODO|Doing|Done.

Delega em `kf sp-validate-hook` (JSON do hook no stdin). Sem o binário `kf` não valida (rc 0).

Uso: configurado como hook PostToolUse (`.claude/settings.json`), sem argumentos.
rc: 0 sem problemas ou fora de um SP, 2 SP inválido
"""
import sys
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import kf_shim
    _rc = kf_shim.delegar("sp-validate-hook")
    if _rc is not None:
        sys.exit(_rc)

sys.exit(0)
