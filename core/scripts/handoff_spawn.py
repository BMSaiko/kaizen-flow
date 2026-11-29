"""`sp-handoff.py --spawn`: um painel e uma worktree por SP, a correr `/michi --auto <slug>`.

Uso: módulo importado por sp-handoff.py (`--spawn`); sem execução direta
rc: n/a
"""
import os
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import herdr_ops  # noqa: E402
import kf_nomes  # noqa: E402
import painel_backend  # noqa: E402
import sp_leitura  # noqa: E402
from handoff_pane import (ENTER_SETTLE, ENTER_TRIES, HandoffError, _argvs, _copy, detect_backend, herdr_enter_argv,  # noqa: E402
                          prompt_has_text, read_screen, run_hidden, send_confirmed)

from sp_fila_estado import ESTADO, atualizar, guardar, registar_sessao  # noqa: E402
import contextlib
try:
    import modelos  # noqa: E402
except ImportError:  # kaizen-flow sem modelos.py: lança só `claude`
    modelos = None

MAX_SPAWN = 3
MODELOS = modelos.DEFAULT if modelos else None  # .claude/modelos.json; os testes trocam-no
PAPEL = "michi-exec"  # defeito quando o SP não tem nível
RAIZ = Path(__file__).resolve().parent.parent  # vault; os testes trocam-no
SPAWN_READY_S = 40  # espera máxima pelo prompt do Claude Code num painel novo
SPAWN_ENTER_TRIES = ENTER_TRIES
SPAWN_SETTLE = ENTER_SETTLE


def _nivel_sp(slug):
    """`michi_modelo` do SP em Doing (ou TODO) com esse slug, via `sp_leitura`; None se não houver SP ou campo."""
    if not slug:
        return None
    for pasta in ("Doing", "TODO"):
        for f in sorted((RAIZ / "knowledge" / "projects").glob(f"*/*/sp/{pasta}/{slug}.md")):
            try:
                return sp_leitura.ler(f)[0].get("michi_modelo") or None
            except OSError:
                continue
    return None


def _claude_cmd(slug=None):
    """`_claude_base` com o prefixo `env ANTHROPIC_BASE_URL=... ANTHROPIC_MODEL=...` se `KF_ENDPOINT` nomear um perfil
    de `endpoints` em modelos.json (só loopback); sem `KF_ENDPOINT`, igual ao atual. O token vem de ANTHROPIC_AUTH_TOKEN já exportado."""
    cmd = _claude_base(slug)
    nome = os.environ.get("KF_ENDPOINT")
    if not nome or modelos is None:
        return cmd
    try:
        modelo = cmd[cmd.index("--model") + 1] if "--model" in cmd else None
        env = modelos.endpoint_env(modelos.load(MODELOS), nome, modelo)
    except (modelos.ModelosError, OSError) as exc:
        print(f"aviso: endpoint '{nome}' ignorado ({exc})", file=sys.stderr)
        return cmd
    return ["env", *(f"{k}={v}" for k, v in env.items()), *cmd] if env else cmd


def _claude_base(slug=None):
    """`claude` com o modelo/effort do nível `michi_modelo` do SP (`modelos.michi`); sem SP ou nível, papel `michi-exec`.
    Sem config válida avisa e devolve só `claude`."""
    if modelos is None:
        print(f"aviso: modelos.py em falta; a lançar claude sem --model para '{PAPEL}'", file=sys.stderr)
        return ["claude"]
    try:
        nivel = _nivel_sp(slug)
        if nivel is None:
            return ["claude", *modelos.cli_args(PAPEL, MODELOS)]
        m, aviso = modelos.michi(modelos.load(MODELOS), nivel)
        if aviso:
            print(aviso, file=sys.stderr)
        return ["claude", "--model", m["model"], "--effort", m["effort"]]
    except (modelos.ModelosError, OSError, AttributeError, TypeError) as exc:
        print(f"aviso: sem modelo para '{PAPEL}' ({exc}); a lançar claude sem --model", file=sys.stderr)
        return ["claude"]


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


def _confirmar_submissao(pane, cmd, run, sleep):
    """`agent prompt` pode escrever o texto sem o submeter (Claude Code ainda a arrancar): se o prompt continuar com texto, repete o Enter."""
    for _ in range(SPAWN_ENTER_TRIES):
        sleep(SPAWN_SETTLE)
        if not prompt_has_text(read_screen("herdr", pane, run)):
            return
        run(herdr_enter_argv(pane), check=True)
    sleep(SPAWN_SETTLE)
    if prompt_has_text(read_screen("herdr", pane, run)):
        raise HandoffError(f"painel {pane}: o Enter não submeteu {cmd!r}")


