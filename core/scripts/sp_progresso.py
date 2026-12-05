"""Ficheiro do SP no /sp-handoff: resolver o SP em Doing, registar `## Progresso` e sincronizar o SP-mãe.

Uso: módulo importado pelo handoff Python que resta; sem execução direta
rc: n/a
"""
import re
import sys
from typing import Any
from datetime import date, datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
import kaizen_engine  # noqa: E402
from handoff_pane import HandoffError  # noqa: E402

sp_list = kaizen_engine.load("sp-list")

UPDATED_RE = re.compile(r"^updated:.*$")
MAX_BODY_LINES = 45
SP_SECTION_RE = re.compile(r"^#{1,6}\s*(?:\d+\.\s*)?(role|context|objective|success criteria|constraints|seams|steps|done-when)", re.I)


def worktree_agent() -> str | None:
    """Nome do agente (branch `agent/<nome>`) se o cwd é uma worktree; None no checkout principal."""
    if not Path(__file__).with_name("sb-agent.py").is_file():
        return None
    mod = kaizen_engine.load("sb-agent")
    try:
        agent = mod.current_agent(Path.cwd())
        return str(agent) if agent else None
    except (mod.SbAgentError, OSError):
        return None


def _agent_claims(agent: str | None = None) -> set[str] | None:
    """Slugs reclamados pelo agente deste worktree; None fora de worktrees (comportamento original)."""
    agent = agent or worktree_agent()
    if not agent:
        return None
    mod = kaizen_engine.load("sb-agent")
    try:
        return set(mod.claims_of(Path.cwd(), agent))
    except (mod.SbAgentError, OSError):
        return set()


def _of_agent(sps: Any, agent: str | None) -> list[Any]:
    """SPs em Doing/TODO da worktree: o slug do `kf sb-worktree` é o do SP, truncado (≤31 caracteres)."""
    if not agent:
        return []
    return [sp for sp in sps if sp.status in ("Doing", "TODO") and sp.slug.startswith(agent)]


def _unique(cands: list[Any], what: str) -> Path:
    if len(cands) > 1:
        raise HandoffError(f"vários SPs {what}, indicar o slug:\n" + "\n".join(f"  {sp.slug} ({sp.project})" for sp in cands))
    return Path(cands[0].path.resolve())


def resolve(root: Any, slug: str | None = None, mine: Any = None, agent: str | None = None) -> Path:
    sps = sp_list.collect(root, include_done=True)
    if slug:
        kids = [sp for sp in sps if sp.parent == slug]
        if kids and not any(sp.slug == slug and sp.status == "Doing" for sp in sps):
            doing = [sp for sp in kids if sp.status == "Doing"] or _of_agent(kids, agent)
            if not doing:
                raise HandoffError(f"programa '{slug}': nenhum filho em Doing")
            if len(doing) > 1:
                raise HandoffError("vários filhos em Doing, indicar o slug:\n" + "\n".join(f"  {sp.slug}" for sp in doing))
            return Path(doing[0].path.resolve())
        matches = [sp for sp in sps if sp.slug == slug]
        if not matches:
            raise HandoffError(f"SP '{slug}' não encontrado")
        doing = [sp for sp in matches if sp.status in ("Doing", "TODO")]  # TODO: o michi da sessão nova move-o para Doing
        if not doing:
            raise HandoffError(f"SP '{slug}' não está em TODO nem Doing (está em {matches[0].status})")
        if len(doing) > 1:
            raise HandoffError("slug em vários projetos: " + ", ".join(f"{sp.slug} ({sp.project})" for sp in doing))
        return Path(doing[0].path.resolve())
    doing = [sp for sp in sps if sp.status == "Doing" and (mine is None or sp.slug in mine)]
    if doing:
        return _unique(doing, "em Doing")
    own = _of_agent(sps, agent)  # worktree do kf sb-worktree: sem claims, o SP vem do nome da branch
    if own:
        return _unique([sp for sp in own if sp.status == "Doing"] or own, f"da worktree '{agent}'")
    raise HandoffError("nenhum SP em Doing" + (f" reclamado por este agente nem com slug '{agent}*'" if agent
                                              else " reclamado por este agente" if mine is not None else ""))


