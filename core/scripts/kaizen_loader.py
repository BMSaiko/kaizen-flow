"""Carregador partilhado dos scripts irmãos: `load` (por nome) e `load_path` (por caminho).

É um importador dinâmico de Python, sem porta Rust: fica no repo e é o que o vault e os testes
importam para carregar os `.py` com hífen. O motor `kaizen_engine` que o alojava foi apagado (ADR 0013).

Uso: `kaizen_loader.load("kaizen_config")`, `kaizen_loader.load_path(caminho)`; sem execução direta
rc: n/a
"""
from __future__ import annotations

import importlib.util
import os
import sys
from os import PathLike
from pathlib import Path
from types import ModuleType

HERE = Path(os.path.abspath(__file__)).parent


def _pastas_irmaos() -> list[Path]:
    """Onde procurar os irmãos: primeiro o `scripts/` de quem chama, depois o `sys.path`, por último o do carregador.

    A pasta de `sys.argv[0]` sem `.resolve()`: num repo ligado é o `scripts/` dele (symlink do carregador), e é essa
    a raiz que os irmãos expõem (`DEFAULT_ROOT`). O `sys.path` já leva HERE, daí vir depois do chamador.
    """
    entrada = os.path.dirname(os.path.abspath(sys.argv[0])) if sys.argv and sys.argv[0] else ""
    return [Path(d) for d in [entrada, *sys.path] if d] + [HERE]


def load(name: str) -> ModuleType:
    """Carrega `scripts/<name>.py` (nome com hífen incluído) uma só vez por processo, preferindo o irmão de quem chama."""
    ficheiro = f"{name}.py"
    alvo = next((p / ficheiro for p in _pastas_irmaos() if (p / ficheiro).is_file()), HERE / ficheiro)
    return load_path(alvo, name.replace("-", "_"))


def load_path(path: str | PathLike[str], name: str | None = None, *, register: bool = True, fresh: bool = False) -> ModuleType:
    """Carrega o ficheiro `path` como módulo (nomes com hífen não se importam).

    `name`: nome em `sys.modules` (omissão: o nome do ficheiro com `-` trocado por `_`).
    `register`: põe o módulo em `sys.modules` antes de o executar; se falhar, o nome volta ao que era (EC-013).
    `fresh`: volta a executar mesmo que o nome já esteja registado; sem isto, o módulo registado é reutilizado.
    """
    target = Path(path)
    if not target.is_file():
        raise FileNotFoundError(f"script não encontrado: {target}")
    name = name or target.stem.replace("-", "_")
    if register and not fresh and name in sys.modules:
        return sys.modules[name]
    spec = importlib.util.spec_from_file_location(name, target)
    if spec is None or spec.loader is None:
        raise ImportError(f"não é um módulo Python: {target}")
    mod = importlib.util.module_from_spec(spec)
    previous = sys.modules.get(name)
    if register:
        sys.modules[name] = mod
    try:
        spec.loader.exec_module(mod)
    except BaseException:
        if register:
            if previous is None:
                sys.modules.pop(name, None)
            else:
                sys.modules[name] = previous
        raise
    return mod
