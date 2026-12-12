"""Testes de painel_backend: contrato (abrir/estado/fechar), os três backends e a escolha/fallback."""
import importlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path
from types import SimpleNamespace

import pytest

import painel_backend as pb


class Falso(pb.Backend):
    """Backend em memória: serve de referência ao contrato."""
    nome = "falso"
    interativo = False

    def __init__(self):
        self.vivos = {}
        self.n = 0

    def abrir(self, cmd, cwd):
        self.n += 1
        self.vivos[str(self.n)] = str(cwd)
        return str(self.n)

    def listar(self):
        return dict(self.vivos)

    def fechar(self, id):
        return self.vivos.pop(str(id), None) is not None

    def ecra(self, id):
        return ""


def test_contrato_abrir_estado_fechar():
    b = Falso()
    i = b.abrir(["x"], "/tmp/a")
    assert b.estado(i) == "vivo"
    assert b.fechar(i) is True
    assert b.estado(i) == "morto"
    assert b.fechar(i) is False  # já não existe: não é erro


def test_backend_base_e_abstrato():
    with pytest.raises(TypeError):
        pb.Backend()


def _run(respostas, chamadas):
    def run(argv, **kw):
        chamadas.append(list(argv))
        out = respostas(argv) if callable(respostas) else respostas
        return SimpleNamespace(stdout=out, returncode=0)
    return run


def test_wezterm_abrir_estado_fechar(monkeypatch):
    monkeypatch.delenv("WEZTERM_PANE", raising=False)
    chamadas = []
    lista = json.dumps([{"pane_id": 7, "cwd": "file:///C:/wt"}])
    b = pb.WeztermBackend(_run(lambda a: "7\n" if a[:3] == ["wezterm", "cli", "spawn"] else lista, chamadas))
    assert b.abrir(["claude", "-p", "x"], "C:/wt") == "7"
    assert chamadas[0] == ["wezterm", "cli", "spawn", "--cwd", "C:/wt", "--", "claude", "-p", "x"]
    assert b.estado("7") == "vivo" and b.estado("8") == "morto"
    assert b.listar() == {"7": "file:///C:/wt"}
    assert b.fechar("7") is True
    assert ["wezterm", "cli", "kill-pane", "--pane-id", "7"] in chamadas
    chamadas.clear()
    assert b.fechar("9") is False and not any(c[2] == "kill-pane" for c in chamadas)


def test_titulo_por_defeito_nao_faz_nada():
    b = Falso()
    assert b.titulo(b.abrir(["x"], "/tmp/a"), "meu-sp") is False and b.titulos() == {}


def test_wezterm_titulo_e_titulos_do_separador():
    chamadas = []
    lista = json.dumps([{"pane_id": 7, "tab_title": "a"}, {"pane_id": 8, "tab_title": ""}, {"pane_id": 9}])
    b = pb.WeztermBackend(_run(lista, chamadas))
    assert b.titulo("7", "meu-sp") is True
    assert ["wezterm", "cli", "set-tab-title", "--pane-id", "7", "meu-sp"] in chamadas
    assert b.titulos() == {"7": "a"}


def test_wezterm_titulos_sem_executavel_e_vazio():
    def run(argv, **kw):
        raise FileNotFoundError("wezterm")
    assert pb.WeztermBackend(run).titulos() == {}


def test_wezterm_devolve_foco_ao_painel_de_origem(monkeypatch):
    monkeypatch.setenv("WEZTERM_PANE", "3")
    chamadas = []
    b = pb.WeztermBackend(_run("7\n", chamadas))
    b.abrir(["claude"], "C:/wt")
    assert ["wezterm", "cli", "activate-pane", "--pane-id", "3"] in chamadas


