"""Caracterização do CLI `sp-autor.py` (argv -> stdout/rc/ficheiros). Complementa test_sp_autor_painel.py (funções e prompts).

Inventário (comportamento atual, a congelar):
  --consume F           imprime F e apaga-o; rc 0; F inexistente -> rc 1 + `erro: semente inexistente` em stderr
  --sp S --semente F    lança painel: `<chave> · <estado> · <modelo>`; rc 0 a-correr, 2 pendente, 1 falhou
  --sp sem --semente    argparse error -> SystemExit(2)
  --dry-run             título · comando · cwd + prompt; nada abre, rc 0
  --avisar SLUG         rc 0 sempre (falha de backend só em stderr)
  --fechar SLUG         `<chave> · fechar · <pane|nada>`; rc 0; erro do backend -> rc 1
  --lote M [--dry-run]  rc 0 só se todos `done`; manifesto inválido -> rc 1
  --modelos X           modelos.json alternativo; ficheiro inexistente -> rc 1
Efeitos: estado dos painéis em ficheiro (sp_painel_estado), semente apagada pelo --consume.
"""
import json
import sys
from pathlib import Path

import pytest

SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS))
import sp_painel_estado as pe  # noqa: E402
from kaizen_engine import load_path  # noqa: E402

sa = load_path(SCRIPTS / "sp-autor.py", "sp_autor_carac", register=False, fresh=True)


class Backend:
    nome = "fake"
    interativo = True

    def __init__(self):
        self.abertos, self.fechados, self.enviados = [], [], []

    def abrir(self, cmd, cwd):
        self.abertos.append((cmd, cwd))
        return "p9"

    def enviar(self, pane, texto):
        self.enviados.append((pane, texto))
        return True

    def titulo(self, pane, texto):
        return True

    def titulos(self):
        return {}

    def fechar(self, pane):
        self.fechados.append(pane)
        return True


@pytest.fixture
def amb(tmp_path, monkeypatch):
    """Estado, modelos e backend isolados; nada toca no vault nem em ~/.claude."""
    modelos = tmp_path / "modelos.json"
    modelos.write_text(json.dumps({"papeis": {"sp-autor": {"model": "m-teste", "effort": "low"}}}), encoding="utf-8")
    monkeypatch.setattr(sa, "MODELOS", modelos)
    monkeypatch.setattr(pe, "raiz", lambda root=None, _r=tmp_path / "estado": Path(root) if root else _r)
    be = Backend()
    monkeypatch.setattr(sa.painel_backend, "escolher_por_config", lambda *a, **k: be)
    monkeypatch.setattr(sa.painel_backend, "painel_atual", lambda env=None: (None, None))
    sp = tmp_path / "proj-x-2026-11-11.md"
    sp.write_text("---\nslug: proj-x-2026-11-11\n---\n# SP\n", encoding="utf-8")
    sem = tmp_path / "semente.md"
    sem.write_text("decisões", encoding="utf-8")
    return type("A", (), {"be": be, "sp": sp, "sem": sem, "tmp": tmp_path, "modelos": modelos})


def test_consume_imprime_apaga_rc0(amb, capsys):
    assert sa.main(["--consume", str(amb.sem)]) == 0
    assert capsys.readouterr().out.strip() == "decisões"
    assert not amb.sem.exists()


def test_consume_inexistente_rc1(amb, capsys):
    assert sa.main(["--consume", str(amb.tmp / "nao.md")]) == 1
    assert "erro: semente inexistente" in capsys.readouterr().err


def test_lancar_a_correr_rc0(amb, capsys):
    assert sa.main(["--sp", str(amb.sp), "--semente", str(amb.sem), "--cwd", str(amb.tmp)]) == 0
    assert capsys.readouterr().out.strip() == "sp-autor-proj-x-2026-11-11 · a-correr · m-teste"
    assert amb.be.abertos == [(["claude", "--model", "m-teste", "--effort", "low"], str(amb.tmp))]
    assert amb.sem.exists()  # a semente só é apagada pelo painel (--consume)


def test_lancar_sem_vaga_rc2(amb, monkeypatch, capsys):
    monkeypatch.setattr(sa.pe, "reclamar_vaga", lambda *a, **k: False)
    assert sa.main(["--sp", str(amb.sp), "--semente", str(amb.sem), "--cwd", str(amb.tmp)]) == 2
    assert "pendente" in capsys.readouterr().out
    assert amb.be.abertos == []


