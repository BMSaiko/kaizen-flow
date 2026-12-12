"""Testes de handoff_pane.py (argv de envio para painéis, deteção de backend, prompt com texto)."""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import handoff_pane as hp  # noqa: E402


def test_pane_id_exige_wezterm_pane():
    assert hp.pane_id({"WEZTERM_PANE": "7"}) == "7"
    with pytest.raises(hp.HandoffError, match="WEZTERM_PANE"):
        hp.pane_id({})


@pytest.mark.parametrize("send", [hp.send_argv, hp.tmux_send_argv])
def test_send_recusa_caracteres_de_controlo(send):
    for bad in ("a\nb", "a\rb", "a\x1bb"):
        with pytest.raises(hp.HandoffError):
            send("1", bad)


def test_argv_wezterm_e_tmux():
    assert hp.send_argv(3, "oi") == ["wezterm", "cli", "send-text", "--pane-id", "3", "--no-paste", "oi"]
    assert hp.enter_argv(3)[-1] == "\r"
    assert hp.tmux_send_argv("%1", "oi") == ["tmux", "send-keys", "-t", "%1", "-l", "oi"]
    assert hp.tmux_enter_argv("%1")[-1] == "Enter"


def test_detect_backend_prefere_wezterm_depois_tmux_depois_clipboard():
    assert hp.detect_backend({"WEZTERM_PANE": "1", "TMUX_PANE": "%2"}) == ("wezterm", "1")
    assert hp.detect_backend({"TMUX_PANE": "%2"}) == ("tmux", "%2")
    assert hp.detect_backend({}) == ("clipboard", None)


def test_argvs_recusa_clipboard():
    assert hp._argvs("tmux", "%1") == (hp.tmux_send_argv, hp.tmux_enter_argv)
    with pytest.raises(hp.HandoffError):
        hp._argvs("clipboard", None)


def test_prompt_has_text_usa_a_ultima_linha_do_prompt():
    assert hp.prompt_has_text("x\n❯ \n") is False
    assert hp.prompt_has_text("❯ antigo\n❯ \n") is False
    assert hp.prompt_has_text("❯ \n❯ escrito") is True
    assert hp.prompt_has_text("sem prompt") is False


def test_prompt_has_text_ignora_a_sugestao_do_prompt_vazio():
    assert hp.prompt_has_text('❯ Try "edit __main__.py to…"') is False
    assert hp.text_arrived('❯ Try "fix lint errors"', "Continua a conversa anterior: corre x") is False
    assert hp.prompt_has_text("❯ Try fazer isto") is True


class _Res:
    def __init__(self, stdout):
        self.stdout = stdout


class _Painel:
    """Ecrã simulado: o texto fica no prompt até o Enter número `enters_perdidos + 1`."""

    def __init__(self, enters_perdidos=0, textos_perdidos=0):
        self.perdidos = enters_perdidos
        self.textos_perdidos = textos_perdidos  # escritas descartadas (sessão a reiniciar depois de /clear)
        self.escritas = 0
        self.enters = 0
        self.texto = ""

    def run(self, argv, **kw):
        if argv[-1] == "\r":
            self.enters += 1
            if self.enters > self.perdidos:
                self.texto = ""
            return _Res("")
        if "get-text" in argv:
            return _Res("saida\n❯ " + self.texto)
        self.escritas += 1
        if self.escritas > self.textos_perdidos:
            self.texto = argv[-1]
        return _Res("")


def _enviar(painel, **kw):
    return hp.send_confirmed(3, "/michi x", hp.send_argv, hp.enter_argv, lambda p: hp.read_screen("wezterm", p, painel.run),
                             run=painel.run, sleep=lambda s: None, **kw)


def test_send_confirmed_um_enter_basta_quando_o_prompt_fica_vazio():
    p = _Painel()
    _enviar(p)
    assert p.enters == 1


def test_send_confirmed_reenvia_o_enter_ate_o_prompt_esvaziar():
    p = _Painel(enters_perdidos=2)
    _enviar(p)
    assert p.enters == 3


def test_send_confirmed_esgota_tentativas_e_falha():
    p = _Painel(enters_perdidos=99)
    with pytest.raises(hp.HandoffError, match="Enter não submeteu"):
        _enviar(p)
    assert p.enters == hp.ENTER_TRIES


