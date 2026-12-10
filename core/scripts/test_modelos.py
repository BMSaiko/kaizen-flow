"""Testes de scripts/modelos.py (config de modelo/effort por papel)."""
import argparse
import contextlib
import io
import json
import subprocess
import sys
from pathlib import Path

import pytest
from kaizen_loader import load_path  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "modelos.py"

BASE = {
    "papeis": {
        "sp-autor": {"model": "claude-opus-5-5", "effort": "medium"},
        "michi-exec": {"model": "claude-sonnet-5-5", "effort": "medium"},
        "michi-leve": {"model": "claude-haiku-5-5", "effort": "low"},
    },
    "aliases": {"opus": "claude-opus-5-5", "sonnet": "claude-sonnet-5-5",
                "haiku": "claude-haiku-5-5", "fable": "claude-fable-5-1"},
}


@pytest.fixture
def cfg(tmp_path):
    p = tmp_path / "modelos.json"
    p.write_bytes(json.dumps(BASE, indent=2).encode() + b"\r\n")
    return p


def run(cfg, *args):
    """Corre modelos.main em-processo (a cobertura do pacote kf so mede o que corre aqui)."""
    mod = load_path(SCRIPT, "modelos_sob_teste", register=False, fresh=True)
    out = io.TextIOWrapper(io.BytesIO(), encoding="utf-8")
    err = io.TextIOWrapper(io.BytesIO(), encoding="utf-8")
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            rc = mod.main(["--config", str(cfg), *args])
        except SystemExit as exc:
            rc = exc.code if isinstance(exc.code, int) else 1
    out.flush()
    err.flush()
    return rc or 0, out.buffer.getvalue().decode("utf-8").strip(), err.buffer.getvalue().decode("utf-8").strip()


def test_list(cfg):
    rc, out, _ = run(cfg, "list")
    assert rc == 0
    assert "michi-exec" in out and "claude-sonnet-5-5" in out and "low" in out


def test_get_e_json(cfg):
    assert run(cfg, "get", "sp-autor")[1] == "claude-opus-5-5"
    rc, out, _ = run(cfg, "get", "michi-leve", "--json")
    assert rc == 0 and json.loads(out) == {"model": "claude-haiku-5-5", "effort": "low"}


def test_args(cfg):
    assert run(cfg, "args", "michi-exec")[1] == "--model claude-sonnet-5-5 --effort medium"


def test_set_alias_preserva_resto_e_crlf(cfg):
    rc, _, _ = run(cfg, "set", "michi-exec", "fable")
    assert rc == 0
    assert run(cfg, "args", "michi-exec")[1] == "--model claude-fable-5-1 --effort medium"
    data = json.loads(cfg.read_text(encoding="utf-8"))
    assert data["papeis"]["sp-autor"] == BASE["papeis"]["sp-autor"]
    assert data["aliases"] == BASE["aliases"]
    assert cfg.read_bytes().endswith(b"}\r\n")


def test_set_effort(cfg):
    rc, _, _ = run(cfg, "set", "sp-autor", "opus", "--effort", "high")
    assert rc == 0
    assert run(cfg, "args", "sp-autor")[1] == "--model claude-opus-5-5 --effort high"


def test_effort_invalido(cfg):
    rc, _, _ = run(cfg, "set", "sp-autor", "opus", "--effort", "turbo")
    assert rc == 2
    assert json.loads(cfg.read_text(encoding="utf-8")) == BASE


def test_papel_inexistente(cfg):
    assert run(cfg, "get", "nada")[0] == 2
    assert run(cfg, "set", "nada", "opus")[0] == 2


def test_modelo_desconhecido_avisa_e_grava(cfg):
    rc, _, err = run(cfg, "set", "michi-exec", "fable-5-2")
    assert rc == 0 and "aviso" in err
    assert run(cfg, "get", "michi-exec")[1] == "fable-5-2"


def test_id_completo_sem_aviso(cfg):
    rc, _, err = run(cfg, "set", "michi-exec", "claude-fable-5-2")
    assert rc == 0 and err == ""
    assert run(cfg, "get", "michi-exec")[1] == "claude-fable-5-2"


def test_config_inexistente(tmp_path):
    assert run(tmp_path / "nao.json", "list")[0] == 2


SKILL = (b"---\r\nname: super-prompt\r\nmodel: claude-haiku-5-5\r\ntriggers:\r\n- sp\r\n---\r\n"
         b"# corpo\r\nmodel: nao-mexer\r\n")
