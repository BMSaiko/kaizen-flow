"""Golden de `kf sp-cobertura-diff` sobre repo git real em tmp_path (added-lines precisa de diff git).

O `.py` foi removido na fase 6; os 13 cenários sobrevivem como golden só-do-`kf` com rc e
stdout congelados (paridade py↔Rust provada na fase 4 antes da remoção).
"""
import json
import os
import subprocess
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

CODIGO = "def f(x):\n    a = x + 1\n    b = a * 2\n    return b\n"


def git(d, *a):
    subprocess.run(["git", "-C", str(d), *a], check=True, capture_output=True)


def repo_com_diff(tmp_path, extra=None):
    tmp_path.mkdir(parents=True, exist_ok=True)
    git(tmp_path, "init", "-q")
    git(tmp_path, "config", "user.email", "t@t")
    git(tmp_path, "config", "user.name", "t")
    (tmp_path / "base.py").write_text("x = 1\n", encoding="utf-8")
    git(tmp_path, "add", "-A")
    git(tmp_path, "commit", "-qm", "base")
    (tmp_path / "src").mkdir()
    (tmp_path / "src" / "mod.py").write_text(CODIGO, encoding="utf-8")
    for nome, texto in (extra or {}).items():
        (tmp_path / nome).write_text(texto, encoding="utf-8")
    return tmp_path


def lcov(tmp_path, hits):
    linhas = ["SF:src/mod.py"] + [f"DA:{n},{h}" for n, h in hits.items()] + ["end_of_record"]
    p = tmp_path / "lcov.info"
    p.write_text("\n".join(linhas) + "\n", encoding="utf-8")
    return str(p)


def _s_100(repo):
    return ["--cobertura", lcov(repo, {1: 1, 2: 3, 3: 1, 4: 1})]


def _s_50(repo):
    return ["--cobertura", lcov(repo, {1: 1, 2: 0, 3: 0, 4: 1})]


def _s_sem_codigo(repo):
    (repo / "tests").mkdir()
    (repo / "README.md").write_text("# x\n", encoding="utf-8")
    (repo / "cfg.json").write_text("{}\n", encoding="utf-8")
    (repo / "tests" / "a.py").write_text("def t():\n    assert 1\n", encoding="utf-8")
    (repo / "src" / "mod.py").unlink()
    return ["--cobertura", lcov(repo, {1: 0})]


def _s_limiar_arg(repo):
    return ["--cobertura", lcov(repo, {1: 1, 2: 0, 3: 0, 4: 1}), "--limiar", "50"]


def _s_limiar_config(repo):
    (repo / "kaizen.config.json").write_text('{"qualidade": {"coberturaDiff": 40}}', encoding="utf-8")
    return ["--cobertura", lcov(repo, {1: 1, 2: 0, 3: 0, 4: 1})]


def _s_nao_executaveis(repo):
    return ["--cobertura", lcov(repo, {2: 1, 3: 1})]


def _s_sem_relatorio(repo):
    return []


def _s_ilegivel(repo):
    (repo / "mau.xml").write_text("<coverage", encoding="utf-8")
    return ["--cobertura", str(repo / "mau.xml")]


def _s_por_defeito(repo):
    (repo / "coverage").mkdir()
    (repo / "coverage" / "lcov.info").write_text(Path(lcov(repo, {1: 1, 2: 1, 3: 1, 4: 1})).read_text(encoding="utf-8"), encoding="utf-8")
    return []


def _s_json(repo):
    j = repo / "c.json"
    j.write_text(json.dumps({"files": {"src/mod.py": {"executed_lines": [1, 2], "missing_lines": [3, 4]}}}), encoding="utf-8")
    return ["--cobertura", str(j)]


def _s_json_limiar(repo):
    j = repo / "c.json"
    j.write_text(json.dumps({"files": {"src/mod.py": {"executed_lines": [1, 2], "missing_lines": [3, 4]}}}), encoding="utf-8")
    return ["--cobertura", str(j), "--limiar", "50"]


