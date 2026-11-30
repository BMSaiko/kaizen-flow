"""Testes de scripts/sp-list.py (fixtures em ficheiros temporários)."""
import dataclasses
from pathlib import Path

import pytest
from sp_carregar import carregar  # noqa: E402

sp_list = carregar(Path(__file__).with_name("sp-list.py"), "sp_list", fresco=True)


from functools import partial
from conftest import criar_sp

make_sp = partial(criar_sp, phase="SP", body="# corpo")


def test_parse_frontmatter_aspas_e_sem_aspas():
    text = "---\nstatus: TODO\ncreated: '2026-10-16T17:40:00Z'\nslug: \"abc\"\npriority: P1 # nota\n---\ncorpo: x"
    fm = sp_list.parse_frontmatter(text)
    assert fm == {"status": "TODO", "created": "2026-10-16T17:40:00Z", "slug": "abc", "priority": "P1"}


def test_parse_frontmatter_sem_frontmatter():
    assert sp_list.parse_frontmatter("# so corpo") == {}


def test_collect_ignora_done_e_arquivo(tmp_path):
    make_sp(tmp_path, "atlas/sp/TODO", "a", project="atlas")
    make_sp(tmp_path, "atlas/sp/Doing", "b", status="Doing", project="atlas")
    make_sp(tmp_path, "atlas/sp/Done", "c", status="Done", project="atlas")
    make_sp(tmp_path, "atlas/sp/arquivo/TODO", "d", project="atlas")
    slugs = sorted(s.slug for s in sp_list.collect(tmp_path))
    assert slugs == ["a", "b"]


def test_collect_all_inclui_done(tmp_path):
    make_sp(tmp_path, "atlas/sp/Done", "c", status="Done", project="atlas")
    assert [s.slug for s in sp_list.collect(tmp_path, include_done=True)] == ["c"]


def test_pasta_manda_e_avisa(tmp_path):
    make_sp(tmp_path, "atlas/sp/Doing", "x", status="Done", project="atlas")
    (sp,) = sp_list.collect(tmp_path)
    assert sp.status == "Doing"
    assert sp.warning
    assert "⚠ status≠pasta" in sp_list.render([sp])


def test_priority_default_p3_e_projeto_global(tmp_path):
    make_sp(tmp_path, "sp/TODO", "g")
    (sp,) = sp_list.collect(tmp_path)
    assert sp.priority == "P3"
    assert sp.project == "-"


def test_projeto_do_frontmatter_ganha(tmp_path):
    make_sp(tmp_path, "sp/TODO", "g", project="foodlister")
    (sp,) = sp_list.collect(tmp_path)
    assert sp.project == "foodlister"


def test_created_irregular_nao_rebenta(tmp_path):
    make_sp(tmp_path, "p/sp/TODO", "zz", created="2026-09-24T20:36:41.698ZZ")
    make_sp(tmp_path, "p/sp/TODO", "lixo", created="ontem")
    by_slug = {s.slug: s for s in sp_list.collect(tmp_path)}
    assert str(by_slug["zz"].created) == "2026-09-24"
    assert by_slug["lixo"].created is None
    assert "?" in sp_list.render([by_slug["lixo"]])


def test_ordenacao_default(tmp_path):
    make_sp(tmp_path, "p/sp/TODO", "todo-p1", priority="P1", created="2026-10-05")
    make_sp(tmp_path, "p/sp/Doing", "doing-p3-novo", status="Doing", created="2026-10-10")
    make_sp(tmp_path, "p/sp/Doing", "doing-p3-velho", status="Doing", created="2026-10-01")
    make_sp(tmp_path, "p/sp/TODO", "todo-p3-sem-data", created="???")
    make_sp(tmp_path, "p/sp/TODO", "todo-p3", created="2026-10-02")
    order = [s.slug for s in sp_list.sort_sps(sp_list.collect(tmp_path), "status")]
    assert order == ["doing-p3-velho", "doing-p3-novo", "todo-p1", "todo-p3", "todo-p3-sem-data"]


def test_ordenacao_priority_e_reverse(tmp_path):
    make_sp(tmp_path, "p/sp/TODO", "a", priority="P2")
    make_sp(tmp_path, "p/sp/TODO", "b", priority="P1")
    sps = sp_list.collect(tmp_path)
    assert [s.slug for s in sp_list.sort_sps(sps, "priority")] == ["b", "a"]
    assert [s.slug for s in sp_list.sort_sps(sps, "priority", reverse=True)] == ["a", "b"]


