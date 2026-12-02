"""Guarda da política Python/Rust: docs/rust-migracao.md lista todos os scripts e congela os `rust`."""
import hashlib
from pathlib import Path

import pytest


DOC = Path(__file__).resolve().parents[2] / "docs" / "rust-migracao.md"
SCRIPTS = Path(__file__).resolve().parent
ESTADOS = {"python", "em-migração", "rust"}
LEGADO = SCRIPTS / "python_legado.txt"
PORTADO = SCRIPTS / "python_portado.txt"

# o doc só existe no kaizen-flow; no vault (sync --to-vault) o teste não se aplica
if not DOC.exists():
    pytest.skip("docs/rust-migracao.md ausente (só no kaizen-flow)", allow_module_level=True)


def ler_tabela(path):
    """Linhas `| script | estado | sha256 | nota |` -> {script: (estado, sha256)}."""
    tabela = {}
    for linha in Path(path).read_text(encoding="utf-8").splitlines():
        if not linha.startswith("|"):
            continue
        celulas = [c.strip().strip("`") for c in linha.strip().strip("|").split("|")]
        if len(celulas) < 3 or not celulas[0].endswith(".py"):
            continue
        tabela[celulas[0]] = (celulas[1], celulas[2])
    return tabela


def scripts_nao_teste(scripts_dir):
    return {p.name for p in Path(scripts_dir).glob("*.py") if not p.name.startswith("test_")}


def ler_legado(path):
    return {l.strip() for l in Path(path).read_text(encoding="utf-8").splitlines() if l.strip() and not l.startswith("#")}


def verificar(tabela, scripts_dir, legado=None):
    """Lista de erros; vazia se a tabela está coerente com `scripts_dir`.

    Com `legado`, só os `.py` dessa lista podem estar em `python`: código novo do kf é Rust."""
    erros = []
    if legado is not None:
        erros += [f"{n}: .py novo em `python`; código novo do kf é Rust (ver docs/rust-migracao.md)"
                  for n, (estado, _) in sorted(tabela.items()) if estado == "python" and n not in legado]
    existentes = scripts_nao_teste(scripts_dir)
    erros += [f"{n}: script sem entrada na tabela" for n in sorted(existentes - tabela.keys())]
    for nome, (estado, sha) in sorted(tabela.items()):
        if estado not in ESTADOS:
            erros.append(f"{nome}: estado inválido '{estado}'")
        elif estado == "rust":
            py = Path(scripts_dir) / nome
            if py.exists() and hashlib.sha256(py.read_bytes()).hexdigest() != sha:
                erros.append(f"{nome}: marcado rust mas o .py foi editado (sha256 difere)")
        elif nome not in existentes:
            erros.append(f"{nome}: entrada sem script")
    return erros


def test_tabela_coerente_com_scripts():
    assert verificar(ler_tabela(DOC), SCRIPTS, ler_legado(LEGADO)) == []


def test_estado_invalido_falha(tmp_path):
    (tmp_path / "a.py").write_text("x = 1\n")
    assert any("estado inválido" in e for e in verificar({"a.py": ("talvez", "")}, tmp_path))


def test_script_em_falta_na_tabela_falha(tmp_path):
    (tmp_path / "a.py").write_text("x = 1\n")
    assert any("sem entrada" in e for e in verificar({}, tmp_path))


def test_entrada_sem_script_falha(tmp_path):
    assert any("sem script" in e for e in verificar({"a.py": ("python", "")}, tmp_path))


def test_rust_inalterado_passa(tmp_path):
    py = tmp_path / "a.py"
    py.write_text("x = 1\n")
    sha = hashlib.sha256(py.read_bytes()).hexdigest()
    assert verificar({"a.py": ("rust", sha)}, tmp_path) == []


def test_rust_editado_falha(tmp_path):
    py = tmp_path / "a.py"
    py.write_text("x = 1\n")
    sha = hashlib.sha256(py.read_bytes()).hexdigest()
    py.write_text("x = 2\n")
    assert any("editado" in e for e in verificar({"a.py": ("rust", sha)}, tmp_path))


def test_rust_sem_py_passa(tmp_path):
    assert verificar({"a.py": ("rust", "0" * 64)}, tmp_path) == []


def test_py_novo_em_python_falha(tmp_path):
    (tmp_path / "novo.py").write_text("x = 1\n")
    erros = verificar({"novo.py": ("python", "")}, tmp_path, legado={"velho.py"})
    assert any("código novo do kf é Rust" in e for e in erros)


def test_py_legado_em_python_passa(tmp_path):
    (tmp_path / "velho.py").write_text("x = 1\n")
    assert verificar({"velho.py": ("python", "")}, tmp_path, legado={"velho.py"}) == []


def ler_portado(path):
    return [l.strip() for l in Path(path).read_text(encoding="utf-8").splitlines() if l.strip() and not l.startswith("#")]


def test_portado_coerente():
    """Só sai do link para o vault o que existe em core/scripts e está marcado `rust` na tabela."""
    nomes = ler_portado(PORTADO)
    tabela = ler_tabela(DOC)
    erros = [f"{n}: entrada repetida" for n in set(nomes) if nomes.count(n) > 1]
    for n in nomes:
        if not (SCRIPTS / n).exists():
            erros.append(f"{n}: listado como portado mas não existe em core/scripts")
        elif not n.startswith("test_") and tabela.get(n, ("", ""))[0] != "rust":
            erros.append(f"{n}: fora do link só se estiver `rust` na tabela")
    assert sorted(erros) == []
