#!/usr/bin/env python3
"""Guarda de contexto: mede o contexto da sessão e pede o handoff do /michi perto do limiar.

Só leitura sobre o transcript (lê apenas o fim do ficheiro). Nunca faz commit, nem move SPs.

Uso:
  python -I scripts/context-guard.py --transcript <caminho> [--limit N]   # imprime "<tokens> <ok|aviso|limite>"
  python -I scripts/context-guard.py --tokens <N> [--limit N | --local]  # pi: contexto já medido; --local = pi.contexto_efetivo
  python -I scripts/context-guard.py                                      # modo hook: JSON no stdin

Modo hook (eventos UserPromptSubmit, PostToolUse e Stop): recebe `session_id`, `transcript_path` e
`hook_event_name`. Limiar em `CLAUDE_CONTEXT_LIMIT` (omissão 100000); aviso a 85%.
- `aviso`: uma `systemMessage` ao utilizador, uma vez por sessão.
- `limite`: `additionalContext` curto a mandar correr, em modo automático e uma vez por sessão,
  `/sp-handoff` se a sessão trabalha num SP (correu `/michi <SP>` nela e o SP está em Doing) ou
  `/handoff` (ficheiro efémero em `handoffs/`) se é conversa livre. Um SP em Doing noutra sessão não conta.
- `Stop`: com contexto >= limite e sem handoff lançado, bloqueia o fim do turno (`decision: block`) a repetir a instrução; uma vez por turno.
Arranque do michi: `/michi ...` (exceto help) num `UserPromptSubmit` com contexto >= 40K
(`CLAUDE_MICHI_START_LIMIT`, omissão 40000) manda correr `/sp-handoff --launch --auto` sem perguntar, uma vez por sessão.
Chamadas de subagentes (payload com `agent_id`) são ignoradas: partilham o `session_id` do principal.
`/michi <caminho>.md` num `UserPromptSubmit` grava o SP em `<session_id>.sp`.
Os marcadores vivem em `%TEMP%/claude-context-guard/<session_id>.<nível>`. Qualquer erro no hook é
silencioso (exit 0): o guard nunca pode estragar um prompt.
rc: 0 ok (ou erro do hook engolido), 1 transcript sem usage
"""
import json
import os
import sys
from pathlib import Path

# argparse, re e tempfile custam ~190 ms de import: carregados só quando precisos (hook a cada tool call).

DEFAULT_LIMIT = 100_000
WARN_RATIO = 0.85
HANDOFF_RATIO = 0.725  # pi: handoff automático a 72,5 % do contexto efetivo, antes de o limite do servidor cortar a sessão
TAIL_SIZES = (64 * 1024, 1024 * 1024, 16 * 1024 * 1024)
USAGE_FIELDS = ("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens")


def _tail_lines(path, size):
    with open(path, "rb") as fh:
        total = fh.seek(0, os.SEEK_END)
        start = max(0, total - size)
        fh.seek(start)
        data = fh.read()
    lines = data.split(b"\n")
    if start > 0:
        lines = lines[1:]  # primeira linha da janela pode estar cortada
    return lines, start == 0


def _last_usage(lines):
    for raw in reversed(lines):
        try:
            d = json.loads(raw)
        except ValueError:
            continue
        if not isinstance(d, dict) or d.get("type") != "assistant" or d.get("isSidechain"):
            continue
        msg = d.get("message")
        usage = msg.get("usage") if isinstance(msg, dict) else None
        if isinstance(usage, dict):
            return sum(int(usage.get(f) or 0) for f in USAGE_FIELDS)
    return None


def context_tokens(path):
    """Tokens de contexto do último pedido do assistente (input + cache lida + cache escrita)."""
    try:
        for size in TAIL_SIZES:
            lines, whole = _tail_lines(path, size)
            tokens = _last_usage(lines)
            if tokens is not None or whole:
                return tokens
    except OSError:
        pass
    return None


def state(tokens, limit):
    if tokens >= limit:
        return "limite"
    if tokens >= limit * WARN_RATIO:
        return "aviso"
    return "ok"


