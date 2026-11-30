#!/usr/bin/env python3
"""Mede o contexto carregado no arranque e sai com rc=1 se passar o limite (15 KB).

Fontes sempre carregadas: CLAUDE.md, AGENTS.md, MEMORY.md (memória do projeto),
descrições das skills em .claude/skills/*/SKILL.md. Limites por ficheiro avisam cedo o
crescimento silencioso de CLAUDE.md (1 KB), AGENTS.md (7 KB) e MEMORY.md (3,5 KB).
Uso: python -I scripts/context-budget.py
rc: 0 dentro do limite, 1 limite ultrapassado
Opcional: KF_BUDGET_ROOT e KF_BUDGET_MEMORY fixam a raiz e o MEMORY.md (paridade com o `kf`).
"""
import os
import re
import sys
from pathlib import Path

TOTAL_LIMIT = 15 * 1024
FILE_LIMITS = {"CLAUDE.md": 1024, "AGENTS.md": 7 * 1024, "MEMORY.md": 3584}
ROOT = Path(os.environ.get("KF_BUDGET_ROOT") or Path(os.path.abspath(__file__)).parent.parent)
WORKTREE_GITDIR = re.compile(r"gitdir:\s*(.+?)[/\\]\.git[/\\]worktrees[/\\]")
DESCRIPTION = re.compile(r"^description:\s*(.*)$", re.MULTILINE)


def main_root(root: str | Path) -> Path:
    """Raiz do checkout principal: numa worktree `.git` é um ficheiro que aponta para ele."""
    dotgit = Path(root) / ".git"
    if dotgit.is_file():
        match = WORKTREE_GITDIR.match(dotgit.read_text(encoding="utf-8", errors="replace"))
        if match:
            return Path(match.group(1))
    return Path(root)


def memory_index(root: str | Path) -> Path:
    """MEMORY.md do projeto: a memória pertence ao checkout principal, não à worktree."""
    project = re.sub(r"[^A-Za-z0-9]", "-", str(main_root(root)))
    return Path.home() / ".claude" / "projects" / project / "memory" / "MEMORY.md"


MEMORY_INDEX = Path(os.environ["KF_BUDGET_MEMORY"]) if os.environ.get("KF_BUDGET_MEMORY") else memory_index(ROOT)


def size(path: str | Path) -> int:
    try:
        return len(Path(path).read_bytes())
    except OSError:
        return 0


def skill_descriptions(skills_dir: str | Path) -> int:
    """Bytes de `name + description` de cada skill (o que a lista de skills carrega)."""
    total = 0
    for skill in sorted(Path(skills_dir).glob("*/SKILL.md")):
        head = skill.read_text(encoding="utf-8", errors="replace").split("---")[1:2]
        match = DESCRIPTION.search(head[0]) if head else None
        total += len(skill.parent.name.encode()) + (len(match.group(1).encode()) if match else 0)
    return total


def collect(root: str | Path = ROOT, memory_index: str | Path = MEMORY_INDEX) -> list[tuple[str, int, str]]:
    root = Path(root)
    return [
        ("CLAUDE.md", size(root / "CLAUDE.md"), "sempre"),
        ("AGENTS.md", size(root / "AGENTS.md"), "sempre"),
        ("MEMORY.md", size(memory_index), "sempre"),
        ("descrições das skills", skill_descriptions(root / ".claude" / "skills"), "sempre"),
    ]


def check(rows: list[tuple[str, int, str]], total_limit: int = TOTAL_LIMIT, file_limits: dict[str, int] = FILE_LIMITS) -> tuple[int, list[str]]:
    """Devolve (total, lista de falhas)."""
    total = sum(n for _, n, _ in rows)
    failures: list[str] = []
    if total > total_limit:
        failures.append(f"total {total} B > limite {total_limit} B")
    for name, n, _ in rows:
        if name in file_limits and n > file_limits[name]:
            failures.append(f"{name} {n} B > limite {file_limits[name]} B")
    return total, failures


def main() -> int:
    rows = collect()
    total, failures = check(rows)
    print("fonte | bytes | carregado")
    for name, n, when in rows:
        print(f"{name} | {n} | {when}")
    print(f"TOTAL | {total} | limite {TOTAL_LIMIT}")
    for failure in failures:
        print(f"FALHA: {failure}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
    import kf_shim
    _rc = kf_shim.delegar("context-budget")
    if _rc is not None:
        sys.exit(_rc)
    sys.exit(main())