def test_wezterm_spawn_sem_no_color_no_ambiente(monkeypatch):
    monkeypatch.setenv("NO_COLOR", "1")
    monkeypatch.setenv("FORCE_COLOR", "0")
    monkeypatch.setenv("PATH_MARCA", "fica")
    envs = []

    def run(argv, **kw):
        if argv[:3] == ["wezterm", "cli", "spawn"]:
            envs.append(kw.get("env"))
        return SimpleNamespace(stdout="7\n", returncode=0)
    pb.WeztermBackend(run).abrir(["claude"], "C:/wt")
    assert envs[0] is not None
    assert "NO_COLOR" not in envs[0] and "FORCE_COLOR" not in envs[0]
    assert envs[0]["PATH_MARCA"] == "fica"


def test_wezterm_spawn_repete_sem_socket_herdado(monkeypatch):
    monkeypatch.setenv("WEZTERM_UNIX_SOCKET", "C:/velho/gui-sock-1")
    monkeypatch.delenv("WEZTERM_PANE", raising=False)
    envs = []

    def run(argv, **kw):
        envs.append(kw.get("env"))
        if "WEZTERM_UNIX_SOCKET" in kw["env"]:
            raise subprocess.CalledProcessError(1, argv, "", "connect failed")
        return SimpleNamespace(stdout="9\n", returncode=0)
    assert pb.WeztermBackend(run).abrir(["claude"], "C:/wt") == "9"
    assert len(envs) == 2 and "WEZTERM_UNIX_SOCKET" not in envs[1]


def test_wezterm_spawn_erro_final_traz_stderr(monkeypatch):
    monkeypatch.setenv("WEZTERM_UNIX_SOCKET", "C:/velho/gui-sock-1")

    def run(argv, **kw):
        raise subprocess.CalledProcessError(1, argv, "", "sem janela")
    with pytest.raises(subprocess.CalledProcessError) as e:
        pb.WeztermBackend(run).abrir(["claude"], "C:/wt")
    assert "sem janela" in e.value.stderr


def test_wezterm_sem_executavel_lista_vazia():
    def run(argv, **kw):
        raise FileNotFoundError("wezterm")
    b = pb.WeztermBackend(run)
    assert b.listar() == {} and b.estado("1") == "morto"


def test_tmux_abrir_estado_fechar(monkeypatch):
    monkeypatch.delenv("TMUX_PANE", raising=False)
    chamadas = []
    saida = "%4\t/work/wt\n%5\t/work/outro\n"
    b = pb.TmuxBackend(_run(lambda a: "%9\n" if a[:2] == ["tmux", "split-window"] else saida, chamadas))
    assert b.abrir(["claude"], "/work/wt") == "%9"
    assert chamadas[0] == ["tmux", "split-window", "-d", "-P", "-F", "#{pane_id}", "-c", "/work/wt", "claude"]
    assert b.listar() == {"%4": "/work/wt", "%5": "/work/outro"}
    assert b.estado("%4") == "vivo" and b.estado("%1") == "morto"
    assert b.fechar("%4") is True and ["tmux", "kill-pane", "-t", "%4"] in chamadas
    assert b.fechar("%1") is False


def test_background_corre_processo_escreve_log_e_da_estado_por_pid(tmp_path):
    b = pb.BackgroundBackend(tmp_path / "estado")
    cmd = [sys.executable, "-c", "import time; print('ola', flush=True); time.sleep(30)"]
    i = b.abrir(cmd, tmp_path)
    try:
        assert i.isdigit()
        assert b.estado(i) == "vivo"
        assert i in b.listar() and Path(b.listar()[i]) == tmp_path
        for _ in range(50):  # o log enche-se de forma assíncrona
            if "ola" in b.ecra(i):
                break
            time.sleep(0.1)  # espera real: o subprocesso escreve o log e termina de forma assíncrona; relógio injetado não o acelera
        assert "ola" in b.ecra(i)
    finally:
        assert b.fechar(i) is True
    for _ in range(50):
        if b.estado(i) == "morto":
            break
        time.sleep(0.1)  # espera real: o subprocesso escreve o log e termina de forma assíncrona; relógio injetado não o acelera
    assert b.estado(i) == "morto" and i not in b.listar()
    assert b.fechar(i) is False


