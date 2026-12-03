"""Testes de scripts/handoff.py (ficheiros temporários; nada fala com o WezTerm)."""
import argparse
import os
import time
from datetime import datetime
from pathlib import Path

import pytest
from sp_carregar import carregar  # noqa: E402

handoff = carregar(Path(__file__).with_name("handoff.py"), "handoff", fresco=True)

@pytest.fixture(autouse=True)
def _loops_hermeticos(tmp_path_factory, monkeypatch):
    """Nunca ler o estado real dos loops do user."""
    monkeypatch.setenv("SB_LOOPS_DIR", str(tmp_path_factory.mktemp("loops")))

@pytest.fixture(autouse=True)
def _lock_isolado(monkeypatch, tmp_path_factory):
    import handoff_pane
    monkeypatch.setattr(handoff_pane.tempfile, "gettempdir", lambda: str(tmp_path_factory.mktemp("lock")))



BODY = "**Feito**\n- a\n\n**Por fazer**\n- b\n\n**Próximo passo**\nc\n"


def test_write_cria_ficheiro_com_nome_data_hora_slug(tmp_path):
    path = handoff.write(tmp_path / "handoffs", BODY, "Conversa Livre!", now=datetime(2026, 10, 18, 9, 5))
    assert path.name == "2026-10-18-0905-conversa-livre.md"
    text = path.read_text(encoding="utf-8")
    assert text.startswith("---\n") and "type: handoff" in text and "**Próximo passo**" in text


def test_write_slug_vazio_usa_omissao(tmp_path):
    path = handoff.write(tmp_path / "handoffs", BODY, "", now=datetime(2026, 10, 18, 9, 5))
    assert path.name == "2026-10-18-0905-conversa.md"


def test_write_nao_apaga_o_ficheiro_acabado_de_escrever_nem_recentes(tmp_path):
    folder = tmp_path / "handoffs"
    first = handoff.write(folder, BODY, "a", now=datetime(2026, 10, 18, 9, 5))
    second = handoff.write(folder, BODY, "b", now=datetime(2026, 10, 18, 9, 6))
    assert first.exists() and second.exists()


def test_write_limpa_so_handoffs_md_com_mais_de_7_dias(tmp_path):
    folder = tmp_path / "handoffs"
    folder.mkdir()
    old, fresh, other = folder / "velho.md", folder / "novo.md", folder / "notas.txt"
    for f in (old, fresh, other):
        f.write_text("x", encoding="utf-8")
    ancient = time.time() - 8 * 86400
    os.utime(old, (ancient, ancient))
    os.utime(other, (ancient, ancient))
    handoff.write(folder, BODY, "z", now=datetime.now())
    assert not old.exists() and fresh.exists() and other.exists()


def test_consume_imprime_e_so_depois_apaga(tmp_path):
    path = handoff.write(tmp_path / "handoffs", BODY, "z", now=datetime(2026, 10, 18, 9, 5))
    seen = []
    handoff.consume(path, out=lambda text: seen.append((text, path.exists())))
    assert "**Próximo passo**" in seen[0][0] and seen[0][1] is True
    assert not path.exists()


def test_consume_falha_a_imprimir_nao_apaga(tmp_path):
    path = handoff.write(tmp_path / "handoffs", BODY, "z", now=datetime(2026, 10, 18, 9, 5))

    def boom(text):
        raise OSError("sem saída")

    with pytest.raises(OSError):
        handoff.consume(path, out=boom)
    assert path.exists()


def test_consume_recusa_o_que_nao_e_handoff(tmp_path):
    outside = tmp_path / "outros" / "x.md"
    outside.parent.mkdir()
    outside.write_text("x", encoding="utf-8")
    with pytest.raises(handoff.HandoffError):
        handoff.consume(outside, out=lambda text: None)
    assert outside.exists()
    txt = tmp_path / "handoffs" / "x.txt"
    txt.parent.mkdir()
    txt.write_text("x", encoding="utf-8")
    with pytest.raises(handoff.HandoffError):
        handoff.consume(txt, out=lambda text: None)


