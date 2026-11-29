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


def test_kf_bin_usa_env_e_devolve_none_sem_binario(tmp_path, monkeypatch):
    f = tmp_path / "kf"
    f.write_text("", encoding="utf-8")
    monkeypatch.setenv("KF_BIN", str(f))
    assert lat.kf_bin() == str(f)
    monkeypatch.setenv("KF_BIN", str(tmp_path / "nao-existe"))
    monkeypatch.setattr(lat, "ROOT", tmp_path)
    assert lat.kf_bin() is None


def test_corrida_materializa_files_bytes(tmp_path):
    caso = {"files_bytes": {"b.bin": "01 02"}, "args": ["b.bin"]}
    prog = "import sys;assert open(sys.argv[1],'rb').read()==b'\\x01\\x02'"
    assert lat._corrida([sys.executable, "-c", prog], caso) > 0


def test_main_tabela_e_json(tmp_path, monkeypatch, capsys):
    d = tmp_path / "fixtures" / "parity-x"
    d.mkdir(parents=True)
    (d / "001.json").write_text(json.dumps({"name": "001"}), encoding="utf-8")
    monkeypatch.setattr(lat, "FIXTURES", tmp_path / "fixtures")
    monkeypatch.setattr(lat, "COMANDOS", {"x": "x.py"})
    monkeypatch.setattr(lat, "kf_bin", lambda: sys.executable)
    monkeypatch.setattr(lat, "HERE", tmp_path)
    assert lat.main(["-n", "2", "--warmup", "0"]) == 0
    assert "x" in capsys.readouterr().out
    assert lat.main(["x", "-n", "2", "--warmup", "0", "--json"]) == 0
    assert json.loads(capsys.readouterr().out)["comandos"]["x"]["py"]["n"] == 2