def test_background_processo_que_termina_fica_morto(tmp_path):
    b = pb.BackgroundBackend(tmp_path)
    i = b.abrir([sys.executable, "-c", "print('fim')"], tmp_path)
    for _ in range(100):
        if b.estado(i) == "morto":
            break
        time.sleep(0.1)  # espera real: o subprocesso escreve o log e termina de forma assíncrona; relógio injetado não o acelera
    assert b.estado(i) == "morto"
    assert "fim" in b.ecra(i)  # o log sobrevive ao processo


def test_background_cwd_inexistente_levanta_erro_claro(tmp_path):
    b = pb.BackgroundBackend(tmp_path)
    with pytest.raises(pb.BackendError):
        b.abrir([sys.executable, "-c", "pass"], tmp_path / "nao-existe")


# --- escolha e fallback ---

def test_escolher_automatico_pelo_ambiente():
    sempre = lambda nome: "/bin/" + nome
    assert pb.escolher("auto", {"WEZTERM_PANE": "1"}, sempre).nome == "wezterm"
    assert pb.escolher("auto", {"TMUX_PANE": "%1"}, sempre).nome == "tmux"
    assert pb.escolher("auto", {"WEZTERM_PANE": "1", "TMUX_PANE": "%1"}, sempre).nome == "wezterm"


def test_escolher_automatico_sem_multiplexer_e_none():
    assert pb.escolher("auto", {}, lambda n: None) is None
    assert pb.escolher("auto", {"WEZTERM_PANE": "1"}, lambda n: None) is None  # sem executável


def test_escolher_por_config_manda_sobre_o_ambiente(tmp_path):
    sempre = lambda nome: "/bin/" + nome
    b = pb.escolher("background", {"WEZTERM_PANE": "1"}, sempre, estado_dir=tmp_path)
    assert b.nome == "background" and not b.interativo
    assert pb.escolher("tmux", {}, sempre).nome == "tmux"
    assert pb.escolher("tmux", {}, lambda n: None) is None  # pedido mas indisponível


def test_falta_diz_o_que_falta():
    assert "wezterm" in pb.falta("wezterm", {}, lambda n: None)
    assert "tmux" in pb.falta("tmux", {}, lambda n: None)
    msg = pb.falta("auto", {}, lambda n: None)
    assert "WezTerm" in msg and "tmux" in msg and "painelBackend" in msg and "background" in msg


def test_por_nome_desconhecido_levanta():
    with pytest.raises(pb.BackendError):
        pb.por_nome("zellij")
    assert pb.por_nome("background").nome == "background"


def test_config_painel_backend_sem_kf_cai_para_auto(tmp_path, monkeypatch):
    monkeypatch.setattr(pb, "_kf_bin", lambda: None)
    assert pb.config_efetiva("auto", repo=tmp_path) == "auto"


def test_config_painel_backend_via_kf(tmp_path, monkeypatch):
    from test_parity import _kf_bin
    caminho = _kf_bin()
    if caminho is None:
        pytest.skip("kf não construído")
    monkeypatch.setattr(pb, "_kf_bin", lambda: caminho)
    assert pb.config_efetiva("auto", repo=tmp_path) == "auto"
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"painelBackend": "tmux"}), encoding="utf-8")
    assert pb.config_efetiva("auto", repo=tmp_path) == "tmux"
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"painelBackend": "zellij"}), encoding="utf-8")
    assert pb.config_efetiva("auto", repo=tmp_path) == "auto"  # valor inválido: defeito
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"herdr": {"maxPanesPorTab": 5}}), encoding="utf-8")
    assert pb._kf_config("herdr", tmp_path) == {"maxPanesPorTab": 5, "workspacePorProjeto": True}


def test_background_falha_a_lancar_da_backend_error_e_nao_deixa_log(tmp_path):
    def popen(*a, **kw):
        raise FileNotFoundError("sem claude")
    b = pb.BackgroundBackend(estado_dir=tmp_path / "e", popen=popen)
    with pytest.raises(pb.BackendError):
        b.abrir(["claude", "-p", "x"], str(tmp_path))
    assert list((tmp_path / "e").iterdir()) == []