CMD = b"---\ndescription: atalho\n---\nInvoca model: x\n"


@pytest.fixture
def repo(tmp_path):
    (tmp_path / ".claude").mkdir()
    (tmp_path / "s").mkdir()
    (tmp_path / "s" / "SKILL.md").write_bytes(SKILL)
    (tmp_path / "s" / "cmd.md").write_bytes(CMD)
    data = dict(BASE, alvos={"sp-autor": ["s/SKILL.md", "s/cmd.md"]})
    p = tmp_path / ".claude" / "modelos.json"
    p.write_bytes(json.dumps(data, indent=2).encode() + b"\n")
    return p


def test_sync_escreve_frontmatter_e_preserva_resto(repo):
    root = repo.parent.parent
    assert run(repo, "sync", "--check")[0] == 1
    rc, out, _ = run(repo, "sync")
    assert rc == 0 and "s/SKILL.md" in out and "s/cmd.md" in out
    assert (root / "s" / "SKILL.md").read_bytes() == SKILL.replace(
        b"model: claude-haiku-5-5\r\n", b"model: claude-opus-5-5\r\n").replace(
        b"- sp\r\n---", b"- sp\r\neffort: medium\r\n---")
    assert (root / "s" / "cmd.md").read_bytes() == (
        b"---\ndescription: atalho\nmodel: claude-opus-5-5\neffort: medium\n---\nInvoca model: x\n")
    assert run(repo, "sync", "--check")[0] == 0


def test_set_corre_sync(repo):
    root = repo.parent.parent
    rc, out, _ = run(repo, "set", "sp-autor", "fable", "--effort", "high")
    assert rc == 0 and "sync:" in out
    for f in ("SKILL.md", "cmd.md"):
        raw = (root / "s" / f).read_bytes()
        assert b"model: claude-fable-5-1" in raw and b"effort: high" in raw
    assert run(repo, "sync", "--check")[0] == 0


def test_sync_alvo_em_falta(repo):
    (repo.parent.parent / "s" / "cmd.md").unlink()
    assert run(repo, "sync")[0] == 2


@pytest.mark.skipif(not (SCRIPT.parent / "sb.py").exists(), reason="sb.py só existe no vault (não no pacote kaizen-flow)")
def test_sb_models_encaminha(cfg):
    sb = SCRIPT.parent / "sb.py"
    r = subprocess.run([sys.executable, "-I", str(sb), "models", "--config", str(cfg), "get", "sp-autor"],
                       capture_output=True, text=True)
    assert r.returncode == 0 and r.stdout.strip() == "claude-opus-5-5"


# --- cadeia do sp-autor e níveis do michi ---

NOVO = {
    "papeis": {
        "sp-autor": {"model": "claude-fable-5-2", "effort": "medium",
                     "fallback": ["claude-fable-5-1", "claude-opus-5-5"]},
        "michi-exec": {"model": "claude-sonnet-5-5", "effort": "low"},
        "michi-leve": {"model": "claude-haiku-5-5", "effort": "low"},
        "michi-complexo": {"model": "claude-opus-5-5", "effort": "low"},
    },
    "michi_modelo": {"simples": "michi-leve", "default": "michi-exec", "complexo": "michi-complexo"},
    "aliases": {},
}


@pytest.fixture
def cfg_novo(tmp_path):
    p = tmp_path / "modelos.json"
    p.write_bytes(json.dumps(NOVO, indent=2).encode() + b"\n")
    return p


def test_cadeia_sp_autor(cfg_novo):
    rc, out, _ = run(cfg_novo, "get", "sp-autor", "--cadeia")
    assert rc == 0
    assert out.splitlines() == ["claude-fable-5-2", "claude-fable-5-1", "claude-opus-5-5"]


def test_cadeia_sem_fallback(cfg):
    rc, out, _ = run(cfg, "get", "michi-leve", "--cadeia")
    assert (rc, out) == (0, "claude-haiku-5-5")


def test_get_json_traz_fallback(cfg_novo):
    rc, out, _ = run(cfg_novo, "get", "sp-autor", "--json")
    d = json.loads(out)
    assert rc == 0 and d["effort"] == "medium"
    assert d["fallback"] == ["claude-fable-5-1", "claude-opus-5-5"]


@pytest.mark.parametrize("nivel,modelo", [("simples", "claude-haiku-5-5"),
                                          ("default", "claude-sonnet-5-5"),
                                          ("complexo", "claude-opus-5-5")])