def check_delta(body: str) -> None:
    """O handoff só leva o delta: ≤MAX_BODY_LINES linhas e sem repetir secções 1-8 do SP."""
    lines = body.splitlines()
    while lines and not lines[-1].strip():
        lines.pop()
    if len(lines) > MAX_BODY_LINES:
        raise HandoffError(f"handoff com {len(lines)} linhas (máx {MAX_BODY_LINES}): só o delta (próximo passo, ficheiros, decisões novas)")
    dup = next((l for l in lines if SP_SECTION_RE.match(l)), None)
    if dup:
        raise HandoffError(f"handoff repete uma secção do SP ({dup.strip()!r}): apontar para o SP em vez de copiar")


def write(path: Any, progress: str, today: str | None = None) -> None:
    check_delta(progress)
    path = Path(path)
    raw = path.read_bytes().decode("utf-8")
    eol = "\r\n" if "\r\n" in raw else "\n"
    lines = raw.splitlines(keepends=True)
    if not lines or lines[0].strip() != "---":
        raise HandoffError("SP sem frontmatter")
    end = next((i for i in range(1, len(lines)) if lines[i].strip() == "---"), None)
    if end is None:
        raise HandoffError("frontmatter sem fecho")
    stamp = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    for i in range(1, end):
        if UPDATED_RE.match(lines[i]):
            lines[i] = f"updated: {stamp}{eol}"
            break
    else:
        raise HandoffError("frontmatter sem updated")

    heading = f"## Progresso (sessão {today or date.today().isoformat()})"
    body = progress.replace("\r\n", "\n").strip("\n").replace("\n", eol)
    section = [f"{heading}{eol}", eol, f"{body}{eol}"]

    start = next((i for i in range(end + 1, len(lines)) if lines[i].rstrip("\r\n") == heading), None)
    if start is None:
        if lines and not lines[-1].endswith("\n"):
            lines[-1] += eol
        tail = [] if lines[-1].strip() == "" else [eol]
        lines += tail + section
    else:
        stop = next((i for i in range(start + 1, len(lines)) if lines[i].startswith("## ")), len(lines))
        keep_gap = [eol] if stop < len(lines) else []
        previous = lines[start + 1:stop]
        while previous and not previous[-1].strip():
            previous.pop()
        rounds = 2 + sum(1 for l in previous if l.startswith("### Ronda "))
        lines[start:stop] = [f"{heading}{eol}"] + previous + [eol, f"### Ronda {rounds}{eol}", eol, f"{body}{eol}"] + keep_gap
    path.write_bytes("".join(lines).encode("utf-8"))


def sync_program(root: Any, child_path: Any) -> str | None:
    """Escreve o estado (pasta) do filho no SP-mãe e devolve a linha do próximo elegível; None se não há mãe."""
    result = sync_program_ready(root, child_path)
    return result[1] if result else None


def sync_program_ready(root: Any, child_path: Any) -> tuple[Any, str] | None:
    """Como `sync_program`, mas devolve (próximo elegível ou None, linha); None se não há mãe."""
    child_path = Path(child_path).resolve()
    sps = sp_list.collect(root, include_done=True)
    child = next((sp for sp in sps if sp.path.resolve() == child_path), None)
    if child is None or not child.parent:
        return None
    mother = next((sp for sp in sps if sp.project == child.project and sp.slug == child.parent), None)
    if mother is None:
        raise HandoffError(f"SP-mãe '{child.parent}' não encontrado em {child.project}")
    raw = mother.path.read_bytes().decode("utf-8")
    eol = "\r\n" if "\r\n" in raw else "\n"
    lines = raw.splitlines(keepends=True)
    item = next((i for i, line in enumerate(lines) if line.rstrip("\r\n").strip() == f"- slug: {child.slug}"), None)
    if item is not None:
        for i in range(item + 1, len(lines)):
            if lines[i].lstrip().startswith("- ") or not lines[i].startswith(" "):
                break
            if lines[i].strip().startswith("state:"):
                lines[i] = f"{lines[i][:len(lines[i]) - len(lines[i].lstrip())]}state: {child.status}{eol}"
                break
        mother.path.write_bytes("".join(lines).encode("utf-8"))

    groups, _ = sp_list.build_tree(sps)
    kids = next(kids for m, kids in groups if m.slug == mother.slug and m.project == mother.project)
    if kids and all(sp.status == "Done" for sp, _ in kids) and mother.status != "Done":
        return None, (f"programa completo: {mother.slug}; fechar com: "
                      f"kf sp-move --project {mother.project} {mother.slug} done")
    todo = [(sp, unmet) for sp, unmet in kids if sp.status == "TODO"]
    ready = next((sp for sp, unmet in todo if not unmet), None)
    if ready:
        return ready, f"próximo elegível: {ready.slug}"
    waiting = ", ".join(f"{sp.slug} aguarda: {', '.join(unmet)}" for sp, unmet in todo)
    return None, (f"próximo elegível: nenhum ({waiting})" if waiting else "próximo elegível: nenhum")