def test_background_registo_anterior_ao_arranque_nao_e_vivo(tmp_path, monkeypatch):
    monkeypatch.setattr(pb, "_arranque_sistema", lambda: time.time() - 3600)
    b = pb.BackgroundBackend(estado_dir=tmp_path)
    (tmp_path / f"{os.getpid()}.json").write_text(json.dumps({"pid": os.getpid(), "cwd": str(tmp_path), "log": "x", "inicio": 1.0}), encoding="utf-8")
    assert b.estado(os.getpid()) == "morto"
    assert b.fechar(os.getpid()) is False


def test_background_limpa_registos_mortos_antigos(tmp_path):
    b = pb.BackgroundBackend(estado_dir=tmp_path)
    velho = tmp_path / "999999.json"
    velho.write_text(json.dumps({"pid": 999999, "cwd": "x", "log": str(tmp_path / "999999.log"), "inicio": 1.0}), encoding="utf-8")
    (tmp_path / "999999.log").write_text("x", encoding="utf-8")
    os.utime(velho, (1.0, 1.0))
    b._limpar()
    assert not velho.exists() and not (tmp_path / "999999.log").exists()


def test_tmux_foco_so_em_painel_existente():
    chamadas = []
    b = pb.TmuxBackend(_run(lambda a: "%4" + chr(9) + "/w" + chr(10), chamadas))
    assert b.foco("%4") is True and ["tmux", "select-pane", "-t", "%4"] in chamadas
    assert b.foco("%1") is False


_PANES = [{"pane_id": "w1:p1", "cwd": "/work/wt", "tab_id": "w1:t1", "workspace_id": "w1", "label": "sb"},
          {"pane_id": "w1:p2", "cwd": "/work/outro", "tab_id": "w1:t2", "workspace_id": "w1"}]


def _kf(pane="w2:p1", paineis=_PANES):
    def f(argv):
        if argv[1] == "herdr":
            met = argv[2]
            if met == "paineis":
                return json.dumps({"ok": True, "result": paineis})
            if met == "painel_novo":
                return json.dumps({"ok": True, "result": {"pane": pane}})
            return json.dumps({"ok": True, "result": {}})
        return "{}"
    return f


def _args(chamadas, met):
    return next(json.loads(c[3]) for c in chamadas if c[1:3] == ["herdr", met])


def test_herdr_abrir_pede_painel_novo_e_corre_o_comando(monkeypatch):
    monkeypatch.setenv("HERDR_PANE_ID", "w1:p1")
    chamadas = []
    b = pb.HerdrBackend(_run(_kf("w1:p9"), chamadas), max_panes=3, workspace_por_projeto=False)
    assert b.abrir(["claude", "/michi x y"], "/work/wt", "proj") == "w1:p9"
    assert _args(chamadas, "painel_novo") == {"cwd": "/work/wt", "max_panes": 3, "workspace_por_projeto": False, "projeto": "proj", "origem": "w1:p1"}
    assert _args(chamadas, "correr") == {"pane": "w1:p9", "cmd": ["claude", "/michi x y"]}


def test_herdr_abrir_fora_do_herdr_sem_origem(monkeypatch):
    monkeypatch.delenv("HERDR_PANE_ID", raising=False)
    chamadas = []
    b = pb.HerdrBackend(_run(_kf(), chamadas))
    assert b.abrir(["claude"], "/w") == "w2:p1"
    assert _args(chamadas, "painel_novo") == {"cwd": "/w", "max_panes": 2, "workspace_por_projeto": True}


def test_herdr_sem_id_levanta(monkeypatch):
    monkeypatch.setenv("HERDR_PANE_ID", "w1:p1")
    b = pb.HerdrBackend(_run(_kf(pane=None), []))
    with pytest.raises(pb.BackendError):
        b.abrir(["claude"], "/w")


