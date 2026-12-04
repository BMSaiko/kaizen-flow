#!/usr/bin/env python3
"""Cria um Super Prompt vazio (frontmatter + 8 secções) em <projeto>/sp/TODO/.

As secções ficam vazias de propósito: `sp-validate.py` aponta o que falta preencher.
Recusa slug já existente no projeto (em qualquer pasta) e projeto inexistente.
Nunca faz commit.

Uso:
  python -I scripts/sp-new.py --project <nome> --slug <slug> --priority P1|P2|P3 [--modo auto|manual] [--michi simples|default|complexo|critico] [--commit|--push|--pr auto|pergunta|nunca] [--permissoes all|nenhuma|commit,push,pr,merge] [--restricoes "<texto>"] [--gate "<cmd>" ...] [--prova "<cmd>"] [--permitir "<cmd>" ...] [--decisao "<texto>" ...] [--ui] [--origem <veredicto:id|auditar:slug>] [--parent <slug>] [--depends-on <slug> ...]
  python -I scripts/sp-new.py --project <nome> --program <slug> --children a,b@complexo:a,c:a+b --priority P1|P2|P3

`--parent <mãe>` exige que a mãe seja `kind: program` e acrescenta o filho a `children:` dela (depends_on, `state: TODO`, sem duplicar).
`--program` cria o SP-mãe (`kind: program`, `children:`) e os filhos (`parent`, `depends_on`) em sp/TODO/.
Em `--children`, `b@complexo` fixa o `michi_modelo` do filho (simples|default|complexo|critico); `b:a` = b depende de a; `c:a+b` = c depende de a e b. Valida tudo antes de escrever.
rc: 0 criado, 1 erro
"""
import os
import argparse
import re
import sys
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
import kaizen_config  # noqa: E402
import kaizen_engine  # noqa: E402
import kf_git  # noqa: E402


NIVEIS = ("simples", "default", "complexo", "critico")
CONFIG_REPO = Path(os.path.abspath(__file__)).parent.parent  # raiz com kaizen.config.json (testes fazem monkeypatch)


def _modelo_sp_autor():
    """ID do modelo do papel `sp-autor`, ou aviso se modelos.py/config faltar."""
    try:
        import modelos
        return modelos.papel(modelos.load(), "sp-autor")["model"]
    except Exception as exc:  # noqa: BLE001
        return f"desconhecido ({type(exc).__name__})"

sp_list = kaizen_engine.load("sp-list")

sp_gates = kaizen_engine.load("sp-gates")
sp_escalao = kaizen_engine.load("sp-escalao")

SECTIONS = (
    "1. Role", "2. Context", "3. Objective (single sentence)", "4. Success criteria (verifiable)",
    "5. Constraints / invariants", "6. Seams (public interfaces to test / change)",
    "7. Steps (numbered, ordered)", "8. Done-when",
)
SLUG_RE = re.compile(r"^[a-z0-9][a-z0-9-]*$")
DATE_TAIL = re.compile(r"-\d{4}-\d{2}-\d{2}$")


def full_slug(project, name, today):
    """Slug `<projeto>-<nome>-AAAA-MM-DD`; idempotente (não repete projeto nem data já presentes).

    Projeto que não serve de prefixo de slug (p.ex. `_default`, a pasta que o `kaizen init` cria) não é prefixado.
    """
    if not name:
        return name
    if not DATE_TAIL.search(name):
        name = f"{name}-{today.isoformat()}"
    if SLUG_RE.fullmatch(project) and not name.startswith(project + "-"):
        name = f"{project}-{name}"
    return name


AUTH_VALUES = ("auto", "pergunta", "nunca")
PERFIS = ("cauteloso", "normal", "autonomo")
PARAR_SE = ("gate-falha", "ambiguidade", "ficheiro-fora-de-escopo", "custo")


class SpNewError(Exception):
    pass


def autorizacoes_por_destino(project):
    """Autorizações por defeito (commit/push/pr/merge) do destino do `project`, da tabela de kaizen_config."""
    return kaizen_config.autorizacoes(CONFIG_REPO, project)


PERMISSOES = ("commit", "push", "pr", "merge")


