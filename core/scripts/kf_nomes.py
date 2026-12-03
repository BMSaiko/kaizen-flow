"""Nomes canónicos de painéis: `kaizen` (principal, no path do Second Brain) e `<papel>-<slug>` para os restantes.

Registo JSON atómico nome→pane em `<estado>/nomes.json` (mesma pasta do estado dos painéis, `SP_FILA_ROOT`).
Entradas cujo pane já não está vivo são podadas na leitura quando se passa `vivos`. Sem registo, ids opacos
e títulos antigos continuam válidos (`ref_a_pane` devolve a referência tal e qual).

Uso: módulo importado por handoff_spawn e kf_term_ls; sem execução direta
rc: n/a
"""
from __future__ import annotations

import contextlib
import json
import os
import re
import sys
from collections.abc import Callable, Iterable, Mapping
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, cast

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
import sp_painel_estado as pe  # noqa: E402

_raiz = cast("Callable[[str | Path | None], Path]", pe.raiz)  # sp_painel_estado ainda não é strict

NOME_PRINCIPAL = os.environ.get("KF_NOME_PRINCIPAL", "kaizen")
PAPEIS = ("sp", "autor", "handoff", "fila", "livre")
MAX_NOME = 48
FICHEIRO = "nomes.json"
ENV_SB = "SB_ROOT"
_VALIDO = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")


def raiz_sb() -> str:
    """Raiz do Second Brain (`SB_ROOT` ou `~/Documents/Second Brain`)."""
    return os.environ.get(ENV_SB) or str(Path.home() / "Documents" / "Second Brain")


def _mesmo_caminho(a: object, b: object) -> bool:
    def norm(p: object) -> str:
        return str(p).replace("\\", "/").rstrip("/").lower()
    return bool(a) and norm(a) == norm(b)


def _limpar(texto: object) -> str:
    return re.sub(r"-+", "-", re.sub(r"[^a-z0-9]+", "-", str(texto).lower())).strip("-")


def nome_painel(papel: str, slug: object, existentes: Iterable[str]) -> str:
    """`<papel>-<slug>` em minúsculas `[a-z0-9-]`, ≤48; colisão → `-2`, `-3`… (como `titulo_livre`)."""
    if papel not in PAPEIS:
        raise ValueError(f"papel inválido {papel!r}: use {', '.join(PAPEIS)}")
    s = _limpar(slug)
    if not s:
        raise ValueError(f"slug sem caracteres válidos: {slug!r}")
    usados: set[str] = set(existentes)
    base = f"{papel}-{s}"[:MAX_NOME].rstrip("-")
    if base not in usados:
        return base
    n = 2
    while True:
        suf = f"-{n}"
        cand = base[:MAX_NOME - len(suf)].rstrip("-") + suf
        if cand not in usados:
            return cand
        n += 1


def _caminho(root: str | Path | None = None) -> Path:
    return _raiz(root) / FICHEIRO


def _ler(root: str | Path | None = None) -> dict[str, dict[str, Any]]:
    p = _caminho(root)
    try:
        dados = json.loads(p.read_text(encoding="utf-8"))
        if not isinstance(dados, dict):
            raise ValueError("raiz não é objeto")
        return {str(k): v for k, v in dados.items() if isinstance(v, dict)}
    except FileNotFoundError:
        return {}
    except (OSError, ValueError):
        print(f"aviso: registo de nomes corrompido ({p}); recriado vazio", file=sys.stderr)
        return {}


