"""Testes de caracterização de context-guard.py (comportamento atual, congelado antes da migração para Rust).

Inventário (CLI e hook):
- `--transcript <p> [--limit N]`: stdout `<tokens> <ok|aviso|limite>`, rc 0; sem usage: stderr «sem usage no transcript», rc 1.
- sem argv (hook): JSON no stdin; stdout JSON ou vazio; rc 0 sempre (JSON inválido engolido).
- eventos: UserPromptSubmit/PostToolUse (aviso 80%, limite uma vez por sessão), Stop (block uma vez por turno).
- efeitos: marcadores `<session>.<nível>` e `<session>.sp` no diretório de marcadores (isolado em tmp_path).
Sem rede, sem esperas, sem subprocess.
"""
import json
from pathlib import Path

import pytest

from sp_carregar import carregar

cg = carregar(Path(__file__).with_name("context-guard.py"), "context_guard", fresco=True)


def usage_line(tokens, **extra):
    d = {"type": "assistant", "message": {"usage": {"input_tokens": tokens, "cache_read_input_tokens": 0,
                                                      "cache_creation_input_tokens": 0}}}
    d.update(extra)
    return json.dumps(d)


def transcript(tmp_path, tokens, name="t.jsonl"):
    p = tmp_path / name
    p.write_text(usage_line(tokens) + "\n", encoding="utf-8")
    return p


def payload(tmp_path, tokens, event="PostToolUse", session="s1", **kw):
    return {"session_id": session, "transcript_path": str(transcript(tmp_path, tokens)),
            "hook_event_name": event, **kw}


ENV: dict[str, str] = {}  # sem SB_LOOPS_DIR: loops inativos


# --- medição ---

def test_context_tokens_soma_os_tres_campos(tmp_path):
    p = tmp_path / "t.jsonl"
    p.write_text(json.dumps({"type": "assistant", "message": {"usage": {
        "input_tokens": 1, "cache_read_input_tokens": 20, "cache_creation_input_tokens": 300}}}) + "\n")
    assert cg.context_tokens(p) == 321


def test_context_tokens_ignora_sidechain_e_linhas_invalidas(tmp_path):
    p = tmp_path / "t.jsonl"
    p.write_text("\n".join([usage_line(500), usage_line(9999, isSidechain=True), "não é json", "[1]"]) + "\n")
    assert cg.context_tokens(p) == 500


def test_context_tokens_sem_usage_ou_ficheiro_inexistente(tmp_path):
    p = tmp_path / "t.jsonl"
    p.write_text(json.dumps({"type": "user"}) + "\n")
    assert cg.context_tokens(p) is None
    assert cg.context_tokens(tmp_path / "nao-existe.jsonl") is None


def test_context_tokens_le_so_o_fim_de_ficheiros_grandes(tmp_path):
    p = tmp_path / "t.jsonl"
    p.write_text(usage_line(777) + "\n" + ("x" * 200_000) + "\n", encoding="utf-8")
    assert cg.context_tokens(p) == 777  # cresce a janela até encontrar


@pytest.mark.parametrize("tokens,esperado", [(0, "ok"), (99_999, "ok"), (100_000, "aviso"), (124_999, "aviso"),
                                             (125_000, "limite")])
def test_state_limiares(tokens, esperado):
    assert cg.state(tokens, 125_000) == esperado


@pytest.mark.parametrize("raw,esperado", [(None, 125_000), ("", 125_000), ("abc", 125_000), ("0", 125_000),
                                          ("-5", 125_000), ("50000", 50_000)])
def test_limit_from_env(raw, esperado):
    env = {} if raw is None else {"CLAUDE_CONTEXT_LIMIT": raw}
    assert cg.limit_from_env(env) == esperado


@pytest.mark.parametrize("raw,esperado", [(None, 40_000), ("x", 40_000), ("0", 40_000), ("10", 10)])
def test_start_limit_from_env(raw, esperado):
    env = {} if raw is None else {"CLAUDE_MICHI_START_LIMIT": raw}
    assert cg.start_limit_from_env(env) == esperado


def test_marker_path_sanitiza_o_session_id(tmp_path):
    assert cg.marker_path(tmp_path, "a/b c", "aviso") == tmp_path / "a_b_c.aviso"


# --- hook ---

def test_hook_ok_sem_saida(tmp_path):
    assert cg.hook(payload(tmp_path, 1000), env=ENV, marker_dir=tmp_path / "m") is None


def test_hook_aviso_uma_vez_por_sessao(tmp_path):
    m = tmp_path / "m"
    out = cg.hook(payload(tmp_path, 110_000), env=ENV, marker_dir=m)
    assert out == {"systemMessage": "[context-guard] contexto em 110K de 125K: handoff perto."}
    assert (m / "s1.aviso").exists()
    assert cg.hook(payload(tmp_path, 110_000), env=ENV, marker_dir=m) is None


