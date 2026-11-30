#!/usr/bin/env python3
"""`kaizen version`: imprime {"version": ...} (referência Python do `kf version`).

Uso:
  python -I core/scripts/kf_version.py
rc: 0 sempre
"""
import json
import sys
from pathlib import Path


def read_version(root: Path) -> str:
    return str(json.loads((root / "package.json").read_text(encoding="utf-8"))["version"])


def main() -> int:
    root = Path(__file__).resolve().parents[2]
    print(json.dumps({"version": read_version(root)}))
    return 0


if __name__ == "__main__":
    sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
    import kf_shim
    _rc = kf_shim.delegar("version")
    if _rc is not None:
        sys.exit(_rc)
    sys.exit(main())