def limit_from_env(env=None):
    raw = (os.environ if env is None else env).get("CLAUDE_CONTEXT_LIMIT", "")
    try:
        value = int(raw)
    except ValueError:
        return DEFAULT_LIMIT
    return value if value > 0 else DEFAULT_LIMIT


def marker_path(marker_dir, session_id, level):
    import re

    safe = re.sub(r"[^A-Za-z0-9_-]", "_", str(session_id))
    return Path(marker_dir) / f"{safe}.{level}"


def _claim(marker_dir, session_id, level):
    """True só na primeira chamada por sessão e nível."""
    path = marker_path(marker_dir, session_id, level)
    path.parent.mkdir(parents=True, exist_ok=True)
    try:
        with open(path, "x"):
            return True
    except FileExistsError:
        return False


MICHI_PATTERN = r"^\s*/michi\s+(\S.*\.md)\s*$"


def bind_sp(marker_dir, session_id, prompt):
    """Liga a sessão ao SP quando o prompt é `/michi <caminho>.md` (marcador `<session_id>.sp`)."""
    if not isinstance(prompt, str) or "/michi" not in prompt.lower():
        return
    import re

    match = re.match(MICHI_PATTERN, prompt.strip().strip('"'), re.IGNORECASE)
    if not match:
        return
    path = marker_path(marker_dir, session_id, "sp")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(match.group(1).strip('"'), encoding="utf-8")


def _bound_sp_doing(marker_dir, session_id):
    """Caminho do SP desta sessão se o marcador existe e o SP continua em Doing; senão None."""
    try:
        sp = marker_path(marker_dir, session_id, "sp").read_text(encoding="utf-8").strip()
        head = Path(sp).read_text(encoding="utf-8")
    except OSError:
        return None
    status = ""
    for line in head.splitlines()[1:40]:
        if line.strip() == "---":
            break
        if line.startswith("status:"):
            status = line.split(":", 1)[1].strip().lower()
    return sp if status == "doing" else None


def _k(n):
    return f"{n // 1000}K"


START_LIMIT = 40_000
MICHI_START = r"^\s*/michi(?:\s+(\S.*?))?\s*$"


def start_limit_from_env(env=None):
    raw = (os.environ if env is None else env).get("CLAUDE_MICHI_START_LIMIT", "")
    try:
        value = int(raw)
    except ValueError:
        return START_LIMIT
    return value if value > 0 else START_LIMIT


def michi_start(marker_dir, session_id, payload, tokens, env=None):
    """Arranque do /michi numa sessão já cheia (>= 40K): handoff automático e sessão nova, sem perguntar."""
    prompt = payload.get("prompt")
    if payload.get("hook_event_name") != "UserPromptSubmit" or not isinstance(prompt, str):
        return None
    import re

    match = re.match(MICHI_START, prompt.strip(), re.IGNORECASE)
    if not match or (match.group(1) or "").lower() in ("help", "--help", "-h", "?"):
        return None
    limit = start_limit_from_env(env)
    if tokens < limit or not _claim(marker_dir, session_id, "arranque"):
        return None
    target = match.group(1) or "o SP indicado"
    text = (f"[context-guard] /michi arrancou com contexto {_k(tokens)} >= {_k(limit)}. Não comeces o ciclo aqui: "
            f"corre já /sp-handoff em modo automático sem perguntar (`sp-handoff.py --launch <SP> --auto`, SP: "
            f"{target}) para retomar numa sessão nova. Se ainda não há SP em Doing, passa-o a Doing primeiro. "
            "Não repitas este aviso.")
    return {"hookSpecificOutput": {"hookEventName": "UserPromptSubmit", "additionalContext": text}}


def _default_marker_dir():
    import tempfile

    return Path(tempfile.gettempdir()) / "claude-context-guard"