def permissoes_para_auth(selecao):
    """Seleção do AskUserQuestion multiSelect (`all` ou `commit,push,...`; `nenhuma`) → commit/push/pr/merge auto|nunca."""
    itens = {s.strip().lower() for s in (selecao or "").split(",") if s.strip()}
    if not itens:
        raise SpNewError("--permissoes vazio (all|nenhuma|commit,push,pr,merge)")
    invalidos = itens - set(PERMISSOES) - {"all", "nenhuma"}
    if invalidos:
        raise SpNewError(f"--permissoes inválido: {', '.join(sorted(invalidos))} (all|nenhuma|{','.join(PERMISSOES)})")
    marcadas = set(PERMISSOES) if "all" in itens else itens - {"nenhuma"}
    auth = {k: ("auto" if k in marcadas else "nunca") for k in PERMISSOES}
    for k, antes in zip(PERMISSOES[1:], PERMISSOES):
        if auth[k] == "auto" and auth[antes] != "auto":
            raise SpNewError(f"--permissoes: {k} exige {antes} (merge ⇒ pr ⇒ push ⇒ commit)")
    return auth


def resolver_auth(project, auth):
    """Defeito do destino + flags explícitas (ganham); derivados incompatíveis são rebaixados (push≠auto ⇒ pr nunca ⇒ merge nunca)."""
    explicit = {k: v for k, v in (auth or {}).items() if v is not None}
    metodo = kaizen_config.metodo_autorizacoes(CONFIG_REPO, "feature")  # ramo não principal: valores do método
    out = {**autorizacoes_por_destino(project), **(metodo or {}), **explicit}
    if "push" not in explicit and out.get("commit") == "nunca":
        out["push"] = "nunca"
    if "pr" not in explicit and out["push"] != "auto":
        out["pr"] = "nunca"
    if "merge" not in explicit and out["pr"] != "auto":
        out["merge"] = "nunca"
    return out


def check_auth(auth):
    """`auth`: dict opcional commit/push/pr/restricoes; valida valores e dependências."""
    auth = {k: v for k, v in (auth or {}).items() if v is not None}
    if "merge" in auth and auth["merge"] not in ("auto", "nunca"):
        raise SpNewError(f"merge inválido '{auth['merge']}' (auto|nunca)")
    for key in ("commit", "push", "pr"):
        if key in auth and auth[key] not in AUTH_VALUES:
            raise SpNewError(f"{key} inválido '{auth[key]}' ({'|'.join(AUTH_VALUES)})")
    if "restricoes" in auth and any(c in auth["restricoes"] for c in ("\n", "\r")):
        raise SpNewError("restricoes tem de ser uma só linha")
    if auth.get("push") == "auto" and auth.get("commit") == "nunca":
        raise SpNewError("push auto exige commit ≠ nunca")
    if auth.get("pr") == "auto" and auth.get("push") != "auto":
        raise SpNewError("pr auto exige push auto")
    if auth.get("merge") == "auto" and auth.get("pr") != "auto":
        raise SpNewError("merge auto exige pr auto")
    return auth


def check_perfil(perfil, gates=()):
    """`perfil`: dict opcional perfil/max_tentativas/max_requests/parar_se (lista); valida valores."""
    perfil = {k: v for k, v in (perfil or {}).items() if v is not None}
    if "perfil" in perfil and perfil["perfil"] not in PERFIS:
        raise SpNewError(f"perfil inválido '{perfil['perfil']}' ({'|'.join(PERFIS)})")
    for key in ("max_tentativas", "max_requests"):
        if key in perfil and (not isinstance(perfil[key], int) or perfil[key] < 1):
            raise SpNewError(f"{key} tem de ser um inteiro ≥ 1")
    if "escalar" in perfil and perfil["escalar"] not in ("sim", "nao"):
        raise SpNewError(f"escalar inválido '{perfil['escalar']}' (sim|nao)")
    bad = [x for x in perfil.get("parar_se", []) if x not in PARAR_SE]
    if bad:
        raise SpNewError(f"parar_se inválido {bad} ({'|'.join(PARAR_SE)})")
    if perfil.get("perfil") == "autonomo" and not gates:
        raise SpNewError("perfil autonomo exige gates")
    return perfil


def check_escopo(escopo, fora):
    """Globs do escopo: não vazios, sem `..`, sem vírgulas/colchetes (vão em lista inline)."""
    for g in list(escopo) + list(fora):
        if not g.strip() or ".." in g.replace("\\", "/").split("/") or any(c in g for c in ",[]"):
            raise SpNewError(f"glob de escopo inválido '{g}'")
    if fora and not escopo:
        raise SpNewError("fora_de_escopo exige escopo")
    return [g.strip() for g in escopo], [g.strip() for g in fora]