def test_michi_niveis(cfg_novo, nivel, modelo):
    rc, out, _ = run(cfg_novo, "michi", nivel)
    assert (rc, out) == (0, modelo)
    rc, out, _ = run(cfg_novo, "michi", nivel, "--json")
    d = json.loads(out)
    assert d["model"] == modelo and d["effort"] == "low"


@pytest.mark.parametrize("nivel", ["xpto", ""])
def test_michi_nivel_invalido_resolve_default(cfg_novo, nivel):
    rc, out, err = run(cfg_novo, "michi", nivel)
    assert rc == 0 and out == "claude-sonnet-5-5"
    assert "aviso" in err


def test_michi_respeita_effort_do_papel(tmp_path):
    d = json.loads(json.dumps(NOVO))
    for p in ("michi-exec", "michi-leve", "michi-complexo"):
        d["papeis"][p]["effort"] = "high"
    f = tmp_path / "m.json"
    f.write_bytes(json.dumps(d).encode())
    for nivel in ("simples", "default", "complexo"):
        rc, out, _ = run(f, "michi", nivel, "--json")
        assert json.loads(out)["effort"] == "high"
    d["papeis"]["michi-exec"].pop("effort")  # sem effort no papel: defeito low, sem erro
    f.write_bytes(json.dumps(d).encode())
    rc, out, _ = run(f, "michi", "default", "--json")
    assert rc == 0 and json.loads(out)["effort"] == "low"


def test_michi_nivel_critico(tmp_path):
    d = json.loads(json.dumps(NOVO))
    d["papeis"]["michi-critico"] = {"model": "claude-fable-5-2", "effort": "low"}
    d["michi_modelo"]["critico"] = "michi-critico"
    f = tmp_path / "m.json"
    f.write_bytes(json.dumps(d).encode())
    rc, out, err = run(f, "michi", "critico", "--json")
    assert rc == 0 and json.loads(out) == {"model": "claude-fable-5-2", "effort": "low"} and not err


def test_michi_critico_sem_config_cai_no_defeito_com_aviso(cfg_novo):
    rc, out, err = run(cfg_novo, "michi", "critico")
    assert rc == 0 and out == "claude-sonnet-5-5" and "aviso" in err


def test_cadeia_sem_duplicados(tmp_path):
    d = json.loads(json.dumps(NOVO))
    d["papeis"]["sp-autor"] = {"model": "claude-opus-5-5", "fallback": ["claude-fable-5-1", "claude-opus-5-5", "claude-fable-5-1"]}
    f = tmp_path / "m.json"
    f.write_bytes(json.dumps(d).encode())
    rc, out, _ = run(f, "get", "sp-autor", "--cadeia")
    assert rc == 0 and out.splitlines() == ["claude-opus-5-5", "claude-fable-5-1"]


def test_id_desconhecido_avisa_com_rc_0(tmp_path):
    d = json.loads(json.dumps(NOVO))
    d["papeis"]["michi-exec"]["model"] = "claude-xyz-9"
    d["aliases"] = {"opus": "claude-opus-5-5"}
    d["conhecidos"] = ["claude-sonnet-5-5", "claude-haiku-5-5", "claude-fable-5-2", "claude-fable-5-1"]
    f = tmp_path / "m.json"
    f.write_bytes(json.dumps(d).encode())
    rc, _out, err = run(f, "list")
    assert rc == 0 and "claude-xyz-9" in err and "michi-exec" in err
    assert "claude-sonnet-5-5" not in err


def test_sem_lista_conhecidos_nao_avisa(cfg_novo):
    rc, _, err = run(cfg_novo, "list")
    assert rc == 0 and "desconhecido" not in err


def test_json_antigo_sem_campos_novos(cfg):
    rc, out, _ = run(cfg, "michi", "default")
    assert (rc, out) == (0, "claude-sonnet-5-5")
    rc, out, err = run(cfg, "michi", "complexo")
    assert rc == 0 and out == "claude-sonnet-5-5" and "aviso" in err


def test_json_real_do_repo():
    real = Path(__file__).resolve().parent.parent / ".claude" / "modelos.json"
    if not real.exists():
        pytest.skip("sem .claude/modelos.json (pacote kf)")
    d = json.loads(real.read_bytes())
    assert d["aliases"]["fable"] == "claude-fable-5-2"
    assert "claude-fable-5-1" not in d["papeis"]["sp-autor"]["fallback"]
    assert d["papeis"]["revisor"]["model"] == "claude-fable-5-2"
    assert d["papeis"]["michi-critico"]["model"] == "claude-fable-5-2"
    assert d["michi_modelo"]["critico"] == "michi-critico"
    assert d["papeis"]["michi-complexo"]["model"] == "claude-opus-5-5"
    assert d["papeis"]["sp-autor"]["effort"] == "low"