def test_consume_inexistente_da_erro_limpo(tmp_path):
    with pytest.raises(handoff.HandoffError, match="não existe"):
        handoff.consume(tmp_path / "handoffs" / "nao.md", out=lambda text: None)


def test_prompt_manda_ler_com_consume_e_e_uma_linha(tmp_path):
    path = tmp_path / "handoffs" / "x.md"
    text = handoff.continuation_prompt(path)
    assert "--consume" in text and str(path) in text and "\n" not in text and "\r" not in text


def _sem_painel(monkeypatch):
    for var in ("HERDR_PANE_ID", "WEZTERM_PANE", "TMUX_PANE"):
        monkeypatch.delenv(var, raising=False)


def test_dry_run_mostra_clear_e_prompt_no_painel(tmp_path, capsys, monkeypatch):
    _sem_painel(monkeypatch)
    monkeypatch.setenv("WEZTERM_PANE", "7")
    path = handoff.write(tmp_path / "handoffs", BODY, "z", now=datetime(2026, 10, 18, 9, 5))
    assert handoff.main(["--launch", str(path), "--auto", "--dry-run", "--pane", "7"]) == 0
    out = capsys.readouterr().out.splitlines()
    assert len(out) == 4
    assert "/clear" in out[0] and "--pane-id 7" in out[0]
    assert "--consume" in out[2] and str(path) in out[2]
    assert path.exists()


def test_auto_recusa_ficheiro_inexistente_ou_fora_de_handoffs(tmp_path, capsys):
    assert handoff.main(["--launch", str(tmp_path / "handoffs" / "nao.md"), "--auto", "--dry-run", "--pane", "7"]) == 1
    other = tmp_path / "x.md"
    other.write_text("x", encoding="utf-8")
    assert handoff.main(["--launch", str(other), "--auto", "--dry-run", "--pane", "7"]) == 1
    assert "erro" in capsys.readouterr().err


def test_send_manda_clear_e_depois_o_prompt(tmp_path):
    calls = []
    handoff.send("continua", "7", delay=0, gap=0, enter_gap=0, run=lambda argv, check: calls.append(argv),
                 sleep=lambda s: None)
    texts = [c[-1] for c in calls]
    assert texts == ["/clear", "\r", "continua", "\r"]


def test_write_recusa_handoff_com_mais_de_25_linhas(tmp_path):
    with pytest.raises(handoff.HandoffError, match="máx 25"):
        handoff.write(tmp_path / "handoffs", "x\n" * 26, "z", now=datetime(2026, 10, 18, 9, 5))


def test_write_aceita_25_linhas_e_recusa_secao_copiada_do_sp(tmp_path):
    handoff.write(tmp_path / "handoffs", "x\n" * 25, "z", now=datetime(2026, 10, 18, 9, 5))
    with pytest.raises(handoff.HandoffError, match="secção do SP"):
        handoff.write(tmp_path / "handoffs", "## Objective\nc\n", "z", now=datetime(2026, 10, 18, 9, 6))


CAMPOS = ("Estado", "Último passo", "Próximo passo", "Ficheiros tocados", "Gates por correr")
_RAIZ = Path(__file__).resolve().parents[1]
COMANDOS = _RAIZ / ".claude" / "commands" if (_RAIZ / ".claude" / "commands").is_dir() else _RAIZ / "commands"


def test_retoma_so_com_o_handoff_regista_campos_e_apaga(tmp_path, capsys):
    body = "".join(f"**{c}**\n- x\n\n" for c in CAMPOS)
    path = handoff.write(tmp_path / "handoffs", body, "retoma")
    assert "consume" in handoff.continuation_prompt(path) and str(path) in handoff.continuation_prompt(path)
    handoff.consume(path)
    out = capsys.readouterr().out
    assert all(f"**{c}**" in out for c in CAMPOS)
    assert not path.exists()


