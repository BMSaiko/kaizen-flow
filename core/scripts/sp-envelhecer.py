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
import argparse
import json
import os
import re
import shutil
import sys
from datetime import date
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(os.path.abspath(__file__)).parent))
from painel_backend import run_hidden  # noqa: E402

REPO = Path(os.path.abspath(__file__)).parent.parent


def _kf():
    exe = os.environ.get("KF_BIN") or shutil.which("kf")
    if not exe:
        raise RuntimeError("kf binary not found on PATH (set KF_BIN)")
    return exe


def plan(root, today):
    cmd = [_kf(), "sp-envelhecer-plan", "--json"] + (["--root", str(root)] if root else [])
    r = run_hidden(cmd, capture_output=True, text=True, env={**os.environ, "KF_HOJE": today.isoformat()})
    if r.returncode != 0:
        raise RuntimeError(f"kf sp-envelhecer-plan rc={r.returncode}: {r.stderr.strip()}")
    return [(SimpleNamespace(slug=x["slug"], path=Path(x["path"])), x["old"], x["new"], x["base"], x["age"])
            for x in json.loads(r.stdout)]


def apply(sp, new, base):
    raw = sp.path.read_bytes().decode("utf-8")
    raw = re.sub(r"^priority:.*$", f"priority: {new}", raw, count=1, flags=re.M)
    if not re.search(r"^priority_base:", raw, re.M):
        raw = re.sub(r"^(priority: .*)$", rf"\1\npriority_base: {base}", raw, count=1, flags=re.M)
    sp.path.write_bytes(raw.encode("utf-8"))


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
    ap.add_argument("--root", default=None)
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