def hook(payload, env=None, marker_dir=None):
    session_id = payload.get("session_id")
    transcript = payload.get("transcript_path")
    if not session_id or not transcript or payload.get("agent_id"):
        return None  # subagente: o aviso gastaria o marcador da sessão e não chegaria ao modelo principal
    marker_dir = marker_dir or _default_marker_dir()
    if payload.get("hook_event_name") == "UserPromptSubmit":
        bind_sp(marker_dir, session_id, payload.get("prompt"))
    tokens = context_tokens(transcript)
    if tokens is None:
        return None
    started = michi_start(marker_dir, session_id, payload, tokens, env)
    if started:
        return started
    limit = limit_from_env(env)
    loops = []
    if payload.get("hook_event_name") == "Stop":
        return _stop(payload, marker_dir, env, session_id, (tokens, limit, transcript))
    if tokens >= min(limit, LOOP_LIMIT) * WARN_RATIO:  # loop ativo: o teto é sempre o dos loops (100K), o contexto longo gasta a cache
        loops = _loops_ativos(marker_dir, env, session_id)
        if loops:
            limit = min(limit, LOOP_LIMIT)
    level = state(tokens, limit)
    if level == "ok":
        return None
    if level == "aviso":
        if not _claim(marker_dir, session_id, "aviso"):
            return None
        return {"systemMessage": f"[context-guard] contexto em {_k(tokens)} de {_k(limit)}: handoff perto."}
    if not _claim(marker_dir, session_id, "limite"):
        return None
    event = payload.get("hook_event_name") or "UserPromptSubmit"
    text = _limite_loop(tokens, limit, loops) if loops else _limite_texto(tokens, limit, _bound_sp_doing(marker_dir, session_id))
    return {"hookSpecificOutput": {"hookEventName": event, "additionalContext": text}}


HANDOFF_FEITO = ("handoff.py", "--launch")


def _handoff_feito(transcript):
    """True se o fim do transcript já tem o lançamento do handoff (`handoff.py`/`sp-handoff.py ... --launch`)."""
    try:
        lines, _ = _tail_lines(transcript, TAIL_SIZES[1])
    except OSError:
        return False
    for raw in lines:
        if b"handoff.py" not in raw or b"--launch" not in raw or b'"tool_use"' not in raw:
            continue  # o texto injetado pelo guard também cita o comando: só conta uma chamada de ferramenta
        try:
            content = json.loads(raw).get("message", {}).get("content")
        except (ValueError, AttributeError):
            continue
        for block in content if isinstance(content, list) else []:
            cmd = (block.get("input") or {}).get("command") if isinstance(block, dict) and block.get("type") == "tool_use" else None
            if isinstance(cmd, str) and "handoff.py" in cmd and "--launch" in cmd:
                return True
    return False


def _stop(payload, marker_dir, env, session_id, medida):
    """Fim de turno com contexto >= limite e sem handoff lançado: bloqueia uma vez por turno (`stop_hook_active` evita ciclos)."""
    if payload.get("stop_hook_active"):
        return None
    tokens, limit, transcript = medida
    loops = _loops_ativos(marker_dir, env, session_id) if tokens >= min(limit, LOOP_LIMIT) * WARN_RATIO else []
    if loops:
        limit = min(limit, LOOP_LIMIT)
    if tokens < limit or _handoff_feito(transcript):
        return None
    text = _limite_loop(tokens, limit, loops) if loops else _limite_texto(tokens, limit, _bound_sp_doing(marker_dir, session_id))
    return {"decision": "block", "reason": text.replace(" Não repitas este aviso.", "")}


LOOP_LIMIT = 100_000  # teto de contexto dos loops (ronda, manutencao, derivadas); a partir daqui o loop passa à sessão nova


def _loops_ativos(marker_dir, env=None, session_id=None):
    """Nomes dos loops ativos de que esta sessão é dona (`loop_estado.py`); nunca levanta. Com `env` sem SB_LOOPS_DIR (testes) não lê o estado real."""
    try:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import loop_estado

        base = None
        if env is not None:
            base = env.get("SB_LOOPS_DIR") or Path(marker_dir) / "sem-loops"
        return [d["skill"] for d in loop_estado.ativos(base, session_id=session_id)]
    except Exception:  # noqa: BLE001 — o guard nunca estraga um prompt
        return []


