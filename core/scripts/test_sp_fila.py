"""Testes de caracterização do CLI sp-fila.py (comportamento atual, congelado antes da migração para Rust).

Inventário (argv -> stdout/rc/ficheiros):
- `--dry-run [--max N] [--projeto P] [--programa M] [--concorrencia N]`: imprime «Ordem de execução»/«Excluídos»/«Limites»; rc 0; sem estado.
- `--ajuda`: imprime as regras do orquestrador; rc 0.
- `--parar`: apaga o estado (e filas órfãs), «fila abandonada»; rc 0 mesmo sem estado.
- `--gastos`: lê `estado` ou `ultima.json`; sem nenhum: erro EC-067, rc 1; JSON ilegível: EC-045, rc 1.
- `--seguinte [--slug S]`: sem fila: EC-067 rc 1; estado ilegível: EC-045 rc 1; paralelo sem slug: EC-067 rc 1; fim: «fila terminada», rc 0.
- `--concorrencia N` fora de 1..MAX_PARALELO: EC-067, rc 1. `--programa` desconhecido ou sem `execucao:`: EC-067, rc 1.
- arranque com estado já existente (vivo): EC-067 «fila já em curso», rc 1.
- sub-comandos: `status`, `resume` (sem fila rc 1), `stop`, `gastos` (traduzidos para as flags antigas).
Elegibilidade/ordem: TODO + `modo: auto` + `gates:` + dependências Done; prioridade, depois idade.
Fronteiras falsificadas: `seguinte`/backends (sem painéis reais), `_arrancar_vigia`, estado/relatórios em tmp_path; sem sleep.
"""
import json
from datetime import datetime
from pathlib import Path

import pytest

from sp_fila_testlib import PainelFalso, _arvore, _estado, _runner, make_sp, sp_fila


@pytest.fixture(autouse=True)
def isolado(monkeypatch):
    """Nenhum teste abre painéis, vigia ou toca em filas reais."""
    monkeypatch.setattr(sp_fila, "_arrancar_vigia", lambda estado: None)
    monkeypatch.setattr(sp_fila, "_limpar_paineis", lambda fid: None)
    monkeypatch.setattr(sp_fila, "filas_orfas", lambda root=None: [])


def cli(tmp_path, root, *extra):
    return sp_fila.main(["--root", str(root), "--estado", str(tmp_path / "estado.json"),
                         "--relatorios", str(tmp_path / "rel"), *extra])


# --- --dry-run: elegibilidade, ordem, limites ---

def test_dry_run_ordena_por_prioridade_e_depois_idade(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "p3-velho", priority="P3", created="2026-01-01T00:00:00Z")
    make_sp(root, "p1-novo", priority="P1", created="2026-09-01T00:00:00Z")
    make_sp(root, "p1-velho", priority="P1", created="2026-02-01T00:00:00Z")
    assert cli(tmp_path, root, "--dry-run") == 0
    out = capsys.readouterr().out
    assert out.index("p1-velho") < out.index("p1-novo") < out.index("p3-velho")
    assert out.startswith("Ordem de execução:")
    assert "Limites: máx 20 SPs" in out or "Limites: máx" in out


def test_dry_run_exclui_manual_sem_gates_e_dependencia_por_cumprir(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "ok")
    make_sp(root, "manual", modo="manual")
    make_sp(root, "sem-gates", gates=False)
    make_sp(root, "bloq", depends_on=["fora-da-fila"])
    assert cli(tmp_path, root, "--dry-run") == 0
    out = capsys.readouterr().out
    ordem, excl = out.split("Excluídos:")
    assert "ok" in ordem and "manual" not in ordem and "sem-gates" not in ordem and "bloq" not in ordem
    for s in ("manual", "sem-gates", "bloq"):
        assert f"- {s}:" in excl


def test_dry_run_dependencia_em_done_liberta_o_sp(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "base", folder="Done")
    make_sp(root, "dep", depends_on=["base"])
    cli(tmp_path, root, "--dry-run")
    assert "1. dep" in capsys.readouterr().out


