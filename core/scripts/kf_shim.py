"""Shim `.py` → `kf`: delega o comando no binário Rust e devolve o rc; sem binário devolve None (corre o Python).

Usado só no `__main__` dos scripts marcados `rust` em `docs/rust-migracao.md`. O stdio é herdado (stdin, stdout, stderr).
`KF_RS=0` (ou `off`) força o Python. `so_se(args)` limita a delegação aos argv que o `kf` cobre.

Uso: módulo importado; sem execução direta
rc: n/a
"""
import os
import shutil
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

ROOT = Path(__import__("os").path.abspath(__file__)).parent.parent.parent

#: rc do `kf` para "comando ainda não portado": o shim recua no Python (docs/rust-migracao.md).
NAO_PORTADO = 127


def kf_bin(raiz: Path | str | None = None) -> str | None:
    """Caminho do `kf`: `KF_BIN`, depois `rust/target/{release,debug}/kf` de `raiz` (defeito: `ROOT`, o repo), por fim o `kf` do PATH.

    `raiz` é para os comandos que só existem no `kf` de outro projeto (`sb-worktree` e `link` só estão no crate do vault).
    """
    exe = "kf.exe" if os.name == "nt" else "kf"
    base = Path(raiz) if raiz is not None else ROOT
    cands = [os.environ.get("KF_BIN", ""), *(str(base / "rust" / "target" / t / exe) for t in ("release", "debug"))]
    return next((c for c in cands if c and Path(c).is_file()), None) or shutil.which(exe)


def raiz_do_script(script: Path | str) -> Path:
    """Raiz do projeto a partir do `__file__` de um script em `<raiz>/scripts/` — sem `.resolve()`: é o symlink do vault que diz o projeto."""
    return Path(script).parent.parent


def _binario(args: list[str], so_se: Callable[[list[str]], bool] | None) -> str | None:
    """Caminho do `kf` se a delegação está ativa para este argv; senão None."""
    if os.environ.get("KF_RS", "").strip().lower() in {"0", "off"}:
        return None
    if so_se is not None and not so_se(args):
        return None
    return kf_bin()


def delegar(cmd: str, args: list[str] | None = None, so_se: Callable[[list[str]], bool] | None = None,
            run: Callable[..., Any] = subprocess.run, recuar_se_erro: bool = False) -> int | None:
    """rc de `kf <cmd> <args>` ou None (desligado por `KF_RS`, argv fora do que o `kf` cobre, binário ausente).

    `recuar_se_erro`: o `kf` corre com a saída capturada e só um rc 0 é emitido; com rc≠0 devolve None e o Python
    repete (para scripts com registo de erros em `kf_errlog`, que o `kf` não faz). Só para scripts sem stdin."""
    args = sys.argv[1:] if args is None else args
    kf = _binario(args, so_se)
    if not kf:
        return None
    try:
        r = run([kf, cmd, *args], **({"capture_output": True} if recuar_se_erro else {}))
    except OSError:
        return None
    if not recuar_se_erro:
        if r.returncode == NAO_PORTADO:
            return None
        return int(r.returncode)
    if r.returncode != 0:
        return None
    for fluxo, dados in ((sys.stdout, r.stdout), (sys.stderr, r.stderr)):
        fluxo.flush()
        fluxo.buffer.write(dados)
        fluxo.flush()
    return 0


def sem_args(args: list[str]) -> bool:
    """Só o modo sem argumentos (ex.: hook que lê o JSON do stdin); com opções fica no Python."""
    return not args


def _tem(args: list[str], flag: str) -> bool:
    return any(a == flag or a.startswith(f"{flag}=") for a in args)


def sp_list_cobre(args: list[str]) -> bool:
    """Argv que o `kf sp-list` cobre (espelha `RUST_SO_SE` de `bin/kf-dispatch.js`): com `--root`, `--tipo sp`, e
    `--tree-closed` só com `--repo`. O resto fica no Python (raiz por omissão, aviso do sp-envelhecer)."""
    valor = "sp"
    for i, a in enumerate(args):
        if a == "--tipo":
            valor = args[i + 1] if i + 1 < len(args) else ""
            break
        if a.startswith("--tipo="):
            valor = a.split("=", 1)[1]
            break
    return _tem(args, "--root") and valor == "sp" and (not _tem(args, "--tree-closed") or _tem(args, "--repo"))


if __name__ == "__main__":
    print("módulo importado; sem execução direta", file=sys.stderr)
    sys.exit(2)
