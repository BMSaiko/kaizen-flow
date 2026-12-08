"""Primitivas de painel do handoff: abrir painel, esperar o prompt do agente e enviar uma linha com Enter confirmado.

Uso: módulo importado por `painel_backend.py` e pelo `pendentes.py` do vault; o lançamento de painéis por SP
(`--spawn`) é do `kf sp-handoff --spawn` (`rust/kf-vault/src/cmd/handoff_spawn.rs`); sem execução direta
rc: n/a
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
import painel_backend  # noqa: E402
from handoff_pane import (ENTER_SETTLE, ENTER_TRIES, HandoffError, _argvs, detect_backend,  # noqa: E402
                          read_screen, run_hidden, send_confirmed)

__all__ = ["HandoffError", "detect_backend", "run_hidden"]

SPAWN_READY_S = 40  # espera máxima pelo prompt do Claude Code num painel novo
SPAWN_ENTER_TRIES = ENTER_TRIES
SPAWN_SETTLE = ENTER_SETTLE


def _spawn_pane(backend, wt, run, cmd=("claude",)):
    """Abre um painel novo em `wt` a correr `cmd` pela interface de backends; devolve o id do painel."""
    return painel_backend.por_nome(backend, run).abrir(list(cmd), wt)


def _pronto(screen):
    """Ecrã pronto a receber o prompt: `❯` (Claude Code) ou rodapé/extensões do pi."""
    if "[Extensions]" in screen or "(openrouter)" in screen:
        return True
    return any(ln.lstrip().startswith("❯") for ln in screen.splitlines())


def _wait_prompt(backend, pane, run, sleep):
    """Espera o ecrã pronto (`❯` do Claude, ou rodapé do pi); «Trust project folder?» do pi: Enter (→ Trust)."""
    confirmou = False
    for _ in range(SPAWN_READY_S):
        screen = read_screen(backend, pane, run)
        if "Trust project folder?" in screen:
            if not confirmou:
                run(_argvs(backend, pane)[1](pane), check=True)
                confirmou = True
        elif _pronto(screen):
            sleep(1)
            return
        sleep(1)
    raise HandoffError(f"painel {pane}: o agente não ficou pronto em {SPAWN_READY_S}s")


def _send_line(backend, pane, text, run, sleep):
    """Envia `text` e Enter; se o texto continuar no prompt (Enter perdido), repete o Enter."""
    text_argv, key_argv = _argvs(backend, pane)
    send_confirmed(pane, text, text_argv, key_argv, lambda p: read_screen(backend, p, run), run, sleep,
                   tries=SPAWN_ENTER_TRIES, settle=SPAWN_SETTLE)