def test_ordenacao_created(tmp_path):
    make_sp(tmp_path, "p/sp/TODO", "novo", created="2026-10-10")
    make_sp(tmp_path, "p/sp/TODO", "velho", created="2026-10-01")
    sps = sp_list.collect(tmp_path)
    assert [s.slug for s in sp_list.sort_sps(sps, "created")] == ["velho", "novo"]


def test_main_filtros_e_resumo(tmp_path, capsys):
    make_sp(tmp_path, "atlas/sp/TODO", "a", project="atlas")
    make_sp(tmp_path, "kaizen-core/sp/Doing", "b", status="Doing", project="kaizen-core")
    make_sp(tmp_path, "atlas/sp/Doing", "c", status="Done", project="atlas")
    assert sp_list.main(["--root", str(tmp_path), "--flat", "--project", "atlas", "--status", "todo"]) == 0
    out = capsys.readouterr().out
    rows = [line.split()[-1] for line in out.splitlines()[1:-1]]
    assert rows == ["a"]
    assert out.strip().splitlines()[-1] == "1 TODO, 0 Doing, 0 avisos"


def test_main_resumo_com_aviso(tmp_path, capsys):
    make_sp(tmp_path, "atlas/sp/TODO", "a", project="atlas")
    make_sp(tmp_path, "atlas/sp/Doing", "c", status="Done", project="atlas")
    sp_list.main(["--root", str(tmp_path), "--flat"])
    assert capsys.readouterr().out.strip().splitlines()[-1] == "1 TODO, 1 Doing, 1 aviso"


def test_sp_malformado_ignorado_com_aviso(tmp_path, capsys):
    bad = tmp_path / "p" / "sp" / "TODO" / "bad.md"
    bad.parent.mkdir(parents=True)
    bad.write_bytes(b"\xff\xfe\x00 nao utf8")
    make_sp(tmp_path, "p/sp/TODO", "ok")
    assert sp_list.main(["--root", str(tmp_path), "--flat"]) == 0
    captured = capsys.readouterr()
    assert captured.out.splitlines()[1].endswith(" ok")
    assert "bad.md" in captured.err


def program(tmp_path):
    make_sp(tmp_path, "atlas/sp/TODO", "mae", project="atlas", kind="program", priority="P2")
    make_sp(tmp_path, "atlas/sp/Done", "a", status="Done", project="atlas", parent="mae")
    make_sp(tmp_path, "atlas/sp/Doing", "b", status="Doing", project="atlas", parent="mae", depends_on=["a"], priority="P1")
    make_sp(tmp_path, "atlas/sp/TODO", "c", project="atlas", parent="mae", depends_on=["a", "b"])
    make_sp(tmp_path, "atlas/sp/TODO", "solto", project="atlas")
    return sp_list.collect(tmp_path, include_done=True)


def test_collect_le_parent_depends_on_e_kind(tmp_path):
    by_slug = {s.slug: s for s in program(tmp_path)}
    assert by_slug["c"].parent == "mae"
    assert by_slug["c"].depends_on == ["a", "b"]
    assert by_slug["mae"].kind == "program"
    assert by_slug["solto"].parent == "" and by_slug["solto"].depends_on == []


def test_build_tree_agrupa_filhos_e_deps_por_cumprir(tmp_path):
    groups, loose = sp_list.build_tree(program(tmp_path))
    assert [m.slug for m, _ in groups] == ["mae"]
    children = groups[0][1]
    assert [(sp.slug, unmet) for sp, unmet in children] == [("a", []), ("b", []), ("c", ["b"])]
    assert [sp.slug for sp in loose] == ["solto"]


def test_build_tree_mae_so_com_kind_program_sem_filhos(tmp_path):
    make_sp(tmp_path, "atlas/sp/TODO", "vazio", project="atlas", kind="program")
    groups, loose = sp_list.build_tree(sp_list.collect(tmp_path, include_done=True))
    assert [(m.slug, c) for m, c in groups] == [("vazio", [])]
    assert loose == []