def _escrever(dados: Mapping[str, Any], root: str | Path | None = None) -> None:
    p = _caminho(root)
    p.parent.mkdir(parents=True, exist_ok=True)
    tmp = p.with_name(p.name + f".{os.getpid()}.tmp")
    try:
        tmp.write_text(json.dumps(dados, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf-8")
        os.replace(tmp, p)
    except BaseException:
        with contextlib.suppress(OSError):
            tmp.unlink()
        raise


def _podar(dados: dict[str, dict[str, Any]], vivos: Iterable[Any] | None) -> tuple[dict[str, dict[str, Any]], bool]:
    if vivos is None:
        return dados, False
    vivos = {str(v) for v in vivos}
    ficam = {n: e for n, e in dados.items() if str(e.get("pane")) in vivos}
    return ficam, len(ficam) != len(dados)


def _lido(vivos: Iterable[Any] | None = None, root: str | Path | None = None) -> dict[str, dict[str, Any]]:
    dados, mudou = _podar(_ler(root), vivos)
    if mudou:
        _escrever(dados, root)
    return dados


def registar(nome: str, backend: str, pane: object, cwd: object, papel: str, slug: str,  # noqa: PLR0913
            root: str | Path | None = None, raiz_sb: str | None = None) -> dict[str, Any]:
    """Regista `nome`→`pane`. `kaizen` só para o pane cujo cwd é a raiz do Second Brain, e só um."""
    if nome == NOME_PRINCIPAL:
        if not _mesmo_caminho(cwd, raiz_sb or globals()["raiz_sb"]()):
            raise ValueError(f"o nome {NOME_PRINCIPAL} é reservado ao painel do Second Brain")
    elif len(nome) > MAX_NOME or not _VALIDO.match(nome):
        raise ValueError(f"nome inválido {nome!r}: minúsculas [a-z0-9-], ≤{MAX_NOME}")
    dados = _ler(root)
    atual = dados.get(nome)
    if atual and str(atual.get("pane")) != str(pane):
        raise ValueError(f"o nome {nome} já pertence ao painel {atual.get('pane')}" + (
            f" ({NOME_PRINCIPAL} só tem um painel)" if nome == NOME_PRINCIPAL else ""))
    dados[nome] = {"nome": nome, "backend": backend, "pane": str(pane), "cwd": str(cwd), "papel": papel, "slug": slug,
                   "criado": (atual or {}).get("criado") or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")}
    _escrever(dados, root)
    return dados[nome]


def resolver(nome: str, vivos: Iterable[Any] | None = None, root: str | Path | None = None) -> dict[str, Any] | None:
    """Entrada do registo para `nome` (None se não existe ou o pane morreu)."""
    return _lido(vivos, root).get(nome)


def remover(nome: str, root: str | Path | None = None) -> bool:
    """Tira `nome` do registo; True se existia. `kaizen` não se remove."""
    if nome == NOME_PRINCIPAL:
        raise PermissionError(f"o painel {NOME_PRINCIPAL} não se fecha nem se renomeia")
    dados = _ler(root)
    if nome not in dados:
        return False
    del dados[nome]
    _escrever(dados, root)
    return True


def listar(vivos: Iterable[Any] | None = None, root: str | Path | None = None) -> list[dict[str, Any]]:
    """Entradas do registo por nome, podadas contra `vivos` (ids) quando dado."""
    dados = _lido(vivos, root)
    return [dados[n] for n in sorted(dados)]


def detetar_kaizen(backend: str, vivos_cwd: Mapping[Any, Any], root: str | Path | None = None,
                   raiz_sb: str | None = None) -> str | None:
    """Regista `kaizen` no pane cujo cwd é a raiz do Second Brain (`vivos_cwd` = {id: cwd}); devolve o id ou None."""
    sb = raiz_sb or globals()["raiz_sb"]()
    for pane, cwd in vivos_cwd.items():
        if _mesmo_caminho(cwd, sb):
            atual = _ler(root).get(NOME_PRINCIPAL)
            if atual and str(atual.get("pane")) != str(pane) and str(atual.get("pane")) in {str(p) for p in vivos_cwd}:
                return str(atual["pane"])  # já há um kaizen vivo
            dados = _ler(root)
            dados.pop(NOME_PRINCIPAL, None)
            _escrever(dados, root)
            registar(NOME_PRINCIPAL, backend, pane, cwd, "livre", NOME_PRINCIPAL, root=root, raiz_sb=sb)
            return str(pane)
    return None


def ref_a_pane(ref: str, vivos: Iterable[Any] | None = None, root: str | Path | None = None) -> str:
    """Nome → id do pane (se registado e vivo); caso contrário `ref` tal e qual (id opaco continua válido)."""
    e = resolver(ref, vivos=vivos, root=root)
    return str(e["pane"]) if e else ref


def nome_de_pane(pane: object, root: str | Path | None = None) -> str | None:
    """Nome registado para `pane`, ou None."""
    for e in _ler(root).values():
        if str(e.get("pane")) == str(pane):
            return e.get("nome")
    return None