# --- resolve-model ---

MODELOS_CFG = {
    "papeis": {"michi-exec": {"model": "claude-sonnet-5-5", "effort": "low"}},
    "modelos": {
        "claude-sonnet-5-5": {"harness": "claude", "model": "claude-sonnet-5-5", "effort": "low"},
        "claude-opus-5-5": {"harness": "claude", "model": "claude-opus-5-5", "effort": "low"},
        "openrouter:free:test": {"harness": "pi", "provider": "openrouter", "model": "test", "free": True},
        "basalt:kf-qualidade": {"harness": "pi", "provider": "basalt", "model": "kf-qualidade"},
    },
}

@pytest.fixture
def cfg_modelos(tmp_path):
    p = tmp_path / "modelos.json"
    p.write_bytes(json.dumps(MODELOS_CFG, indent=2).encode() + b"\r\n")
    return p


def test_resolve_model_claude(cfg_modelos):
    mod = load_path(SCRIPT, "modelos_resolve", register=False, fresh=True)
    data = mod.load(cfg_modelos)
    cmd, aviso = mod.resolve_model(data, "claude-sonnet-5-5")
    assert cmd == ["claude", "--model", "claude-sonnet-5-5", "--effort", "low"]
    assert aviso is None


def test_resolve_model_openrouter_free(cfg_modelos, monkeypatch):
    mod = load_path(SCRIPT, "modelos_resolve2", register=False, fresh=True)
    data = mod.load(cfg_modelos)
    monkeypatch.setattr(mod, "uso_free", lambda *a: None)
    cmd, aviso = mod.resolve_model(data, "openrouter:free:test")
    assert cmd == ["pi", "--provider", "openrouter", "--model", "test"]
    assert aviso == "aviso: modelo free (OpenRouter)"


def test_resolve_model_basalt(cfg_modelos):
    mod = load_path(SCRIPT, "modelos_resolve3", register=False, fresh=True)
    data = mod.load(cfg_modelos)
    cmd, aviso = mod.resolve_model(data, "basalt:kf-qualidade")
    assert cmd == ["pi", "--provider", "basalt", "--model", "kf-qualidade"]
    assert aviso is None


def test_resolve_model_desconhecido_falha(cfg_modelos):
    mod = load_path(SCRIPT, "modelos_resolve4", register=False, fresh=True)
    data = mod.load(cfg_modelos)
    with pytest.raises(mod.ModelosError, match="modelo desconhecido"):
        mod.resolve_model(data, "invalido")


def test_resolve_model_harness_desconhecido_falha(cfg_modelos):
    mod = load_path(SCRIPT, "modelos_resolve5", register=False, fresh=True)
    data = {**mod.load(cfg_modelos), "modelos": {"foo:bar": {"harness": "x", "provider": "p", "model": "m"}}}
    with pytest.raises(mod.ModelosError, match="harness desconhecido"):
        mod.resolve_model(data, "foo:bar")


# --- endpoint local (base_url + modelo por perfil) ---

EP = {"endpoints": {"local": {"base_url": "http://127.0.0.1:9000", "models": {"claude-sonnet-5-5": "modelo-local"}}}}


def _mod():
    return load_path(SCRIPT, "modelos_endpoint", register=False, fresh=True)


def test_endpoint_env_sem_perfil_nao_muda_nada():
    assert _mod().endpoint_env({**BASE, **EP}, None) == {}
    assert _mod().endpoint_env(BASE, "local") == {}


def test_endpoint_env_devolve_base_url_e_modelo_mapeado():
    m = _mod()
    env = m.endpoint_env({**BASE, **EP}, "local", "claude-sonnet-5-5")
    assert env == {"ANTHROPIC_BASE_URL": "http://127.0.0.1:9000", "ANTHROPIC_MODEL": "modelo-local"}


def test_endpoint_env_sem_mapeamento_nao_define_modelo():
    env = _mod().endpoint_env({**BASE, **EP}, "local", "claude-opus-5-5")
    assert env == {"ANTHROPIC_BASE_URL": "http://127.0.0.1:9000"}


def test_endpoint_env_perfil_desconhecido_falha():
    m = _mod()
    with pytest.raises(m.ModelosError):
        m.endpoint_env({**BASE, **EP}, "nao-existe")