def test_lancar_backend_falha_rc1(amb, monkeypatch, capsys):
    def rebenta(cmd, cwd):
        raise RuntimeError("sem terminal")

    monkeypatch.setattr(amb.be, "abrir", rebenta)
    assert sa.main(["--sp", str(amb.sp), "--semente", str(amb.sem), "--cwd", str(amb.tmp)]) == 1
    out = capsys.readouterr().out
    assert "falhou" in out and "sem terminal" in out


def test_sp_inexistente_rc1(amb, capsys):
    assert sa.main(["--sp", str(amb.tmp / "nao.md"), "--semente", str(amb.sem)]) == 1
    assert "erro: SP inexistente" in capsys.readouterr().err


def test_sp_sem_semente_e_erro_argparse(amb):
    with pytest.raises(SystemExit) as e:
        sa.main(["--sp", str(amb.sp)])
    assert e.value.code == 2


def test_dry_run_nao_abre(amb, capsys):
    assert sa.main(["--sp", str(amb.sp), "--semente", str(amb.sem), "--cwd", "/x", "--dry-run"]) == 0
    out = capsys.readouterr().out
    assert out.startswith("sp-autor proj-x-2026-11-11 · claude --model m-teste --effort low · /x\n")
    assert "--consume" in out and amb.be.abertos == []


def test_modelos_alternativo_inexistente_rc1(amb, capsys):
    assert sa.main(["--sp", str(amb.sp), "--semente", str(amb.sem), "--modelos", str(amb.tmp / "nao.json"), "--dry-run"]) == 1
    assert capsys.readouterr().err.startswith("erro:")


def test_avisar_sem_estado_rc0_e_so_stderr(amb, capsys):
    assert sa.main(["--avisar", "slug-sem-estado"]) == 0
    cap = capsys.readouterr()
    assert "aviso falhou (ignorado)" in cap.err and cap.out == ""


def test_fechar_sem_estado_diz_nada_rc0(amb, capsys):
    assert sa.main(["--fechar", "slug-sem-estado"]) == 0
    assert capsys.readouterr().out.strip() == "sp-autor-slug-sem-estado · fechar · nada"
    assert amb.be.fechados == []


def test_fechar_depois_de_lancar_fecha_o_pane(amb, capsys):
    sa.main(["--sp", str(amb.sp), "--semente", str(amb.sem), "--cwd", str(amb.tmp)])
    capsys.readouterr()
    assert sa.main(["--fechar", "proj-x-2026-11-11", "--backend", "fake"]) == 0
    assert capsys.readouterr().out.strip() == "sp-autor-proj-x-2026-11-11 · fechar · p9"
    assert amb.be.fechados == ["p9"]


def test_fechar_erro_do_backend_rc1(amb, monkeypatch, capsys):
    def rebenta(*a, **k):
        raise RuntimeError("backend morto")

    monkeypatch.setattr(sa, "fechar", rebenta)
    assert sa.main(["--fechar", "x"]) == 1
    assert "erro a fechar: backend morto" in capsys.readouterr().err


def test_papel_revisor_muda_a_chave(amb, capsys):
    assert sa.main(["--fechar", "x", "--papel", "revisor"]) == 0
    assert capsys.readouterr().out.startswith("revisor-x · fechar")


def test_lote_manifesto_invalido_rc1(amb, capsys):
    m = amb.tmp / "m.txt"
    m.write_text("# c\nsem-separador\n", encoding="utf-8")
    assert sa.main(["--lote", str(m)]) == 1
    assert "esperado `sp|semente`" in capsys.readouterr().err


def test_lote_dry_run_lista_por_ordem(amb, capsys):
    m = amb.tmp / "m.txt"
    m.write_text(f"a-1.md|{amb.sem}\n\n# x\nb-2.md|{amb.sem}\n", encoding="utf-8")
    assert sa.main(["--lote", str(m), "--dry-run"]) == 0
    assert capsys.readouterr().out.splitlines() == ["1. sp-autor a-1", "2. sp-autor b-2"]
    assert amb.be.abertos == []
