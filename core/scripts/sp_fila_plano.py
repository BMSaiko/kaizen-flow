"""Sp-fila: elegibilidade, ordem da fila (plan), limites e orçamento.

Uso: módulo importado por sp-fila.py; sem execução direta
rc: n/a
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kaizen_engine  # noqa: E402
import kf_git  # noqa: E402
import kf_ponte  # noqa: E402
import sp_aprovacao  # noqa: E402
import sp_indice  # noqa: E402
from sp_fila_estado import USER, run_hidden

sp_list = kaizen_engine.load("sp-list")


def load(root, project=None):
    """[(Sp, frontmatter)] de todos os SPs (incluindo Done, para saber as dependências cumpridas)."""
    items = []
    for sp in sp_list.collect(root, include_done=True):
        if project and sp.project != project:
            continue
        fm = sp_indice.frontmatter(sp.path)
        items.append((sp, fm))
    return items


def aplicar_master(items, run=run_hidden):
    """Põe em cada `sp.status` a pasta onde o SP está em master (`git ls-tree`), não a do disco da worktree onde corre.
    Fora de um repo, sem master ou SP ausente de master: mantém o estado do disco."""
    por_dir = {}
    for sp, _ in items:
        d = sp.path.parent.parent
        if d not in por_dir:
            r = kf_git.run(d, "ls-tree", "-r", "--name-only", "master", "--", ".", run=run)
            por_dir[d] = {}
            if r.returncode == 0:
                for linha in (r.stdout or "").splitlines():
                    pasta, _, nome = linha.strip().partition("/")
                    if pasta in ("TODO", "Doing", "Done") and nome:
                        por_dir[d][nome.rpartition("/")[2]] = pasta
        pasta = por_dir[d].get(sp.path.name)
        if pasta:
            sp.status = pasta
    return items


def autorizacao(fm):
    """Motivo de exclusão por autorizações insuficientes, ou ''."""
    commit, push, pr = (fm.get(k, "") for k in ("commit", "push", "pr"))
    if push == "pergunta" or pr == "pergunta":
        return f"autorização insuficiente (push/pr «pergunta» precisa do {USER})"
    if push == "auto" and commit == "nunca":
        return "autorização insuficiente (push auto com commit nunca)"
    if pr == "auto" and push != "auto":
        return "autorização insuficiente (pr auto sem push auto)"
    return ""


def estatico(sp, fm):
    if sp.status == "Doing":
        return "já em Doing"
    if sp.kind == "program":
        return "programa (SP-mãe, só agrupador)"
    if fm.get("modo") != "auto":
        return f"modo {fm.get('modo') or 'em falta'} (só `modo: auto`)"
    if "gates" not in fm:
        return "sem gates no frontmatter"
    if sp_aprovacao.por_aprovar(fm):
        return f"por aprovar (sp-resumo.py {sp.slug}, e com o «sim» do {USER}: sp-aprovar.py {sp.slug})"
    return autorizacao(fm)


def descendentes(items, mae):
    """Slugs dos SPs na árvore de `mae` (netos incluídos, sem a própria mãe)."""
    arvore, novos = set(), {mae}
    while novos:
        novos = {sp.slug for sp, _ in items if sp.parent in novos and sp.slug not in arvore and sp.slug != mae}
        arvore |= novos
    return arvore


def plan(items, maximo=None, so=None, por_commitar=()):
    """(fila ordenada, [(slug, motivo)]). Com `KF_RS=sp-fila` delega no `kf sp-fila plano`; sem binário ou em erro, Python puro."""
    r = kf_ponte.chamar(["sp-fila", "plano"], {
        "items": [_item_json(sp, fm) for sp, fm in items], "maximo": maximo,
        "so": None if so is None else sorted(so), "por_commitar": sorted(por_commitar), "user": USER})
    if r is not None:
        por_slug = {sp.slug: sp for sp, _ in items}
        if all(s in por_slug for s in r.get("fila", [])):
            return [por_slug[s] for s in r["fila"]], [tuple(e) for e in r["excluidos"]]
    return _plan_py(items, maximo, so, por_commitar)


def _item_json(sp, fm):
    """Item da fronteira JSON v1 (`docs/sp-fila-contrato.md`); `por_aprovar` e datas calculados aqui."""
    return {"slug": sp.slug, "project": sp.project, "priority": sp.priority,
            "created": sp.created.isoformat() if sp.created else None, "status": sp.status, "kind": sp.kind,
            "parent": sp.parent, "depends_on": list(sp.depends_on), "arquivo": sp.path.name,
            "por_aprovar": bool(sp_aprovacao.por_aprovar(fm)),
            "fm": {"modo": fm.get("modo"), "gates": "gates" in fm, "commit": fm.get("commit", ""),
                   "push": fm.get("push", ""), "pr": fm.get("pr", "")}}


def _plan_py(items, maximo=None, so=None, por_commitar=()):
    """Implementação Python pura de `plan` (função pura, sem FS). `so`: só estes slugs são candidatos; `por_commitar`: slugs fora do HEAD."""
    done = {sp.slug for sp, _ in items if sp.status == "Done"}
    excluidos, cand = [], {}
    for sp, fm in items:
        if sp.status == "Done" or (so is not None and sp.slug not in so):
            continue
        why = estatico(sp, fm) or (f"por commitar (SP fora do HEAD; a worktree nasceria sem ele): git add {sp.path.name} && git commit, em master, e repetir" if sp.slug in por_commitar else "")
        if why:
            excluidos.append((sp.slug, why))
        else:
            cand[sp.slug] = sp

    def chave(sp):
        return (sp.priority, sp.created is None, sp.created or sp_list.date.min, sp.slug)

    fila, feitos = [], set(done)
    while True:
        prontos = [sp for sp in cand.values() if sp.slug not in feitos and all(d in feitos for d in sp.depends_on)]
        if not prontos:
            break
        sp = min(prontos, key=chave)
        fila.append(sp)
        feitos.add(sp.slug)

    excluidos += _motivos_resto({s: sp for s, sp in cand.items() if s not in feitos}, feitos)
    return (fila[:maximo] if maximo else fila), sorted(excluidos)


def _motivos_resto(resto, feitos):
    """[(slug, motivo)] dos candidatos que não entraram na fila: dependência em falta (direta ou herdada) ou ciclo."""
    excluidos = []
    bloqueados = {s: [d for d in sp.depends_on if d not in feitos and d not in resto] for s, sp in resto.items()}
    bloqueados = {s: ds for s, ds in bloqueados.items() if ds}
    mudou = True
    while mudou:
        mudou = False
        for s, sp in resto.items():
            if s not in bloqueados and (ds := [d for d in sp.depends_on if d in bloqueados]):
                bloqueados[s], mudou = ds, True
    for s in sorted(resto):
        if s in bloqueados:
            excluidos.append((s, f"dependência em falta ({', '.join(bloqueados[s])})"))
        else:
            excluidos.append((s, "ciclo de dependências"))
    return excluidos


def falhas(estado):
    """Motivo para parar por falhas seguidas, ou None (vale também no modo paralelo). Delega no `kf` com `KF_RS=sp-fila`."""
    r = kf_ponte.chamar(["sp-fila", "limite"], {"estado": estado, "modo": "falhas"})
    if r is not None and "motivo" in r:
        return r["motivo"]
    return _falhas_py(estado)


def _falhas_py(estado):
    teto = estado.get("max_falhas")
    if teto and estado.get("seguidas", 0) >= teto:
        return f"{estado['seguidas']} falhas seguidas (máximo {teto})"
    return None


def limite_paralelo(estado, agora):
    """Motivo para parar no modo paralelo: falhas seguidas, `max` só se passado explicitamente (None = sem máximo) e hora limite; sem orçamento.
    Delega no `kf` com `KF_RS=sp-fila` (`agora` ISO injetado)."""
    r = kf_ponte.chamar(["sp-fila", "limite"], {"estado": estado, "modo": "paralelo", "agora": agora.isoformat()})
    if r is not None and "motivo" in r:
        return r["motivo"]
    return _limite_paralelo_py(estado, agora)


def _limite_paralelo_py(estado, agora):
    if motivo := _falhas_py(estado):
        return motivo
    maximo = estado.get("max")
    if maximo is not None and len(estado["feitos"]) + len(estado["falhados"]) + len(estado.get("sessoes", {})) >= maximo:
        return f"atingido o máximo de {maximo} SPs"
    if estado.get("ate"):
        h, m = (int(x) for x in estado["ate"].split(":"))
        if (agora.hour, agora.minute) >= (h, m):
            return f"atingida a hora limite {estado['ate']}"
    return None


def render_plan(fila, excluidos):
    linhas = ["Ordem de execução:"]
    linhas += [f"  {i}. {sp.slug} ({sp.project}, {sp.priority}, {sp.created or '?'})" for i, sp in enumerate(fila, 1)] or ["  (vazia)"]
    linhas.append("Excluídos:")
    linhas += [f"  - {slug}: {why}" for slug, why in excluidos] or ["  (nenhum)"]
    return "\n".join(linhas)


def sem_commit(items, run=run_hidden):
    """Slugs dos SPs cujo ficheiro não está no HEAD do repo (só leitura). Sem git ou fora de um repo: nenhum."""
    fora = set()
    por_dir = {}  # uma chamada git por diretório, não por SP
    for sp, _ in items:
        if sp.status == "Done":
            continue
        d = sp.path.parent
        if d not in por_dir:
            por_dir[d] = kf_git.ficheiros_em_head(d, run=run)
        em_head = por_dir[d]
        if em_head is not None and sp.path.name not in em_head:
            fora.add(sp.slug)
    return fora
