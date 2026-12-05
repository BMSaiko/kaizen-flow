"""Carrega scripts/sp-list.py (nome com hífen) como módulo.

Uso: módulo importado por os testes e scripts que usam sp-list.py; sem execução direta
rc: n/a
"""
import sys
from pathlib import Path
sys.path.insert(0, str(__import__('pathlib').Path(__import__("os").path.abspath(__file__)).parent))
from kaizen_engine import load_path  # noqa: E402

_m = load_path(Path(__import__("os").path.abspath(__file__)).parent / "sp-list.py", "sp_list", fresh=True)
globals().update({k: v for k, v in vars(_m).items() if not k.startswith("__")})
