"""Fixtures partilhados pelos testes que criam SPs falsos.

Uso: importado pelos testes (make_sp); sem execução direta
rc: n/a
"""
from __future__ import annotations

import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))


def make_sp(  # noqa: PLR0913
    root: Path,
    slug: str,
    folder: str = "TODO",
    project: str = "p",
    priority: str = "P2",
    created: str = "2026-10-01T10:00:00Z",
    modo: str = "auto",
    gates: bool = True,
    depends_on: Sequence[str] | None = None,
    kind: str | None = None,
    extra: Mapping[str, object] | None = None,
) -> Path:
    """Escreve um SP falso em `root/project/sp/folder/slug.md` e devolve o caminho."""
    path = root / project / "sp" / folder / f"{slug}.md"
    path.parent.mkdir(parents=True, exist_ok=True)
    lines = ["---", f"status: {folder}", f"created: {created}", f"updated: {created}", f"slug: {slug}", f"project: {project}",
             f"priority: {priority}"]
    if modo:
        lines.append(f"modo: {modo}")
    if depends_on:
        lines.append(f"depends_on: [{', '.join(depends_on)}]")
    if kind:
        lines.append(f"kind: {kind}")
    for k, v in (extra or {}).items():
        lines.append(f"{k}: {v}")
    if gates:
        lines += ["gates:", "  - cmd: echo ok"]
    lines += ["---", "# corpo"]
    path.write_text("\n".join(lines), encoding="utf-8")
    return path
