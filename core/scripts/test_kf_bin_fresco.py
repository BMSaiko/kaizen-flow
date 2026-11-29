"""`_kf_bin()` refresca um binário existente via `cargo build` (incremental) uma vez por sessão."""
import os
import stat
import sys

import pytest

import test_parity as tp

pytestmark = pytest.mark.skipif(os.name == "nt", reason="cargo falso com shebang; a lógica é independente do SO")

EXE = "kf.exe" if os.name == "nt" else "kf"


@pytest.fixture(autouse=True)
def _iso(monkeypatch, tmp_path):
    tp._COMPILADO.clear()
    monkeypatch.delenv("KF_BIN", raising=False)
    monkeypatch.setattr(tp, "ROOT", tmp_path)
    (tmp_path / "rust").mkdir()
    yield
    tp._COMPILADO.clear()


def _cargo_toml(root):
    (root / "rust" / "Cargo.toml").write_text("")


def _bin(root, perfil="release"):
    p = root / "rust" / "target" / perfil / EXE
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text("kf")
    return p


def _fake_cargo(tmp_path, monkeypatch, rc=0, cria=True):
    d = tmp_path / "fakebin"
    d.mkdir(exist_ok=True)
    log = tmp_path / "cargo.log"
    alvo = tmp_path / "rust" / "target" / "release" / EXE
    corpo = f"import sys,pathlib\nopen({str(log)!r},'a').write(' '.join(sys.argv[1:])+'\\n')\n"
    if cria:
        corpo += f"p=pathlib.Path({str(alvo)!r});p.parent.mkdir(parents=True,exist_ok=True);p.write_text('kf')\n"
    corpo += f"sys.exit({rc})\n"
    f = d / "cargo"
    f.write_text(f"#!{sys.executable}\n{corpo}")
    f.chmod(f.stat().st_mode | stat.S_IXUSR)
    monkeypatch.setenv("PATH", str(d))
    return log


def _sem_cargo(monkeypatch, tmp_path):
    monkeypatch.setenv("PATH", str(tmp_path / "vazio"))


def test_kf_bin_explicito_nao_compila(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    log = _fake_cargo(tmp_path, monkeypatch)
    x = tmp_path / "meu-kf"
    x.write_text("x")
    monkeypatch.setenv("KF_BIN", str(x))
    assert tp._kf_bin() == str(x)
    assert not log.exists()


def test_binario_release_existente_passa_pelo_cargo_release(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    b = _bin(tmp_path)
    log = _fake_cargo(tmp_path, monkeypatch)
    assert tp._kf_bin() == str(b)
    assert log.read_text().strip() == f"build --release --manifest-path {tmp_path / 'rust' / 'Cargo.toml'}"


def test_so_debug_usa_cargo_sem_release(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    b = _bin(tmp_path, "debug")
    log = _fake_cargo(tmp_path, monkeypatch)
    assert tp._kf_bin() == str(b)
    assert log.read_text().strip() == f"build --manifest-path {tmp_path / 'rust' / 'Cargo.toml'}"


def test_release_tem_prioridade_sobre_debug(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _bin(tmp_path, "debug")
    r = _bin(tmp_path)
    _fake_cargo(tmp_path, monkeypatch)
    assert tp._kf_bin() == str(r)


def test_compila_so_uma_vez_por_sessao(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _bin(tmp_path)
    log = _fake_cargo(tmp_path, monkeypatch)
    tp._kf_bin()
    tp._kf_bin()
    assert len(log.read_text().splitlines()) == 1


def test_sem_binario_salta_sem_compilar(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    log = _fake_cargo(tmp_path, monkeypatch)
    assert tp._kf_bin() is None
    assert not log.exists()


def test_sem_cargo_falha_com_instrucao(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _bin(tmp_path)
    _sem_cargo(monkeypatch, tmp_path)
    with pytest.raises(pytest.fail.Exception, match=r"cargo build --release --manifest-path rust/Cargo.toml"):
        tp._kf_bin()


def test_build_falha_levanta_com_rc(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _bin(tmp_path)
    _fake_cargo(tmp_path, monkeypatch, rc=101, cria=False)
    with pytest.raises(pytest.fail.Exception, match="rc 101"):
        tp._kf_bin()


def test_falha_nao_marca_como_compilado(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _bin(tmp_path)
    _fake_cargo(tmp_path, monkeypatch, rc=1, cria=False)
    with pytest.raises(pytest.fail.Exception):
        tp._kf_bin()
    assert not tp._COMPILADO


def test_sem_cargo_toml_devolve_binario_sem_cargo(tmp_path, monkeypatch):
    b = _bin(tmp_path)
    _sem_cargo(monkeypatch, tmp_path)
    assert tp._kf_bin() == str(b)
