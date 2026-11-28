"""Ponte Python → `kf`: chama um subcomando Rust com JSON v1 em stdin e devolve o JSON de stdout.

Canário: só delega quando `KF_RS` (lista separada por vírgulas) inclui a chave pedida. Binário ausente, rc≠0,
timeout, JSON inválido ou versão errada → devolve None e o chamador corre o Python puro (fallback sempre disponível).
Remover a chave de `KF_RS` volta ao Python sem outra alteração.

Uso: módulo importado (sp_fila_plano, sp_fila_relatorio, sp_fila_estado); sem execução direta
rc: n/a
"""
import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any
from collections.abc import Callable

ROOT = Path(__file__).resolve().parent.parent.parent
VERSAO = 1
TIMEOUT_S = 10


def ativo(chave: str) -> bool:
    """True se `KF_RS` inclui `chave`."""
    return chave in {c.strip() for c in os.environ.get("KF_RS", "").split(",") if c.strip()}


def kf_bin() -> str | None:
    exe = "kf.exe" if os.name == "nt" else "kf"
    cands = [os.environ.get("KF_BIN", ""), *(str(ROOT / "rust" / "target" / t / exe) for t in ("release", "debug"))]
    return next((c for c in cands if c and Path(c).is_file()), None)


def chamar(cmd: list[str], dados: dict[str, Any], chave: str = "sp-fila",
           run: Callable[..., Any] = subprocess.run) -> dict[str, Any] | None:
    """Resposta JSON de `kf <cmd...>` ou None (canário inativo, binário ausente, rc≠0, JSON inválido, versão errada).

    `cmd` é o argv depois de `kf` (ex.: ["sp-fila", "plano"]); `dados` é um dict, ao qual se junta `"v": 1`."""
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
