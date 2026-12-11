import json
from pathlib import Path
from kaizen_loader import load_path  # noqa: E402

HERE = Path(__file__).resolve().parent


def load(name, file):
    return load_path(HERE / file, name, fresh=True)


cfg = load("kaizen_config", "kaizen_config.py")


def test_defaults_without_config(tmp_path):
    assert cfg.sp_root(tmp_path) == tmp_path / "knowledge/projects/kaizen"
    assert cfg.docs_root(tmp_path) == tmp_path / "knowledge/projects"


def test_alternative_root(tmp_path):
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"spRoot": "work/sps", "docsRoot": "work/docs"}))
    assert cfg.sp_root(tmp_path) == tmp_path / "work/sps"
    assert cfg.docs_root(tmp_path) == tmp_path / "work/docs"


def test_partial_and_invalid_config(tmp_path):
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"spRoot": "x"}))
    assert cfg.docs_root(tmp_path) == tmp_path / "knowledge/projects"
    (tmp_path / "kaizen.config.json").write_text("{not json")
    assert cfg.sp_root(tmp_path) == tmp_path / "knowledge/projects/kaizen"


def _dev(tmp_path, **kw):
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"desenvolvimento": kw}))


def test_desenvolvimento_defaults_por_metodo(tmp_path):
    assert cfg.desenvolvimento(tmp_path) is None
    _dev(tmp_path, metodo="worktree-pr")
    d = cfg.desenvolvimento(tmp_path)
    assert (d["commit"], d["push"], d["pr"]) == ("auto", "auto", "auto")
    assert d["pr_vigia"] is True and d["pr_merge"] == "auto-se-verde"
    assert d["ramo_principal"] == "main" and d["merge_estrategia"] == "squash"
    _dev(tmp_path, metodo="worktree-merge")
    d = cfg.desenvolvimento(tmp_path)
    assert (d["commit"], d["push"], d["pr"]) == ("auto", "nunca", "nunca")
    _dev(tmp_path, metodo="direto")
    d = cfg.desenvolvimento(tmp_path)
    assert (d["commit"], d["push"], d["pr"]) == ("pergunta",) * 3


def test_desenvolvimento_invalido_ou_sobreposto(tmp_path):
    _dev(tmp_path, metodo="x")
    assert cfg.desenvolvimento(tmp_path) is None
    _dev(tmp_path, metodo="worktree-pr", push="lixo", pr="pergunta", merge_estrategia="rebase")
    d = cfg.desenvolvimento(tmp_path)
    assert d["push"] == "auto" and d["pr"] == "pergunta" and d["merge_estrategia"] == "rebase"


def test_guarda_ramo_principal(tmp_path):
    _dev(tmp_path, metodo="worktree-pr")
    assert cfg.metodo_autorizacoes(tmp_path, "agent/x") == {"commit": "auto", "push": "auto", "pr": "auto"}
    assert cfg.metodo_autorizacoes(tmp_path, "main") == {"commit": "pergunta", "push": "pergunta", "pr": "pergunta"}
    assert cfg.metodo_autorizacoes(tmp_path, "master")["commit"] == "pergunta"
    assert cfg.metodo_autorizacoes(tmp_path, "")["push"] == "pergunta"
    (tmp_path / "kaizen.config.json").write_text("{}")
    assert cfg.metodo_autorizacoes(tmp_path, "agent/x") is None


def test_herdr_defeitos_e_valores(tmp_path):
    import kaizen_config as kc
    assert kc.herdr(tmp_path) == {"maxPanesPorTab": 2, "workspacePorProjeto": True}
    (tmp_path / "kaizen.config.json").write_text('{"herdr": {"maxPanesPorTab": 3, "workspacePorProjeto": false}}', encoding="utf-8")
    assert kc.herdr(tmp_path) == {"maxPanesPorTab": 3, "workspacePorProjeto": False}
    (tmp_path / "kaizen.config.json").write_text('{"herdr": {"maxPanesPorTab": 0, "workspacePorProjeto": "x"}}', encoding="utf-8")
    assert kc.herdr(tmp_path) == {"maxPanesPorTab": 2, "workspacePorProjeto": True}


def test_qualidade_perfil_ausente_ou_so_cobertura_e_none(tmp_path):
    assert cfg.qualidade(tmp_path) is None
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"qualidade": {"coberturaDiff": 90}}))
    assert cfg.qualidade(tmp_path) is None


def test_qualidade_perfil_limpa_e_defeitos(tmp_path):
    conf = {"qualidade": {"bloqueantes": ["a", " a ", "", 3, "b"], "consultivos": ["b", "c"], "fases": ["review", "x"]}}
    (tmp_path / "kaizen.config.json").write_text(json.dumps(conf))
    assert cfg.qualidade(tmp_path) == {"bloqueantes": ["a", "b"], "consultivos": ["c"], "fases": ["review"]}
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"qualidade": {"consultivos": ["c"]}}))
    assert cfg.qualidade(tmp_path) == {"bloqueantes": [], "consultivos": ["c"], "fases": ["auditar", "review"]}