def _limite_loop(tokens, limit, loops):
    nome = loops[0]
    return (f"[context-guard] Contexto {_k(tokens)} >= limite {_k(limit)} com o loop /{nome} ativo. Acaba a ação em curso "
            f"(nunca a meio de uma edição ou teste) e passa o loop à sessão nova com a skill ronda-handoff "
            f"(`ronda_handoff.py --loop {nome}`, em modo automático, sem perguntar). Num loop só este handoff vale. "
            "Não repitas este aviso.")


def _limite_texto(tokens, limit, sp):
    if sp:
        action = (f"corre `/reflect fase {Path(sp).stem}` e só depois /sp-handoff em modo automático:\n"
                  f"sem perguntar, com `sp-handoff.py --launch {sp} --auto` (num SP, só sp-handoff; sem a linha Reflect da fase recusa).")
    else:
        action = ("corre /handoff em modo automático:\nsem perguntar, escreve o handoff e lança-o com "
                  "`handoff.py --launch <ficheiro> --auto`.")
    return (f"[context-guard] Contexto {_k(tokens)} >= limite {_k(limit)}. Acaba o passo em curso (nunca a meio de "
            f"uma edição ou teste) e {action} Não repitas este aviso.")


def _medir_tokens(args):
    """`--tokens N [--limit N | --local]`: estado de um contexto já medido (extensão do pi); --local usa `pi.contexto_efetivo`."""
    limit = args.limit if args.limit and args.limit > 0 else None
    if limit is None and args.local:
        sys.path.insert(0, str(Path(__file__).resolve().parent))  # `python -I` não põe a pasta do script no path
        import modelos

        try:
            data = modelos.load(os.environ.get("KF_MODELOS_JSON") or modelos.DEFAULT)
            limit = modelos.contexto_efetivo(data)
        except modelos.ModelosError as exc:
            print(f"erro: {exc}", file=sys.stderr)
            return 2
    limit = limit or limit_from_env()
    if args.handoff:
        print(f"{args.tokens} {'handoff' if args.tokens >= limit * HANDOFF_RATIO else 'ok'}")
        return 0
    print(f"{args.tokens} {state(args.tokens, limit)}")
    return 0


def main(argv=None):
    if argv is None:
        argv = sys.argv[1:]
    args = None
    if argv:  # caminho quente (hook) não tem argumentos: sem argparse
        import argparse

        ap = argparse.ArgumentParser(description="Guarda de contexto do Claude Code")
        ap.add_argument("--transcript", help="transcript (.jsonl) a medir")
        ap.add_argument("--limit", type=int, help="limiar em tokens (omissão: CLAUDE_CONTEXT_LIMIT ou 100000)")
        ap.add_argument("--tokens", type=int, help="tokens já medidos (pi): dispensa o transcript")
        ap.add_argument("--local", action="store_true", help="limiar = pi.contexto_efetivo de modelos.json (KF_MODELOS_JSON)")
        ap.add_argument("--handoff", action="store_true", help="com --tokens: devolve `handoff` a partir de 72,5 %% do limite (pi), senão `ok`")
        args = ap.parse_args(argv)
    if args and args.tokens is not None:
        return _medir_tokens(args)
    if args and args.transcript:
        tokens = context_tokens(args.transcript)
        if tokens is None:
            print("sem usage no transcript", file=sys.stderr)
            return 1
        limit = args.limit if args.limit and args.limit > 0 else limit_from_env()
        print(f"{tokens} {state(tokens, limit)}")
        return 0
    try:
        out = hook(json.loads(sys.stdin.read() or "{}"))
    except Exception:
        return 0
    if out:
        print(json.dumps(out))
    return 0


if __name__ == "__main__":
    sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
    import kf_shim
    _rc = kf_shim.delegar("context-guard", so_se=kf_shim.sem_args)
    if _rc is not None:
        sys.exit(_rc)
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    sys.exit(main())