@pytest.mark.parametrize("nome", ["handoff.md", "sp-handoff.md"])
def test_comandos_usam_o_nucleo_comum_e_pedem_os_campos(nome):
    texto = (COMANDOS / nome).read_text(encoding="utf-8")
    assert "handoff-launch" in texto
    assert "Gates por correr" in texto
    assert "Modo automático" not in texto


def test_dry_run_em_herdr_usa_comandos_do_herdr(tmp_path, capsys, monkeypatch):
    _sem_painel(monkeypatch)
    monkeypatch.setenv("HERDR_PANE_ID", "w3:p1")
    path = handoff.write(tmp_path / "handoffs", BODY, "z", now=datetime(2026, 10, 18, 9, 5))
    assert handoff.main(["--launch", str(path), "--dry-run"]) == 0
    out = capsys.readouterr().out.splitlines()
    assert len(out) == 4 and all(linha.startswith("herdr ") for linha in out)
    assert "/clear" in out[0] and "w3:p1" in out[0] and str(path) in out[2]


def test_launch_em_herdr_agenda_envio_com_backend(tmp_path, monkeypatch):
    _sem_painel(monkeypatch)
    chamadas = []
    monkeypatch.setattr(handoff.pane_lib, "launch_detached", lambda script, args, env=None: chamadas.append(args) or args)
    path = tmp_path / "h.md"
    args = handoff.launch(path, env={"HERDR_PANE_ID": "w3:p1"})
    assert args == ["--send", str(path), "--pane", "w3:p1", "--backend", "herdr"] and chamadas


def test_launch_sem_painel_copia_prompt(tmp_path, capsys, monkeypatch):
    copiado = []
    path = tmp_path / "h.md"
    assert handoff.launch(path, env={}, copy=copiado.append) is None
    assert copiado == [handoff.continuation_prompt(path)]
    assert "copiado:" in capsys.readouterr().out


def test_write_acrescenta_loops_ativos_fora_do_limite(tmp_path, monkeypatch):
    import loop_estado
    monkeypatch.setenv("SB_LOOPS_DIR", str(tmp_path / "loops"))
    sem = handoff.write(tmp_path / "h1", BODY, "a", now=datetime(2026, 10, 18, 9, 5)).read_text(encoding="utf-8")
    assert "Loops ativos" not in sem
    loop_estado.set_estado("ronda", int(time.time()) + 3600, perm="SB: commit,merge", sessao="dono", pid=999_999_991)
    monkeypatch.setenv("CLAUDE_CODE_SESSION_ID", "alheia")
    alheia = handoff.write(tmp_path / "h3", BODY, "a", now=datetime.now()).read_text(encoding="utf-8")
    assert "Loops ativos" not in alheia  # loop de outra sessão não vai no handoff desta
    monkeypatch.setenv("CLAUDE_CODE_SESSION_ID", "dono")
    com = handoff.write(tmp_path / "h2", BODY, "a", now=datetime.now()).read_text(encoding="utf-8")
    assert "## Loops ativos" in com and "/ronda" in com and "SB: commit,merge" in com


def test_dry_run_agent_pi_manda_new_e_nao_clear(tmp_path, capsys, monkeypatch):
    _sem_painel(monkeypatch)
    monkeypatch.setenv("HERDR_PANE_ID", "w3:p1")
    monkeypatch.setenv("KF_PI_PROVIDER", "basalt")
    monkeypatch.setenv("KF_PI_MODEL", "kf-medio")
    path = handoff.write(tmp_path / "handoffs", BODY, "z", now=datetime(2026, 10, 18, 9, 5))
    assert handoff.main(["--launch", str(path), "--agent", "pi", "--dry-run"]) == 0
    out = capsys.readouterr().out.splitlines()
    assert len(out) == 4 and "/new" in out[0] and "/clear" not in "".join(out) and str(path) in out[2]