def test_main_agrupa_filhos_sob_a_mae_por_omissao(tmp_path, capsys):
    program(tmp_path)
    assert sp_list.main(["--root", str(tmp_path)]) == 0
    out = capsys.readouterr().out.splitlines()
    mae = next(i for i, line in enumerate(out) if " mae " in line)
    assert "0/3 feitos" not in out[mae] and "1/3 feitos" in out[mae]
    assert "├─ b" in out[mae + 1] and "Doing" in out[mae + 1] and "P1" in out[mae + 1]
    assert "└─ c" in out[mae + 2] and "aguarda: b" in out[mae + 2]
    assert not any("─ a" in line for line in out)  # Done só com --all
    assert any(line.rstrip().endswith("atlas") and " solto " in line + " " for line in out)
    assert out[-1] == "3 TODO, 1 Doing, 0 avisos"


def test_main_tree_e_sinonimo_do_predefinido(tmp_path, capsys):
    program(tmp_path)
    sp_list.main(["--root", str(tmp_path)])
    base = capsys.readouterr().out
    sp_list.main(["--root", str(tmp_path), "--tree"])
    assert capsys.readouterr().out == base


def test_main_all_mostra_done(tmp_path, capsys):
    program(tmp_path)
    sp_list.main(["--root", str(tmp_path), "--all"])
    out = capsys.readouterr().out
    assert any("├─ a" in line and "Done" in line for line in out.splitlines())


def test_main_flat_nao_agrupa(tmp_path, capsys):
    program(tmp_path)
    sp_list.main(["--root", str(tmp_path), "--flat"])
    out = capsys.readouterr().out.splitlines()
    assert out[0].split() == ["#", "Estado", "Prio", "Criado", "Projeto", "Slug"]
    assert "aguarda" not in " ".join(out)


def test_tree_marca_mae_pronta_para_fechar(tmp_path):
    groups, _ = sp_list.build_tree(program(tmp_path))
    mother, kids = groups[0]
    done_kids = [(dataclasses.replace(sp, status="Done"), []) for sp, _ in kids]
    assert "pronto para fechar" in sp_list.render_tree([(mother, done_kids)], [], lambda sp: True)
    assert "pronto para fechar" not in sp_list.render_tree(groups, [], lambda sp: True)


def test_parse_list_variantes():
    assert sp_list.parse_list("[a, b ,c]") == ["a", "b", "c"]
    assert sp_list.parse_list("a") == ["a"]
    assert sp_list.parse_list("[]") == [] and sp_list.parse_list(None) == [] and sp_list.parse_list("") == []


def test_parse_date_invalida_ou_ausente():
    assert sp_list.parse_date("2026-13-45") is None
    assert sp_list.parse_date("") is None and sp_list.parse_date(None) is None
    assert str(sp_list.parse_date("2026-10-25T00:00:00Z")) == "2026-10-25"


def test_parse_frontmatter_ignora_comentario_e_linhas_sem_chave():
    fm = sp_list.parse_frontmatter("---\npriority: P1  # urgente\nsem-dois-pontos\n: vazio\n---\nx: y\n")
    assert fm == {"priority": "P1"}


def test_bar_e_short_unmet():
    assert sp_list.bar(0, 0) == "▱" * 10
    assert sp_list.bar(5, 10) == "▰" * 5 + "▱" * 5
    assert sp_list.bar(3, 3) == "▰" * 10
    assert sp_list.short_unmet(["a", "b"]) == "a, b"
    assert sp_list.short_unmet(["a", "b", "c", "d"]) == "a, b +2"


def test_collect_ignora_moc_e_pastas_fora_de_sp(tmp_path):
    make_sp(tmp_path, "atlas/sp/TODO", "MOC")
    make_sp(tmp_path, "atlas/dr/TODO", "pesquisa")
    make_sp(tmp_path, "atlas/sp/TODO", "real", project="atlas")
    assert [s.slug for s in sp_list.collect(tmp_path)] == ["real"]


def test_build_tree_ciclo_de_dependencias_nao_rebenta(tmp_path):
    make_sp(tmp_path, "atlas/sp/TODO", "mae", project="atlas", kind="program")
    make_sp(tmp_path, "atlas/sp/TODO", "x", project="atlas", parent="mae", depends_on=["y"])
    make_sp(tmp_path, "atlas/sp/TODO", "y", project="atlas", parent="mae", depends_on=["x"])
    groups, _ = sp_list.build_tree(sp_list.collect(tmp_path, include_done=True))
    assert sorted(sp.slug for sp, _ in groups[0][1]) == ["x", "y"]