def test_send_confirmed_reescreve_o_texto_perdido_depois_do_clear():
    p = _Painel(textos_perdidos=1)
    _enviar(p)
    assert (p.escritas, p.enters) == (2, 1)


def test_send_confirmed_falha_se_o_texto_nunca_chega_ao_prompt():
    p = _Painel(textos_perdidos=99)
    with pytest.raises(hp.HandoffError, match="não chegou ao prompt"):
        _enviar(p)
    assert p.enters == 0


def test_read_screen_usa_get_text_no_wezterm_e_capture_pane_no_tmux():
    vistos = []
    run = lambda argv, **k: vistos.append(argv) or _Res("x")  # noqa: E731
    assert hp.read_screen("wezterm", 3, run) == "x"
    hp.read_screen("tmux", "%1", run)
    assert vistos == [["wezterm", "cli", "get-text", "--pane-id", "3"], ["tmux", "capture-pane", "-p", "-t", "%1"]]


def test_send_lines_com_screen_confirma_cada_linha():
    p = _Painel(enters_perdidos=1)
    hp.send_lines(["/clear", "/michi y"], 3, hp.send_argv, hp.enter_argv, run=p.run, sleep=lambda s: None,
                  screen=lambda pane: hp.read_screen("wezterm", pane, p.run))
    assert p.enters == 3  # 1.ª linha: Enter perdido + reenvio; 2.ª linha: um Enter (o contador perdido já passou)


def test_wait_idle_espera_pelo_fim_do_turno():
    ecras = iter(["⏵⏵ auto · esc to interrupt", "⏵⏵ auto · esc to interrupt", "❯ "])
    dormiu = []
    hp.wait_idle(1, lambda p: next(ecras), sleep=dormiu.append)
    assert len(dormiu) == 2
    hp.wait_idle(1, lambda p: "esc to interrupt", sleep=lambda s: None, timeout=4)  # esgota e segue


def test_pane_exists_e_check_prompt_com_run_falso():
    run = lambda *a, **k: _Res('[{"pane_id": 4}]')  # noqa: E731
    hp.pane_exists(4, run=run)
    with pytest.raises(hp.HandoffError, match="não existe"):
        hp.pane_exists(9, run=run)
    with pytest.raises(hp.HandoffError, match="texto por enviar"):
        hp.check_prompt(4, run=lambda *a, **k: _Res("❯ rascunho"), espera=0)
    hp.check_prompt(4, run=lambda *a, **k: _Res("❯ "))


def test_run_hidden_wezterm_sem_auto_start_e_timeout(monkeypatch):
    import subprocess as sp
    import handoff_pane as hp
    vistos = {}

    def fake_run(argv, **kw):
        vistos.update(argv=argv, kw=kw)
        raise sp.TimeoutExpired(argv, kw["timeout"])

    monkeypatch.setattr(hp.subprocess, "run", fake_run)
    import pytest
    with pytest.raises(hp.HandoffError, match="não respondeu"):
        hp.run_hidden(["wezterm", "cli", "list"], capture_output=True)
    assert vistos["argv"][:3] == ["wezterm", "cli", "--no-auto-start"]
    assert vistos["kw"]["timeout"] == hp.CLI_TIMEOUT


def test_run_hidden_wezterm_rc_erro_vira_handoff_error(monkeypatch):
    import subprocess as sp
    import handoff_pane as hp
    import pytest

    def fake_run(argv, **kw):
        raise sp.CalledProcessError(1, argv)

    monkeypatch.setattr(hp.subprocess, "run", fake_run)
    with pytest.raises(hp.HandoffError, match="inacessível"):
        hp.run_hidden(["wezterm", "cli", "list"], check=True)


def test_detect_backend_herdr():
    assert hp.detect_backend({"HERDR_PANE_ID": "w1:p1", "WEZTERM_PANE": "1"}) == ("herdr", "w1:p1")
    send, enter = hp._argvs("herdr", "w1:p1")
    assert send("w1:p1", "/michi x") == ["herdr", "pane", "send-text", "w1:p1", "/michi x"]
    assert enter("w1:p1") == ["herdr", "pane", "send-keys", "w1:p1", "Enter"]