def test_agent_pi_sem_perfil_falha_sem_cair_no_defeito(tmp_path, capsys, monkeypatch):
    _sem_painel(monkeypatch)
    monkeypatch.setenv("HERDR_PANE_ID", "w3:p1")
    monkeypatch.delenv("KF_PI_PROVIDER", raising=False)
    monkeypatch.delenv("KF_PI_MODEL", raising=False)
    monkeypatch.setattr(handoff, "MODELOS_JSON", tmp_path / "modelos.json")
    (tmp_path / "modelos.json").write_text('{"papeis": {}}', encoding="utf-8")
    assert handoff.main(["--launch", str(tmp_path / "h.md"), "--agent", "pi", "--dry-run"]) == 1
    assert "perfil do pi" in capsys.readouterr().err


def test_send_agent_pi_manda_new_e_depois_o_prompt():
    calls = []
    handoff.send("continua", "7", delay=0, gap=0, enter_gap=0, run=lambda argv, check: calls.append(argv),
                 sleep=lambda s: None, agent="pi")
    assert [c[-1] for c in calls] == ["/new", "\r", "continua", "\r"]


def test_launch_agent_pi_propaga_o_agente_ao_envio(tmp_path, monkeypatch):
    _sem_painel(monkeypatch)
    chamadas = []
    monkeypatch.setattr(handoff.pane_lib, "launch_detached", lambda script, args, env=None: chamadas.append(args) or args)
    args = handoff.launch(tmp_path / "h.md", env={"HERDR_PANE_ID": "w3:p1"}, agent="pi")
    assert args[-2:] == ["--agent", "pi"]


def test_launch_agent_pi_anuncia_new_no_painel(tmp_path, capsys, monkeypatch):
    monkeypatch.setenv("KF_PI_PROVIDER", "basalt")
    monkeypatch.setenv("KF_PI_MODEL", "kf-medio")
    monkeypatch.setattr(handoff, "launch", lambda *a, **k: ["--send"])
    assert handoff.main(["--launch", str(tmp_path / "h.md"), "--agent", "pi"]) == 0
    assert "/new" in capsys.readouterr().out


def test_agent_defeito_pi_quando_painel_corre_pi(tmp_path, capsys, monkeypatch):
    _sem_painel(monkeypatch)
    monkeypatch.setenv("HERDR_PANE_ID", "w3:p1")
    monkeypatch.setenv("PI_CODING_AGENT", "true")
    monkeypatch.setenv("KF_PI_PROVIDER", "basalt")
    monkeypatch.setenv("KF_PI_MODEL", "kf-medio")
    path = handoff.write(tmp_path / "handoffs", BODY, "z", now=datetime(2026, 10, 18, 9, 5))
    assert handoff.main(["--launch", str(path), "--dry-run"]) == 0
    assert "/new" in capsys.readouterr().out


def test_continuation_prompt_manda_consume():
    assert "--consume" in handoff.continuation_prompt("/x/h.md") and "/x/h.md" in handoff.continuation_prompt("/x/h.md")


def test_enviar_tarefa_herdr_limpa_o_prompt_pre_escrito_antes_do_new(monkeypatch):
    ordem = []
    monkeypatch.setattr(handoff.pane_lib, "limpar_prompt", lambda pane, backend, run=None: ordem.append(("limpar", backend)))
    monkeypatch.setattr(handoff.pane_lib, "send_comandos",
                        lambda linhas, pane, backend, delay, gap, enter_gap, run, sleep, inspect, confirm:
                        (inspect(pane), ordem.append(("envio", linhas[0]))))
    args = argparse.Namespace(send="h.md", pane="w3:p1", backend="herdr", socket=None, agent="pi")
    handoff._enviar_tarefa(args)
    assert ordem == [("limpar", "herdr"), ("envio", "/new")]
