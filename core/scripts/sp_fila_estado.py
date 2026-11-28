"""Sp-fila: configuração, execução sem janela e estado partilhado (bloqueio, leitura e escrita atómica).

O bloqueio, a escrita atómica e o `pid_vivo` vivem em `sp_painel_estado.py` (estado por fila e por SP);
este módulo delega neles e mantém o estado único `~/.claude/sp-fila-estado.json` da série.

Uso: módulo importado por sp-fila.py; sem execução direta
rc: n/a
"""
import json
import os  # noqa: F401  (os testes instrumentam `sp_fila_estado.os`)
import subprocess  # noqa: F401
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kaizen_engine  # noqa: E402
import kf_ponte  # noqa: E402
from painel_backend import run_hidden  # noqa: E402,F401  (reexportado: a fila e o vigia importam-no daqui)
import sp_painel_estado  # noqa: E402
from sp_painel_estado import LOCK_VELHO_S, _lock_obsoleto, bloqueio, guardar, pid_vivo  # noqa: E402,F401

_cfg = kaizen_engine.load("kaizen_config")
REPO = Path(__file__).resolve().parent.parent
USER = _cfg.user_name(REPO)
SCRIPTS = Path(__file__).resolve().parent
ESTADO = Path.home() / ".claude" / "sp-fila-estado.json"
ESTADOS_DIR = Path.home() / ".claude" / "sp-fila"  # um estado por mãe: `<mãe>/fila.json`
RELATORIOS = REPO / "knowledge" / "infra" / "reports" / "sp-fila"
REQ_POR_SP = 50  # unidade de contagem do teto opt-in (--orcamento / orcamento_requests); por defeito sem limite
ORCAMENTO = None  # sem limite de requests
MAX_FALHAS_DEFEITO = 2  # falhas seguidas até parar a fila
MAX_DEFEITO = 5


def estado_de(programa, base=None):
    """Caminho do estado da fila da mãe `programa` (`<base>/<mãe>/fila.json`); duas mães não partilham estado."""
    return Path(base or ESTADOS_DIR) / programa / "fila.json"


def estados_existentes(base=None):
    """Estados por mãe que existem em disco, por ordem de nome.

    A mesma pasta guarda as filas de painéis (`sp_painel_estado`, chave `fila`, sem `max`/`usados`): ficam de fora,
    senão `localizar` devolvia-as e o `--seguinte` lia/escrevia o ficheiro errado (KeyError no vigia)."""
    d = Path(base or ESTADOS_DIR)
    return [c for c in sorted(d.glob("*/fila.json")) if not _fila_de_paineis(c)] if d.is_dir() else []


def _fila_de_paineis(path):
    try:
        return "fila" in json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False


def da_fila_paineis(fila, base=None, legado=None):
    """Estado da fila-mãe (`sp-fila`) cuja `fila_paineis` é `fila`; None se a fila de painéis não tem mãe."""
    legado = Path(legado or ESTADO)
    for c in estados_existentes(base) + ([legado] if legado.exists() else []):
        try:
            if ler(c).get("fila_paineis") == fila:
                return c
        except (OSError, ValueError):
            continue
    return None


def localizar(slug=None, base=None, legado=None):
    """Estado onde está o SP `slug` (em `sessoes`); sem slug, o único existente; None se não há ou é ambíguo."""
    legado = Path(legado or ESTADO)
    cands = estados_existentes(base) + ([legado] if legado.exists() else [])
    if slug:
        for c in cands:
            try:
                if slug in ler(c).get("sessoes", {}):
                    return c
            except (OSError, ValueError):
                continue
        return None
    return cands[0] if len(cands) == 1 else None


def registar_sessao(dados, slug, inicio, **campos):
    """Único sítio que escreve `estado["sessoes"][slug]`: `inicio` mais os campos dados (painel, worktree, requests, ...)."""
    dados["sessoes"][slug] = {"inicio": inicio, **campos}


def migrar_para_filas(path=None, root=None):
    """Converte o estado único (`ESTADO`) numa fila do estado por fila; devolve o fila-id ou None se não há ficheiro.

    O ficheiro antigo fica onde está: a série (`sp-handoff --launch`) continua a usá-lo."""
    return sp_painel_estado.migrar_antigo(path or ESTADO, root=root)


def migrar(estado):
    """Formato antigo (`lancado`: um slug) → `sessoes`: {slug: {inicio, ...}} (uma entrada por SP em curso).
    Com `KF_RS=sp-fila` delega no `kf sp-fila estado-migrar` (o resultado substitui o conteúdo de `estado`, no sítio)."""
    r = kf_ponte.chamar(["sp-fila", "estado-migrar"], {"estado": estado})
    if r is not None and isinstance(r.get("estado"), dict):
        estado.clear()
        estado.update(r["estado"])
        return estado
    return _migrar_py(estado)


def _migrar_py(estado):
    antigo = estado.pop("lancado", None)
    estado.setdefault("sessoes", {})
    estado.setdefault("feitos", [])  # estado só com sessoes+vigia (sem chaves de fila): tolerar a ausência
    estado.setdefault("falhados", [])
    if antigo:
        estado["sessoes"].setdefault(antigo, {})
    return estado


def ler(path):
    return migrar(json.loads(Path(path).read_text(encoding="utf-8")))


def atualizar(path, fn):
    """Ler-alterar-escrever o estado sob bloqueio; `fn(estado)` altera-o no sítio."""
    with bloqueio(path):
        estado = ler(path)
        fn(estado)
        guardar(path, estado)
        return estado
