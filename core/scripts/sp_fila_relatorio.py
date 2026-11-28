"""Sp-fila: custo por sessão e relatório final / progresso da mãe.

Uso: módulo importado por sp-fila.py; sem execução direta
rc: n/a
"""
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kf_git  # noqa: E402
import kf_ponte  # noqa: E402
from sp_fila_estado import REPO


def gastos(estado, custos):
    """[(slug, USD)] das sessões da corrida (em curso, feitas e falhadas) e o total. Só mede, nunca limita."""
    slugs = [*estado.get("sessoes", {}), *estado.get("feitos", []), *estado.get("falhados", [])]
    # o claude-usage atribui o custo ao slug sem o sufixo de data; o estado guarda o slug completo
    linhas = [(s, custos.get(s) or custos.get(re.sub(r"-\d{4}-\d{2}-\d{2}$", "", s), 0.0)) for s in dict.fromkeys(slugs)]
    return linhas, sum(c for _, c in linhas)


def escaladas(estado):
    """{slug: "de → para"} das escaladas de modelo registadas pelo vigia (`sp_escalada.registar_fila`)."""
    return {e["slug"]: f"{e.get('de')} → {e.get('para')}" for e in estado.get("escaladas") or [] if e.get("slug")}


def render_gastos(estado, custos):
    r = kf_ponte.chamar(["sp-fila", "relatorio"], {"tipo": "gastos", "estado": estado, "custos": custos})
    if r is not None and isinstance(r.get("texto"), str):
        return r["texto"]
    return _render_gastos_py(estado, custos)


def _render_gastos_py(estado, custos):
    linhas, total = gastos(estado, custos)
    esc = escaladas(estado)  # o custo por slug já soma os dois painéis (mesmo slug); só se anota
    corpo = [f"  {s}: {c:.2f}" + (f" (2 painéis, escalado {esc[s]})" if s in esc else "") for s, c in linhas] or ["  (nenhuma sessão)"]
    return "\n".join(["Gasto por sessão (USD equivalente API, só medição):", *corpo, f"  total: {total:.2f}"])


def commits_desde(inicio, run):
    out = kf_git.run(REPO, "log", f"--since={inicio}", "--format=%h %s", run=run).stdout or ""
    return [ln for ln in out.splitlines() if ln.strip()]


def reflect_lacunas(slug, texto):
    """Linhas `Reflect ...` do SP com gap (as «sem patch» não contam), prefixadas pelo slug."""
    return [f"{slug}: {l.strip()}" for l in texto.splitlines()
            if l.startswith("Reflect ") and not l.rstrip(". ").endswith("sem patch")]


MAX_LINHAS = 30


def _modo(estado):
    """Modo da corrida: `execucao:` da mãe; sem ele, paralelo (`--concorrencia N`) ou série."""
    return estado.get("modo") or (f"paralelo (--concorrencia {estado['concorrencia']})" if estado.get("concorrencia") else "série")


def relatorio(estado, fila, excluidos, motivo, rel_dir, run, agora, custos=None, sps=None):
    """Relatório final em ≤ MAX_LINHAS linhas: feito, parado, porquê, próximo passo (listas longas cortam em «+N mais»)."""
    rel_dir.mkdir(parents=True, exist_ok=True)
    path = rel_dir / f"fila-{agora:%Y-%m-%d-%H%M}.md"
    commits = commits_desde(estado["inicio"], run)
    r = kf_ponte.chamar(["sp-fila", "relatorio"], {
        "tipo": "relatorio", "estado": estado, "fila": [sp.slug for sp in fila], "excluidos": [list(e) for e in excluidos],
        "motivo": motivo, "agora": agora.isoformat(), "custos": custos or {}, "commits": commits,
        "sps": {s: list(v) for s, v in (sps or {}).items()}})
    if r is not None and isinstance(r.get("texto"), str):
        path.write_text(r["texto"], encoding="utf-8")
        return path
    path.write_text(_texto_relatorio_py(estado, fila, excluidos, (motivo, agora, custos, sps, commits)), encoding="utf-8")
    return path