def check_gates(gates, prova):
    """`gates`: comandos do frontmatter; `prova`: comando/critério. Uma linha cada, sem proibidos."""
    for cmd in [*gates, prova or ""]:
        if "\n" in cmd or "\r" in cmd:
            raise SpNewError("gates e prova têm de ser uma só linha")
    found = sp_gates.problems([{"cmd": c} for c in gates])
    if prova is not None and not prova.strip():
        found.append("prova vazia")
    elif prova and sp_gates.forbidden(prova):
        found.append(f"prova proibida ({sp_gates.forbidden(prova)}): {prova}")
    if found:
        raise SpNewError("; ".join(found))


def check(root, project, slug, priority, modo="manual"):
    if not SLUG_RE.fullmatch(slug):
        raise SpNewError(f"slug inválido '{slug}' (minúsculas, dígitos e hífens)")
    if priority not in ("P1", "P2", "P3"):
        raise SpNewError(f"prioridade inválida '{priority}' (P1|P2|P3)")
    if modo not in ("auto", "manual"):
        raise SpNewError(f"modo inválido '{modo}' (auto|manual)")
    if not (root / project).is_dir():
        raise SpNewError(f"projeto '{project}' não existe em {root}")
    if any(sp.slug == slug and sp.project == project for sp in sp_list.collect(root, include_done=True)):
        raise SpNewError(f"SP '{slug}' já existe no projeto '{project}'")


def check_master(project, slug, master_paths):
    """Recusa slug que já existe em master (worktree desatualizada não o vê)."""
    pref = f"/{project}/sp/"
    for p in master_paths:
        name = Path(p).name
        if pref in "/" + p and (name == slug + ".md" or (name.startswith(slug + "-") and re.fullmatch(r"\d{4}-\d{2}-\d{2}\.md", name[len(slug) + 1:]))):
            raise SpNewError(f"SP '{slug}' já existe em master ({p}); git merge master")


def git_master():
    root = Path(os.path.abspath(__file__)).parent.parent
    return kf_git.atras_de(root), kf_git.ficheiros_em(root)


def check_permitir(permitir):
    """Cada comando da allowlist: uma só linha, sem `;` e não proibido (irreversíveis perguntam sempre)."""
    for cmd in permitir:
        if not cmd.strip() or any(c in cmd for c in ("\n", "\r", ";")):
            raise SpNewError(f"permitir inválido (uma linha, sem ';'): {cmd!r}")
        if sp_gates.forbidden(cmd):
            raise SpNewError(f"permitir proibido ({sp_gates.forbidden(cmd)}): {cmd}")


def _listas(**campos):
    """Linhas «chave: [a, b]» do frontmatter, só para as listas não vazias, pela ordem dada."""
    return [f"{k}: [{', '.join(v)}]" for k, v in campos.items() if v]


def _corpo(slug, today, decisoes, ui):
    """Corpo do SP: título, secções vazias e, se houver, Decisões e Esboço."""
    body = [f"# Super Prompt - {slug} ({today.isoformat()})", ""]
    for title in SECTIONS:
        body += [f"## {title}", "", ""]
    if decisoes:
        body += ["## Decisões", ""] + [f"- {d.strip()}" for d in decisoes] + [""]
    if ui:
        body += ["## Esboço", "", "(ASCII ou mermaid do ecrã; o resumo mostra-o)", ""]
    return body


