"""Testes de kf_rust_metricas: loc, subprocess, refs, teste e lado por script, Python vs Rust."""
import json
import subprocess
import sys
from pathlib import Path

import pytest

import kf_rust_metricas as m

AQUI = Path(__file__).resolve().parent


@pytest.fixture()
def repo(tmp_path):
    s = tmp_path / "scripts"
    s.mkdir()
    (s / "orquestra.py").write_text(
        "import subprocess\n\n\ndef f():\n    subprocess.run(['x'])\n    subprocess.Popen(['y'])\n", encoding="utf-8")
    (s / "folha.py").write_text("def g():\n    return 1\n", encoding="utf-8")
    (s / ("test_" + "folha.py")).write_text("import folha\n", encoding="utf-8")
    (s / "usa.py").write_text("import orquestra\nfrom folha import g\n", encoding="utf-8")
    (s / "conftest.py").write_text("", encoding="utf-8")
    r = tmp_path / "rust" / "kf-x" / "src"
    r.mkdir(parents=True)
    (r / "lib.rs").write_text("use std::process::Command;\nfn a() {\n    Command::new(\"x\");\n}\n", encoding="utf-8")
    (r / "main.rs").write_text("fn main() {}\n", encoding="utf-8")
    (tmp_path / "rust" / "target" / "debug").mkdir(parents=True)
    (tmp_path / "rust" / "target" / "debug" / "lixo.rs").write_text("fn x() {}\n", encoding="utf-8")
    doc = tmp_path / "rust-migracao.md"
    doc.write_text("| script | estado | sha256 | nota |\n|---|---|---|---|\n"
                   "| `folha.py` | em-migração |  |  |\n| `orquestra.py` | python |  |  |\n", encoding="utf-8")
    return tmp_path


def por_nome(linhas):
    return {x["script"]: x for x in linhas}


def test_python_loc_subprocess_refs_teste(repo):
    py = por_nome([x for x in m.metricas(repo / "scripts", repo / "rust", repo / "rust-migracao.md") if x["lado"] != "rust"])
    assert set(py) == {"orquestra.py", "folha.py", "usa.py"}  # sem testes nem conftest
    assert py["orquestra.py"]["loc"] == 6
    assert py["orquestra.py"]["subprocess"] == 3  # import + run + Popen
    assert py["folha.py"]["subprocess"] == 0
    assert py["folha.py"]["tem_teste"] is True
    assert py["orquestra.py"]["tem_teste"] is False
    assert py["orquestra.py"]["refs"] == 1  # usa.py
    assert py["folha.py"]["refs"] == 1  # usa.py (o teste não conta)
    assert py["usa.py"]["refs"] == 0


def test_lado_vem_do_doc(repo):
    py = por_nome(m.metricas(repo / "scripts", repo / "rust", repo / "rust-migracao.md"))
    assert py["folha.py"]["lado"] == "em-migração"
    assert py["orquestra.py"]["lado"] == "python"
    assert py["usa.py"]["lado"] == "python"  # sem linha no doc


def test_rust_por_crate_sem_target(repo):
    rs = [x for x in m.metricas(repo / "scripts", repo / "rust", None) if x["lado"] == "rust"]
    assert [x["script"] for x in rs] == ["kf-x"]
    assert rs[0]["loc"] == 5
    assert rs[0]["subprocess"] == 1
    assert rs[0]["tem_teste"] is False


def test_resumo_percentagens(repo):
    r = m.resumo(m.metricas(repo / "scripts", repo / "rust", repo / "rust-migracao.md"))
    assert r["scripts_total"] == 3
    assert r["scripts_migrados"] == 1
    assert r["pct_scripts"] == pytest.approx(33.3, abs=0.1)
    assert r["loc_python"] == 6 + 2 + 2
    assert r["loc_rust"] == 5


def test_cli_json_rc0(repo):
    p = subprocess.run([sys.executable, "-I", str(AQUI / "kf_rust_metricas.py"), "--scripts", str(repo / "scripts"),
                        "--rust", str(repo / "rust"), "--doc", str(repo / "rust-migracao.md")],
                       capture_output=True, text=True)
    assert p.returncode == 0
    d = json.loads(p.stdout)
    assert {"resumo", "scripts"} <= set(d)
    assert {"script", "loc", "subprocess", "refs", "tem_teste", "lado"} <= set(d["scripts"][0])


def test_cli_pasta_inexistente_rc2(tmp_path):
    p = subprocess.run([sys.executable, "-I", str(AQUI / "kf_rust_metricas.py"), "--scripts", str(tmp_path / "nao")],
                       capture_output=True, text=True)
    assert p.returncode == 2


def test_main_em_processo_json_e_rc(repo, tmp_path, capsys):
    rc = m.main(["--scripts", str(repo / "scripts"), "--rust", str(repo / "rust"), "--doc", str(repo / "rust-migracao.md")])
    assert rc == 0
    assert json.loads(capsys.readouterr().out)["resumo"]["scripts_total"] >= 3
    assert m.main(["--scripts", str(tmp_path / "nada")]) == 2
    assert "inexistente" in capsys.readouterr().err
