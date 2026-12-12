"""Binário `kf` fresco para os testes de paridade: helper extraído do teste de paridade antigo (aposentado na fase 6 do SP `kaizenflow-nativo-testes-2026-11-29`); mesma lógica, sem alteração de comportamento."""
import os
import shutil
import subprocess
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]

_COMPILADO: set[tuple[str, str]] = set()


def _kf_bin() -> str | None:
    """`kf` fresco: `KF_BIN` tal e qual; se já há binário (release, senão debug), `cargo build` do mesmo perfil
    (incremental, no-op se fresco) uma vez por sessão. Sem binário: None (skip). Sem `cargo`: falha com a instrução."""
    explicito = os.environ.get("KF_BIN", "")
    if explicito and Path(explicito).is_file():
        return explicito
    exe = "kf.exe" if os.name == "nt" else "kf"
    rust = ROOT / "rust"
    for perfil in ("release", "debug"):
        bin_ = rust / "target" / perfil / exe
        if bin_.is_file():
            break
    else:
        return None
    if (rust / "Cargo.toml").is_file() and (str(rust), perfil) not in _COMPILADO:
        instrucao = f"cargo build {'--release ' if perfil == 'release' else ''}--manifest-path rust/Cargo.toml"
        cargo = shutil.which("cargo")
        if not cargo:
            pytest.fail(f"binário kf pode estar velho e `cargo` não está no PATH: corre `{instrucao}` ou define KF_BIN", pytrace=False)
            return None
        cmd = [cargo, "build", *(["--release"] if perfil == "release" else []), "--manifest-path", str(rust / "Cargo.toml")]
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode:
            pytest.fail(f"cargo build falhou (rc {r.returncode}): {(r.stderr or r.stdout).strip()[-500:]}", pytrace=False)
        _COMPILADO.add((str(rust), perfil))
    return str(bin_)