def _texto_relatorio_py(estado, fila, excluidos, extra):
    motivo, agora, custos, sps, commits = extra  # agrupados para ficar abaixo de 6 argumentos (ratchet)
    passos = [f"inspecionar o SP falhado `{s}` (continua em Doing) e correr `/michi` à mão" for s in estado["falhados"]]
    passos += [f"por correr: `{sp.slug}`" for sp in fila if sp.slug not in estado["falhados"]]
    passos += ["rever os saltados e, se fizer sentido, dar-lhes `modo: auto` e `gates:`"] if excluidos else []
    secoes = [("Feitos", list(estado["feitos"])), ("Falhados", list(estado["falhados"])),
              ("Saltados", [f"{s}: {w}" for s, w in excluidos]),
              ("Gasto", [f"{s}: {c:.2f} USD" for s, c in gastos(estado, custos or {})[0]]), ("Commits", commits),
              ("Reflect (lacunas)", [l for s, (_, t) in (sps or {}).items() for l in reflect_lacunas(s, t)]),
              ("Falhas", [f"{s}: não chegou a Done (fase {sps[s][0]})" if s in (sps or {}) else f"{s}: não chegou a Done"
                          for s in estado["falhados"]]),
              ("Próximos passos", passos)]
    if escaladas(estado):  # só com escaladas: sem elas o relatório fica igual ao de sempre
        secoes.insert(2, ("Escaladas", [f"{s}: {x}" for s, x in escaladas(estado).items()]))
    cabeca = ["---", "type: report", "tags: [sp-fila]", f"date: {agora:%Y-%m-%d}", "---",
              f"# Fila de SPs ({agora:%Y-%m-%d %H:%M})", f"Fim: {motivo}.", f"Modo: {_modo(estado)}."]
    for cap in range(len(passos) + len(excluidos) + len(commits) + 99, 0, -1):
        corpo = []
        for nome, xs in secoes:
            corpo.append(f"## {nome}")
            corpo += [f"- {x}" for x in xs[:cap]] + ([f"- … +{len(xs) - cap} mais"] if len(xs) > cap else []) or ["- nenhum"]
        if len(cabeca) + len(corpo) <= MAX_LINHAS:
            break
    return chr(10).join(cabeca + corpo) + chr(10)


def progresso(mae_path, estado, fila, motivo, agora):
    """Acrescenta `## Progresso (sessão <data>)` à mãe: feitos, falhados, por correr."""
    r = kf_ponte.chamar(["sp-fila", "relatorio"], {
        "tipo": "progresso", "estado": estado, "fila": [sp.slug for sp in fila], "motivo": motivo, "agora": agora.isoformat()})
    if r is not None and isinstance(r.get("texto"), str):
        with Path(mae_path).open("a", encoding="utf-8") as f:
            f.write(r["texto"])
        return
    def listar(xs):
        return [f"- {x}" for x in xs] or ["- nenhum"]
    porcorrer = [sp.slug for sp in fila if sp.slug not in estado["falhados"]]
    linhas = ["", f"## Progresso (sessão {agora:%Y-%m-%d %H:%M})", "", f"Paragem: {motivo}.", f"Modo: {_modo(estado)}.", "", "Feitos:",
              *listar(estado["feitos"]), "", "Falhados:", *listar(estado["falhados"]), "", "Por correr:",
              *listar(porcorrer), ""]
    with Path(mae_path).open("a", encoding="utf-8") as f:
        f.write("\n".join(linhas))


def destino_relatorio(rel_dir, agora, run):
    """(rel_dir, slug da worktree): se `rel_dir` está no checkout principal, devolve o equivalente numa worktree nova.

    Assim o relatório nunca fica untracked em master. Fora do repo (testes, --relatorios) fica igual."""
    rel_dir = Path(rel_dir)
    try:
        rel = rel_dir.resolve().relative_to(REPO.resolve())
    except ValueError:
        return rel_dir, None
    slug = f"fila-relatorio-{agora:%Y-%m-%d-%H%M}"
    r = run([sys.executable, "-I", str(Path(__file__).resolve().parent / "sb-worktree.py"), "ensure", slug],
            capture_output=True, text=True, encoding="utf-8")
    linhas = [l.strip() for l in (r.stdout or "").splitlines() if l.strip()]
    if r.returncode != 0 or not linhas:
        raise RuntimeError(f"worktree do relatório: {(r.stderr or r.stdout or '').strip()}")
    return Path(linhas[-1]) / rel, slug


def escrever_commit_md(wt, relatorio_path, agora):
    """COMMIT_*.md na raiz da worktree para o relatório (sem commit; a confirmação é humana)."""
    rel = Path(relatorio_path).resolve().relative_to(Path(wt).resolve()).as_posix()
    path = Path(wt) / f"COMMIT_{agora:%Y%m%d_%H%M%S}.md"
    texto = ["## Mensagem", "", "```", "vault: relatório da fila sp-fila", "",
             f"Relatório {Path(rel).name}, escrito já na worktree.", "```", "", "## Stage", "", "```",
             f"git add {rel}", "```", "", "## Fora do commit", "",
             "Nada além do relatório; rever antes de confirmar.", ""]
    path.write_text(chr(10).join(texto), encoding="utf-8")
    return path
