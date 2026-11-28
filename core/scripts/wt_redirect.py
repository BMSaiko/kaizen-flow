"""Do checkout principal, corre o script do SP na worktree dele (`agent/<slug>`).

Os scripts `sp-move` e `sp-fechar` escrevem em `Path(__file__)/..`; chamados do checkout principal
sujavam `master`. `redirect` volta a lançar a cópia da worktree (raiz, gates, orçamento e COMMIT_*.md
ficam lá); sem worktree cria-a primeiro com `sb-worktree ensure`.

Uso: módulo importado por sp-move.py e sp-fechar.py (`redirect`); sem execução direta
rc: 2 se não for possível criar a worktree do SP
"""
import sys as _s
import pathlib as _p
_s.path.insert(0, str(_p.Path(__file__).resolve().parent))
from painel_backend import run_hidden, run_visivel  # noqa: E402
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kaizen_engine  # noqa: E402


def _worktree_of(repo: str | Path, slug: str) -> tuple[Path | None, bool]:
    """(worktree, no_principal): worktree registada do SP (ou None) e se `repo` é o checkout principal."""
    if not Path(__file__).with_name("sb-worktree.py").is_file():
        return None, False
    sbwt = kaizen_engine.load("sb-worktree")
    try:
        if Path(sbwt.agent.main_root(repo)).resolve() != Path(repo).resolve():
            return None, False
        found = sbwt._find(Path(repo), sbwt.name_of(slug))
        return (Path(found) if found else None), True
    except sbwt.SbWorktreeError:
        return None, False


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
    here = Path(script).resolve()
    wt, principal = _worktree_of(here.parent.parent, slug)
    if wt is None and principal and _sp_existe(here.parent.parent, slug):
        sbwt = kaizen_engine.load("sb-worktree")
        try:
            wt = sbwt.ensure(here.parent.parent, slug)
        except Exception as e:  # SbWorktreeError ou imprevisto: nunca traceback, nunca escrever em master
            print(f"erro: não foi possível criar a worktree de '{slug}': {e}", file=sys.stderr)
            return 2
    if wt is not None and principal:
        _levar_nao_commitado(here.parent.parent, wt, slug)
    target = wt / "scripts" / here.name if wt else None
    if wt is None or target is None or not target.is_file():
        return None
    cwd = None if _repo_declarado(wt, slug) else wt  # SP de outro repo: gates no cwd do chamador
    return int(run_visivel([sys.executable, "-I", str(target), *argv], cwd=cwd).returncode)