def test_build_tree_deps_de_outro_projeto_nao_contam(tmp_path):
    make_sp(tmp_path, "atlas/sp/Done", "a", status="Done", project="atlas")
    make_sp(tmp_path, "outro/sp/TODO", "mae", project="outro", kind="program")
    make_sp(tmp_path, "outro/sp/TODO", "f", project="outro", parent="mae", depends_on=["a"])
    groups, _ = sp_list.build_tree(sp_list.collect(tmp_path, include_done=True))
    assert groups[0][1][0][1] == ["a"]


def test_main_project_filtra_na_vista_em_arvore(tmp_path, capsys):
    program(tmp_path)
    make_sp(tmp_path, "outro/sp/TODO", "estranho", project="outro")
    sp_list.main(["--root", str(tmp_path), "--project", "outro"])
    out = capsys.readouterr().out
    assert "estranho" in out and "mae" not in out
    assert out.splitlines()[-1] == "1 TODO, 0 Doing, 0 avisos"


def test_main_status_filtra_na_vista_em_arvore(tmp_path, capsys):
    program(tmp_path)
    sp_list.main(["--root", str(tmp_path), "--status", "doing"])
    out = capsys.readouterr().out
    assert "─ b" in out and "─ c" not in out and "solto" not in out
    assert out.splitlines()[-1] == "0 TODO, 1 Doing, 0 avisos"


def test_main_sem_sps_imprime_so_resumo(tmp_path, capsys):
    assert sp_list.main(["--root", str(tmp_path)]) == 0
    assert capsys.readouterr().out == "\n0 TODO, 0 Doing, 0 avisos\n"


def test_main_flat_resumo_singular_do_aviso(tmp_path, capsys):
    make_sp(tmp_path, "atlas/sp/TODO", "torto", status="Doing", project="atlas")
    sp_list.main(["--root", str(tmp_path), "--flat"])
    out = capsys.readouterr().out
    assert "⚠ status≠pasta" in out and out.splitlines()[-1] == "1 TODO, 0 Doing, 1 aviso"


def test_paint_sem_tty_nao_poe_codigos(monkeypatch):
    monkeypatch.delenv("FORCE_COLOR", raising=False)
    monkeypatch.setattr(sp_list.sys.stdout, "isatty", lambda: False, raising=False)
    assert sp_list.paint("x", "1") == "x"
    monkeypatch.setenv("FORCE_COLOR", "1")
    assert sp_list.paint("x", "1").startswith("\x1b[1m") and sp_list.paint("x") == "x"


def test_tree_closed_via_main_codigos_de_saida(tmp_path, capsys):
    program(tmp_path)
    repo = tmp_path / "repo"
    repo.mkdir()
    assert sp_list.main(["--root", str(tmp_path), "--repo", str(repo), "--tree-closed", "nada"]) == 2
    assert sp_list.main(["--root", str(tmp_path), "--repo", str(repo), "--tree-closed", "mae"]) == 1
    assert "sem COMMIT_*.md gerado" in capsys.readouterr().out


# --- próximo elegível, bloqueados, limite de linhas ---

def test_eligibility_proximo_e_bloqueados(tmp_path):
    sps = program(tmp_path)
    eligible, blocked = sp_list.eligibility(sps)
    # Doing antes de TODO; mãe (program) e Done nunca entram
    assert [sp.slug for sp in eligible] == ["b", "solto"]
    assert [(sp.slug, unmet) for sp, unmet in blocked] == [("c", ["b"])]


def test_eligibility_dependencia_inexistente_bloqueia(tmp_path):
    make_sp(tmp_path, "atlas/sp/TODO", "x", project="atlas", depends_on=["fantasma"])
    eligible, blocked = sp_list.eligibility(sp_list.collect(tmp_path, include_done=True))
    assert eligible == []
    assert [(sp.slug, unmet) for sp, unmet in blocked] == [("x", ["fantasma"])]