def _spawn_herdr(wt, claude, cmd, run, res, sleep=time.sleep):
    """herdr: painel novo (layout do HerdrBackend), `claude` como agente e `agent prompt` com o comando; id em `res`."""
    backend = painel_backend.por_nome("herdr", run)
    ops = backend._ops
    pane = ops.painel_novo(wt, None, backend.max_panes, backend.workspace_por_projeto, os.environ.get("HERDR_PANE_ID"))
    if not pane:
        raise painel_backend.BackendError("herdr não devolveu o id do painel novo (o servidor está a correr? `herdr status`)")
    res["painel"] = pane
    ops.lancar_agente(pane, wt, claude)
    for i in range(SPAWN_READY_S):  # o herdr só deteta o agente uns segundos depois de o `claude` arrancar
        try:
            ops.prompt(pane, cmd)
            _confirmar_submissao(pane, cmd, run, sleep)
            return
        except herdr_ops.HerdrErro as exc:
            if exc.code != "agent_not_found" or i == SPAWN_READY_S - 1:
                raise HandoffError(f"painel {pane}: {exc}") from exc
        sleep(1)


def _nomear(slug, backend, res, run):
    """Nome canónico `handoff-<slug>` (sufixo se já usado) registado para o painel; título best effort. Nunca falha o spawn."""
    if not res.get("painel") or backend == "clipboard":
        return
    try:
        vivos = None
        with contextlib.suppress(Exception):
            vivos = set(painel_backend.por_nome(backend, run).listar()) or None  # lista vazia = não fiável
        nome = kf_nomes.nome_painel("handoff", slug, [e["nome"] for e in kf_nomes.listar(vivos=vivos)])
        kf_nomes.registar(nome, backend, res["painel"], res.get("worktree") or "", "handoff", slug)
        res["nome"] = nome
        with contextlib.suppress(Exception):
            painel_backend.por_nome(backend, run).titulo(res["painel"], nome)
    except (OSError, ValueError) as exc:
        print(f"aviso: painel {res['painel']} sem nome canónico ({exc})", file=sys.stderr)


def _adiado(slug, maximo):
    return {"slug": slug, "ok": False, "painel": None, "worktree": None,
            "erro": f"adiado: máximo de {maximo} painéis em simultâneo"}


def _spawn_um(slug, backend, run, sleep, res):
    """Cria a worktree e o painel de um SP e envia o `/michi --auto`; preenche `res` e levanta se algo falhar."""
    wt = run([sys.executable, "-I", str(Path(__file__).with_name("sb-worktree.py")), "ensure", slug],
             check=True, capture_output=True, text=True, encoding="utf-8").stdout.strip().splitlines()[-1]
    res["worktree"] = wt
    cmd = f"/michi --auto {slug}"
    claude = _claude_cmd(slug)
    if backend == "clipboard":
        print(f"{slug}: cd {wt} && {' '.join(claude)}  →  {cmd}")
    elif backend == "background":  # sem terminal: não há prompt a esperar, o comando corre direto em `claude -p`
        res["painel"] = _spawn_pane(backend, wt, run, (*claude, "-p", cmd))
    elif backend == "herdr":  # herdr_ops único: painel, agente e prompt sem ler o ecrã
        _spawn_herdr(wt, claude, cmd, run, res, sleep)
    else:
        res["painel"] = _spawn_pane(backend, wt, run, claude)
        _wait_prompt(backend, res["painel"], run, sleep)
        _send_line(backend, res["painel"], cmd, run, sleep)
    res["ok"] = True


def spawn(slugs, backend=None, maximo=MAX_SPAWN, run=run_hidden, sleep=time.sleep, estado_path=None, copy=None, registar=True, dry_run=False):
    """Um painel e uma worktree por SP: `sb-worktree ensure`, painel novo, `/michi --auto <slug>`, registo no estado.

    Cada SP é independente: a falha de um fica em `erro` e não pára os outros. Acima de `maximo` os SPs ficam adiados.
    Sem multiplexer (clipboard) imprime, por SP, o `cd` e o comando de retoma.
    """
    backend = backend or detect_backend()[0]
    if dry_run:  # sem efeitos: nem worktree, nem painel, nem estado
        return [{"slug": s, "ok": True, "painel": None, "worktree": None, "dry_run": True, "cmd": " ".join(_claude_cmd(s))} for s in slugs[:maximo]] + [_adiado(s, maximo) for s in slugs[maximo:]]
    estado_path = Path(estado_path or ESTADO)
    estado_path.parent.mkdir(parents=True, exist_ok=True)
    if registar and not estado_path.exists():
        guardar(estado_path, {"sessoes": {}})
    results = []
    for n, slug in enumerate(slugs):
        res = {"slug": slug, "ok": False, "painel": None, "worktree": None}
        results.append(res)
        if n >= maximo:
            res["erro"] = _adiado(slug, maximo)["erro"]
            continue
        try:
            _spawn_um(slug, backend, run, sleep, res)
        except (subprocess.CalledProcessError, OSError, HandoffError, IndexError, painel_backend.BackendError) as exc:
            res["erro"] = (getattr(exc, "stderr", None) or str(exc)).strip() or type(exc).__name__
            continue
        _nomear(slug, backend, res, run)
        if not registar:
            continue
        inicio = datetime.now(timezone.utc).isoformat(timespec="seconds")
        atualizar(estado_path, lambda e, s=slug, i=inicio, r=res: registar_sessao(e, s, i, worktree=r["worktree"], painel=r["painel"], estado="lancado"))
    if backend == "clipboard":
        ok = [r["slug"] for r in results if r["ok"]]
        if ok:
            with contextlib.suppress(OSError):
                (copy or _copy)(f"/michi --auto {ok[-1]}")
    return results