def test_herdr_cli_erro_levanta_herdr_erro():
    erro = json.dumps({"ok": False, "code": "agent_blocked", "message": "x"})
    with pytest.raises(pb.HerdrErro) as e:
        pb.herdr_cli(_run(erro, []), "prompt", alvo="p", texto="t")
    assert e.value.code == "agent_blocked"
    with pytest.raises(pb.HerdrErro) as e:
        pb.herdr_cli(_run("", []), "paineis")
    assert e.value.code == "resposta_vazia"


def test_herdr_listar_titulos_foco_enviar_fechar(monkeypatch):
    monkeypatch.setattr(pb.time, "sleep", lambda s: None)
    chamadas, ecra = [], {"txt": "❯ "}

    def herdr(argv):
        if argv[1:3] == ["pane", "send-text"]:
            ecra["txt"] = "❯ " + argv[4]
        elif argv[1:3] == ["pane", "send-keys"]:
            ecra["txt"] = "❯ "
        elif argv[1:3] == ["pane", "read"]:
            return ecra["txt"]
        return _kf()(argv)
    b = pb.HerdrBackend(_run(herdr, chamadas))
    assert b.listar() == {"w1:p1": "/work/wt", "w1:p2": "/work/outro"}
    assert b.titulos() == {"w1:p1": "sb"}
    assert b.estado("w1:p2") == "vivo" and b.estado("w9:p9") == "morto"
    assert b.foco("w1:p2") is True and ["herdr", "tab", "focus", "w1:t2"] in chamadas
    assert b.foco("w9:p9") is False
    assert b.enviar("w1:p1", "/michi a") is True
    assert ["herdr", "pane", "send-text", "w1:p1", "/michi a"] in chamadas
    assert ["herdr", "pane", "send-keys", "w1:p1", "Enter"] in chamadas
    assert chamadas.index(["herdr", "pane", "send-keys", "w1:p1", "Enter"]) > chamadas.index(["herdr", "pane", "read", "w1:p1", "--source", "visible", "--ansi"])
    assert b.enviar("w9:p9", "x") is False
    assert b.fechar("w1:p1") is True and ["herdr", "pane", "close", "w1:p1"] in chamadas
    assert b.fechar("w9:p9") is False


def test_herdr_listar_com_servidor_em_baixo():
    def falha(argv, **kw):
        raise OSError("sem herdr")
    assert pb.HerdrBackend(falha).listar() == {}


def test_painel_atual_prefere_herdr():
    assert pb.painel_atual({"HERDR_PANE_ID": "w1:p1", "WEZTERM_PANE": "3"}) == ("herdr", "w1:p1")
    assert pb.painel_atual({"TMUX_PANE": "%1"}) == ("tmux", "%1")
    assert pb.painel_atual({}) == (None, None)


def test_escolher_auto_deteta_herdr():
    sempre = lambda nome: "/usr/bin/" + nome  # noqa: E731
    assert pb.escolher("auto", {"HERDR_PANE_ID": "w1:p1"}, sempre).nome == "herdr"
    assert pb.escolher("herdr", {}, sempre).nome == "herdr"


def test_tmux_abrir_divide_o_painel_de_origem(monkeypatch):
    monkeypatch.setenv("TMUX_PANE", "%3")
    chamadas = []
    b = pb.TmuxBackend(_run("%9\n", chamadas))
    assert b.abrir(["claude"], "/w") == "%9"
    assert chamadas[0] == ["tmux", "split-window", "-d", "-P", "-F", "#{pane_id}", "-t", "%3", "-c", "/w", "claude"]


def test_herdr_defeitos_sem_config():
    b = pb.por_nome("herdr", _run("{}", []))
    assert (b.max_panes, b.workspace_por_projeto) == (2, True)


def test_config_efetiva_explicito_manda(tmp_path):
    assert pb.config_efetiva("tmux", tmp_path) == "tmux"


@pytest.mark.parametrize("cfg,esperado", [("herdr", "herdr"), ("tmux", "tmux"), (None, "auto"), ("lixo", "auto")])
def test_config_efetiva_auto_le_painel_backend(tmp_path, cfg, esperado):
    if cfg is not None:
        (tmp_path / "kaizen.config.json").write_text(json.dumps({"painelBackend": cfg}), encoding="utf-8")
    assert pb.config_efetiva("auto", tmp_path) == esperado
    assert pb.config_efetiva(None, tmp_path) == esperado


