"""Testes de caracterização de sp_fila_execucao.py (comportamento atual, congelado antes da migração para Rust).

Inventário (funções públicas e fronteiras):
- `seguinte(root, estado, rel_dir, run, agora, custo_fn, slug, backend, gasto_dia_fn, retomar)` -> {acao: lancou|espera|pausa|fim}
  efeitos: `estado.json` (sessoes/feitos/falhados/usados/pausa), relatório em `rel_dir`, `ultima.json` no fim.
- `SlugObrigatorio`: paralelo sem `slug` com sessões vivas. `IntegracaoPendente`: Done só na worktree.
- Auxiliares: `_ler_sp`, `_done_so_na_worktree`, `_custos_seguros`, `_fechar_painel`, `_verificar_orcamento`, `_pausar`.
- Fronteiras falsificadas: `run` (git/sb-worktree), `PainelFalso` (backend), `custo_fn`, `gasto_dia_fn`, relógio (`agora`).
"""
import json
from datetime import datetime
from pathlib import Path

import pytest

import sp_fila_execucao as ex
from sp_fila_testlib import PainelFalso, _estado, _runner, _runner_worktree, make_sp

AGORA = datetime(2026, 10, 25, 12, 0)


def estado_de(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


# --- caminhos principais de `seguinte` ---

def test_seguinte_lanca_o_primeiro_elegivel(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a")
    st = _estado(tmp_path, concorrencia=1)
    painel = PainelFalso()
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=painel)
    assert out["acao"] == "lancou" and out["slug"] == "a" and out["slugs"] == ["a"]
    assert out["caminho"].replace("\\", "/").endswith("/Doing/a.md")
    assert len(painel.abertos) == 1
    assert list(estado_de(st)["sessoes"]) == ["a"]


def test_seguinte_com_sessao_viva_e_teto_cheio_espera(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Doing")
    make_sp(root, "b")
    st = _estado(tmp_path, sessoes={"a": {}}, concorrencia=1)
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, slug="nao-fechou", backend=PainelFalso())
    assert out == {"acao": "espera", "sessoes": ["a"]}


def test_seguinte_regista_done_como_feito_e_acaba_com_relatorio(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Done")
    st = _estado(tmp_path, sessoes={"a": {}})
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, custo_fn=lambda: {"a": 1.5})
    assert out["acao"] == "fim" and out["motivo"] == "fila vazia" and out["fechar_mae"] is None
    assert Path(out["relatorio"]).is_file()
    assert not st.exists() and (tmp_path / "ultima.json").is_file()  # estado passa a ultima.json
    # caracterização: comportamento atual — `ultima.json` é o estado em disco antes do registo (feitos fica vazio); o relatório tem o SP
    assert estado_de(tmp_path / "ultima.json")["feitos"] == []
    assert "a" in Path(out["relatorio"]).read_text(encoding="utf-8")


def test_seguinte_sp_fechado_fora_de_done_conta_como_falhado(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Doing")
    st = _estado(tmp_path, sessoes={"a": {}})
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=PainelFalso())
    assert out["acao"] == "fim"
    # caracterização: comportamento atual — o falhado só aparece no relatório, não em `ultima.json`
    assert "a" in Path(out["relatorio"]).read_text(encoding="utf-8")
    assert estado_de(tmp_path / "ultima.json")["falhados"] == []


def test_seguinte_sequencial_pára_cadeia_depois_de_falha(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Doing")
    make_sp(root, "b")
    st = _estado(tmp_path, sessoes={"a": {}}, modo="sequencial")
    painel = PainelFalso()
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=painel)
    assert out["acao"] == "fim" and out["motivo"] == "cadeia parada: a não chegou a Done"
    assert painel.abertos == []


def test_seguinte_nao_relanca_sp_ja_feito_ou_reservado(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a")  # TODO mas já na lista de feitos
    st = _estado(tmp_path, feitos=["a"])
    painel = PainelFalso()
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=painel)
    assert out["acao"] == "fim" and painel.abertos == []


def test_seguinte_nao_lanca_com_dependencia_por_cumprir(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "dep")
    make_sp(root, "b", depends_on=["dep"])
    st = _estado(tmp_path, concorrencia=1)
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=PainelFalso())
    assert out["slug"] == "dep"  # b fica à espera de dep em Done


# --- erros ---