def _s_xml_absoluto(repo):
    x = repo / "c.xml"
    x.write_text(f'<coverage><sources><source>{repo / "src"}</source></sources><packages><package><classes>'
                 '<class filename="mod.py"><lines><line number="1" hits="1"/><line number="2" hits="1"/>'
                 '<line number="3" hits="1"/><line number="4" hits="1"/></lines></class></classes></package></packages></coverage>', encoding="utf-8")
    return ["--cobertura", str(x)]


def _s_sem_dados(repo):
    (repo / "src" / "mod.py").rename(repo / "src" / "outro.py")
    return ["--cobertura", lcov(repo, {1: 1})]


def _s_xml_branch(repo):
    x = repo / "b.xml"
    x.write_text('<coverage><packages><package><classes><class filename="src/mod.py"><lines>'
                 '<line number="1" hits="1" branch="true" condition-coverage="100% (2/2)"/>'
                 '<line number="2" hits="1" branch="true" condition-coverage="100% (2/2)"/>'
                 '<line number="3" hits="1" branch="true" condition-coverage="100% (2/2)"/>'
                 '<line number="4" hits="1" branch="true" condition-coverage="100% (2/2)"/>'
                 '</lines></class></classes></package></packages></coverage>', encoding="utf-8")
    return ["--cobertura", str(x)]


def _cenarios():
    """(nome, rc congelado, setup(repo), stdout esperado) — setup devolve args extra."""
    return [
        ("100-coberto-rc0", 0, _s_100, "100.0% (4/4)"),
        ("50-parcial-rc1", 1, _s_50, "50.0% (2/4)"),
        ("sem-linhas-de-codigo-rc0", 0, _s_sem_codigo, "sem linhas de código"),
        ("limiar-por-argumento-rc0", 0, _s_limiar_arg, "limiar 50%"),
        ("limiar-por-config-rc0", 0, _s_limiar_config, "limiar 40%"),
        ("nao-executaveis-nao-contam-rc0", 0, _s_nao_executaveis, "(2/2)"),
        ("sem-relatorio-rc2", 2, _s_sem_relatorio, None),
        ("relatorio-ilegivel-rc2", 2, _s_ilegivel, None),
        ("relatorio-por-defeito-coverage-rc0", 0, _s_por_defeito, "100.0% (4/4)"),
        ("json-coverage-py-rc1", 1, _s_json, "50.0% (2/4)"),
        ("json-coverage-py-limiar-rc0", 0, _s_json_limiar, "limiar 50%"),
        ("xml-source-absoluto-rc0", 0, _s_xml_absoluto, "100.0% (4/4)"),
        ("xml-branch-atributos-rc0", 0, _s_xml_branch, "100.0% (4/4)"),
        ("sem-dados-nao-contado-rc0", 0, _s_sem_dados, "sem dados de cobertura"),
    ]


@pytest.fixture()
def kf():
    bin_ = _kf_bin()
    if not bin_:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    return bin_


@pytest.mark.parametrize("cenario", _cenarios(), ids=[c[0] for c in _cenarios()])
def test_golden(kf, tmp_path, cenario):
    nome, rc_esperado, setup, esperado = cenario
    repo = repo_com_diff(tmp_path / "repo")
    args = setup(repo)
    cmd = [kf, "sp-cobertura-diff", "--repo", str(repo), "--base", "HEAD", *args]
    env = {
        **os.environ,
        "KF_BIN": kf,
        "KF_ERRLOG": str(Path(tempfile.gettempdir()) / "kf-parity-cobertura-errlog.jsonl"),
    }
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", env=env, cwd=str(repo))
    assert r.returncode == rc_esperado, f"{nome}: rc={r.returncode} esperado={rc_esperado}\nstdout={r.stdout!r}\nstderr={r.stderr!r}"
    if esperado:
        assert esperado in r.stdout, f"{nome}: {esperado!r} ausente de {r.stdout!r}"
    if nome == "50-parcial-rc1":
        assert "sem cobertura: src/mod.py:2,3" in r.stdout
    if nome == "sem-relatorio-rc2":
        assert "sem relatório" in r.stderr