def test_dry_run_max_limita_a_lista(tmp_path, capsys):
    root = tmp_path / "sps"
    for i in range(4):
        make_sp(root, f"s{i}", created=f"2026-10-0{i + 1}T00:00:00Z")
    cli(tmp_path, root, "--dry-run", "--max", "2")
    out = capsys.readouterr().out
    assert "máx 2 SPs" in out and "3. " not in out.split("Excluídos:")[0]


def test_dry_run_fila_vazia(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "feito", folder="Done")
    assert cli(tmp_path, root, "--dry-run") == 0
    assert "(vazia)" in capsys.readouterr().out


def test_dry_run_nao_cria_estado(tmp_path):
    root = tmp_path / "sps"
    make_sp(root, "a")
    cli(tmp_path, root, "--dry-run")
    assert not (tmp_path / "estado.json").exists()


def test_dry_run_programa_mostra_so_a_arvore(tmp_path, capsys):
    root = tmp_path / "sps"
    _arvore(root, {})
    assert cli(tmp_path, root, "--dry-run", "--programa", "mae") == 0
    out = capsys.readouterr().out.split("Excluídos:")[0]
    assert "f1" in out and "f2" in out and "f3" in out and "fora" not in out


def test_dry_run_concorrencia_mostra_paineis_previstos(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "a")
    assert cli(tmp_path, root, "--dry-run", "--concorrencia", "2") == 0
    assert "Painéis previstos:" in capsys.readouterr().out


def test_dry_run_avisa_de_fila_obsoleta_sem_lhe_tocar(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "velho", folder="Done")
    make_sp(root, "novo")
    st = _estado(tmp_path, inicio="2020-01-01T10:00:00", sessoes={"velho": {}},
                 vigia={"pid": 0, "ts": "2020-01-01T10:05:00", "incidentes": []})
    antes = st.read_text(encoding="utf-8")
    cli(tmp_path, root, "--dry-run")
    assert "arquivaria a fila obsoleta" in capsys.readouterr().out
    assert st.read_text(encoding="utf-8") == antes


# --- --ajuda, --parar, --gastos ---

def test_ajuda_imprime_as_regras(tmp_path, capsys):
    assert cli(tmp_path, tmp_path, "--ajuda") == 0
    assert capsys.readouterr().out.strip() == sp_fila.AJUDA.strip()


def test_parar_sem_estado_rc0(tmp_path, capsys):
    assert cli(tmp_path, tmp_path, "--parar") == 0
    assert capsys.readouterr().out.strip().endswith("fila abandonada")


def test_parar_apaga_o_estado(tmp_path, capsys):
    st = _estado(tmp_path, sessoes={"a": {}})
    assert cli(tmp_path, tmp_path, "--parar") == 0
    assert not st.exists() and "fila abandonada" in capsys.readouterr().out


def test_parar_com_estado_corrompido_apaga_na_mesma(tmp_path):
    st = tmp_path / "estado.json"
    st.write_text("{truncado", encoding="utf-8")
    assert cli(tmp_path, tmp_path, "--parar") == 0 and not st.exists()


def test_gastos_sem_fila_erro_ec067(tmp_path, capsys):
    assert cli(tmp_path, tmp_path, "--gastos") == 1
    err = capsys.readouterr().err
    assert "EC-067" in err and "sem fila em curso" in err


def test_gastos_estado_ilegivel_erro_ec045(tmp_path, capsys):
    (tmp_path / "estado.json").write_text("{truncado", encoding="utf-8")
    assert cli(tmp_path, tmp_path, "--gastos") == 1
    assert "EC-045" in capsys.readouterr().err