def test_escolher_por_config_usa_a_chave_e_nao_o_ambiente(tmp_path):
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"painelBackend": "tmux"}), encoding="utf-8")
    b = pb.escolher_por_config("auto", tmp_path, env={"HERDR_PANE_ID": "1"}, which=lambda n: "/bin/" + n)
    assert b.nome == "tmux"


def test_escolher_por_config_explicito_ignora_a_chave(tmp_path):
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"painelBackend": "tmux"}), encoding="utf-8")
    b = pb.escolher_por_config("herdr", tmp_path, env={}, which=lambda n: "/bin/" + n)
    assert b.nome == "herdr"


def test_ler_json_le_ficheiro_valido(tmp_path):
    f = tmp_path / "x.json"
    f.write_text(json.dumps({"a": 1}), encoding="utf-8")
    assert pb.ler_json(f) == {"a": 1}


def test_ler_json_em_falta_devolve_defeito(tmp_path):
    assert pb.ler_json(tmp_path / "nao-existe.json", defeito={}) == {}


def test_ler_json_invalido_devolve_defeito(tmp_path):
    f = tmp_path / "ruim.json"
    f.write_text("{lixo", encoding="utf-8")
    assert pb.ler_json(f, defeito=None) is None


# --- cobertura: envio de prompt, defeitos da base, ecra/enviar/foco dos backends, caminhos de erro ---

def test_enviar_prompt_painel_interativo_usa_handoff_spawn(monkeypatch):
    import handoff_spawn
    chamadas = []
    monkeypatch.setattr(handoff_spawn, "_wait_prompt", lambda b, p, r, s: chamadas.append(("wait", b, p)))
    monkeypatch.setattr(handoff_spawn, "_send_line", lambda b, p, t, r, s: chamadas.append(("send", b, p, t)))
    b = Falso()
    b.nome = "wezterm"
    pb.enviar_prompt(b, "p1", "/michi x", None, None)
    assert chamadas == [("wait", "wezterm", "p1"), ("send", "wezterm", "p1", "/michi x")]


def test_enviar_prompt_backend_sem_terminal_falha_se_envio_falhar():
    with pytest.raises(RuntimeError, match="envio do prompt falhou"):
        pb.enviar_prompt(Falso(), "p1", "x", None, None)


def test_enviar_prompt_backend_sem_terminal_ok_quando_enviar_devolve_true():
    class Env(Falso):
        def enviar(self, id, texto):
            return True
    pb.enviar_prompt(Env(), "p1", "x", None, None)


def test_backend_base_enviar_e_foco_devolvem_defeito():
    b = Falso()
    assert b.enviar("x", "y") is False
    assert b.foco("x") is False


def test_wezterm_spawn_falha_sem_socket_herdado_propaga(monkeypatch):
    monkeypatch.delenv("WEZTERM_UNIX_SOCKET", raising=False)
    monkeypatch.delenv("WEZTERM_PANE", raising=False)
    def run(argv, **kw):
        raise subprocess.CalledProcessError(1, argv)
    with pytest.raises(subprocess.CalledProcessError):
        pb.WeztermBackend(run).abrir(["claude"], "C:/wt")


def test_wezterm_foco_ecra_e_enviar():
    chamadas = []
    lista = json.dumps([{"pane_id": 7, "cwd": "/w"}])
    def respostas(argv):
        if argv[2] == "list":
            return lista
        if argv[2] == "get-text":
            return "ecra aqui"
        return ""
    b = pb.WeztermBackend(_run(respostas, chamadas))
    assert b.foco("7") is True and ["wezterm", "cli", "activate-pane", "--pane-id", "7"] in chamadas
    assert b.ecra("7") == "ecra aqui"
    assert b.enviar("7", "/michi x") is True
    assert ["wezterm", "cli", "send-text", "--pane-id", "7", "--no-paste", "--", "/michi x"] in chamadas
    assert ["wezterm", "cli", "send-text", "--pane-id", "7", "--no-paste", "--", chr(13)] in chamadas
    assert b.enviar("9", "x") is False


