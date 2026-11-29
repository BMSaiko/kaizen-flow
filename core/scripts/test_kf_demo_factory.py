"""Testes de kf_demo_factory: a demo da factory corre de ponta a ponta num repo temporário (gate vermelho, orçamento, release, publish)."""
import os
import shutil
import subprocess
import sys
from pathlib import Path

import kf_demo_factory as demo
import kf_ponte
import pytest

SCRIPTS = Path(__file__).resolve().parent


def _projeto(tmp_path):
    """Repo de exemplo com os scripts do motor; sem `sb-worktree.py` (só do vault), o `sp-move` não cria worktrees."""
    shutil.copytree(SCRIPTS, tmp_path / "scripts", ignore=shutil.ignore_patterns("__pycache__", "sb-worktree.py"))
    subprocess.run(["git", "init", "-q"], cwd=str(tmp_path), check=True)
    return tmp_path


@pytest.mark.skipif(not kf_ponte.kf_bin(), reason="kf nao compilado")
def test_demo_completa_rc0(tmp_path):
    dirp = _projeto(tmp_path)
    env = {**os.environ, "KF_BIN": kf_ponte.kf_bin() or ""}
    r = subprocess.run([sys.executable, "-I", str(dirp / "scripts" / "kf_demo_factory.py"), "--dir", str(dirp)],
                       env=env, capture_output=True, text=True, encoding="utf-8", timeout=300)
    out = r.stdout
    assert r.returncode == 0, r.stdout + r.stderr
    assert "factory demo concluída" in out
    assert "[gate-vermelho]" in out
    assert "paragem: orcamento" in out
    assert "rc 3: recusado sem --confirmo" in out
    assert any("correcao" in p.name for p in (dirp / "knowledge" / "projects" / "kaizen" / "mini" / "sp").rglob("*.md"))


def test_criar_correcao_poe_data_no_fim():
    chamadas = []
    demo.py = lambda dirp, script, *a: chamadas.append(a) or subprocess.CompletedProcess(a, 0)
    try:
        novo = demo.criar_correcao(Path("."), "mini-visao-m2-tema-2026-11-27")
    finally:
        import importlib
        importlib.reload(demo)
    assert novo == "mini-visao-m2-tema-correcao-2026-11-27"
    assert chamadas[0][chamadas[0].index("--slug") + 1] == novo


def test_sem_dir_e_erro_de_uso():
    r = subprocess.run([sys.executable, "-I", str(SCRIPTS / "kf_demo_factory.py")], capture_output=True, text=True)
    assert r.returncode == 2


def test_kf_resolve_env_e_fallback(tmp_path, monkeypatch):
    exe = tmp_path / "kf-falso"
    exe.write_text("", encoding="utf-8")
    monkeypatch.setenv("KF_BIN", str(exe))
    assert demo._kf() == str(exe)
    monkeypatch.setenv("KF_BIN", str(tmp_path / "nao-existe"))
    assert demo._kf().endswith("kf") or demo._kf().endswith("kf.exe") or Path(demo._kf()).is_file()


def test_gates_design_vermelho(tmp_path, monkeypatch):
    class R:
        returncode = 2
        stdout = "erro de tokens\n"
        stderr = ""

    monkeypatch.setattr(demo.subprocess, "run", lambda *a, **k: R())
    ok, motivo = demo.gates_design(tmp_path)
    assert not ok and "ds-validate vermelho: erro de tokens" in motivo


class _Portos:
    def __init__(self, *a):
        pass

    def backlog(self, projeto):
        return [{"slug": "mini-visao-m3-x"}, {"slug": "mini-visao-m1-y"}]


class _KfFalso:
    """kf_factory mínimo: só o que a demo toca, para correr as classes em-processo."""
    RC_PAUSA, RC_OK = 4, 0
    Portos = _Portos
    PortosReais = _Portos

    class Fabrica:
        def __init__(self, projeto, portos, pasta, intervalo=0):
            self.portos, self.max_voltas = portos, 0

        def run(self, release_feito=False):
            self.portos.lancar("mini-visao-m1-x")
            assert self.portos.custo("x") > 0
            self.portos.esperar(1)
            return 0


def test_classe_demo_portos(monkeypatch, tmp_path):
    chamadas = []
    monkeypatch.setattr(demo, "py", lambda d, s, *a: chamadas.append((s, a)) or subprocess.CompletedProcess(a, 0))
    monkeypatch.setattr(demo, "lancar_agente", lambda d, ag, slug: chamadas.append(("lancar", slug)))
    monkeypatch.setattr(demo, "resultado_demo", lambda d, slug: {"estado": "done", "slug": slug})
    monkeypatch.setattr(demo, "criar_correcao", lambda d, slug: slug + "-c")
    p = demo.fazer_portos(_KfFalso, tmp_path, {})
    assert [b["release"] for b in p.backlog("mini")] == [True, False]
    p.lancar("s")
    assert p.resultado("s")["estado"] == "done"
    assert p.merge("pr", "s") == (0, "merged")
    assert p.corrigir("s", "m") == "s-c"
    assert p.custo("s") == 0.5
    assert p.orcamento() == {"spUsd": 5, "diaUsd": 20}
    assert p.esperar(1) is None
    assert ("sp-move.py", ("s", "done")) in chamadas and ("lancar", "s") in chamadas


def test_fabrica_e_cenario_orcamento(tmp_path):
    f = demo.fabrica(_KfFalso, _Portos(), tmp_path)
    assert f.max_voltas == 400
    rc, lancados = demo.cenario_orcamento(_KfFalso, tmp_path)
    assert rc == 0 and lancados == ["mini-visao-m1-x"]


def test_etapa_orcamento_em_processo(tmp_path):
    class Kf(_KfFalso):
        class Fabrica(_KfFalso.Fabrica):
            def ler(self):
                return {"paragem": "orcamento", "razao": "teto"}

        @staticmethod
        def Portos():  # noqa: N802
            return _Portos()

    kf = Kf
    kf.Portos = _Portos
    # run devolve 0, mas a demo espera RC_PAUSA: erro descritivo, sem lançar
    assert "esperava pausa por orçamento" in demo.etapa_orcamento(kf, tmp_path)
    kf.RC_PAUSA = 0  # agora o rc bate, mas o fake lançou o SP: continua a ser erro
    assert "esperava pausa por orçamento" in demo.etapa_orcamento(kf, tmp_path)


def test_gates_design_com_kf_falso(monkeypatch, tmp_path):
    saidas = iter([subprocess.CompletedProcess([], 0, "ok", ""), subprocess.CompletedProcess([], 1, "mau", "err")])
    monkeypatch.setattr(subprocess, "run", lambda *a, **k: next(saidas))
    ok, motivo = demo.gates_design(tmp_path)
    assert ok is False and motivo