def create(root, project, slug, priority, today, parent=None, depends_on=(), extra=(), modo="manual", auth=None, gates=(), prova=None, perfil=None, escopo=(), fora_de_escopo=(), permitir=(), decisoes=(), michi="default", programa=False, ui=False, origem=None):
    root = Path(root)
    check(root, project, slug, priority, modo)
    if michi not in NIVEIS:
        raise SpNewError(f"michi '{michi}' inválido ({'|'.join(NIVEIS)})")
    auth = check_auth(auth)
    check_gates(list(gates), prova)
    check_permitir(list(permitir))
    perfil = check_perfil(perfil, gates)
    escopo, fora_de_escopo = check_escopo(escopo, fora_de_escopo)
    stamp = f"{today.isoformat()}T00:00:00Z"
    head = [
        "---", "status: TODO", f"created: {stamp}", f"updated: {stamp}", "phase: SP",
        f"slug: {slug}", f"date: {today.isoformat()}", f"project: {project}", f"priority: {priority}",
        f"modo: {modo}", f"michi_modelo: {michi}",
    ]
    if programa:
        head.append("execucao:")
    head += [f"{k}: {auth[k]}" for k in ("commit", "push", "pr", "merge", "restricoes") if k in auth]
    head += [f"{k}: {perfil[k]}" for k in ("perfil", "max_tentativas", "max_requests", "escalar") if k in perfil]
    head += _listas(parar_se=perfil.get("parar_se"), escopo=escopo, fora_de_escopo=fora_de_escopo)
    if gates:
        head.append("gates:")
        head += [f"  - cmd: {g.strip()}" for g in gates]
    if permitir:
        head.append("permitir: " + "; ".join(c.strip() for c in permitir))
    if prova is not None:
        head.append(f"prova: {prova.strip()}")
    head += extra
    if ui:
        head.append("ui: sim")
    if origem:
        head.append(f"origem: {origem.strip()}")
    if parent:
        head.append(f"parent: {parent}")
    head += _listas(depends_on=depends_on)
    head.append("---")
    body = _corpo(slug, today, decisoes, ui)
    path = root / project / "sp" / "TODO" / f"{slug}.md"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(head + body), encoding="utf-8")
    sp_list.sp_indice.invalidar()  # mtime de pasta é grosseiro no Windows: sem isto o slug novo fica fora da cache
    return path


def check_links(root, project, parent, depends_on):
    """CLI de SP avulso: `parent` e `depends_on` têm de ser slugs válidos de SPs existentes no projeto."""
    known = {sp.slug for sp in sp_list.collect(root, include_done=True) if sp.project == project}
    for link in [l for l in [parent, *depends_on] if l]:
        if not SLUG_RE.fullmatch(link):
            raise SpNewError(f"slug inválido '{link!r}' em --parent/--depends-on")
        if link not in known:
            raise SpNewError(f"'{link}' não existe no projeto '{project}'")
    if parent:
        mother = next(sp for sp in sp_list.collect(root, include_done=True) if sp.project == project and sp.slug == parent)
        if mother.kind != "program":
            raise SpNewError(f"'{parent}' não é um programa (falta kind: program)")


def link_parent(root, project, parent, slug, depends_on=()):
    """Acrescenta `slug` a `children:` do SP-mãe (depends_on, state: TODO), sem duplicar; edita bytes e mantém o fim de linha."""
    mother = next((sp for sp in sp_list.collect(root, include_done=True) if sp.project == project and sp.slug == parent), None)
    if mother is None or mother.kind != "program":
        raise SpNewError(f"'{parent}' não é um programa (falta kind: program)")
    data = mother.path.read_bytes().decode("utf-8")
    eol = "\r\n" if "\r\n" in data else "\n"
    lines = data.split(eol)
    end = lines.index("---", 1)
    if f"  - slug: {slug}" in lines[:end]:
        return mother.path
    if "children:" not in lines[:end]:
        raise SpNewError(f"'{parent}' não tem children:")
    at = lines.index("children:") + 1
    while at < end and lines[at].startswith(" "):
        at += 1
    lines[at:at] = [f"  - slug: {slug}", f"    depends_on: [{', '.join(depends_on)}]", "    state: TODO"]
    mother.path.write_bytes(eol.join(lines).encode("utf-8"))
    return mother.path


def parse_children(text):
    children = []
    for item in text.split(","):
        slug, _, deps = item.strip().partition(":")
        slug = slug.partition("@")[0].strip()
        children.append((slug, [d for d in deps.split("+") if d]))
    return children


def parse_niveis(text):
    """`a,b@complexo:a` -> {slug: nível} só dos filhos com `@nível`; valida o nível."""
    niveis = {}
    for item in text.split(","):
        slug, sep, nivel = item.strip().partition(":")[0].partition("@")
        if sep:
            if nivel.strip() not in NIVEIS:
                raise SpNewError(f"michi '{nivel.strip()}' inválido em --children ({'|'.join(NIVEIS)})")
            niveis[slug.strip()] = nivel.strip()
    return niveis


def _sem_ciclos(graph, names):
    for name in names:
        seen, stack = set(), [name]
        while stack:
            for dep in graph[stack.pop()]:
                if dep == name:
                    raise SpNewError(f"dependências cíclicas em '{name}'")
                if dep not in seen:
                    seen.add(dep)
                    stack.append(dep)


