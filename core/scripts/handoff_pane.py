"""Primitivas partilhadas pelo handoff Python que resta (`kf sp-handoff --spawn`, `michi_handoff_auto.py go`, `handoff_spawn.py`): painel, teclas, envio e lançamento.

Sem lógica de SP nem de ficheiros de handoff: só falar com o multiplexer (wezterm, tmux) ou a área de transferência.

Uso: módulo importado pelo handoff Python que resta, handoff_spawn.py e michi_handoff_auto.py; sem execução direta
rc: n/a
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
from painel_backend import popen_sem_janela, run_hidden as run_hidden_base  # noqa: E402

SEND_DELAY = 5.0
SEND_GAP = 2.0
ENTER_GAP = 0.5
ENTER_TRIES = 3
SEND_LOG = Path(tempfile.gettempdir()) / "handoff-send.log"
LOCK_TTL = 90.0
ENTER_SETTLE = 6.0  # o Claude Code demora a limpar o prompt (hooks UserPromptSubmit)


class HandoffError(Exception):
    pass

PANE_ENV = {"herdr": "HERDR_PANE_ID", "wezterm": "WEZTERM_PANE", "tmux": "TMUX_PANE"}


def pane_id(env=None, backend=None):
    """Painel onde o agente corre, pela variável do backend (sem backend: WezTerm, como antes)."""
    nome = PANE_ENV.get(backend, "WEZTERM_PANE")
    pane = (os.environ if env is None else env).get(nome)
    if not pane:
        raise HandoffError(f"{nome} não definido: o Claude Code não está a correr num painel do {backend or 'WezTerm'}")
    return pane


CLI_TIMEOUT = 10


def run_cli(*args, **kwargs):
    """`run_hidden` do backend com a política dos painéis: wezterm sem auto-start, timeout e erros como HandoffError."""
    argv = list(args[0]) if args else list(kwargs.pop("args"))
    if argv[:2] == ["wezterm", "cli"] and "--no-auto-start" not in argv:
        # Sem GUI acessível, o wezterm cli arranca um mux-server que herda o pipe e deixa o run pendurado.
        argv.insert(2, "--no-auto-start")
    if argv[:1] in (["wezterm"], ["tmux"], ["herdr"]):
        kwargs.setdefault("timeout", CLI_TIMEOUT)
    try:
        return run_hidden_base(argv, *args[1:], **kwargs)
    except subprocess.TimeoutExpired as exc:
        raise HandoffError(f"{' '.join(argv[:3])} não respondeu em {exc.timeout:.0f}s") from exc
    except subprocess.CalledProcessError as exc:
        if argv[:1] not in (["wezterm"], ["tmux"], ["herdr"]):
            raise
        raise HandoffError(f"{argv[0]} inacessível ({' '.join(argv[:4])}, rc={exc.returncode}): "
                           "abre a sessão nova à mão com o /michi impresso") from exc


run_hidden = run_cli  # nome histórico usado pelos handoffs e pela fila

def send_argv(pane, text):
    if any(ch in text for ch in "\r\n\x1b"):
        raise HandoffError("texto com caracteres de controlo")
    return ["wezterm", "cli", "send-text", "--pane-id", str(pane), "--no-paste", text]


def enter_argv(pane):
    # O Enter vai num envio à parte: "texto\r" no mesmo bloco é tratado como colagem e dá nova linha.
    return ["wezterm", "cli", "send-text", "--pane-id", str(pane), "--no-paste", "\r"]


def socket_dir(env=None):
    env = os.environ if env is None else env
    home = env.get("USERPROFILE") or env.get("HOME") or str(Path.home())
    return Path(home) / ".local" / "share" / "wezterm"


def _lista(run, env):
    """Painéis do GUI a que `env` aponta; HandoffError se o GUI não responde."""
    kw = {"env": env} if env is not None else {}
    out = run(["wezterm", "cli", "list", "--format", "json"], check=True, capture_output=True, text=True,
              encoding="utf-8", **kw).stdout
    return json.loads(out)


def live_socket(env=None, run=run_hidden, sockets=None):
    """Socket do GUI do WezTerm vivo: o atual (`WEZTERM_UNIX_SOCKET`), senão o `gui-sock-*` vivo mais recente.

    "" = o ambiente responde sem socket definido; None = nenhum GUI vivo.
    """
    env = dict(os.environ if env is None else env)
    atual = env.get("WEZTERM_UNIX_SOCKET", "")
    if sockets is None:
        try:
            sockets = sorted(socket_dir(env).glob("gui-sock-*"), key=lambda f: f.stat().st_mtime, reverse=True)
        except OSError:
            sockets = []
    candidatos = [atual] if (atual or not sockets) else [""]
    candidatos += [str(s) for s in sockets if str(s) != atual]
    for sock in candidatos:
        teste = {k: v for k, v in env.items() if k != "WEZTERM_UNIX_SOCKET"}
        if sock:
            teste["WEZTERM_UNIX_SOCKET"] = sock
        try:
            _lista(run, teste)
            return sock
        except (HandoffError, OSError, ValueError):
            continue
    return None


def socket_env(sock, env=None):
    """Ambiente com `WEZTERM_UNIX_SOCKET` ajustado ao socket escolhido."""
    env = dict(os.environ if env is None else env)
    if sock:
        env["WEZTERM_UNIX_SOCKET"] = sock
    return env


def pane_exists(pane, run=run_hidden, env=None, retoma=None):
    """Confere que o painel existe no GUI de `env`; `retoma` (ficheiro) acrescenta a retoma manual à mensagem."""
    if not any(str(p.get("pane_id")) == str(pane) for p in _lista(run, env)):
        dica = (f': retoma à mão numa sessão nova com `kf handoff --consume "{retoma}"`'
                if retoma else "")
        raise HandoffError(f"painel {pane} não existe no WezTerm (janela fechada?){dica}")


PLACEHOLDER = re.compile(r'^Try "[^"]*"$')  # sugestão do prompt vazio (sessão nova, depois de /clear)


def prompt_has_text(screen):
    """True se o prompt do Claude Code (última linha `❯`) já tem texto escrito; a sugestão `Try "…"` não conta."""
    lines = [ln for ln in screen.splitlines() if ln.lstrip().startswith("❯")]
    if not lines:
        return False
    resto = lines[-1].lstrip()[1:].strip()
    return bool(resto) and not PLACEHOLDER.match(resto)


def text_arrived(screen, text):
    """True se `text` já está no prompt: a linha `❯` tem texto, ou (prompt longo num painel estreito, `❯` fora do ecrã) o fim do texto aparece no ecrã."""
    if prompt_has_text(screen):
        return True
    cauda = "".join(text.split())[-24:]
    return bool(cauda) and cauda in "".join(screen.split())


PROMPT_PASSO = 2.0
PROMPT_ESPERA = 30.0  # rascunho ou mensagem em fila costuma limpar quando o turno acaba


def limpar_prompt(pane, backend, run=run_hidden):
    """Ctrl+U no prompt: apaga a sugestão fantasma ou o rascunho (só em painéis de fila, sem humano a escrever)."""
    argv = {"herdr": ["herdr", "pane", "send-keys", str(pane), "ctrl+u"],
            "tmux": ["tmux", "send-keys", "-t", str(pane), "C-u"],
            "wezterm": ["wezterm", "cli", "send-text", "--pane-id", str(pane), "--no-paste", "\x15"]}[backend]
    run(argv, check=True)


def check_prompt(pane, run=run_hidden, backend="wezterm", espera=PROMPT_ESPERA, sleep=time.sleep, limpar=False):  # noqa: PLR0913 — parâmetros injetáveis nos testes
    """Aborta se o prompt do painel continua com texto depois de `espera` s (não o corromper); lê o ecrã pelo backend.

    Com `limpar` (painel de fila) esgotada a espera faz Ctrl+U e confere de novo antes de abortar.
    """
    waited = 0.0
    limpou = False
    while True:
        screen = read_screen(backend, pane, run)
        if not prompt_has_text(screen):
            return
        if waited >= espera:
            if limpar and not limpou:
                limpar_prompt(pane, backend, run)
                limpou = True
                sleep(PROMPT_PASSO)
                continue
            ultima = [ln for ln in screen.splitlines() if ln.lstrip().startswith("❯")][-1].strip()[:80]
            raise HandoffError(f"o prompt do painel {pane} tem texto por enviar ({ultima!r}): handoff abortado para não o corromper")
        sleep(PROMPT_PASSO)
        waited += PROMPT_PASSO


def agente_painel(env=None):
    """«pi» se o agente do painel é o pi (`PI_CODING_AGENT`, definido pelo pi nos filhos); senão «claude»."""
    env = os.environ if env is None else env
    return "pi" if env.get("PI_CODING_AGENT") else "claude"


def detect_backend(env=None):
    """(backend, painel): herdr, wezterm ou tmux se o agente corre num painel; senão clipboard (apps desktop)."""
    env = os.environ if env is None else env
    if env.get("HERDR_PANE_ID"):
        return "herdr", env["HERDR_PANE_ID"]
    if env.get("WEZTERM_PANE"):
        return "wezterm", env["WEZTERM_PANE"]
    if env.get("TMUX_PANE"):
        return "tmux", env["TMUX_PANE"]
    return "clipboard", None


def tmux_send_argv(pane, text):
    if any(ch in text for ch in "\r\n\x1b"):
        raise HandoffError("texto com caracteres de controlo")
    return ["tmux", "send-keys", "-t", str(pane), "-l", text]


def tmux_enter_argv(pane):
    return ["tmux", "send-keys", "-t", str(pane), "Enter"]


def herdr_send_argv(pane, text):
    if any(ch in text for ch in "\r\n\x1b"):
        raise HandoffError("texto com caracteres de controlo")
    return ["herdr", "pane", "send-text", str(pane), text]


def herdr_enter_argv(pane):
    return ["herdr", "pane", "send-keys", str(pane), "Enter"]


def _argvs(backend, pane):
    if backend == "wezterm":
        return send_argv, enter_argv
    if backend == "tmux":
        return tmux_send_argv, tmux_enter_argv
    if backend == "herdr":
        return herdr_send_argv, herdr_enter_argv
    raise HandoffError(f"backend '{backend}' não envia para painéis")


def _copy(text):
    """Copia para a área de transferência com a ferramenta do sistema; OSError se não há nenhuma."""
    for argv in (["clip"], ["pbcopy"], ["wl-copy"], ["xclip", "-selection", "clipboard"]):
        try:
            run_hidden(argv, input=text.encode("utf-16-le" if argv[0] == "clip" else "utf-8"), check=True)
            return
        except (OSError, subprocess.CalledProcessError):
            continue
    raise OSError("nenhuma ferramenta de área de transferência")


DIM_SPAN = re.compile(r"\x1b\[2m.*?(?=\x1b\[0m|\x1b\[22m|$)", re.M)  # texto esmaecido: a sugestão fantasma do prompt
ANSI = re.compile(r"\x1b\[[0-9;:?]*[A-Za-z]")


def strip_ghost(ansi):
    """Ecrã em texto simples sem o texto esmaecido (`\\e[2m`): a sugestão de prompt do Claude Code não é texto escrito."""
    return ANSI.sub("", DIM_SPAN.sub("", ansi))


def read_screen(backend, pane, run=run_hidden):
    """Texto do ecrã do painel (`wezterm cli get-text`, `tmux capture-pane` ou `herdr pane read`).

    No herdr lê com `--ansi` e descarta a sugestão fantasma, senão `prompt_has_text` toma-a por texto do {{userName}}.
    """
    argv = {"wezterm": ["wezterm", "cli", "get-text", "--pane-id", str(pane)],
            "herdr": ["herdr", "pane", "read", str(pane), "--source", "visible", "--ansi"]}.get(
        backend, ["tmux", "capture-pane", "-p", "-t", str(pane)])
    out = run(argv, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    return strip_ghost(out) if backend == "herdr" else out


def clear_argv(backend, pane):
    return {"herdr": ["herdr", "pane", "send-keys", str(pane), "ctrl+u"],
            "tmux": ["tmux", "send-keys", "-t", str(pane), "C-u"],
            "wezterm": ["wezterm", "cli", "send-text", "--pane-id", str(pane), "--no-paste", "\x15"]}[backend]


def send_confirmed(pane, text, text_argv, key_argv, screen, run=run_hidden, sleep=time.sleep, enter_gap=ENTER_GAP,
                   tries=ENTER_TRIES, settle=ENTER_SETTLE, clear=None):
    """Envia `text` e Enter e lê o ecrã (`screen(pane)`); se o texto continuar no prompt (Enter perdido), repete o Enter.

    Antes do Enter confirma que o texto chegou ao prompt: logo a seguir a `/clear` o Claude Code reinicia a
    sessão (hooks SessionStart) e descarta o que for escrito entretanto; nesse caso espera e reescreve.
    """
    for attempt in range(tries):
        if attempt and clear:
            run(clear(pane), check=True)
            sleep(enter_gap)
        run(text_argv(pane, text), check=True)
        sleep(enter_gap)
        if text_arrived(screen(pane), text):
            break
        sleep(settle)
    else:
        raise HandoffError(f"painel {pane}: o texto {text!r} não chegou ao prompt")
    for _ in range(tries):
        sleep(enter_gap)
        run(key_argv(pane), check=True)
        sleep(settle)
        if not prompt_has_text(screen(pane)):
            return
    raise HandoffError(f"painel {pane}: o Enter não submeteu {text!r}")


BUSY = ("esc to interrupt", "Enter to select")  # turno a correr, ou diálogo AskUserQuestion à espera (o Enter só enfileirava o /clear)
IDLE_TIMEOUT = 180.0


def wait_idle(pane, screen, sleep=time.sleep, timeout=IDLE_TIMEOUT, step=2.0):
    """Espera que o Claude Code acabe o turno (hooks Stop incluídos) antes de escrever; esgotado o tempo, segue."""
    waited = 0.0
    while waited < timeout:
        ecra = screen(pane)
        if not any(marca in ecra for marca in BUSY):
            return
        sleep(PROMPT_PASSO)
        waited += PROMPT_PASSO


def send_lines(lines, pane, text_argv, key_argv, delay=SEND_DELAY, gap=SEND_GAP, enter_gap=ENTER_GAP, run=run_hidden,
               sleep=time.sleep, inspect=None, screen=None, clear=None):
    """Espera `delay`, confere o prompt (`inspect`) e envia cada linha de `lines` com Enter, com `gap` entre elas.

    Com `screen(pane)` cada linha passa por `send_confirmed` (Enter reenviado se o texto ficar no prompt).
    """
    def line(text):
        if screen:
            send_confirmed(pane, text, text_argv, key_argv, screen, run, sleep, enter_gap, clear=clear)
            return
        run(text_argv(pane, text), check=True)
        sleep(enter_gap)
        run(key_argv(pane), check=True)

    sleep(delay)
    if screen:
        wait_idle(pane, screen, sleep)
    if inspect:
        inspect(pane)
    for n, text in enumerate(lines):
        if n:
            sleep(gap)
        line(text)


def send_comandos(linhas, pane, backend="wezterm", delay=SEND_DELAY, gap=SEND_GAP, enter_gap=ENTER_GAP, run=None, sleep=time.sleep,
                  inspect=None, confirm=False):
    """Único `send` dos handoffs: escreve `linhas` no painel (wezterm/tmux), com o ecrã lido para confirmar se `confirm`."""
    run = run or run_hidden
    text_argv, key_argv = _argvs(backend, pane)
    screen = (lambda p: read_screen(backend, p, run)) if confirm else None
    send_lines(linhas, pane, text_argv, key_argv, delay, gap, enter_gap, run, sleep, inspect, screen=screen,
               clear=(lambda p: clear_argv(backend, p)) if confirm else None)


def consume_ficheiro(path, out=print):
    """Único `consume`: imprime o ficheiro (utf-8) e só depois o apaga (se imprimir falhar, o ficheiro fica)."""
    path = Path(path)
    out(path.read_bytes().decode("utf-8"))
    path.unlink()


def launch_detached(script, args, env=None):
    """Corre `script args...` num processo separado, sem janela, para o envio só chegar depois de o turno atual acabar."""
    argv = [sys.executable, "-I", str(Path(script).resolve()), *args]
    if "--pane" in args:
        lock = Path(tempfile.gettempdir()) / f"handoff-{re.sub(r'[^A-Za-z0-9]', '_', args[args.index('--pane') + 1])}.lock"
        if lock.exists() and time.time() - lock.stat().st_mtime < LOCK_TTL:
            raise HandoffError("já há um envio em curso para este painel: handoff duplicado ignorado")
        lock.write_text(str(os.getpid()), encoding="utf-8")
    with open(SEND_LOG, "a", encoding="utf-8") as log:  # erros do envio (HandoffError) ficam aqui, não no vazio
        log.write(f"--- {time.strftime('%Y-%m-%d %H:%M:%S')} {' '.join(argv)}\n")
        log.flush()
        popen_sem_janela(argv, "grupo", stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=log,
                         close_fds=True, **({"env": env} if env is not None else {}))
    return argv