def test_hook_limite_conversa_livre_manda_handoff(tmp_path):
    m = tmp_path / "m"
    out = cg.hook(payload(tmp_path, 130_000), env=ENV, marker_dir=m)
    h = out["hookSpecificOutput"]
    assert h["hookEventName"] == "PostToolUse"
    assert "/handoff" in h["additionalContext"] and "sp-handoff" not in h["additionalContext"]
    assert "Contexto 130K >= limite 125K" in h["additionalContext"]
    assert cg.hook(payload(tmp_path, 130_000), env=ENV, marker_dir=m) is None  # só uma vez


def test_hook_limite_com_sp_em_doing_manda_sp_handoff(tmp_path):
    m = tmp_path / "m"
    sp = tmp_path / "meu-sp.md"
    sp.write_text("---\nstatus: Doing\n---\n# x", encoding="utf-8")
    cg.hook(payload(tmp_path, 1000, event="UserPromptSubmit", prompt=f"/michi {sp}"), env=ENV, marker_dir=m)
    assert (m / "s1.sp").read_text(encoding="utf-8") == str(sp)
    out = cg.hook(payload(tmp_path, 130_000), env=ENV, marker_dir=m)
    txt = out["hookSpecificOutput"]["additionalContext"]
    assert "/reflect fase meu-sp" in txt and f"sp-handoff.py --launch {sp} --auto" in txt


def test_hook_limite_com_sp_fora_de_doing_cai_para_handoff(tmp_path):
    m = tmp_path / "m"
    sp = tmp_path / "meu-sp.md"
    sp.write_text("---\nstatus: Done\n---\n", encoding="utf-8")
    cg.bind_sp(m, "s1", f"/michi {sp}")
    txt = cg.hook(payload(tmp_path, 130_000), env=ENV, marker_dir=m)["hookSpecificOutput"]["additionalContext"]
    assert "sp-handoff" not in txt and "/handoff" in txt


def test_hook_respeita_limite_do_env(tmp_path):
    out = cg.hook(payload(tmp_path, 6000), env={"CLAUDE_CONTEXT_LIMIT": "5000"}, marker_dir=tmp_path / "m")
    assert "limite 5K" in out["hookSpecificOutput"]["additionalContext"]


@pytest.mark.parametrize("falta", ["session_id", "transcript_path"])
def test_hook_ignora_payload_incompleto(tmp_path, falta):
    p = payload(tmp_path, 130_000)
    del p[falta]
    assert cg.hook(p, env=ENV, marker_dir=tmp_path / "m") is None


def test_hook_ignora_subagentes(tmp_path):
    m = tmp_path / "m"
    assert cg.hook(payload(tmp_path, 130_000, agent_id="a1"), env=ENV, marker_dir=m) is None
    assert not m.exists()


def test_hook_transcript_sem_usage_ou_inexistente(tmp_path):
    p = payload(tmp_path, 1)
    p["transcript_path"] = str(tmp_path / "nao-existe")
    assert cg.hook(p, env=ENV, marker_dir=tmp_path / "m") is None


def test_hook_loop_ativo_baixa_o_teto_para_100k(tmp_path, monkeypatch):
    monkeypatch.setattr(cg, "_loops_ativos", lambda *a, **k: ["ronda"])
    env = {"CLAUDE_CONTEXT_LIMIT": "300000"}
    out = cg.hook(payload(tmp_path, 150_000), env=env, marker_dir=tmp_path / "m")
    txt = out["hookSpecificOutput"]["additionalContext"]
    assert "loop /ronda ativo" in txt and "ronda_handoff.py --loop ronda" in txt


# --- arranque do michi ---

def test_michi_arranque_com_contexto_alto_manda_handoff(tmp_path):
    m = tmp_path / "m"
    out = cg.hook(payload(tmp_path, 50_000, event="UserPromptSubmit", prompt="/michi meu-sp"), env=ENV, marker_dir=m)
    txt = out["hookSpecificOutput"]["additionalContext"]
    assert "/michi arrancou com contexto 50K >= 40K" in txt and "SP: meu-sp" in txt
    assert (m / "s1.arranque").exists()
    assert cg.hook(payload(tmp_path, 50_000, event="UserPromptSubmit", prompt="/michi meu-sp"), env=ENV, marker_dir=m) is None