def _validar_filhos(root, project, slug, priority, children, modo):
    names = [name for name, _ in children]
    if not children:
        raise SpNewError("programa sem filhos (--children)")
    if len(set(names)) != len(names):
        raise SpNewError("filho repetido em --children")
    for name, deps in children:
        for dep in deps:
            if dep not in names:
                raise SpNewError(f"'{name}' depende de '{dep}', que não é filho do programa")
    if slug in names:
        raise SpNewError(f"o programa '{slug}' não pode ser filho de si próprio")
    for name in [slug, *names]:
        check(root, project, name, priority, modo)
    _sem_ciclos(dict(children), names)


def create_program(root, project, slug, priority, today, children, modo="manual", auth=None, niveis=None, gates=(), michi="default"):
    """Mãe + filhos; `gates` e `michi` valem para todos os filhos (`niveis` sobrepõe o nível por filho)."""
    root = Path(root)
    auth = check_auth(auth)
    _validar_filhos(root, project, slug, priority, children, modo)
    extra = ["kind: program", "children:"]
    for name, deps in children:
        extra += [f"  - slug: {name}", f"    depends_on: [{', '.join(deps)}]", "    state: TODO"]
    paths = [create(root, project, slug, priority, today, extra=extra, modo=modo, auth=auth, programa=True)]
    for name, deps in children:
        paths.append(create(root, project, name, priority, today, parent=slug, depends_on=deps, modo=modo, auth=auth, gates=gates, michi=(niveis or {}).get(name, michi)))
    return paths


def split(value):
    return [x.strip() for x in value.split(",") if x.strip()] if value else []


def _parser():
    ap = argparse.ArgumentParser(description="Cria um SP vazio em sp/TODO")
    ap.add_argument("--project", required=True, type=lambda v: v.replace("\\", "/").rstrip("/").split("/")[-1])
    ap.add_argument("--slug")
    ap.add_argument("--program", metavar="SLUG", help="cria um SP-mãe com os filhos de --children")
    ap.add_argument("--children", help="a,b:a,c:a+b (b depende de a; c de a e b)")
    ap.add_argument("--priority", help="P1|P2|P3; sem ele, --ficheiros e --horas propõem o escalão (sp-escalao) e a prioridade fica P2")
    ap.add_argument("--ficheiros", type=int, help="tamanho estimado: ficheiros a tocar (sp-escalao)")
    ap.add_argument("--horas", type=float, help="tamanho estimado: horas (sp-escalao)")
    ap.add_argument("--risco", choices=("baixo", "medio", "alto"), default="baixo", help="risco para o escalão (defeito baixo)")
    ap.add_argument("--modo", default="auto", help="modo do michi: auto|manual (defeito auto)")
    ap.add_argument("--michi", default="default", help="nível do modelo do michi: simples|default|complexo|critico (defeito default)")
    ap.add_argument("--commit", help="commit: auto|pergunta|nunca (defeito do destino)")
    ap.add_argument("--push", help="push: auto|pergunta|nunca")
    ap.add_argument("--pr", help="pr: auto|pergunta|nunca")
    ap.add_argument("--merge", help="merge do PR: auto|nunca (defeito do destino)")
    ap.add_argument("--permissoes", help="seleção multiSelect: all|nenhuma|commit,push,pr,merge (marcado=auto, resto=nunca; ganha a --commit/--push/--pr/--merge)")
    ap.add_argument("--restricoes", help="restrições extra do SP (uma linha)")
    ap.add_argument("--gate", action="append", default=[], help="gate executável (repetível), corrido por sp-gates.py")
    ap.add_argument("--prova", help="comando ou critério verificável da prova")
    ap.add_argument("--permitir", action="append", default=[], help="comando pré-aprovado (repetível; irreversíveis são recusados)")
    ap.add_argument("--decisao", action="append", default=[], help="decisão do grill (repetível), vai para ## Decisões")
    ap.add_argument("--ui", action="store_true", help="SP com UI: grava ui: sim e a secção ## Esboço (obrigatória)")
    ap.add_argument("--origem", help="origem do SP (veredicto:<id> ou auditar:<slug>): fica aprovado pela origem, sem grill")
    ap.add_argument("--perfil", help="perfil de execução: cauteloso|normal|autonomo")
    ap.add_argument("--max-tentativas", type=int, help="tentativas por gate (override do perfil)")
    ap.add_argument("--max-requests", type=int, help="máximo de pedidos (override do perfil)")
    ap.add_argument("--escalar", choices=("sim", "nao"), help="na paragem por gate, relançar uma vez no nível de modelo seguinte (defeito do perfil)")
    ap.add_argument("--parar-se", help="lista separada por vírgulas: gate-falha,ambiguidade,ficheiro-fora-de-escopo,custo")
    ap.add_argument("--escopo", help="globs permitidos, separados por vírgulas (documentação do SP)")
    ap.add_argument("--fora-de-escopo", help="globs negados, separados por vírgulas")
    ap.add_argument("--parent", help="SP-mãe (kind: program); o filho é acrescentado a children: da mãe")
    ap.add_argument("--depends-on", nargs="*", default=[])
    ap.add_argument("--root", default=str(sp_list.DEFAULT_ROOT), help=argparse.SUPPRESS)
    return ap