def require_doing(path: Any) -> None:
    status = sp_list.parse_frontmatter(Path(path).read_text(encoding="utf-8")).get("status", "")
    if status.lower() not in ("doing", "todo"):
        raise HandoffError(f"modo automático só com SP em TODO ou Doing (este está em {status or 'estado desconhecido'})")


FASE_RE = re.compile(r"^\s*(?:[-*]\s*)?fase\s*:\s*([\w-]+)", re.I | re.M)


def _seccao(texto: str, titulo: str) -> str:
    """Corpo das secções `## <titulo>...` (título por prefixo, pode haver várias), sem os cabeçalhos."""
    partes: list[str] = []
    dentro = False
    for linha in texto.splitlines():
        if linha.startswith("## "):
            dentro = linha[3:].strip().lower().startswith(titulo.lower())
            continue
        if dentro:
            partes.append(linha)
    return "\n".join(partes)


def fase_corrente(texto: str, extra: str = "") -> str | None:
    """Fase michi corrente: última linha `Fase: <nome>` de `extra` (corpo do progresso) ou de `## Progresso`; None se não há."""
    for fonte in (extra, _seccao(texto, "Progresso")):
        achados = FASE_RE.findall(fonte or "")
        if achados:
            return str(achados[-1]).lower()
    return None


def tem_reflect(texto: str, fase: str) -> bool:
    """True se `## Reflect` tem uma linha `Reflect <fase>: ...` (patch ou «sem patch»)."""
    padrao = re.compile(rf"^\s*(?:[-*]\s*)?reflect\s+{re.escape(fase)}\s*:\s*\S", re.I | re.M)
    return bool(padrao.search(_seccao(texto, "Reflect")))


def exigir_reflect(path: Any, fase: str | None = None, extra: str = "") -> str | None:
    """Recusa (HandoffError) se a fase corrente não tem linha em `## Reflect` do SP. Sem fase conhecida não há o que exigir."""
    texto = Path(path).read_text(encoding="utf-8")
    fase = (fase or fase_corrente(texto, extra) or "").lower() or None
    if fase and not tem_reflect(texto, fase):
        raise HandoffError(f"falta Reflect da fase {fase}: correr /reflect fase {Path(path).stem}")
    return fase


def registar_excecao_reflect(path: Any, motivo: str = "--sem-reflect pedido pelo user", today: str | None = None) -> None:
    """Regista em `## Progresso` (sessão de hoje, sem apagar o que lá está) que o handoff avançou sem Reflect de fase."""
    path = Path(path)
    heading = f"## Progresso (sessão {today or date.today().isoformat()})"
    linha = f"- exceção: handoff sem Reflect de fase ({motivo})."
    texto = path.read_bytes().decode("utf-8")
    eol = "\r\n" if "\r\n" in texto else "\n"
    linhas = texto.split(eol)
    if heading in linhas:
        ini = linhas.index(heading)
        fim = next((k for k in range(ini + 1, len(linhas)) if linhas[k].startswith("## ")), len(linhas))
        while fim > ini + 1 and linhas[fim - 1].strip() == "":
            fim -= 1
        linhas.insert(fim, linha)
        path.write_bytes(eol.join(linhas).encode("utf-8"))
    else:
        write(path, linha, today=today)
