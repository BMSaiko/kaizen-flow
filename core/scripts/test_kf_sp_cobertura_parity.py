"""Paridade py↔Rust de sp-cobertura-diff: repo git real em tmp_path (added-lines precisa de diff git).

Compara rc e stdout entre `sp-cobertura-diff.py` e `kf sp-cobertura-diff`; o stderr só se
compara quando as mensagens são determinísticas (falta de relatório).
"""
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent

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


def _corre(kf, repo, cmd, *args):
    env = {**os.environ, "KF_BIN": kf}
    r = subprocess.run([*cmd, *args], capture_output=True, text=True, encoding="utf-8", env=env, cwd=str(repo))
    return r.returncode, r.stdout, r.stderr


def _cenarios():
    """(nome, setup(repo), args(repo), stdout esperado em rc0/1) — setup devolve args extra ou None."""
    def s_100(repo):
        return ["--cobertura", lcov(repo, {1: 1, 2: 3, 3: 1, 4: 1})]

    def s_50(repo):
        return ["--cobertura", lcov(repo, {1: 1, 2: 0, 3: 0, 4: 1})]

    def s_sem_codigo(repo):
        (repo / "tests").mkdir()
        (repo / "README.md").write_text("# x\n", encoding="utf-8")
        (repo / "cfg.json").write_text("{}\n", encoding="utf-8")
        (repo / "tests" / "a.py").write_text("def t():\n    assert 1\n", encoding="utf-8")
        (repo / "src" / "mod.py").unlink()
        return ["--cobertura", lcov(repo, {1: 0})]

    def s_limiar_arg(repo):
        return ["--cobertura", lcov(repo, {1: 1, 2: 0, 3: 0, 4: 1}), "--limiar", "50"]

    def s_limiar_config(repo):
        (repo / "kaizen.config.json").write_text('{"qualidade": {"coberturaDiff": 40}}', encoding="utf-8")
        return ["--cobertura", lcov(repo, {1: 1, 2: 0, 3: 0, 4: 1})]

    def s_nao_executaveis(repo):
        return ["--cobertura", lcov(repo, {2: 1, 3: 1})]

    def s_sem_relatorio(repo):
        return []

    def s_ilegivel(repo):
        (repo / "mau.xml").write_text("<coverage", encoding="utf-8")
        return ["--cobertura", str(repo / "mau.xml")]

    def s_por_defeito(repo):
        (repo / "coverage").mkdir()
        (repo / "coverage" / "lcov.info").write_text(Path(lcov(repo, {1: 1, 2: 1, 3: 1, 4: 1})).read_text(encoding="utf-8"), encoding="utf-8")
        return []

    def s_json(repo):
        j = repo / "c.json"
        j.write_text(json.dumps({"files": {"src/mod.py": {"executed_lines": [1, 2], "missing_lines": [3, 4]}}}), encoding="utf-8")
        return ["--cobertura", str(j)]

    def s_json_limiar(repo):
        j = repo / "c.json"
        j.write_text(json.dumps({"files": {"src/mod.py": {"executed_lines": [1, 2], "missing_lines": [3, 4]}}}), encoding="utf-8")
        return ["--cobertura", str(j), "--limiar", "50"]

    def s_xml_absoluto(repo):
        x = repo / "c.xml"
        x.write_text(f'<coverage><sources><source>{repo / "src"}</source></sources><packages><package><classes>'
                     '<class filename="mod.py"><lines><line number="1" hits="1"/><line number="2" hits="1"/>'
                     '<line number="3" hits="1"/><line number="4" hits="1"/></lines></class></classes></package></packages></coverage>', encoding="utf-8")
        return ["--cobertura", str(x)]

    def s_sem_dados(repo):
        (repo / "src" / "mod.py").rename(repo / "src" / "outro.py")
        return ["--cobertura", lcov(repo, {1: 1})]

    return [
        ("100-coberto-rc0", s_100, "100.0% (4/4)"),
        ("50-parcial-rc1", s_50, "50.0% (2/4)"),
        ("sem-linhas-de-codigo-rc0", s_sem_codigo, "sem linhas de código"),
        ("limiar-por-argumento-rc0", s_limiar_arg, "limiar 50%"),
        ("limiar-por-config-rc0", s_limiar_config, "limiar 40%"),
        ("nao-executaveis-nao-contam-rc0", s_nao_executaveis, "(2/2)"),
        ("sem-relatorio-rc2", s_sem_relatorio, None),
        ("relatorio-ilegivel-rc2", s_ilegivel, None),
        ("relatorio-por-defeito-coverage-rc0", s_por_defeito, "100.0% (4/4)"),
        ("json-coverage-py-rc1", s_json, "50.0% (2/4)"),
        ("json-coverage-py-limiar-rc0", s_json_limiar, "limiar 50%"),
        ("xml-source-absoluto-rc0", s_xml_absoluto, "100.0% (4/4)"),
        ("sem-dados-nao-contado-rc0", s_sem_dados, "sem dados de cobertura"),
    ]


@pytest.fixture()
def kf():
    bin_ = _kf_bin()
    if not bin_:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    return bin_


@pytest.mark.parametrize("nome,setup,esperado", _cenarios(), ids=[c[0] for c in _cenarios()])
def test_parity(kf, tmp_path, nome, setup, esperado):
    repo = repo_com_diff(tmp_path / "repo")
    args = setup(repo)
    base = ["--repo", str(repo), "--base", "HEAD"]
    py = [sys.executable, "-I", str(HERE / "sp-cobertura-diff.py"), *base, *args]
    rs = [kf, "sp-cobertura-diff", *base, *args]
    rc_py, out_py, err_py = _corre(kf, repo, py)
    rc_rs, out_rs, err_rs = _corre(kf, repo, rs)
    assert rc_py == rc_rs, f"{nome}: rc py={rc_py} rs={rc_rs}"
    assert out_py == out_rs, f"{nome}: stdout diverge\npy={out_py!r}\nrs={out_rs!r}"
    if esperado:
        assert esperado in out_rs, f"{nome}: {esperado!r} ausente de {out_rs!r}"
    if nome == "50-parcial-rc1":
        assert "sem cobertura: src/mod.py:2,3" in out_rs
    if nome == "sem-relatorio-rc2":
        assert err_py == err_rs, f"{nome}: stderr diverge\npy={err_py!r}\nrs={err_rs!r}"
        assert "sem relatório" in err_rs