def test_tmux_listar_sem_executavel_devolve_vazio():
    def run(argv, **kw):
        raise OSError("sem tmux")
    assert pb.TmuxBackend(run).listar() == {}


def test_tmux_enviar_e_ecra():
    chamadas = []
    def respostas(argv):
        if argv[:2] == ["tmux", "list-panes"]:
            return "%4\t/w\n"
        if argv[:2] == ["tmux", "capture-pane"]:
            return "ecra tmux"
        return ""
    b = pb.TmuxBackend(_run(respostas, chamadas))
    assert b.enviar("%4", "/michi x") is True
    assert ["tmux", "send-keys", "-t", "%4", "-l", "--", "/michi x"] in chamadas
    assert ["tmux", "send-keys", "-t", "%4", "Enter"] in chamadas
    assert b.enviar("%9", "x") is False
    assert b.ecra("%4") == "ecra tmux"


def test_tmux_ecra_sem_executavel_devolve_vazio():
    def run(argv, **kw):
        raise subprocess.SubprocessError("x")
    assert pb.TmuxBackend(run).ecra("%4") == ""


def test_herdr_titulo_e_ecra():
    chamadas = []
    b = pb.HerdrBackend(_run(_kf(), chamadas))
    assert b.titulo("w1:p1", "meu-sp") is True
    assert ["herdr", "pane", "rename", "w1:p1", "meu-sp"] in chamadas
    assert b.ecra("w1:p1") == "{}"


def test_herdr_ecra_sem_executavel_devolve_vazio():
    def run(argv, **kw):
        raise OSError("sem herdr")
    assert pb.HerdrBackend(run).ecra("w1:p1") == ""


def test_arranque_sistema_darwin_le_sysctl(monkeypatch):
    monkeypatch.setattr(sys, "platform", "darwin")
    monkeypatch.setattr(pb, "run_hidden", lambda *a, **kw: SimpleNamespace(stdout="{ sec = 1699999999, usec = 0 } ..."))
    assert pb._arranque_sistema() == 1699999999.0


def test_arranque_sistema_nt_indisponivel_devolve_none(monkeypatch):
    importlib.import_module("ctypes")  # antes de fingir "nt": o primeiro import de ctypes verifica os.name
    monkeypatch.setattr(pb.os, "name", "nt")  # ctypes.windll não existe fora de Windows: AttributeError apanhado
    assert pb._arranque_sistema() is None


def test_pid_vivo_processo_proprio():
    assert pb._pid_vivo(os.getpid()) is True


def test_pid_vivo_sem_processo_e_sem_permissao(monkeypatch):
    def kill_sem_processo(pid, sig):
        raise ProcessLookupError
    monkeypatch.setattr(pb.os, "kill", kill_sem_processo)
    assert pb._pid_vivo(424242) is False
    def kill_sem_permissao(pid, sig):
        raise PermissionError
    monkeypatch.setattr(pb.os, "kill", kill_sem_permissao)
    assert pb._pid_vivo(424242) is True


def test_background_replace_falha_mantem_log_provisorio(tmp_path, monkeypatch):
    def popen(*a, **kw):
        return SimpleNamespace(pid=4321)
    def replace_falha(a, b):
        raise OSError("em uso")
    monkeypatch.setattr(pb.os, "replace", replace_falha)
    b = pb.BackgroundBackend(estado_dir=tmp_path / "e", popen=popen)
    assert b.abrir([sys.executable, "-c", "pass"], str(tmp_path)) == "4321"
    reg = json.loads((tmp_path / "e" / "4321.json").read_text(encoding="utf-8"))
    assert "novo-" in reg["log"]


def test_background_registo_id_nao_inteiro_devolve_none(tmp_path):
    assert pb.BackgroundBackend(estado_dir=tmp_path)._registo("lixo") is None