@pytest.mark.parametrize("url", ["http://0.0.0.0:9000", "http://192.168.1.5:9000", "https://exemplo.com", "ftp://127.0.0.1"])
def test_endpoint_env_recusa_hosts_nao_locais(url):
    m = _mod()
    with pytest.raises(m.ModelosError):
        m.endpoint_env({**BASE, "endpoints": {"x": {"base_url": url}}}, "x")


@pytest.mark.parametrize("url", ["http://127.0.0.1:9000", "http://localhost:9000/v1", "http://[::1]:9000"])
def test_endpoint_env_aceita_loopback(url):
    m = _mod()
    assert m.endpoint_env({**BASE, "endpoints": {"x": {"base_url": url}}}, "x")["ANTHROPIC_BASE_URL"] == url


PI = {"provider": "basalt", "papeis": {"michi-exec": "kf-medio"}, "contexto_efetivo": 100000}


def _mod_pi():
    return load_path(SCRIPT, "modelos_pi", register=False, fresh=True)


def test_pi_cmd_vem_do_perfil_do_json():
    m = _mod_pi()
    assert m.pi_cmd({**BASE, "pi": PI}, "michi-exec", env={}) == ["pi", "--provider", "basalt", "--model", "kf-medio"]


def test_pi_cmd_env_sobrepoe_o_perfil():
    m = _mod_pi()
    env = {"KF_PI_PROVIDER": "lmstudio", "KF_PI_MODEL": "qwen"}
    assert m.pi_cmd({**BASE, "pi": PI}, "michi-exec", env=env)[2:] == ["lmstudio", "--model", "qwen"]


def test_pi_cmd_so_env_sem_perfil():
    m = _mod_pi()
    env = {"KF_PI_PROVIDER": "basalt", "KF_PI_MODEL": "kf-medio"}
    assert m.pi_cmd(BASE, "michi-exec", env=env) == ["pi", "--provider", "basalt", "--model", "kf-medio"]


@pytest.mark.parametrize("pi", [None, {}, {"provider": "basalt"}, {"provider": "basalt", "papeis": {"outro": "x"}}])
def test_pi_cmd_sem_perfil_falha_com_mensagem_clara(pi):
    m = _mod_pi()
    data = {**BASE, "pi": pi} if pi is not None else BASE
    with pytest.raises(m.ModelosError, match="perfil do pi"):
        m.pi_cmd(data, "michi-exec", env={})


def test_contexto_efetivo_valido_e_ausente():
    m = _mod_pi()
    assert m.contexto_efetivo({**BASE, "pi": PI}) == 100000
    assert m.contexto_efetivo(BASE) is None


@pytest.mark.parametrize("valor", [0, -5, "100k", 1.5, True, None])
def test_contexto_efetivo_invalido(valor):
    m = _mod_pi()
    with pytest.raises(m.ModelosError, match="contexto_efetivo"):
        m.contexto_efetivo({**BASE, "pi": {**PI, "contexto_efetivo": valor}})


def test_uso_free_e_aviso_95(tmp_path, monkeypatch):
    import json as _j
    modelos = load_path(SCRIPT, "modelos_free", register=False, fresh=True)
    f = tmp_path / "f.json"
    f.write_text(_j.dumps({"limits": [{"percent": 0.96}]}))
    monkeypatch.setattr(modelos, "FREE_ESTADO", f)
    assert modelos.uso_free(f) == 0.96
    assert modelos.uso_free(tmp_path / "x.json") is None
    data = {"modelos": {"o": {"harness": "pi", "provider": "openrouter", "model": "m", "free": True}}}
    monkeypatch.setattr(modelos, "uso_free", lambda *a: 0.96)
    cmd, aviso = modelos.resolve_model(data, "o")
    assert cmd[0] == "pi" and "96%" in aviso


def test_pi_sem_provider_falha():
    modelos = load_path(SCRIPT, "modelos_sem_provider", register=False, fresh=True)
    data = {"modelos": {"o": {"harness": "pi", "model": "m"}}}
    with pytest.raises(modelos.ModelosError, match="provider"):
        modelos.resolve_model(data, "o")