def test_gastos_le_ultima_json_quando_a_fila_acabou(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(sp_fila, "_custos", lambda: {"a": 2.0})
    (tmp_path / "ultima.json").write_text(json.dumps({"feitos": ["a"], "falhados": [], "sessoes": {}}), encoding="utf-8")
    assert cli(tmp_path, tmp_path, "--gastos") == 0
    assert capsys.readouterr().out.strip()


# --- validação de argumentos ---

@pytest.mark.parametrize("n", ["0", "-1", "999"])
def test_concorrencia_fora_do_intervalo_ec067(tmp_path, capsys, n):
    assert cli(tmp_path, tmp_path / "sps", "--concorrencia", n) == 1
    assert "EC-067" in capsys.readouterr().err
    assert not (tmp_path / "estado.json").exists()


def test_programa_desconhecido_ec067(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "a")
    assert cli(tmp_path, root, "--programa", "nao-existe") == 1
    assert "SP-mãe desconhecido: nao-existe" in capsys.readouterr().err


def test_programa_sem_execucao_ec067_e_nao_cria_estado(tmp_path, capsys):
    root = tmp_path / "sps"
    _arvore(root, {})
    assert cli(tmp_path, root, "--programa", "mae") == 1
    assert "modo por escolher" in capsys.readouterr().err
    assert not (tmp_path / "estado.json").exists()


def test_argumento_invalido_sai_com_rc2(tmp_path):
    with pytest.raises(SystemExit) as e:
        cli(tmp_path, tmp_path, "--max", "abc")
    assert e.value.code == 2


# --- --seguinte ---

def test_seguinte_sem_fila_ec067(tmp_path, capsys):
    assert cli(tmp_path, tmp_path / "sps", "--seguinte") == 1
    assert "EC-067" in capsys.readouterr().err


def test_seguinte_estado_ilegivel_ec045_e_ficheiro_intacto(tmp_path, capsys):
    st = tmp_path / "estado.json"
    st.write_text("{truncado", encoding="utf-8")
    assert cli(tmp_path, tmp_path / "sps", "--seguinte") == 1
    assert "EC-045" in capsys.readouterr().err
    assert st.read_text(encoding="utf-8") == "{truncado"


def test_seguinte_paralelo_sem_slug_ec067(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Doing")
    _estado(tmp_path, sessoes={"a": {}}, concorrencia=2)
    assert cli(tmp_path, root, "--seguinte") == 1
    assert "--slug" in capsys.readouterr().err


def test_seguinte_fim_imprime_relatorio_e_rc0(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Done")
    st = _estado(tmp_path, sessoes={"a": {}})
    assert cli(tmp_path, root, "--seguinte", "--slug", "a") == 0
    out = capsys.readouterr().out
    assert "fila terminada: fila vazia" in out and "relatório:" in out
    assert not st.exists()
    assert list((tmp_path / "rel").glob("*.md"))


def test_seguinte_lanca_e_imprime(tmp_path, monkeypatch, capsys):
    root = tmp_path / "sps"
    make_sp(root, "a")
    _estado(tmp_path)
    monkeypatch.setattr(sp_fila, "seguinte", lambda *a, **k: {"acao": "lancou", "slug": "a", "slugs": ["a"], "itens": []})
    assert cli(tmp_path, root, "--seguinte") == 0
    assert "lançado · a · terminar o turno" in capsys.readouterr().out


def test_imprimir_espera_pausa_e_paralelo(capsys):
    sp_fila._imprimir({"acao": "espera", "sessoes": ["a", "b"], "pendentes": ["c"]}, None)
    out = capsys.readouterr().out
    assert "a aguardar · a, b" in out and "pendentes: c" in out
    sp_fila._imprimir({"acao": "pausa", "razao": "teto"}, None)
    assert "fila em pausa (orçamento): teto" in capsys.readouterr().out
    sp_fila._imprimir({"acao": "lancou", "slugs": ["a"], "itens": [{"slug": "a", "modelo": "m", "worktree": "/w"}]}, {})
    assert "  a · m · /w" in capsys.readouterr().out
    sp_fila._imprimir({"acao": "fim", "motivo": "x", "relatorio": "r.md", "fechar_mae": "mae"}, None)
    assert "fechar-mae: mae" in capsys.readouterr().out


# --- arranque ---

def test_arranque_com_fila_viva_recusa(tmp_path, capsys):
    root = tmp_path / "sps"
    make_sp(root, "a", folder="Doing")
    st = _estado(tmp_path, inicio=datetime.now().isoformat(timespec="seconds"), sessoes={"a": {}})
    antes = st.read_text(encoding="utf-8")
    assert cli(tmp_path, root, "--concorrencia", "1") == 1
    assert "fila já em curso" in capsys.readouterr().err
    assert st.read_text(encoding="utf-8") == antes


def test_arranque_sem_backend_ec036_e_sem_estado(tmp_path, monkeypatch, capsys):
    root = tmp_path / "sps"
    make_sp(root, "a")
    monkeypatch.setattr(sp_fila.sp_fila_execucao, "_backend_defeito", lambda: None)
    assert cli(tmp_path, root, "--concorrencia", "1") == 1
    assert "EC-036" in capsys.readouterr().err
    assert not (tmp_path / "estado.json").exists()


def test_arranque_cria_estado_e_lanca_o_primeiro(tmp_path, monkeypatch, capsys):
    root = tmp_path / "sps"
    make_sp(root, "a")
    painel = PainelFalso()
    monkeypatch.setattr(sp_fila.sp_fila_execucao, "_backend_defeito", lambda: painel)
    monkeypatch.setattr(sp_fila.nucleo, "RUN", _runner([]))
    assert cli(tmp_path, root, "--concorrencia", "1", "--max", "3", "--motor", "antigo") == 0
    estado = json.loads((tmp_path / "estado.json").read_text(encoding="utf-8"))
    assert estado["max"] == 3 and estado["concorrencia"] == 1 and list(estado["sessoes"]) == ["a"]
    assert "lançado em painéis · a" in capsys.readouterr().out
    assert len(painel.abertos) == 1


def test_novo_estado_campos_por_defeito(tmp_path, monkeypatch):
    monkeypatch.setattr(sp_fila.kaizen_config, "orcamento", lambda repo: None)
    args = sp_fila._parser().parse_args(["--max", "5", "--projeto", "p"])
    novo = sp_fila._novo_estado(args, None, "", None)
    assert novo["max"] == 5 and novo["projeto"] == "p" and novo["feitos"] == [] and novo["sessoes"] == {}
    assert novo["max_falhas"] == sp_fila.MAX_FALHAS_DEFEITO and novo["orcamento"] is None and novo["concorrencia"] is None


def test_novo_estado_com_orcamento_cfg_desliga_max_falhas(monkeypatch):
    monkeypatch.setattr(sp_fila.kaizen_config, "orcamento", lambda repo: {"diaUsd": 5})
    novo = sp_fila._novo_estado(sp_fila._parser().parse_args([]), None, "", None)
    assert novo["max_falhas"] == 0 and novo["orcamento_cfg"] == {"diaUsd": 5}


# --- sub-comandos ---

def test_subcomando_status_sem_filas(monkeypatch, capsys):
    monkeypatch.setattr(sp_fila.sp_fila_paineis.pe, "filas", lambda: [])
    assert sp_fila.main(["status"]) == 0
    assert capsys.readouterr().out.strip() == "sem filas de painéis"


def test_subcomando_status_lista_filas(monkeypatch, capsys):
    monkeypatch.setattr(sp_fila.sp_fila_paineis.pe, "filas",
                        lambda: [{"fila": "f1", "programa": "mae", "sps": [{"slug": "a", "estado": "done"}, {}]}])
    assert sp_fila.main(["status"]) == 0
    assert capsys.readouterr().out.splitlines() == ["fila f1 · mae", "  a · done", "  ? · ?"]


def test_subcomando_resume_sem_fila_rc1(tmp_path, capsys):
    assert sp_fila.main(["resume", "--estado", str(tmp_path / "nada.json")]) == 1
    assert "EC-067" in capsys.readouterr().err


def test_subcomando_stop_traduz_para_parar(tmp_path):
    st = _estado(tmp_path)
    assert sp_fila.main(["stop", "--estado", str(st)]) == 0 and not st.exists()


def test_traduzir_subcomandos():
    assert sp_fila.nucleo.traduzir(["stop"]) == ("stop", ["--parar"])
