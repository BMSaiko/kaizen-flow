"""Fixtures partilhados pelos testes que criam SPs falsos.

Uso: importado pelos testes (make_sp); sem execução direta
rc: n/a
"""
import sys
sys.path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))


def make_sp(root, slug, folder="TODO", project="p", priority="P2", created="2026-10-01T10:00:00Z", modo="auto",
            gates=True, depends_on=None, kind=None, extra=None):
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
