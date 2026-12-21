import os
from pathlib import Path

_ROOT = Path(__file__).resolve().parents[2]
for _p in (_ROOT / "rust" / "target" / "debug" / "kf", _ROOT / "rust" / "target" / "release" / "kf"):
    if _p.exists():
        os.environ.setdefault("KF_BIN", str(_p))
        break