def test_text_arrived_prompt_longo_quebrado_sem_linha_do_prompt():
    import handoff_pane as hp
    texto = "/michi teste " + "palavra " * 60
    ecra = "\n".join(["  palavra"] * 12 + ["────────", "  ⏵⏵ auto mode"])
    assert hp.text_arrived(ecra, texto) is True
    assert hp.text_arrived("❯ \n────", texto) is False
    assert hp.text_arrived("❯ /michi x", "/michi x") is True


def test_pane_id_por_backend():
    env = {"HERDR_PANE_ID": "w3:p17", "TMUX_PANE": "%4", "WEZTERM_PANE": "7"}
    assert hp.pane_id(env, backend="herdr") == "w3:p17"
    assert hp.pane_id(env, backend="tmux") == "%4"
    assert hp.pane_id(env, backend="wezterm") == hp.pane_id(env) == "7"
    with pytest.raises(hp.HandoffError, match="HERDR_PANE_ID"):
        hp.pane_id({}, backend="herdr")


def test_check_prompt_le_o_ecra_pelo_backend_herdr():
    vistos = []

    def run(argv, **kw):
        vistos.append(argv)
        return _Res("❯ rascunho")
    with pytest.raises(hp.HandoffError):
        hp.check_prompt("w3:p17", run=run, backend="herdr", espera=0)
    assert vistos == [["herdr", "pane", "read", "w3:p17", "--source", "visible", "--ansi"]]


def test_check_prompt_espera_que_o_rascunho_limpe():
    ecras = iter(["❯ /sp-handoff", "❯ /sp-handoff", "❯ "])
    dormiu = []
    hp.check_prompt(4, run=lambda *a, **k: _Res(next(ecras)), sleep=dormiu.append)
    assert len(dormiu) == 2


def test_check_prompt_aborta_se_o_texto_persiste():
    dormiu = []
    with pytest.raises(hp.HandoffError, match="texto por enviar"):
        hp.check_prompt(4, run=lambda *a, **k: _Res("❯ rascunho"), espera=4, sleep=dormiu.append)
    assert len(dormiu) == 2


def test_check_prompt_limpar_faz_ctrl_u_e_segue_se_limpa():
    chamadas = []
    ecras = iter(["❯ sugestao fantasma", "❯ "])

    def run(argv, *a, **k):
        chamadas.append(argv)
        return _Res(next(ecras)) if argv[:3] == ["herdr", "pane", "read"] else _Res("")

    hp.check_prompt("w:p1", run=run, backend="herdr", espera=0, sleep=lambda s: None, limpar=True)
    assert ["herdr", "pane", "send-keys", "w:p1", "ctrl+u"] in chamadas


def test_check_prompt_limpar_aborta_se_continua_com_texto():
    run = lambda argv, *a, **k: _Res("❯ rascunho")  # noqa: E731
    with pytest.raises(hp.HandoffError, match="rascunho"):
        hp.check_prompt("w:p1", run=run, backend="herdr", espera=0, sleep=lambda s: None, limpar=True)


# Captura real do herdr (--ansi): sugestão fantasma esmaecida (\x1b[2m) depois de um turno.
ECRA_SUGESTAO = ("\x1b[0m\x1b[2m────\x1b[0m\r\n❯\xa0\x1b[0m\x1b[2mler o conteúdo de /tmp/x1.txt\x1b[0m\r\n"
                 "\x1b[2m────\x1b[0m\r\n")
ECRA_TEXTO = "❯\xa0\x1b[0m\x1b[38;2;255;255;255mcontinua o michi\x1b[0m\r\n"


def test_strip_ghost_remove_so_a_sugestao_esmaecida():
    assert not hp.prompt_has_text(hp.strip_ghost(ECRA_SUGESTAO))
    assert hp.prompt_has_text(hp.strip_ghost(ECRA_TEXTO))


def test_read_screen_herdr_le_com_ansi_e_ignora_a_sugestao():
    vistos = []
    run = lambda argv, **k: vistos.append(argv) or _Res(ECRA_SUGESTAO)  # noqa: E731
    ecra = hp.read_screen("herdr", "wG:p1", run)
    assert vistos == [["herdr", "pane", "read", "wG:p1", "--source", "visible", "--ansi"]]
    assert not hp.prompt_has_text(ecra)


