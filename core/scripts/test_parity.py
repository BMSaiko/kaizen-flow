import os
import sys
from pathlib import Path

import pytest

import parity

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FIXTURES = HERE / "fixtures" / "parity"


def _py(code):
    return [sys.executable, "-c", code]


def test_caso_igual_passa():
    code = "import sys; print('olá'); open('out.txt','w').write('x'); sys.exit(3)"
    assert parity.run_parity({"name": "igual", "args": []}, _py(code), _py(code)) == ""


def test_rc_stdout_e_ficheiros_divergentes_falham_com_diff():
    a = _py("print('a'); open('f.txt','w').write('1')")
    b = _py("import sys; print('b'); open('g.txt','w').write('1'); sys.exit(1)")
    d = parity.run_parity({"name": "diverge", "args": []}, a, b)
    assert d.startswith("--- py (diverge)")
    for esperado in ("-rc: 0", "+rc: 1", "-a", "+b", "-touched: f.txt", "+touched: g.txt"):
        assert esperado in d


def test_ficheiros_do_caso_e_args_chegam_aos_dois_lados():
    code = "import sys; print(open('in.txt').read(), sys.argv[1:])"
    case = {"name": "in", "args": ["x"], "files": {"in.txt": "dados"}}
    assert parity.run_parity(case, _py(code), _py(code)) == ""


def test_env_do_caso_chega_aos_dois_lados_e_resolve_o_diretorio_do_caso():
    code = "import os; print(os.environ['KF_X'].endswith('/a'), os.path.samefile(os.environ['KF_X'][:-2], os.getcwd()), os.environ.get('PATH') is not None)"
    case = {"name": "env", "args": [], "env": {"KF_X": "{root}/a"}}
    assert parity._run(_py(code), case)["stdout"].split() == ["True", "True", "True"]
    assert parity.run_parity(case, _py(code), _py(code)) == ""


def test_main_devolve_1_e_imprime_o_diff(tmp_path, capsys):
    f = tmp_path / "c.json"
    f.write_text('{"name": "m", "args": []}')
    um, dois = tmp_path / "um.py", tmp_path / "dois.py"
    um.write_text("print(1)")
    dois.write_text("print(2)")
    py = f'"{sys.executable}" "{um}"'
    assert parity.main(["--py", py, "--rs", py, str(f)]) == 0
    assert parity.main(["--py", py, "--rs", f'"{sys.executable}" "{dois}"', str(f)]) == 1
    assert "DIFF m" in capsys.readouterr().out


def _kf_bin():
    exe = "kf.exe" if os.name == "nt" else "kf"
    cands = [os.environ.get("KF_BIN", ""), *(str(ROOT / "rust" / "target" / t / exe) for t in ("release", "debug"))]
    return next((c for c in cands if c and Path(c).is_file()), None)


def test_caso_version_py_vs_kf_real():
    """Caso de exemplo: kaizen version (.py) igual ao `kf version`; salta se o binário não foi compilado."""
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    cases = parity.load_cases([FIXTURES])
    assert [c["name"] for c in cases] == ["version"]
    for c in cases:
        assert parity.run_parity(c, [sys.executable, str(HERE / "kf_version.py")], [kf]) == ""


def test_entrypoint_script(monkeypatch, tmp_path):
    import runpy
    f = tmp_path / "c.json"
    f.write_text('{"name": "m", "args": []}')
    py = f'"{sys.executable}" "{tmp_path / "x.py"}"'
    (tmp_path / "x.py").write_text("print(1)")
    monkeypatch.setattr(sys, "argv", ["parity.py", "--py", py, "--rs", py, str(f)])
    with pytest.raises(SystemExit) as e:
        runpy.run_path(str(Path(parity.__file__)), run_name="__main__")
    assert e.value.code == 0


def test_correr_conteudo_devolve_rc_stdout_normalizado_e_ficheiros():
    cmd = [sys.executable, "-c", "import os,sys;open('o.txt','w').write('x');print(os.getcwd());sys.exit(3)"]
    rc, out, ficheiros = parity.correr_conteudo(cmd, {"args": [], "files": {"d/a.txt": "ola"}})
    assert rc == 3
    assert out.strip() == "<raiz>"
    assert ficheiros == {"d/a.txt": b"ola", "o.txt": b"x"}


def test_correr_conteudo_env_e_args():
    cmd = [sys.executable, "-c", "import os,sys;print(os.environ['KF_T'],sys.argv[1])"]
    rc, out, _ = parity.correr_conteudo(cmd, {"args": ["z"], "env": {"KF_T": "v"}})
    assert (rc, out.strip()) == (0, "v z")