def test_cmd_resolve_model_imprime_texto_json_e_aviso(capsys, monkeypatch):
    modelos = load_path(SCRIPT, "modelos_cli_resolve", register=False, fresh=True)
    data = {"modelos": {"c": {"harness": "claude", "model": "claude-sonnet-5-5"}}}
    ns = argparse.Namespace(modelo="c", json=False)
    assert modelos._cmd_resolve_model(ns, data) == 0
    assert capsys.readouterr().out.strip() == "claude --model claude-sonnet-5-5 --effort low"
    ns.json = True
    assert modelos._cmd_resolve_model(ns, data) == 0
    assert json.loads(capsys.readouterr().out)[0] == "claude"
    monkeypatch.setattr(modelos, "resolve_model", lambda d, n: (["x"], "aviso!"))
    assert modelos._cmd_resolve_model(ns, data) == 0
    assert "aviso!" in capsys.readouterr().err


def test_modelos_free_reais_usam_sufixo_free():
    """Sem o sufixo `:free` o OpenRouter cobra (403 com chave a 0 USD)."""
    data = json.loads((Path(__file__).resolve().parent.parent / ".claude" / "modelos.json").read_text(encoding="utf-8"))
    free = {k: m for k, m in data["modelos"].items() if m.get("free")}
    assert free
    assert all(m["model"].endswith(":free") for m in free.values()), free


# --- perfis locais (Basalt do pai) ---
LOCAIS = {"servidor": "http://x:1234/v1", "ativo": "kaizen",
          "perfis": {"kaizen": {"kf-rapido": "Gemma 26B"}, "pai": {}}}


def test_local_alias_traduz_no_perfil_kaizen_e_nao_no_pai():
    import modelos as m
    assert m.local_alias({"locais": LOCAIS}, "kf-rapido") == "Gemma 26B"
    assert m.local_alias({"locais": {**LOCAIS, "ativo": "pai"}}, "kf-rapido") == "kf-rapido"
    assert m.local_alias({}, "kf-rapido") == "kf-rapido"


def test_pi_cmd_basalt_usa_alias_real():
    import modelos as m
    d = {"locais": LOCAIS, "pi": {"provider": "basalt", "papeis": {"michi-exec": "kf-rapido"}}}
    assert m.pi_cmd(d, "michi-exec", env={})[-1] == "Gemma 26B"


def test_resolve_model_basalt_livre_e_traduzido():
    import modelos as m
    d = {"locais": LOCAIS, "modelos": {}}
    assert m.resolve_model(d, "basalt:kf-rapido")[0][-1] == "Gemma 26B"
    assert m.resolve_model(d, "basalt:Hy4 Flash NVFP4")[0][-1] == "Hy4 Flash NVFP4"


def test_local_use_reescreve_so_o_provider_basalt(tmp_path, monkeypatch):
    import modelos as m
    cfg = tmp_path / "modelos.json"
    cfg.write_text(json.dumps({"papeis": {}, "locais": LOCAIS}))
    pim = tmp_path / "models.json"
    pim.write_text(json.dumps({"providers": {"outro": {"x": 1}}}))
    monkeypatch.setattr(m, "PI_MODELS", pim)
    monkeypatch.setattr(m, "local_listar", lambda url, timeout=5.0: ["A", "B"])
    assert m.main(["--config", str(cfg), "local", "use", "pai"]) == 0
    out = json.loads(pim.read_text())
    assert out["providers"]["outro"] == {"x": 1}
    assert [x["id"] for x in out["providers"]["basalt"]["models"]] == ["A", "B"]
    assert json.loads(cfg.read_text())["locais"]["ativo"] == "pai"
    assert m.main(["--config", str(cfg), "local", "use", "kaizen"]) == 0
    assert json.loads(pim.read_text())["providers"]["basalt"]["models"] == [{"id": "Gemma 26B", "name": "kf-rapido"}]


def test_local_use_perfil_desconhecido_rc2(tmp_path, monkeypatch):
    import modelos as m
    cfg = tmp_path / "modelos.json"
    cfg.write_text(json.dumps({"papeis": {}, "locais": LOCAIS}))
    monkeypatch.setattr(m, "local_listar", lambda url, timeout=5.0: [])
    assert m.main(["--config", str(cfg), "local", "use", "zzz"]) == 2


def test_local_listar_estado_erro_devolve_vazio():
    import threading
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

    import modelos as m

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            corpo = json.dumps({"data": [{"id": "x"}]}).encode()
            self.send_response(500)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(corpo)))
            self.end_headers()
            self.wfile.write(corpo)

        def log_message(self, *args):
            pass

    srv = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    try:
        assert m.local_listar(f"http://127.0.0.1:{srv.server_port}") == []
    finally:
        srv.shutdown()
        srv.server_close()