def test_user_name_defeito_e_config(tmp_path):
    assert cfg.user_name(tmp_path) == "user"
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"userName": " BMS "}))
    assert cfg.user_name(tmp_path) == " BMS "
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"userName": "  "}))
    assert cfg.user_name(tmp_path) == "user"


def test_cobertura_diff_valido_ou_defeito(tmp_path):
    assert cfg.cobertura_diff(tmp_path) == 85
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"qualidade": {"coberturaDiff": 90}}))
    assert cfg.cobertura_diff(tmp_path) == 90.0
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"qualidade": {"coberturaDiff": "x"}}))
    assert cfg.cobertura_diff(tmp_path) == 85
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"qualidade": "x"}))
    assert cfg.cobertura_diff(tmp_path) == 85


def test_orcamento_ausente_e_valores(tmp_path):
    assert cfg.orcamento(tmp_path) is None
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"orcamento": "x"}))
    assert cfg.orcamento(tmp_path) is None
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"orcamento": {"spUsd": 2.5, "diaUsd": 10, "falhasSeguidas": 5}}))
    assert cfg.orcamento(tmp_path) == {"spUsd": 2.5, "diaUsd": 10.0, "falhasSeguidas": 5}
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"orcamento": {"spUsd": "x", "diaUsd": -1, "falhasSeguidas": 0}}))
    assert cfg.orcamento(tmp_path) == {"spUsd": None, "diaUsd": None, "falhasSeguidas": 3}


def test_protected_files_defeito_e_lista(tmp_path):
    assert cfg.protected_files(tmp_path) == list(cfg.PROTEGIDOS_DEFEITO)
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"protectedFiles": ["A.md", " B.md ", "c\\d.md", "", 3]}))
    assert cfg.protected_files(tmp_path) == ["A.md", "B.md", "c/d.md"]


def test_hooks_sem_ficheiro_ou_ilegivel(tmp_path):
    assert cfg.hooks(tmp_path) == []
    (tmp_path / "kaizen-hooks.json").write_text("{not json")
    assert cfg.hooks(tmp_path) == []
    (tmp_path / "kaizen-hooks.json").write_text("[]")
    assert cfg.hooks(tmp_path) == []
    (tmp_path / "kaizen-hooks.json").write_text(json.dumps({"hooks": "x"}))
    assert cfg.hooks(tmp_path) == []


def test_hooks_validos_e_descarte(tmp_path):
    hooks = [
        {"event": "michi.commit", "cmd": "kf hooks fire"},
        {"event": "evento-desconhecido", "cmd": "x"},
        {"event": "michi.closed", "cmd": "  "},
        {"event": "sp.created", "cmd": "x", "modo": "alien"},
        {"event": "sp.created", "cmd": "x", "timeout": True},
        {"event": "sp.created", "cmd": "x", "timeout": 0},
        {"event": "sp.created", "cmd": "x", "if": "x"},
        {"event": "sp.created", "cmd": "x", "enabled": False},
        "lixo",
        {"event": "michi.phase.end", "cmd": "kf hooks fire michi", "modo": "bloqueante", "timeout": 5, "if": {"fase": "da"}},
    ]
    (tmp_path / "kaizen-hooks.json").write_text(json.dumps({"hooks": hooks}))
    assert cfg.hooks(tmp_path) == [
        {"event": "michi.commit", "cmd": "kf hooks fire", "modo": "informativo", "timeout": 10, "if": {}},
        {"event": "michi.phase.end", "cmd": "kf hooks fire michi", "modo": "bloqueante", "timeout": 5, "if": {"fase": "da"}},
    ]


def test_destino_e_autorizacoes_por_projeto(tmp_path):
    assert cfg.destino(tmp_path, "kaizenflow") == "kaizen-flow"
    assert cfg.destino(tmp_path, "desconhecido") == "vault"
    assert cfg.autorizacoes(tmp_path, "atlas") == {"commit": "auto", "push": "auto", "pr": "auto", "merge": "nunca"}
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"destinos": {"atlas": "vault", "x": "lixo"}}))
    assert cfg.destino(tmp_path, "atlas") == "vault"
    assert cfg.destino(tmp_path, "x") == "vault"


def test_desenvolvimento_sobreposicoes_validas(tmp_path):
    _dev(tmp_path, metodo="worktree-pr", ramo_principal="trunk", pr_vigia=False, pr_merge="pergunta", merge_estrategia="merge")
    d = cfg.desenvolvimento(tmp_path)
    assert d["ramo_principal"] == "trunk" and d["pr_vigia"] is False
    assert d["pr_merge"] == "pergunta" and d["merge_estrategia"] == "merge"
