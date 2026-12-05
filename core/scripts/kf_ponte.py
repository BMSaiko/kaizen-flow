"""Ponte Python → `kf`: chama um subcomando Rust com JSON v1 em stdin e devolve o JSON de stdout.

Delega por defeito no `kf`; `KF_RS=0|off` força o Python. Binário ausente, rc≠0, timeout, JSON inválido ou
versão errada → devolve None e o chamador corre o Python puro.

Uso: módulo importado (modelos, sp-gates); sem execução direta
rc: n/a
"""
import json
import os
import subprocess
import os as _os  # noqa: E402
import sys as _sys  # noqa: E402
_sys.path.insert(0, _os.path.dirname(_os.path.abspath(__file__)))
from painel_backend import run_hidden  # noqa: E402
import sys
from pathlib import Path
from typing import Any
from collections.abc import Callable

ROOT = Path(__import__("os").path.abspath(__file__)).parent.parent.parent
VERSAO = 1
TIMEOUT_S = 10


def ativo(chave: str) -> bool:
    """True salvo `KF_RS=0|off`; `chave` mantém-se na assinatura dos chamadores."""
    return os.environ.get("KF_RS", "").strip().lower() not in {"0", "off"}


def kf_bin() -> str | None:
    exe = "kf.exe" if os.name == "nt" else "kf"
    cands = [os.environ.get("KF_BIN", ""), *(str(ROOT / "rust" / "target" / t / exe) for t in ("release", "debug"))]
    return next((c for c in cands if c and Path(c).is_file()), None)


def chamar(cmd: list[str], dados: dict[str, Any], chave: str = "kf",
           run: Callable[..., Any] = run_hidden) -> dict[str, Any] | None:
    """Resposta JSON de `kf <cmd...>` ou None (canário inativo, binário ausente, rc≠0, JSON inválido, versão errada).

    `cmd` é o argv depois de `kf` (ex.: ["sp", "list"]); `dados` é um dict, ao qual se junta `"v": 1`."""
    if not ativo(chave):
        return None
    kf = kf_bin()
    if not kf:
        return None
    try:
        r = run([kf, *cmd], input=json.dumps({"v": VERSAO, **dados}, ensure_ascii=False), capture_output=True,
                text=True, encoding="utf-8", timeout=TIMEOUT_S)
        if r.returncode != 0:
            return None
        saida = json.loads(r.stdout)
    except (OSError, ValueError, subprocess.SubprocessError):
        return None
    if not isinstance(saida, dict) or saida.get("v") != VERSAO:
        return None
    return saida


if __name__ == "__main__":
    print("módulo importado; sem execução direta", file=sys.stderr)
    sys.exit(2)