def test_eligibility_sem_frontmatter_e_elegivel(tmp_path):
    path = tmp_path / "atlas" / "sp" / "TODO" / "cru.md"
    path.parent.mkdir(parents=True)
    path.write_text("# sem frontmatter\n", encoding="utf-8")
    eligible, blocked = sp_list.eligibility(sp_list.collect(tmp_path, include_done=True))
    assert [sp.slug for sp in eligible] == ["cru"] and blocked == []


def test_main_mostra_proximo_e_bloqueados(tmp_path, capsys):
    program(tmp_path)
    assert sp_list.main(["--root", str(tmp_path)]) == 0
    out = capsys.readouterr().out.splitlines()
    assert any(line.startswith("Próximo: b") for line in out)
    assert any(line.startswith("Bloqueados") for line in out)
    assert any("c ← b" in line for line in out)
    assert out[-1] == "3 TODO, 1 Doing, 0 avisos"


def test_main_sem_elegivel_diz_nenhum(tmp_path, capsys):
    make_sp(tmp_path, "atlas/sp/TODO", "x", project="atlas", depends_on=["fantasma"])
    sp_list.main(["--root", str(tmp_path)])
    assert "Próximo: nenhum" in capsys.readouterr().out


def test_main_limita_a_40_linhas_e_tudo_mostra_o_resto(tmp_path, capsys):
    for i in range(60):
        make_sp(tmp_path, "atlas/sp/TODO", f"sp{i:02d}", project="atlas")
    sp_list.main(["--root", str(tmp_path)])
    out = capsys.readouterr().out.splitlines()
    assert len(out) <= 40
    assert any("--tudo" in line for line in out)
    assert out[-1] == "60 TODO, 0 Doing, 0 avisos"
    sp_list.main(["--root", str(tmp_path), "--tudo"])
    full = capsys.readouterr().out.splitlines()
    assert len(full) > 60 and not any("--tudo" in line for line in full)
    assert sum(" sp" in line for line in full) >= 60


def test_main_limite_nao_corta_listas_curtas(tmp_path, capsys):
    program(tmp_path)
    sp_list.main(["--root", str(tmp_path)])
    assert not any("--tudo" in line for line in capsys.readouterr().out.splitlines())


def test_tipo_dr_lista_docs_como_doc_list(tmp_path, capsys):
    for rel, slug in (("atlas/dr/TODO", "a"), ("atlas/dr/Doing", "b"), ("atlas/dr/Done", "c"), ("atlas/dp/TODO", "d")):
        p = tmp_path / rel / f"{slug}.md"
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text("x", encoding="utf-8")
    assert sp_list.main(["--root", str(tmp_path), "--tipo", "dr"]) == 0
    out = capsys.readouterr().out
    assert " b (" in out and " a (" in out and " c (" not in out and " d (" not in out
    sp_list.main(["--root", str(tmp_path), "--tipo", "dr", "--all"])
    assert " c (" in capsys.readouterr().out


def test_envelhecer_aviso_mostra_subidas_e_nunca_escreve(tmp_path, capsys, monkeypatch):
    sp = make_sp(tmp_path, "atlas/sp/TODO", "velho", priority="P3", project="atlas")
    antes = sp.read_bytes()
    fake = type("E", (), {"plan": staticmethod(lambda root, today: [(sp_list.collect(tmp_path)[0], "P3", "P2", "P3", 40)])})
    monkeypatch.setattr(sp_list.kaizen_engine, "load", lambda name: fake)
    args = type("A", (), {"sem_envelhecer": False, "tree_closed": None, "root": str(tmp_path)})()
    assert sp_list.envelhecer_aviso(args, False) == 0
    out = capsys.readouterr().out
    assert "velho: P3 -> P2 (40d parado)" in out and "sp-envelhecer.py --apply" in out
    assert sp.read_bytes() == antes


def test_envelhecer_aviso_salta_com_flag_ou_root_explicito(tmp_path, capsys, monkeypatch):
    monkeypatch.setattr(sp_list.kaizen_engine, "load", lambda name: (_ for _ in ()).throw(AssertionError("não devia carregar")))
    args = type("A", (), {"sem_envelhecer": True, "tree_closed": None, "root": str(tmp_path)})()
    assert sp_list.envelhecer_aviso(args, False) == 0
    args.sem_envelhecer = False
    assert sp_list.envelhecer_aviso(args, True) == 0
    assert capsys.readouterr().out == ""


