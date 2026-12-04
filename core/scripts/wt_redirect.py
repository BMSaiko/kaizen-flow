"""Do checkout principal, corre o script do SP na worktree dele (`agent/<slug>`).

O script `sp-fechar` escreve em `Path(__file__)/..`; chamados do checkout principal
sujavam `master`. `redirect` volta a lançar a cópia da worktree (raiz, gates, orçamento e COMMIT_*.md
ficam lá); sem worktree cria-a primeiro com `kf sb-worktree ensure`. Sem `sb-agent.py` (o pacote instalado
noutro repo não o tem) não há worktrees: `redirect` e `worktree_do_sp` devolvem None.

Uso: módulo importado por sp-gates.py (`worktree_do_sp`); sem execução direta
rc: 2 se não for possível criar a worktree do SP
"""
import sys as _s
import pathlib as _p
_s.path.insert(0, str(_p.Path(__import__("os").path.abspath(__file__)).parent))
from painel_backend import run_hidden, run_visivel  # noqa: E402
import re
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
import kaizen_engine  # noqa: E402
import kf_shim  # noqa: E402
from sp_carregar import carregar  # noqa: E402

MAX_NAME = 31


AGENT = Path(__file__).with_name("sb-agent.py")
_AGENT: Any = None


def tem_agente() -> bool:
    """`sb-agent.py` é do vault: sem ele (pacote instalado noutro repo) não há worktrees de SP para redirecionar."""
    return AGENT.is_file()


def _usar_raiz(raiz: str | Path) -> None:
    """Aponta o `sb-agent.py` para `<raiz>/scripts/` de quem chamou: importado pelo clone do kaizen-flow, `__file__` fica no clone e não o encontra.

    Só troca quando o do chamador existe: sem ele fica o do módulo (`tem_agente()` decide o no-op).
    """
    global AGENT, _AGENT
    alvo = Path(raiz) / "scripts" / AGENT.name
    if alvo != AGENT and alvo.is_file():
        AGENT, _AGENT = alvo, None


def _agent():
    global _AGENT
    if _AGENT is None:
        _AGENT = carregar(AGENT, "sb_agent", registar=False)
    return _AGENT


def _kf_bin(raiz: str | Path | None = None):
    return kf_shim.kf_bin(raiz) or "kf"


def _name_of(slug: str) -> str:
    n = re.sub(r"[^a-z0-9-]+", "-", slug.lower()).strip("-")[:MAX_NAME].rstrip("-")
    if not _agent().NAME_RE.match(n):
        raise _agent().SbAgentError(f"slug inválido '{slug}'")
    return n


def _find(repo: str | Path, name: str) -> Path | None:
    for path, branch in _agent().worktrees(repo):
        if branch == f"agent/{name}":
            return Path(path)
    return None


def _ensure(repo: str | Path, slug: str) -> Path:
    import subprocess

    r = subprocess.run([_kf_bin(repo), "sb-worktree", "ensure", slug, "--repo", str(repo)],
                       capture_output=True, text=True, encoding="utf-8")
    if r.returncode != 0:
        raise _agent().SbAgentError(r.stderr.strip() or r.stdout.strip() or "kf sb-worktree ensure falhou")
    return Path(r.stdout.strip())


def _worktree_of(repo: str | Path, slug: str) -> tuple[Path | None, bool]:
    """(worktree, no_principal): worktree registada do SP (ou None) e se `repo` é o checkout principal; sem `sb-agent.py`, (None, False)."""
    if not tem_agente():
        return None, False
    try:
        if Path(_agent().main_root(repo)).resolve() != Path(repo).resolve():
            return None, False
        found = _find(Path(repo), _name_of(slug))
        return (Path(found) if found else None), True
    except _agent().SbAgentError:
        return None, False


def worktree_do_sp(repo: str | Path, slug: str) -> Path | None:
    """Worktree `agent/<nome>` do SP `slug` no repo principal de `repo` (None se não existe, sem git ou sem `sb-agent.py`)."""
    _usar_raiz(repo)
    if not tem_agente():
        return None
    try:
        return _find(Path(_agent().main_root(repo)), _name_of(slug))
    except _agent().SbAgentError:
        return None


def _sp_existe(repo: str | Path, slug: str) -> bool:
    sp_list = kaizen_engine.load("sp-list")
    return any(s.slug == slug for s in sp_list.collect(sp_list.default_root(repo), include_done=True))


def _levar_nao_commitado(repo: str | Path, wt: str | Path, slug: str) -> None:
    """Copia para a worktree o ficheiro do SP que só existe, por commitar, no principal; só depois apaga o original."""
    sp_list = kaizen_engine.load("sp-list")
    for s in sp_list.collect(sp_list.default_root(repo), include_done=True):
        if s.slug != slug:
            continue
        src = Path(s.path).resolve()
        rel = src.relative_to(Path(repo).resolve())
        tracked = run_hidden(["git", "-C", str(repo), "ls-files", "--error-unmatch", rel.as_posix()],
                                 capture_output=True).returncode == 0
        dst = Path(wt) / rel
        if tracked or dst.exists():
            return
        dst.parent.mkdir(parents=True, exist_ok=True)
        data = src.read_bytes()
        dst.write_bytes(data)
        if dst.read_bytes() == data:
            src.unlink()
        return


def _repo_declarado(wt: Path, slug: str) -> bool:
    """True se o SP `slug` declara `repo:` no frontmatter (os gates têm de correr no cwd de quem chamou)."""
    sp_list = kaizen_engine.load("sp-list")
    sp = next((s for s in sp_list.collect(sp_list.default_root(wt), include_done=True) if s.slug == slug), None)
    if sp is None:
        return False
    partes = sp.path.read_text(encoding="utf-8").split("---", 2)
    return len(partes) > 2 and re.search(r"^repo:\s*\S", partes[1], re.M) is not None


def redirect(script: str, slug: str, argv: list[str]) -> int | None:
    """RC da cópia da worktree, ou None se o script já corre numa worktree ou o SP não existe (o chamador dá o erro).

    No checkout principal, um SP existente sem worktree cria-a (`ensure`); se falhar, aborta com RC 2 sem escrever em `master`.
    """
    aqui = Path(script)
    raiz = kf_shim.raiz_do_script(aqui)
    _usar_raiz(raiz)
    here = aqui.resolve()
    wt, principal = _worktree_of(raiz, slug)
    if wt is None and principal and _sp_existe(raiz, slug):
        try:
            wt = _ensure(raiz, slug)
        except Exception as e:  # SbAgentError ou imprevisto: nunca traceback, nunca escrever em master
            print(f"erro: não foi possível criar a worktree de '{slug}': {e}", file=sys.stderr)
            return 2
    if wt is not None and principal:
        _levar_nao_commitado(raiz, wt, slug)
    target = wt / "scripts" / here.name if wt else None
    if wt is None or target is None or not target.is_file():
        return None
    cwd = None if _repo_declarado(wt, slug) else wt  # SP de outro repo: gates no cwd do chamador
    return int(run_visivel([sys.executable, "-I", str(target), *argv], cwd=cwd).returncode)
