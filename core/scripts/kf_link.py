"""Liga peças do kaizen-flow ao vault por symlink (substitui o /kaizen-sync).

`ligar` cria o link; `verificar` devolve ok|ausente|divergente. `plano`/`estado`/`aplicar` tratam o `core/` inteiro:
peças sem marcadores viram symlinks; as com marcadores de nome são geradas com render (hash em `.kf-link.json`).
Nunca apaga nem pisa um ficheiro editado no vault.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kf_ligados  # noqa: E402

ESTADO = ".kf-link.json"
LEGADO = ".kaizen-sync.json"
# pasta do core -> pasta no vault; ficheiros soltos mapeiam-se a si próprios
PASTAS = {"scripts": "scripts", "commands": ".claude/commands", "skills": ".claude/skills", "pi": "pi"}
IGNORAR = {"__pycache__", ".hypothesis", ".pytest_cache", ".ruff_cache", ".mypy_cache"}
FICHEIROS = [".claude/modelos.json"]


class Divergente(Exception):
    """Ficheiro do vault existe, não é o link esperado e tem conteúdo diferente do clone."""


def verificar(origem: str | Path, destino: str | Path) -> str:
    """`ok` se `destino` é symlink para `origem`; `ausente` se não existe; `divergente` caso contrário."""
    o, d = Path(origem), Path(destino)
    if d.is_symlink():
        return "ok" if d.resolve() == o.resolve() else "divergente"
    if not d.exists():
        return "ausente"
    return "divergente"


def ligar(origem: str | Path, destino: str | Path) -> str:
    """Cria o symlink `destino` -> `origem`; idempotente; recusa ficheiro divergente."""
    o, d = Path(origem), Path(destino)
    estado = verificar(o, d)
    if estado == "ok":
        return "ok"
    if estado == "divergente":
        raise Divergente(str(d))
    d.parent.mkdir(parents=True, exist_ok=True)
    os.symlink(o.resolve(), d)
    return "criado"


@dataclass
class Item:
    rel: str  # caminho no vault
    origem: Path
    tipo: str  # link | render


@dataclass
class Resultado:
    divergentes: list[str] = field(default_factory=list)
    alterados: list[str] = field(default_factory=list)


def _sha(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def _tem_marcador(b: bytes) -> bool:
    return bool(kf_ligados._MARCADOR.search(b.decode("utf-8", "surrogateescape")))


def plano(core: str | Path, vault: str | Path) -> list[Item]:
    """Peças do `core/` que o vault usa: pastas mapeadas e ficheiros soltos; sem caches."""
    core = Path(core)
    itens: list[Item] = []
    for pasta, destino in PASTAS.items():
        for f in sorted((core / pasta).rglob("*")) if (core / pasta).is_dir() else []:
            if f.is_file() and not (set(f.parts) & IGNORAR) and f.suffix != ".pyc":
                itens.append(Item(f"{destino}/{f.relative_to(core / pasta).as_posix()}", f, "link"))
    for rel in FICHEIROS:
        if (core / rel).is_file():
            itens.append(Item(rel, core / rel, "link"))
    for i in itens:
        if _tem_marcador(i.origem.read_bytes()):
            i.tipo = "render"
    return itens


def _json(p: Path) -> dict[str, str]:
    try:
        d = json.loads(p.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return d if isinstance(d, dict) else {}


def _render(i: Item, cfg: dict[str, object]) -> bytes:
    return kf_ligados._render(i.origem.read_bytes(), cfg)


def _avaliar(i: Item, vault: Path, cfg: dict[str, object], conhecidos: dict[str, str]) -> str:
    """ok | ausente | desatualizado (seguro de refazer) | divergente (editado no vault)."""
    d = vault / i.rel
    if i.tipo == "link" and d.is_symlink():
        estado = "ok" if d.resolve() == i.origem.resolve() else "divergente"
    elif i.tipo != "link" and d.is_symlink():
        estado = "divergente"
    elif not d.exists():
        estado = "ausente"
    elif i.tipo == "link":
        h = _sha(d.read_bytes())
        estado = "desatualizado" if h in (_sha(i.origem.read_bytes()), conhecidos.get(i.rel)) else "divergente"
    elif d.read_bytes() == _render(i, cfg):
        estado = "ok"
    else:
        estado = "desatualizado" if _sha(d.read_bytes()) == conhecidos.get(i.rel) else "divergente"
    return estado


def _contexto(core: Path, vault: Path) -> tuple[dict[str, object], dict[str, str], list[Item], set[str]]:
    cfg = kf_ligados._config(vault / "scripts")
    conhecidos = {**_json(vault / LEGADO), **_json(vault / ESTADO)}
    itens = plano(core, vault)
    ligados = {i.rel for i in itens}
    return cfg, conhecidos, itens, ligados


def _orfaos(vault: Path, ligados: set[str], core: Path) -> list[str]:
    out = []
    for pasta in set(PASTAS.values()):
        for f in sorted((vault / pasta).rglob("*")) if (vault / pasta).is_dir() else []:
            if f.is_symlink() and str(f.resolve()).startswith(str(core.resolve())) and f.relative_to(vault).as_posix() not in ligados \
                    and not f.exists():
                out.append(f.relative_to(vault).as_posix())
    return out


def estado(core: str | Path, vault: str | Path) -> dict[str, str]:
    """Só o que não está ok: {caminho: ausente|desatualizado|divergente|orfao}."""
    core, vault = Path(core), Path(vault)
    cfg, conhecidos, itens, ligados = _contexto(core, vault)
    out = {}
    for i in itens:
        e = _avaliar(i, vault, cfg, conhecidos)
        if e != "ok":
            out[i.rel] = e
    for o in _orfaos(vault, ligados, core):
        out[o] = "orfao"
    return out


def aplicar(core: str | Path, vault: str | Path) -> Resultado:
    """Liga/renderiza o que está ausente ou desatualizado; devolve os divergentes sem lhes tocar."""
    core, vault = Path(core), Path(vault)
    cfg, conhecidos, itens, ligados = _contexto(core, vault)
    r = Resultado()
    novos = _json(vault / ESTADO)
    for i in itens:
        e = _avaliar(i, vault, cfg, conhecidos)
        d = vault / i.rel
        if e == "divergente":
            r.divergentes.append(i.rel)
            continue
        if e == "ok":
            if i.tipo == "render":
                novos[i.rel] = _sha(d.read_bytes())
            continue
        d.parent.mkdir(parents=True, exist_ok=True)
        if i.tipo == "link":
            if d.exists() or d.is_symlink():
                d.unlink()
            os.symlink(i.origem.resolve(), d)
        else:
            d.write_bytes(_render(i, cfg))
            novos[i.rel] = _sha(d.read_bytes())
        r.alterados.append(i.rel)
    for o in _orfaos(vault, ligados, core):
        (vault / o).unlink()
        r.alterados.append(o)
    if novos != _json(vault / ESTADO):
        (vault / ESTADO).write_text(json.dumps(dict(sorted(novos.items())), indent=2) + "\n", encoding="utf-8")
    return r


def _vault_do_script() -> Path:
    """Raiz do vault pelo caminho do script SEM seguir symlinks (o script é um link para o clone)."""
    return Path(os.path.abspath(__file__)).parent.parent


def _vault_do_cwd() -> Path:
    """Raiz git do cwd (a worktree de quem chama); sem git, a raiz do vault do script."""
    r = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    top = r.stdout.strip() if r.returncode == 0 else ""
    return Path(top) if top else _vault_do_script()


def _com_vault(args: list[str]) -> list[str]:
    """Acrescenta `--vault` (a raiz git do cwd) se não vier nos argumentos."""
    return list(args) if "--vault" in args else [*args, "--vault", str(_vault_do_cwd())]


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description="Liga o vault ao clone do kaizen-flow (symlinks + render dos marcadores)")
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--check", action="store_true", help="lista o que falta; rc 1 se houver pendentes")
    g.add_argument("--apply", action="store_true", help="liga e renderiza; rc 1 se sobrarem divergentes")
    ap.add_argument("--core", default=None, help="defeito: <KAIZEN_FLOW_HOME>/core")
    ap.add_argument("--vault", default=None, help="defeito: raiz git do cwd")
    a = ap.parse_args(argv)
    core = Path(a.core) if a.core else kf_ligados.pacote() / "core"
    vault = Path(a.vault) if a.vault else _vault_do_cwd()
    if not core.is_dir():
        print(f"kf_link: core não existe: {core}", file=sys.stderr)
        return 2
    if a.check:
        pend = estado(core, vault)
        for k, v in pend.items():
            print(f"{v}: {k}")
        return 1 if pend else 0
    r = aplicar(core, vault)
    print(f"alterados: {len(r.alterados)}")
    for k in r.divergentes:
        print(f"divergente (editado no vault; levar para o clone): {k}")
    return 1 if r.divergentes else 0


if __name__ == "__main__":  # pragma: no cover
    import kf_shim
    _args = _com_vault(sys.argv[1:])
    _rc = kf_shim.delegar("link", _args)
    if _rc is not None:
        sys.exit(_rc)
    sys.exit(main(sys.argv[1:]))