def test_check_prompt_herdr_nao_aborta_com_sugestao_fantasma():
    run = lambda argv, **k: _Res(ECRA_SUGESTAO)  # noqa: E731
    hp.check_prompt("wG:p1", run=run, backend="herdr", espera=0, sleep=lambda s: None)


def test_wait_idle_espera_pelo_dialogo_askuserquestion():
    ecras = iter(["❯ 1. Azul\nEnter to select · ↑/↓ to navigate", "❯ 1. Azul\nEnter to select", "❯\n"])
    passos = []
    hp.wait_idle("p", lambda p: next(ecras), sleep=passos.append)
    assert len(passos) == 2


def test_send_confirmed_limpa_o_prompt_antes_de_reescrever():
    p = _Painel(textos_perdidos=1)
    vistos = []
    run = p.run

    def registar(argv, **kw):
        vistos.append(argv[-1])
        return run(argv, **kw)

    hp.send_confirmed(3, "/michi x", hp.send_argv, hp.enter_argv, lambda q: hp.read_screen("wezterm", q, registar),
                      run=registar, sleep=lambda s: None, clear=lambda q: hp.clear_argv("wezterm", q))
    assert vistos.count("\x15") == 1


def test_clear_argv_por_backend():
    assert hp.clear_argv("tmux", 5)[-1] == "C-u"
    assert hp.clear_argv("herdr", "w:p1")[-1] == "ctrl+u"
    assert hp.clear_argv("wezterm", 3)[-1] == "\x15"


def test_launch_detached_recusa_segundo_envio_para_o_mesmo_painel(monkeypatch, tmp_path):
    monkeypatch.setattr(hp.tempfile, "gettempdir", lambda: str(tmp_path))
    monkeypatch.setattr(hp, "SEND_LOG", tmp_path / "log")
    lancados = []
    monkeypatch.setattr(hp, "popen_sem_janela", lambda *a, **k: lancados.append(a))
    hp.launch_detached(__file__, ["--send", "x", "--pane", "wN:p1"])
    with pytest.raises(hp.HandoffError, match="duplicado"):
        hp.launch_detached(__file__, ["--send", "x", "--pane", "wN:p1"])
    hp.launch_detached(__file__, ["--send", "x", "--pane", "wN:p2"])
    assert len(lancados) == 2


def test_live_socket_socket_atual_vivo():
    from types import SimpleNamespace
    def run(argv, **kw):
        return SimpleNamespace(stdout="[]")
    assert hp.live_socket({"WEZTERM_UNIX_SOCKET": "/s1"}, run, ["/s1", "/s2"]) == "/s1"


def test_live_socket_socket_atual_morto_cai_para_outro():
    from types import SimpleNamespace
    def run(argv, **kw):
        if kw.get("env", {}).get("WEZTERM_UNIX_SOCKET") == "/s1":
            raise OSError("morto")
        return SimpleNamespace(stdout="[]")
    assert hp.live_socket({"WEZTERM_UNIX_SOCKET": "/s1"}, run, ["/s1", "/s2"]) == "/s2"


def test_live_socket_sem_atual_tenta_primeiro_sem_socket():
    from types import SimpleNamespace
    vistos = []
    def run(argv, **kw):
        vistos.append(kw["env"].get("WEZTERM_UNIX_SOCKET"))
        return SimpleNamespace(stdout="[]")
    assert hp.live_socket({}, run, ["/s2", "/s1"]) == ""
    assert vistos == [None]


def test_live_socket_nenhum_vivo_devolve_none():
    def run(argv, **kw):
        raise ValueError("json mau")
    assert hp.live_socket({"WEZTERM_UNIX_SOCKET": "/s1"}, run, ["/s1"]) is None


def test_live_socket_socket_dir_em_falta(monkeypatch):
    from types import SimpleNamespace
    def socket_dir_falha(env=None):
        raise OSError("sem dir")
    monkeypatch.setattr(hp, "socket_dir", socket_dir_falha)
    def run(argv, **kw):
        return SimpleNamespace(stdout="[]")
    assert hp.live_socket({}, run) == ""
