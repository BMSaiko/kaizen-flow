"""`_kf_bin()` delega a frescura no `cargo build --release` (incremental) uma vez por sessão."""
import os
import stat
import sys

import pytest

import test_parity as tp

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


def _release(root):
    p = root / "rust" / "target" / "release" / EXE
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


def test_compila_release_com_manifest(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    log = _fake_cargo(tmp_path, monkeypatch)
    assert tp._kf_bin() == str(tmp_path / "rust" / "target" / "release" / EXE)
    assert log.read_text().strip() == f"build --release --manifest-path {tmp_path / 'rust' / 'Cargo.toml'}"


def test_compila_so_uma_vez_por_sessao(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    log = _fake_cargo(tmp_path, monkeypatch)
    tp._kf_bin()
    tp._kf_bin()
    assert len(log.read_text().splitlines()) == 1


def test_binario_velho_tambem_passa_pelo_cargo(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _release(tmp_path)
    log = _fake_cargo(tmp_path, monkeypatch, cria=False)
    assert tp._kf_bin().endswith(EXE)
    assert log.exists()


def test_sem_cargo_falha_com_instrucao(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _release(tmp_path)
    _sem_cargo(monkeypatch, tmp_path)
    with pytest.raises(pytest.fail.Exception, match=r"cargo build --release --manifest-path rust/Cargo.toml"):
        tp._kf_bin()


def test_build_falha_levanta_com_rc(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _fake_cargo(tmp_path, monkeypatch, rc=101, cria=False)
    with pytest.raises(pytest.fail.Exception, match="rc 101"):
        tp._kf_bin()


def test_falha_nao_marca_como_compilado(tmp_path, monkeypatch):
    _cargo_toml(tmp_path)
    _fake_cargo(tmp_path, monkeypatch, rc=1, cria=False)
    with pytest.raises(pytest.fail.Exception):
        tp._kf_bin()
    assert not tp._COMPILADO


def test_sem_fontes_sem_binario_devolve_none(tmp_path, monkeypatch):
    _sem_cargo(monkeypatch, tmp_path)
    assert tp._kf_bin() is None


def test_sem_fontes_com_binario_devolve_release(tmp_path, monkeypatch):
    b = _release(tmp_path)
    _sem_cargo(monkeypatch, tmp_path)
    assert tp._kf_bin() == str(b)