def test_cor_do_terminal_nao_entra_nos_testes_mas_force_color_explicito_pinta(tmp_path, capsys, monkeypatch):
    """O terminal desta máquina exporta FORCE_COLOR: o conftest limpa-o (o gate corre com FORCE_COLOR=1 para o provar);
    pedido explícito continua a dar cor (decisão: corrigir os testes, não o sp-list)."""
    import os
    assert "FORCE_COLOR" not in os.environ and "NO_COLOR" not in os.environ
    program(tmp_path)
    monkeypatch.setenv("FORCE_COLOR", "1")
    assert sp_list.main(["--root", str(tmp_path)]) == 0
    assert "\x1b[" in capsys.readouterr().out


def test_encontrar_slug_sem_data_exato_primeiro_e_projeto_por_pastas(tmp_path):
    make_sp(tmp_path, "kaizen/kf/sp/TODO", "kf-x-2026-11-01", project="kf")
    make_sp(tmp_path, "kaizen/kf/sp/Done", "kf-x-2026-11-05", project="kf")
    make_sp(tmp_path, "atlas/sp/TODO", "kf-x", project="atlas")
    sps = sp_list.collect(tmp_path, include_done=True)
    assert [s.slug for s in sp_list.encontrar(sps, "kf-x")] == ["kf-x"]
    assert sorted(s.slug for s in sp_list.encontrar(sps, "kf-x", "kaizen/kf")) == ["kf-x-2026-11-01", "kf-x-2026-11-05"]
    assert [s.slug for s in sp_list.encontrar(sps, "kf-x-2026-11-05.md", "kf")] == ["kf-x-2026-11-05"]
    assert sp_list.encontrar(sps, "kf-x-2026-11-01", "kaizen/outro") == []


def test_encontrar_nunca_casa_datas_diferentes(tmp_path):
    make_sp(tmp_path, "kf/sp/TODO", "kf-x-2026-11-01", project="kf")
    make_sp(tmp_path, "kf/sp/TODO", "kf-y", project="kf")
    sps = sp_list.collect(tmp_path, include_done=True)
    assert sp_list.encontrar(sps, "kf-x-2026-11-02") == []
    assert [s.slug for s in sp_list.encontrar(sps, "kf-y-2026-11-02.md")] == ["kf-y"]  # ficheiro datado, slug sem data


def test_encontrar_fragmento_unico_e_ambiguo(tmp_path):
    make_sp(tmp_path, "atlas/sp/TODO", "atlas-terminal-default-2026-11-19", project="atlas")
    make_sp(tmp_path, "atlas/sp/TODO", "atlas-terminal-limpar-2026-11-19", project="atlas")
    sps = sp_list.collect(tmp_path)
    assert [s.slug for s in sp_list.encontrar(sps, "terminal-default")] == ["atlas-terminal-default-2026-11-19"]
    assert len(sp_list.encontrar(sps, "terminal")) == 2
    assert sp_list.encontrar(sps, "termi") == []  # curto demais
    assert sp_list.encontrar(sps, "terminal-default-2026-11-01") == []  # com data nunca por fragmento


def test_normalize_ref_fragmento_so_se_unico(tmp_path):
    make_sp(tmp_path, "atlas/sp/TODO", "atlas-terminal-default-2026-11-19", project="atlas")
    make_sp(tmp_path, "atlas/sp/TODO", "atlas-terminal-limpar-2026-11-19", project="atlas")
    assert sp_list.normalize_ref(tmp_path, "terminal-default") == "atlas-terminal-default-2026-11-19"
    assert sp_list.normalize_ref(tmp_path, "terminal") == "terminal"


def test_repo_nao_segue_symlink(tmp_path):
    """Ligado por symlink ao clone, o sp-list.py continua a tratar o vault como raiz."""
    import importlib.util
    import os
    import sys
    (tmp_path / "scripts").mkdir()
    link = tmp_path / "scripts" / "sp-list.py"
    try:
        os.symlink(Path(__file__).with_name("sp-list.py"), link)
    except (OSError, NotImplementedError):
        pytest.skip("symlinks indisponíveis")
    spec = importlib.util.spec_from_file_location("sp_list_link", link)
    mod = importlib.util.module_from_spec(spec)
    sys.modules["sp_list_link"] = mod
    spec.loader.exec_module(mod)
    assert Path(mod.REPO) == tmp_path