def _criar_programa(args, auth, fs, today):
    if not args.children:
        raise SpNewError("--program exige --children")
    children = [(fs(n), [fs(d) for d in deps]) for n, deps in parse_children(args.children)]
    niveis = {fs(n): v for n, v in parse_niveis(args.children).items()}
    paths = create_program(args.root, args.project, fs(args.program), args.priority, today, children, args.modo, auth, niveis, args.gate, args.michi)
    print("\n".join(str(p) for p in paths))
    if args.modo != "auto":
        print("aviso: programa em modo: manual; o SP avança a cada pergunta/commit. "
              "Para uma fila sem paragens: --modo auto --commit auto", file=sys.stderr)


def _criar_sp(args, auth, perfil, fs, today):
    args.slug, args.parent = fs(args.slug), (fs(args.parent) if args.parent else None)
    args.depends_on = [fs(d) for d in args.depends_on]
    atras, master_paths = git_master()
    if atras:
        print(f"aviso: ramo {atras} commits atrás de master; git merge master", file=sys.stderr)
    check_master(args.project, args.slug, master_paths)
    check_links(args.root, args.project, args.parent, args.depends_on)
    path = create(args.root, args.project, args.slug, args.priority, today, args.parent, args.depends_on, modo=args.modo, auth=auth, gates=args.gate,
                  prova=args.prova, perfil=perfil, escopo=split(args.escopo), fora_de_escopo=split(args.fora_de_escopo), permitir=args.permitir,
                  decisoes=args.decisao, michi=args.michi, ui=args.ui, origem=args.origem)
    if args.parent:
        link_parent(args.root, args.project, args.parent, args.slug, args.depends_on)
    print(path)
    print(f"modelo sp-autor (painel sp-autor.py que preenche o SP): {_modelo_sp_autor()}", file=sys.stderr)


def main(argv=None):
    args = _parser().parse_args(argv)
    sizing = args.ficheiros is not None and args.horas is not None
    if not args.priority and not sizing:
        print("erro: falta --priority (ou --ficheiros e --horas, que propõem o escalão e a prioridade P2)", file=sys.stderr)
        return 1
    if sizing:
        escalao = sp_escalao.classificar(args.ficheiros, args.risco, args.horas)
        print(f"escalão proposto: {escalao} (sp-escalao)", file=sys.stderr)
        if escalao != "pequena" and not args.program:
            print(f"aviso: escalão {escalao}; considera --program com --children: "
                  f"{sp_escalao.comando(escalao, args.project, args.slug or 'slug', args.priority or 'P2')}", file=sys.stderr)
    args.priority = args.priority or "P2"
    auth = {"commit": args.commit, "push": args.push, "pr": args.pr, "merge": args.merge, "restricoes": args.restricoes}
    if args.permissoes is not None:
        try:
            auth.update(permissoes_para_auth(args.permissoes))
        except SpNewError as e:
            print(f"erro: {e}", file=sys.stderr)
            return 2
    perfil = {"perfil": args.perfil, "max_tentativas": args.max_tentativas, "max_requests": args.max_requests, "escalar": args.escalar,
              "parar_se": split(args.parar_se) or None}
    today = date.today()
    fs = lambda n: full_slug(args.project, n, today)  # noqa: E731
    try:
        auth = resolver_auth(args.project, auth)
        if args.program:
            _criar_programa(args, auth, fs, today)
        elif args.slug:
            _criar_sp(args, auth, perfil, fs, today)
        else:
            raise SpNewError("indicar --slug (ou --program com --children)")
    except SpNewError as exc:
        print(f"erro: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.path.insert(0, str(__import__("pathlib").Path(__import__("os").path.abspath(__file__)).parent))
    import kf_errlog
    import kaizen_engine as _engine
    import subprocess
    sys.exit(kf_errlog.executar("sp-new", lambda: subprocess.run([_engine._kf(), "sp-new", *sys.argv[1:]]).returncode))
