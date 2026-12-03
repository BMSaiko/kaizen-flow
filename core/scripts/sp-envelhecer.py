#!/usr/bin/env python3
"""Sobe a prioridade dos SPs (TODO/Doing) parados há muito tempo. Só sobe, nunca desce.

Idade = dias desde `updated` (fallback `created`). P3->P2 aos 14 dias, P2->P1 aos 28.
`priority_base` (guardado no frontmatter à primeira subida) torna a operação idempotente.

Uso:
  python -I scripts/sp-envelhecer.py              # dry-run (lista as subidas)
  python -I scripts/sp-envelhecer.py --apply      # escreve
  python -I scripts/sp-envelhecer.py --hook       # SessionStart: --apply + commit/push autónomo, 1x/dia (selo)
rc: 0
"""
import os
import argparse
import re
import sys
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
import sp_indice  # noqa: E402
import sp_list_mod  # noqa: E402  (carrega sp-list.py)

REPO = Path(os.path.abspath(__file__)).parent.parent
STEP_DAYS = 14
ORDER = ["P3", "P2", "P1"]


def target(base, age):
    steps = max(age, 0) // STEP_DAYS
    return ORDER[min(ORDER.index(base) + steps, 2)]


def age_days(path, sp, today):
    fm = sp_indice.frontmatter(path)
    d = sp_list_mod.parse_date(fm["updated"]) if fm.get("updated") else None
    d = d or sp.created
    return (today - d).days if d else 0, fm


def plan(root, today):
    out = []
    bloqueados = {(sp.project, sp.slug) for sp, _ in sp_list_mod.eligibility(sp_list_mod.collect(root, include_done=True))[1]}
    for sp in sp_list_mod.collect(root):
        if (sp.project, sp.slug) in bloqueados:
            continue
        age, fm = age_days(sp.path, sp, today)
        base = fm["priority_base"] if re.fullmatch(r"P[123]", fm.get("priority_base", "")) else sp.priority
        new = target(base, age)
        if ORDER.index(new) > ORDER.index(sp.priority):
            out.append((sp, sp.priority, new, base, age))
    return out


def apply(sp, new, base):
    raw = sp.path.read_bytes().decode("utf-8")
    raw = re.sub(r"^priority:.*$", f"priority: {new}", raw, count=1, flags=re.M)
    if not re.search(r"^priority_base:", raw, re.M):
        raw = re.sub(r"^(priority: .*)$", rf"\1\npriority_base: {base}", raw, count=1, flags=re.M)
    sp.path.write_bytes(raw.encode("utf-8"))
    sp_indice.invalidar()


def _auto_commit():
    """Módulo auto_commit, ou None (o pacote kaizen-flow não o inclui: sem commit automático)."""
    try:
        import auto_commit
    except ImportError:
        return None
    return auto_commit


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--hook", action="store_true")
    ap.add_argument("--root", default=str(sp_list_mod.DEFAULT_ROOT))
    ap.add_argument("--stamp", default=str(REPO / ".sp-envelhecer.stamp"))
    args = ap.parse_args(argv)
    today = date.today()
    stamp = Path(args.stamp)
    if args.hook:
        if stamp.exists() and stamp.read_text().strip() == str(today):
            return 0
        args.apply = True
    rows = plan(args.root, today)
    for sp, old, new, base, age in rows:
        print(f"{sp.slug}: {old} -> {new} ({age}d parado)")
        if args.apply:
            apply(sp, new, base)
    if args.hook and rows and _auto_commit():
        auto_commit = _auto_commit()
        rel = [str(sp.path.resolve().relative_to(REPO)).replace("\\", "/") for sp, *_ in rows
               if sp.path.resolve().is_relative_to(REPO)]
        msg = auto_commit.commit_push(rel, "vault: envelhece prioridade de %d SP(s)" % len(rel))
        if msg:
            print(msg)
    if not rows:
        print("nada a subir")
    if args.hook:
        stamp.write_text(str(today))
    return 0


if __name__ == "__main__":
    sys.path.insert(0, str(__import__("pathlib").Path(__import__("os").path.abspath(__file__)).parent))
    import kf_errlog
    sys.exit(kf_errlog.executar("sp-envelhecer", main))