@pytest.mark.parametrize("prompt", ["/michi help", "/michi -h", "/michi ?", "ola", "/michi"])
def test_michi_arranque_ignora_help_e_outros(tmp_path, prompt):
    out = cg.hook(payload(tmp_path, 50_000, event="UserPromptSubmit", prompt=prompt), env=ENV, marker_dir=tmp_path / "m")
    if prompt == "/michi":
        assert "o SP indicado" in out["hookSpecificOutput"]["additionalContext"]
    else:
        assert out is None


def test_michi_arranque_abaixo_do_limiar_nao_dispara(tmp_path):
    assert cg.hook(payload(tmp_path, 30_000, event="UserPromptSubmit", prompt="/michi x"), env=ENV,
                   marker_dir=tmp_path / "m") is None


def test_bind_sp_so_aceita_michi_com_md(tmp_path):
    m = tmp_path / "m"
    cg.bind_sp(m, "s", "/michi sem-extensao")
    cg.bind_sp(m, "s", "outra coisa")
    cg.bind_sp(m, "s", None)
    assert not m.exists()
    cg.bind_sp(m, "s", '  "/michi /x/y z.md"  ')
    assert (m / "s.sp").read_text(encoding="utf-8") == "/x/y z.md"


# --- Stop ---

def test_stop_abaixo_do_limite_nao_bloqueia(tmp_path):
    assert cg.hook(payload(tmp_path, 1000, event="Stop"), env=ENV, marker_dir=tmp_path / "m") is None


def test_stop_acima_do_limite_bloqueia_sem_repetir_aviso(tmp_path):
    out = cg.hook(payload(tmp_path, 130_000, event="Stop"), env=ENV, marker_dir=tmp_path / "m")
    assert out["decision"] == "block"
    assert "Não repitas este aviso" not in out["reason"] and "Contexto 130K" in out["reason"]


def test_stop_hook_active_nao_bloqueia(tmp_path):
    assert cg.hook(payload(tmp_path, 130_000, event="Stop", stop_hook_active=True), env=ENV,
                   marker_dir=tmp_path / "m") is None


def test_stop_com_handoff_ja_lancado_nao_bloqueia(tmp_path):
    p = tmp_path / "t.jsonl"
    call = {"type": "assistant", "message": {"content": [{"type": "tool_use", "input": {
        "command": "python -I scripts/sp-handoff.py --launch x.md --auto"}}]}}
    p.write_text(json.dumps(call) + "\n" + usage_line(130_000) + "\n", encoding="utf-8")
    pl = {"session_id": "s1", "transcript_path": str(p), "hook_event_name": "Stop"}
    assert cg.hook(pl, env=ENV, marker_dir=tmp_path / "m") is None


def test_handoff_feito_ignora_texto_que_nao_e_tool_use(tmp_path):
    p = tmp_path / "t.jsonl"
    p.write_text(json.dumps({"type": "user", "message": "corre handoff.py --launch"}) + "\n")
    assert cg._handoff_feito(p) is False
    assert cg._handoff_feito(tmp_path / "nao-existe") is False


# --- CLI ---

def test_main_transcript_imprime_tokens_e_estado(tmp_path, capsys):
    assert cg.main(["--transcript", str(transcript(tmp_path, 110_000)), "--limit", "125000"]) == 0
    assert capsys.readouterr().out == "110000 aviso\n"


def test_main_transcript_limite_do_env_quando_limit_invalido(tmp_path, capsys, monkeypatch):
    monkeypatch.setenv("CLAUDE_CONTEXT_LIMIT", "1000")
    assert cg.main(["--transcript", str(transcript(tmp_path, 2000)), "--limit", "0"]) == 0
    assert capsys.readouterr().out == "2000 limite\n"


def test_main_transcript_sem_usage_rc1(tmp_path, capsys):
    p = tmp_path / "t.jsonl"
    p.write_text("{}\n")
    assert cg.main(["--transcript", str(p)]) == 1
    cap = capsys.readouterr()
    assert cap.out == "" and "sem usage no transcript" in cap.err


def test_main_hook_json_invalido_e_engolido(monkeypatch, capsys):
    monkeypatch.setattr("sys.stdin", __import__("io").StringIO("{não json"))
    assert cg.main([]) == 0
    assert capsys.readouterr().out == ""


def test_main_hook_imprime_json_do_aviso(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(cg, "_default_marker_dir", lambda: tmp_path / "m")
    monkeypatch.delenv("CLAUDE_CONTEXT_LIMIT", raising=False)
    monkeypatch.setattr(cg, "_loops_ativos", lambda *a, **k: [])
    pl = payload(tmp_path, 110_000)
    monkeypatch.setattr("sys.stdin", __import__("io").StringIO(json.dumps(pl)))
    assert cg.main([]) == 0
    assert json.loads(capsys.readouterr().out) == {"systemMessage": "[context-guard] contexto em 110K de 125K: handoff perto."}
