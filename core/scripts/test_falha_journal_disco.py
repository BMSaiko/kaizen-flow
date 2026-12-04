"""Testes de falha (testes-falha-90 §4.4) dos caminhos de erro de sp_disco, em processo.

Recuperação de lock a meio, unlink preso e heartbeat em thread (o journal está em kf-sp, cargo). Herméticos: só `tmp_path`.

Uso: python -m pytest core/scripts/test_falha_journal_disco.py -q
rc: o do pytest
"""
import os
import pathlib
import subprocess
import sys
import time
from pathlib import Path

import pytest

import sp_disco

SLUG = "sp-falha"
SCRIPTS = Path(__file__).resolve().parent


# --- sp_disco: recuperação de lock, unlink preso, heartbeat ---

def _pid_morto():
    p = subprocess.Popen([sys.executable, "-c", "pass"])
    p.wait()
    return p.pid


def test_ec_027_recuperacao_que_morreu_a_meio_e_limpa_por_idade(tmp_path):
    """EC-027: `.rec` de uma recuperação morta a meio bloqueia só até LOCK_VELHO_S; depois é limpa e o lock recupera."""
    lock = tmp_path / "x.lock"
    lock.write_bytes(str(_pid_morto()).encode())
    guarda = Path(f"{lock}.rec")
    guarda.write_bytes(b"")
    assert sp_disco._recuperar(lock) is False and guarda.exists()  # recente: outra recuperação pode estar a correr
    velho = time.time() - sp_disco.LOCK_VELHO_S - 5
    os.utime(guarda, (velho, velho))
    assert sp_disco._recuperar(lock) is False and not guarda.exists()
    assert sp_disco._recuperar(lock) is True and not lock.exists()


def test_ec_027_guarda_impossivel_de_apagar_nao_impede_a_recuperacao(tmp_path, monkeypatch):
    lock = tmp_path / "x.lock"
    lock.write_bytes(str(_pid_morto()).encode())
    real = pathlib.Path.unlink

    def unlink(self, missing_ok=False):
        if self.name.endswith(".rec"):
            raise PermissionError("antivírus")
        return real(self, missing_ok=missing_ok)

    monkeypatch.setattr(pathlib.Path, "unlink", unlink)
    assert sp_disco._recuperar(lock) is True
    assert not lock.exists() and Path(f"{lock}.rec").exists()  # fica para a recuperação por idade


def test_ec_051_unlink_do_lock_preso_e_tentado_de_novo(tmp_path, monkeypatch):
    """EC-051: antivírus segura o `.lock` na largada: tenta de novo até conseguir (sem largar o lock por apagar)."""
    real = pathlib.Path.unlink
    falhas = {"n": 3}

    def unlink(self, missing_ok=False):
        if self.name.endswith(".lock") and falhas["n"]:
            falhas["n"] -= 1
            raise PermissionError("antivírus")
        return real(self, missing_ok=missing_ok)

    monkeypatch.setattr(pathlib.Path, "unlink", unlink)
    monkeypatch.setattr(sp_disco.time, "sleep", lambda s: None)
    with sp_disco.bloqueio(tmp_path / "f"):
        pass
    assert falhas["n"] == 0 and not (tmp_path / "f.lock").exists()


def test_ec_051_unlink_do_lock_sempre_preso_acaba_por_levantar(tmp_path, monkeypatch):
    real = pathlib.Path.unlink

    def unlink(self, missing_ok=False):
        if self.name.endswith(".lock"):
            raise PermissionError("antivírus")
        return real(self, missing_ok=missing_ok)

    monkeypatch.setattr(pathlib.Path, "unlink", unlink)
    monkeypatch.setattr(sp_disco.time, "sleep", lambda s: None)
    with pytest.raises(PermissionError), sp_disco.bloqueio(tmp_path / "f"):
        pass


def test_ec_029_heartbeat_em_thread_renova_e_sobrevive_a_erros_de_disco(tmp_path, monkeypatch):
    """EC-029: o heartbeat em thread renova o lock; um OSError numa renovação não mata a thread."""
    lk = sp_disco.tomar_lock(tmp_path, SLUG, painel="p1")
    hb0 = sp_disco.dono(tmp_path, SLUG)["hb"]
    real = lk.heartbeat
    chamadas = {"n": 0}

    def hb(forcar=False):
        chamadas["n"] += 1
        if chamadas["n"] == 1:
            raise OSError("disco ocupado")
        return real(forcar)

    monkeypatch.setattr(lk, "heartbeat", hb)
    lk.iniciar_heartbeat(intervalo=0.01)
    limite = time.monotonic() + 5
    # no Windows a leitura a meio de um replace pode dar `corrompido` (sem hb): conta como ainda não renovado
    while sp_disco.dono(tmp_path, SLUG).get("hb", hb0) == hb0 and time.monotonic() < limite:
        time.sleep(0.01)
    lk.parar()
    assert chamadas["n"] >= 2 and sp_disco.dono(tmp_path, SLUG)["hb"] > hb0
    assert not lk._thread.is_alive()
    assert sp_disco.libertar_lock(tmp_path, SLUG) is True


def test_ec_029_lock_sp_com_heartbeat_liberta_a_saida(tmp_path):
    with sp_disco.lock_sp(tmp_path, SLUG, painel="p1", heartbeat=True) as lk:
        assert lk._thread.is_alive()
        assert sp_disco.dono(tmp_path, SLUG)["estado"] == "vivo"
    assert not lk._thread.is_alive()
    assert sp_disco.dono(tmp_path, SLUG) == {"estado": "livre"}


def test_ec_029_libertar_lock_que_desaparece_entretanto_devolve_false(tmp_path, monkeypatch):
    """EC-029: outro processo larga o lock entre o `exists()` e a leitura: False, sem exceção."""
    sp_disco.tomar_lock(tmp_path, SLUG, painel="p1")
    p = sp_disco.caminho_lock_sp(tmp_path, SLUG)

    def some(path, defeito=None):
        Path(path).unlink()
        return defeito

    monkeypatch.setattr(sp_disco, "ler_json", some)
    assert sp_disco.libertar_lock(tmp_path, SLUG) is False and not p.exists()


def test_ec_029_renovar_lock_de_outro_processo_vivo_nao_mexe(tmp_path):
    """EC-029: o lock vivo de outro pid (outro painel) não é renovado por este processo."""
    sp_disco.escrever_lock_sp(tmp_path, SLUG, {"pid": os.getppid(), "painel": "outro", "ts": 1.0, "hb": time.time()})
    antes = sp_disco.caminho_lock_sp(tmp_path, SLUG).read_bytes()
    assert sp_disco.renovar_lock(tmp_path, SLUG) is False
    assert sp_disco.caminho_lock_sp(tmp_path, SLUG).read_bytes() == antes