def test_background_limpar_salta_registo_irrecuperavel(tmp_path):
    b = pb.BackgroundBackend(estado_dir=tmp_path)
    lixo = tmp_path / "lixo.json"
    lixo.write_text("{", encoding="utf-8")
    os.utime(lixo, (1.0, 1.0))
    b._limpar()
    assert lixo.exists()  # ValueError em `_vivo`: continue, o ficheiro fica


def test_background_vivo_via_pid_quando_registo_recente(tmp_path, monkeypatch):
    monkeypatch.setattr(pb, "_arranque_sistema", lambda: None)
    b = pb.BackgroundBackend(estado_dir=tmp_path)
    pid = os.getpid()
    (tmp_path / f"{pid}.json").write_text(json.dumps({"pid": pid, "cwd": "x", "log": "x", "inicio": time.time()}), encoding="utf-8")
    assert b._vivo(str(pid)) is True


def test_background_fechar_killpg_indisponivel_cai_para_kill(tmp_path, monkeypatch):
    pid = 424242
    (tmp_path / f"{pid}.json").write_text(json.dumps({"pid": pid, "cwd": "x", "log": "x", "inicio": time.time()}), encoding="utf-8")
    b = pb.BackgroundBackend(estado_dir=tmp_path)
    b._filhos[str(pid)] = SimpleNamespace(poll=lambda: None, wait=lambda timeout: None)
    enviados = []
    def getpgid_falha(p):
        raise OSError("sem grupo")
    monkeypatch.setattr(pb.os, "getpgid", getpgid_falha)
    monkeypatch.setattr(pb.os, "kill", lambda p, sig: enviados.append((p, sig)))
    assert b.fechar(str(pid)) is True
    assert enviados == [(pid, pb.signal.SIGTERM)]


def test_background_ecra_sem_registo_e_com_log_em_falta(tmp_path):
    b = pb.BackgroundBackend(estado_dir=tmp_path)
    assert b.ecra("999") == ""
    (tmp_path / "999.json").write_text(json.dumps({"pid": 999, "cwd": "x", "log": str(tmp_path / "nao-existe.log")}), encoding="utf-8")
    assert b.ecra("999") == ""


def test_abrir_painel_herdr_recebe_projeto_outros_nao():
    chamadas = []
    h = pb.HerdrBackend(_run(_kf("w1:p9"), chamadas))
    assert pb.abrir_painel(h, ["claude"], "/w", "proj") == "w1:p9"
    assert _args(chamadas, "painel_novo")["projeto"] == "proj"
    assert pb.abrir_painel(Falso(), ["claude"], "/w", "proj") == "1"


def test_kf_bin_prefere_path(monkeypatch):
    monkeypatch.setattr(pb.shutil, "which", lambda n: "/usr/local/bin/kf")
    assert pb._kf_bin() == "/usr/local/bin/kf"


def test_kf_bin_cai_para_build_do_repo(monkeypatch):
    monkeypatch.setattr(pb.shutil, "which", lambda n: None)
    caminho = pb._kf_bin()
    assert caminho is None or caminho.endswith(("release/kf", "release/kf.exe", "debug/kf", "debug/kf.exe"))


def test_kf_bin_sem_path_nem_build_devolve_none(monkeypatch, tmp_path):
    monkeypatch.setattr(pb.shutil, "which", lambda n: None)
    class _Raiz:
        def resolve(self):
            return self
        @property
        def parents(self):
            return [tmp_path, tmp_path, tmp_path]
    monkeypatch.setattr(pb, "Path", lambda p: _Raiz())
    assert pb._kf_bin() is None


def test_escolher_por_config_sem_kf_sem_opcoes_de_herdr(tmp_path, monkeypatch):
    monkeypatch.setattr(pb, "_kf_bin", lambda: None)
    b = pb.escolher_por_config("herdr", tmp_path, env={}, which=lambda n: "/bin/" + n)
    assert b.nome == "herdr" and b.max_panes == pb.MAX_PANES_TAB