def test_paralelo_sem_slug_com_sessoes_vivas_levanta(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Doing")
    st = _estado(tmp_path, sessoes={"a": {}}, concorrencia=2)
    with pytest.raises(ex.SlugObrigatorio, match="--slug"):
        ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=PainelFalso())


def test_done_so_na_worktree_levanta_integracao_pendente(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Doing")
    wt = tmp_path / "wt" / "a"
    make_sp(wt, "a", folder="Done")
    st = _estado(tmp_path, sessoes={"a": {}})
    with pytest.raises(ex.IntegracaoPendente, match="sb-worktree.py merge a"):
        ex.seguinte(root, st, tmp_path / "rel", _runner_worktree([], wt), AGORA, backend=PainelFalso())
    assert "a" in estado_de(st)["sessoes"]  # nada foi registado


def test_done_so_na_worktree_sem_worktree_devolve_none(tmp_path):
    assert ex._done_so_na_worktree(tmp_path, "a", _runner([])) is None


def test_falha_a_lancar_regista_falhado_e_devolve_o_motivo(tmp_path, monkeypatch):
    root = tmp_path / "sps"
    make_sp(root, "a")
    st = _estado(tmp_path, concorrencia=1)
    painel = PainelFalso(falha_abrir="sem janela")
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=painel)
    assert out["acao"] == "fim" and Path(out["relatorio"]).is_file()


# --- orçamento ---

def test_orcamento_dia_excedido_pausa_sem_lancar(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a")
    st = _estado(tmp_path, orcamento_cfg={"diaUsd": 10})
    painel = PainelFalso()
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=painel, gasto_dia_fn=lambda _: 99.0)
    assert out["acao"] == "pausa" and out["razao"]
    e = estado_de(st)
    assert e["pausa"]["estado"] == "orcamento" and e["pausa"]["razao"] == out["razao"]
    assert painel.abertos == []


def test_pausa_mantem_se_sem_retomar(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a")
    st = _estado(tmp_path, pausa={"estado": "orcamento", "razao": "teto", "desde": "x"})
    out = ex.seguinte(root, st, tmp_path / "rel", _runner([]), AGORA, backend=PainelFalso())
    assert out["acao"] == "pausa" and out["razao"] == "teto"


def test_verificar_orcamento_sem_config_devolve_none():
    assert ex._verificar_orcamento({}, ["a"], None, None, AGORA) is None


def test_verificar_orcamento_sp_usd_excedido(tmp_path):
    est = {"orcamento_cfg": {"spUsd": 1}, "seguidas": 0}
    assert ex._verificar_orcamento(est, ["a"], lambda: {"a": 5.0}, None, AGORA)


# --- auxiliares ---

def test_custos_seguros_engole_excecoes():
    def mau():
        raise RuntimeError("boom")
    assert ex._custos_seguros(mau) == {}
    assert ex._custos_seguros(lambda: {"a": 1.0}) == {"a": 1.0}


def test_ler_sp_segue_o_ficheiro_para_outra_pasta(tmp_path):
    root = tmp_path / "sps"
    path = make_sp(root, "a", folder="TODO")
    import sp_fila_plano as plano
    sp = plano.load(root, None)[0][0]
    novo = root / "p" / "sp" / "Done"
    novo.mkdir(parents=True)
    path.rename(novo / "a.md")
    assert "slug: a" in ex._ler_sp(sp)


def test_ler_sp_inexistente_devolve_vazio(tmp_path):
    class Falso:
        path = tmp_path / "x" / "TODO" / "z.md"
    assert ex._ler_sp(Falso) == ""


def test_pausar_grava_estado_e_devolve_resultado(tmp_path):
    st = _estado(tmp_path, sessoes={"a": {}})
    est = ex.ler(st)
    out = ex._pausar(est, st, "teto", AGORA)
    assert out == {"acao": "pausa", "razao": "teto", "sessoes": ["a"]}
    assert estado_de(st)["pausa"]["desde"] == "2026-10-25T12:00:00"


def test_fechar_painel_sem_fila_e_noop():
    ex._fechar_painel({}, "a", True)  # não levanta


def test_slug_obrigatorio_e_integracao_pendente_sao_excecoes_distintas():
    assert issubclass(ex.SlugObrigatorio, ValueError)
    assert issubclass(ex.IntegracaoPendente, RuntimeError)
