"""Testes de kf_rust_latencia: materializa o 1.º caso de paridade e mede .py vs `kf` (mediana)."""
import json
import sys

import kf_rust_latencia as lat


def _caso(tmp_path, nome="x"):
    d = tmp_path / f"parity-{nome}"
    d.mkdir()
    (d / "001.json").write_text(json.dumps({"name": "001", "args": ["a.txt"], "files": {"a.txt": "ola"}, "stdin": "in", "env": {"K": "{root}"}}), encoding="utf-8")
    return d


def test_primeiro_caso_ordenado(tmp_path):
    d = _caso(tmp_path)
    (d / "000.json").write_text(json.dumps({"name": "000"}), encoding="utf-8")
    assert lat.primeiro_caso(d)["name"] == "000"


def test_medir_caso_corre_nos_dois_lados_com_ficheiros_e_stdin(tmp_path):
    caso = lat.primeiro_caso(_caso(tmp_path))
    prog = "import sys,os;assert open(sys.argv[1]).read()=='ola';assert sys.stdin.read()=='in';assert os.path.isdir(os.environ['K'])"
    r = lat.medir_caso(caso, [sys.executable, "-c", prog], [sys.executable, "-c", prog], n=3, warmup=1)
    assert r["py"]["n"] == 3 and r["kf"]["n"] == 3
    assert r["py"]["p50"] > 0 and r["razao"] > 0


def test_main_json_sem_binario_devolve_2(tmp_path, capsys, monkeypatch):
    monkeypatch.setattr(lat, "kf_bin", lambda: None)
    assert lat.main(["--json"]) == 2
    assert "kf" in capsys.readouterr().err
