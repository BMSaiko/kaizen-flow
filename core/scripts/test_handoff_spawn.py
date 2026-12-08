"""Testes das primitivas de painel de handoff_spawn.py; o lançamento de painéis é do `kf sp-handoff --spawn` (kf-vault)."""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import handoff_pane as hp  # noqa: E402
import handoff_spawn as hs  # noqa: E402


class _Res:
    def __init__(self, stdout="", returncode=0):
        self.stdout = stdout
        self.returncode = returncode
        self.stderr = ""


class FakeRun:
    """Regista os argv e responde conforme o comando; `screen` é o que o painel mostra."""

    def __init__(self, screen=None):
        self.calls = []
        self.screen = screen  # None = painel real: o texto escrito aparece no prompt e o Enter limpa-o
        self.typed = ""

    def __call__(self, argv, **kwargs):
        self.calls.append(argv)
        if argv[:2] == ["tmux", "split-window"]:
            return _Res("%9\n")
        if argv[:2] == ["tmux", "send-keys"]:
            self.typed = argv[-1] if "-l" in argv else ""
        if argv[:2] == ["tmux", "capture-pane"]:
            return _Res(self.screen if self.screen is not None else "❯ " + self.typed)
        return _Res()


def test_lancar_sp_e_do_kf_e_o_python_fica_so_com_as_primitivas():
    for morta in ("spawn", "_spawn_um", "_spawn_herdr", "_confirmar_submissao", "_nomear", "_adiado",
                  "_claude_cmd", "_claude_base", "_nivel_sp"):
        assert not hasattr(hs, morta), f"handoff_spawn ainda expõe {morta}"
    for viva in ("_spawn_pane", "_pronto", "_wait_prompt", "_send_line", "SPAWN_READY_S",
                 "SPAWN_ENTER_TRIES", "SPAWN_SETTLE", "HandoffError", "detect_backend", "run_hidden"):
        assert hasattr(hs, viva), f"handoff_spawn perdeu {viva}"
    assert hs.__all__ == ["HandoffError", "detect_backend", "run_hidden"]
    assert not hasattr(hs, "MODELOS") and not hasattr(hs, "RAIZ")


def test_enter_perdido_esgota_tentativas_e_fica_em_erro():
    run = FakeRun(screen="❯ /michi --auto x")  # o texto nunca sai do prompt
    with pytest.raises(hp.HandoffError, match="Enter não submeteu"):
        hs._send_line("tmux", "%9", "/michi --auto x", run, lambda s: None)
    assert sum(c == ["tmux", "send-keys", "-t", "%9", "Enter"] for c in run.calls) == hs.SPAWN_ENTER_TRIES


def test_wait_prompt_desiste_sem_prompt(monkeypatch):
    monkeypatch.setattr(hs, "SPAWN_READY_S", 3)
    with pytest.raises(hp.HandoffError, match="não ficou pronto"):
        hs._wait_prompt("tmux", "%1", lambda argv, **kw: _Res("a carregar"), lambda s: None)


def test_wait_prompt_pi_trust_e_rodape():
    ecras = iter(["Trust project folder?\n→ Trust", "a carregar", "0.0%/1.0M (openrouter) x"])
    chamadas = []

    def run(argv, **kw):
        if "read" in argv or "capture-pane" in argv or "get-text" in argv:
            return _Res(next(ecras))
        chamadas.append(argv)
        return _Res("")
    hs._wait_prompt("tmux", "%1", run, lambda s: None)
    assert len(chamadas) == 1


def test_spawn_pane_usa_a_interface_de_backends():
    abertos = []

    def run(argv, **kw):
        abertos.append(argv)
        return _Res("%9\n")
    assert hs._spawn_pane("tmux", "/wt/x", run) == "%9"
    assert abertos and abertos[0][:2] == ["tmux", "split-window"]


def test_pronto_aceita_claude_e_pi():
    assert hs._pronto("❯ ") and hs._pronto("  ❯ /michi --auto x")
    assert hs._pronto("0.0%/1.0M (openrouter) x") and hs._pronto("x [Extensions]")
    assert not hs._pronto("a carregar…")
