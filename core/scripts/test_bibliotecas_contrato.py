"""Contrato das bibliotecas partilhadas (`kaizen_config`, `modelos`, `sp_disco`): fixtures + `esperado.json` por caso.

O mesmo `esperado.json` valida o Python puro e (a partir do passo 4) o binário `kf`; schema em `fixtures/bibliotecas/SCHEMA.md`.
Regenerar os esperados do Python: `KF_REGEN=1 python -m pytest core/scripts/test_bibliotecas_contrato.py`.

Uso: python -m pytest core/scripts/test_bibliotecas_contrato.py -q
rc: n/a
"""
import json
import os
import re
import shutil
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import avisos_caixa as ac  # noqa: E402
import kaizen_config as kc  # noqa: E402
import kf_errlog as kfl  # noqa: E402
import kf_erros as ke  # noqa: E402
import modelos as mo  # noqa: E402
import sp_disco as sd  # noqa: E402

FIX = Path(__file__).resolve().parent / "fixtures" / "bibliotecas"
AGORA = 1050.0
SLUG = "sp"
PROJETOS = ("kaizenflow", "atlas", "outro")
RAMOS = ("main", "agent/x", "")
NIVEIS = ("", "simples", "default", "complexo", "critico", "inventado")


def _rel(p, base):
    try:
        return Path(p).relative_to(base).as_posix()
    except ValueError:
        return str(p)


def config_python(repo):
    repo = Path(repo)
    return {
        "sp_root": _rel(kc.sp_root(repo), repo), "docs_root": _rel(kc.docs_root(repo), repo),
        "user_name": kc.user_name(repo), "painel_backend": kc.painel_backend(repo), "herdr": kc.herdr(repo),
        "cobertura_diff": kc.cobertura_diff(repo), "qualidade": kc.qualidade(repo), "orcamento": kc.orcamento(repo),
        "protected_files": kc.protected_files(repo), "hooks": kc.hooks(repo),
        "destino": {p: kc.destino(repo, p) for p in PROJETOS},
        "autorizacoes": {p: kc.autorizacoes(repo, p) for p in PROJETOS},
        "desenvolvimento": kc.desenvolvimento(repo),
        "metodo_autorizacoes": {r: kc.metodo_autorizacoes(repo, r) for r in RAMOS},
    }


def _erro(f):
    try:
        return {"valor": f(), "erro": None}
    except mo.ModelosError as e:
        return {"valor": None, "erro": str(e)}


def modelos_python(raiz):
    cfg = Path(raiz) / ".claude" / "modelos.json"
    data = mo.load(cfg)
    papeis = list(data["papeis"]) + ["inexistente"]
    out = {"avisos_ids": mo.avisos_ids(data),
           "papel": {n: _erro(lambda n=n: mo.papel(data, n)) for n in papeis},
           "cadeia": {n: _erro(lambda n=n: mo.cadeia(data, n)) for n in papeis},
           "cli_args": {n: _erro(lambda n=n: mo.cli_args(n, cfg)) for n in papeis},
           "michi": {n or "(vazio)": list(mo.michi(data, n)) for n in NIVEIS},
           "proximo_nivel": {n or "(vazio)": mo.proximo_nivel(n, data) for n in NIVEIS},
           "proximo_nivel_sem_config": {n or "(vazio)": mo.proximo_nivel(n) for n in NIVEIS},
           "resolve": {m: list(mo.resolve(data, m)) for m in ("sonnet", "claude-x", "coisa")}}
    out["contexto_efetivo"] = _erro(lambda: mo.contexto_efetivo(data))
    out["pi_cmd"] = {n: _erro(lambda n=n: mo.pi_cmd(data, n, env={})) for n in papeis}
    out["pi_cmd_env"] = _erro(lambda: mo.pi_cmd(data, "inexistente", env={"KF_PI_PROVIDER": "p-env", "KF_PI_MODEL": "m-env"}))
    perfis = list(data.get("endpoints") or {})
    out["endpoint_env"] = {f"{n}|{m}": _erro(lambda n=n, m=m: mo.endpoint_env(data, n, m))
                           for n in perfis + ["inexistente", ""] for m in ("sonnet", "coisa")}
    out["sync_check"] = _erro(lambda: mo.sync(cfg, check=True))
    return out


def disco_python(raiz):
    return {"dono": mo_dict(sd.dono(raiz, SLUG, agora=AGORA))}


def mo_dict(d):
    return json.loads(json.dumps(d))


CASOS = {
    "config": (config_python, sorted(p.name for p in (FIX / "config").iterdir())),
    "modelos": (modelos_python, sorted(p.name for p in (FIX / "modelos").iterdir())),
    "disco": (disco_python, sorted(p.name for p in (FIX / "disco").iterdir())),
}
PARAMS = [(lib, caso) for lib, (_, casos) in CASOS.items() for caso in casos]


@pytest.mark.parametrize("lib,caso", PARAMS)
def test_python_cumpre_o_esperado(lib, caso, tmp_path):
    origem = FIX / lib / caso
    raiz = tmp_path / caso
    shutil.copytree(origem, raiz)  # sync/dono não tocam nas fixtures versionadas
    obtido = {"v": 1, **CASOS[lib][0](raiz)}
    esperado = origem / "esperado.json"
    if os.environ.get("KF_REGEN") == "1":
        esperado.write_text(json.dumps(obtido, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    assert json.loads(esperado.read_text(encoding="utf-8")) == obtido


def _kf():
    import kf_ponte
    return kf_ponte.kf_bin()


@pytest.mark.parametrize("caso", CASOS["config"][1])
def test_kf_config_all_cumpre_o_esperado(caso):
    import subprocess
    kf = _kf()
    if not kf:
        pytest.skip("binário kf não compilado")
    origem = FIX / "config" / caso
    r = subprocess.run([kf, "config", "all", "--repo", str(origem), "--json"], capture_output=True, text=True, encoding="utf-8")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == json.loads((origem / "esperado.json").read_text(encoding="utf-8"))


@pytest.mark.parametrize("caso", CASOS["modelos"][1])
def test_kf_modelos_all_cumpre_o_esperado(caso):
    import subprocess
    kf = _kf()
    if not kf:
        pytest.skip("binário kf não compilado")
    origem = FIX / "modelos" / caso
    r = subprocess.run([kf, "modelos", "all", "--raiz", str(origem), "--json"], input='{"v": 1}', capture_output=True, text=True, encoding="utf-8")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == json.loads((origem / "esperado.json").read_text(encoding="utf-8"))


def test_modelos_sync_preserva_eol_e_e_idempotente(tmp_path):
    raiz = tmp_path / "m"
    shutil.copytree(FIX / "modelos" / "com-avisos", raiz)
    cfg = raiz / ".claude" / "modelos.json"
    assert mo.sync(cfg) == ["agents/rev.md"]
    assert (raiz / "agents" / "rev.md").read_bytes().count(b"\r\n") == 5
    assert mo.sync(cfg) == []


@pytest.mark.parametrize("caso", CASOS["disco"][1])
def test_kf_disco_dono_cumpre_o_esperado(caso):
    import subprocess
    kf = _kf()
    if not kf:
        pytest.skip("binário kf não compilado")
    origem = FIX / "disco" / caso
    r = subprocess.run([kf, "disco", "dono", "--raiz", str(origem), "--slug", SLUG, "--agora", str(AGORA), "--json"],
                       capture_output=True, text=True, encoding="utf-8")
    assert r.returncode == 0, r.stderr
    assert json.loads(r.stdout) == json.loads((origem / "esperado.json").read_text(encoding="utf-8"))


def test_guardar_python_e_kf_escrevem_os_mesmos_bytes(tmp_path):
    import subprocess
    kf = _kf()
    if not kf:
        pytest.skip("binário kf não compilado")
    estado = {"a": [1, 2.5, None], "b": {"c": "é\n\"x\"", "vazio": {}, "l": []}, "z": True}
    py, rs = tmp_path / "py.json", tmp_path / "rs.json"
    sd.guardar(py, estado)
    r = subprocess.run([kf, "disco", "guardar", "--path", str(rs)], input=json.dumps(estado), capture_output=True, text=True, encoding="utf-8")
    assert r.returncode == 0, r.stderr
    assert py.read_bytes() == rs.read_bytes()


@pytest.mark.parametrize("rep", [1, 2, 3])  # repetição 3×: a corrida não pode ser instável
def test_concorrencia_cruzada_python_x_kf_um_so_ganha(tmp_path, rep):
    """Processos Python e `kf` disputam o mesmo lock de SP; exatamente um ganha, os outros recebem LockOcupado (rc 3)."""
    import subprocess
    kf = _kf()
    if not kf:
        pytest.skip("binário kf não compilado")
    meu = os.getpid()  # todos usam o pid deste processo (vivo): o dono não «morre» a meio da corrida
    py_cod = ("import sys; sys.path.insert(0, %r); import sp_disco as sd\n"
              "try:\n sd.tomar_lock(%r, 's', 'py', pid=%d)\nexcept sd.LockOcupado:\n sys.exit(3)\n"
              % (str(Path(__file__).resolve().parent), str(tmp_path), meu))
    cmds = [[sys.executable, "-c", py_cod], [kf, "disco", "lock", "tomar", "--raiz", str(tmp_path), "--slug", "s", "--pid", str(meu), "--painel", "rs", "--json"]] * 4
    procs = [subprocess.Popen(c, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) for c in cmds]
    rcs = sorted(p.wait(timeout=60) for p in procs)
    assert rcs == [0] + [3] * 7
    d = sd.dono(tmp_path, "s")
    assert d["estado"] == "vivo" and d["pid"] == meu


def test_cli_args_delega_no_kf_com_canario(monkeypatch):
    """`modelos.cli_args` com `KF_RS=modelos` devolve o mesmo que o Python puro; sem binário cai no Python."""
    import kf_ponte
    cfg = FIX / "modelos" / "sem-avisos" / ".claude" / "modelos.json"
    monkeypatch.delenv("KF_RS", raising=False)
    puro = mo.cli_args("michi-exec", cfg)
    monkeypatch.setenv("KF_RS", "modelos")
    chamadas = []
    real = kf_ponte.chamar
    monkeypatch.setattr(kf_ponte, "chamar", lambda *a, **k: chamadas.append(a) or real(*a, **k))
    assert mo.cli_args("michi-exec", cfg) == puro and chamadas
    monkeypatch.setenv("KF_BIN", "/inexistente")
    monkeypatch.setattr(kf_ponte, "kf_bin", lambda: None)
    assert mo.cli_args("michi-exec", cfg) == puro


def test_cli_args_usa_valor_do_kf(monkeypatch):
    """Com o `kf` a responder, `cli_args` devolve o `valor` dele (cobre o ramo da delegação sem binário real)."""
    import kf_ponte
    cfg = FIX / "modelos" / "sem-avisos" / ".claude" / "modelos.json"
    monkeypatch.setattr(kf_ponte, "chamar", lambda *a, **k: {"v": 1, "valor": ["--model", "x"]})
    assert mo.cli_args("michi-exec", cfg) == ["--model", "x"]


def erros_python(ent):
    """As quatro funções públicas de `kf_erros` sobre uma entrada de fixture (agora fixo, determinístico)."""
    from datetime import datetime

    agora = datetime.fromisoformat(ent["agora"]) if ent.get("agora") else None
    texto = ent["texto"]
    ler = ke.ler(texto)
    cls = ke.classificar_falha(texto, None, agora, ent.get("intervalo_min"))
    return {"v": 1,
            "ler": None if ler is None else {"ec": ler.ec, "oque": ler.oque, "porque": ler.porque,
                                             "estado": ler.estado, "proximo": ler.proximo},
            "ecs_em": ke.ecs_em(texto),
            "classificar_falha": None if cls is None else {"ec": cls[0], "motivo": cls[1], "retoma_em": cls[2]},
            "ja_passou": ke.ja_passou(ent.get("retoma_em"), agora)}


ERROS_CASOS = sorted(p.name for p in (FIX / "erros").iterdir() if p.is_dir())


@pytest.mark.parametrize("caso", ERROS_CASOS)
def test_python_cumpre_o_esperado_erros(caso):
    origem = FIX / "erros" / caso
    ent = json.loads((origem / "entrada.json").read_text(encoding="utf-8"))
    obtido = erros_python(ent)
    esperado = origem / "esperado.json"
    if os.environ.get("KF_REGEN") == "1":
        esperado.write_text(json.dumps(obtido, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    assert json.loads(esperado.read_text(encoding="utf-8")) == obtido


def test_erros_tem_fixtures():
    assert len(ERROS_CASOS) >= 10


def errlog_python(ent, log):
    """`filtrar_args` e os campos determinísticos da linha JSONL de `registar` (ts/branch fora)."""
    assert kfl.registar(ent["script"], ent["mensagem"], contexto=ent.get("contexto"),
                        rc=ent.get("rc"), args=ent["argv"], ec=ent.get("ec"))
    linha = json.loads(log.read_text(encoding="utf-8").splitlines()[0])
    linha.pop("ts")
    linha.pop("branch")
    return {"v": 1, "filtrar_args": kfl.filtrar_args(ent["argv"]), "linha": linha}


ERRLOG_CASOS = sorted(p.name for p in (FIX / "errlog").iterdir() if p.is_dir())


@pytest.mark.parametrize("caso", ERRLOG_CASOS)
def test_python_cumpre_o_esperado_errlog(caso, tmp_path, monkeypatch):
    origem = FIX / "errlog" / caso
    ent = json.loads((origem / "entrada.json").read_text(encoding="utf-8"))
    log = tmp_path / "errors.jsonl"
    monkeypatch.setenv("KF_ERRLOG", str(log))
    obtido = errlog_python(ent, log)
    esperado = origem / "esperado.json"
    if os.environ.get("KF_REGEN") == "1":
        esperado.write_text(json.dumps(obtido, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    assert json.loads(esperado.read_text(encoding="utf-8")) == obtido


def test_errlog_tem_fixtures():
    assert len(ERRLOG_CASOS) >= 10


def avisos_python(ent, root):
    """`depositar` + campos determinísticos da linha JSONL (`t` fora) + `livre`."""
    ac.depositar(ent["pane"], ent["msg"], root=root)
    f = ac._ficheiro(ent["pane"], root)
    linha = json.loads(f.read_text(encoding="utf-8").splitlines()[0])
    linha.pop("t")
    return {"v": 1, "ficheiro": f.name, "msg": linha["msg"], "livre": ac.livre(ent.get("ecra"))}


AVISOS_CASOS = sorted(p.name for p in (FIX / "avisos").iterdir() if p.is_dir())


@pytest.mark.parametrize("caso", AVISOS_CASOS)
def test_python_cumpre_o_esperado_avisos(caso, tmp_path):
    origem = FIX / "avisos" / caso
    ent = json.loads((origem / "entrada.json").read_text(encoding="utf-8"))
    obtido = avisos_python(ent, tmp_path)
    esperado = origem / "esperado.json"
    if os.environ.get("KF_REGEN") == "1":
        esperado.write_text(json.dumps(obtido, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    assert json.loads(esperado.read_text(encoding="utf-8")) == obtido


def test_avisos_tem_fixtures():
    assert len(AVISOS_CASOS) >= 10


def _norm_updated(bruto):
    """Conteúdo com o valor de `updated:` trocado por `TS` (não determinístico)."""
    linhas = bruto.decode("utf-8").splitlines(keepends=True)
    for i, ln in enumerate(linhas):
        if ln.startswith("updated:"):
            linhas[i] = "updated: TS" + ln[len(ln.rstrip("\r\n")):]
    return "".join(linhas)


def aprovacao_python(ent, tmp_path):
    """`por_aprovar`/`oito_secoes` sobre a entrada e efeito de `gravar_campos` em bytes (com `updated:` normalizado)."""
    import sp_aprovacao as sa
    out = {"v": 1, "por_aprovar": sa.por_aprovar(ent.get("fm", {}))}
    if ent.get("texto") is not None:
        out["oito_secoes"] = sa.oito_secoes(ent["texto"])
    if ent.get("content") is not None:
        f = tmp_path / "sp.md"
        f.write_bytes(ent["content"].encode("utf-8"))
        out["gravou"] = sa.gravar_campos(f, {k: str(v) for k, v in ent.get("campos", {}).items()})
        if "campos2" in ent:
            out["gravou2"] = sa.gravar_campos(f, {k: str(v) for k, v in ent["campos2"].items()})
        out["contepois"] = _norm_updated(f.read_bytes())
    return out


APROVACAO_CASOS = sorted(p.name for p in (FIX / "aprovacao").iterdir() if p.is_dir())


@pytest.mark.parametrize("caso", APROVACAO_CASOS)
def test_python_cumpre_o_esperado_aprovacao(caso, tmp_path):
    origem = FIX / "aprovacao" / caso
    ent = json.loads((origem / "entrada.json").read_text(encoding="utf-8"))
    obtido = aprovacao_python(ent, tmp_path)
    esperado = origem / "esperado.json"
    if os.environ.get("KF_REGEN") == "1":
        esperado.write_text(json.dumps(obtido, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    assert json.loads(esperado.read_text(encoding="utf-8")) == obtido


def test_aprovacao_tem_fixtures():
    assert len(APROVACAO_CASOS) >= 10


DETALHES_ESTAVEIS = ("não é um objeto JSON",)
_ILEGIVEL_RE = re.compile(r"^(estado(?: antigo)? ilegível: .*?) \((.*)\)(; corrigir ou apagar à mão)?$", re.S)


def _norm_msg_estado(msg, root, antigo):
    """Mensagem de erro determinística: caminhos normalizados e detalhe de parser JSON trocado por `<det>`."""
    msg = msg.replace(str(root), "<raiz>")
    if antigo is not None:
        msg = msg.replace(str(antigo), "<antigo>")
    m = _ILEGIVEL_RE.match(msg)
    if m:
        detalhe = m.group(2)
        if detalhe in DETALHES_ESTAVEIS or detalhe.startswith("estado "):
            return f"{m.group(1)} ({detalhe})"
        return f"{m.group(1)} (<det>){m.group(3) or ''}"
    return msg


def _estado_escrever(root, rel, valor):
    p = root / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(valor if isinstance(valor, str) else json.dumps(valor, ensure_ascii=False), encoding="utf-8")


def estado_python(ent, root):
    """Ops da API de estado (`sp_painel_estado`/`sp_estado_base`/`sp_estado_migracao`) sobre uma raiz temporária."""
    from datetime import datetime

    import sp_estado_base as sb
    import sp_painel_estado as pe

    root = Path(root)
    agora = datetime.fromisoformat(ent["agora"]) if ent.get("agora") else None
    antigo = root / "antigo.json"
    for rel, valor in (ent.get("files") or {}).items():
        _estado_escrever(root, rel, valor)
    if "antigo" in ent:
        _estado_escrever(root, "antigo.json", ent["antigo"])
    ops = []
    for op in ent.get("ops", []):
        if "antigo" in op:
            _estado_escrever(root, "antigo.json", op["antigo"])
        fn, args = op["fn"], op.get("args") or {}
        try:
            if fn == "criar_fila":
                valor = pe.criar_fila(programa=args.get("programa"), modo=args.get("modo", "paralelo"),
                                      limites=args.get("limites"), ordem=args.get("ordem") or (), root=root, agora=agora)
            elif fn == "registar":
                valor = pe.registar(args["fila"], args["slug"], root=root, agora=agora, **(args.get("campos") or {}))
            elif fn == "ler":
                valor = pe.ler(args["fila"], args.get("slug"), root=root)
            elif fn == "procurar":
                valor = pe.procurar(args["slug"], root=root)
            elif fn == "vagas_livres":
                valor = pe.vagas_livres(root=root)
            elif fn == "transitar":
                valor = pe.transitar(args["slug"], args["estado"], msg=args.get("msg"), fila=args.get("fila"),
                                     root=root, agora=agora, forcar_done=args.get("forcar_done", False),
                                     **(args.get("campos") or {}))
            elif fn == "reclamar_vaga":
                valor = pe.reclamar_vaga(args["slug"], fila=args.get("fila"), root=root, agora=agora,
                                         **(args.get("campos") or {}))
            elif fn == "filas":
                valor = pe.filas(root=root)
            elif fn == "remover_fila":
                valor = pe.remover_fila(args["fila"], root=root)
            elif fn == "filas_ativas":
                valor = pe.filas_ativas(root=root)
            elif fn == "migrar_antigo":
                valor = pe.migrar_antigo(path=antigo if args.get("path") == "antigo" else None, root=root, agora=agora)
            elif fn == "nome":
                valor = sb._nome(args["valor"], args.get("que", "fila"))
            elif fn == "slug":
                valor = sb._slug(args["valor"])
            elif fn == "fila_id":
                valor = sb.fila_id(args.get("programa"), agora)
            elif fn == "campos":
                valor = sb._campos(args.get("campos") or {})
            else:
                raise AssertionError(f"fn desconhecida: {fn}")
            ops.append({"ok": True, "valor": valor})
        except Exception as e:
            tipo = "SemVaga" if isinstance(e, pe.SemVaga) else (
                "ErroEstado" if isinstance(e, sb.ErroEstado) else type(e).__name__)
            ops.append({"ok": False, "tipo": tipo, "erro": _norm_msg_estado(str(e), root, antigo)})
    arvore = {}
    for p in sorted(root.rglob("*.json")):
        bruto = p.read_text(encoding="utf-8")
        try:
            arvore[p.relative_to(root).as_posix()] = json.loads(bruto)
        except ValueError:
            arvore[p.relative_to(root).as_posix()] = bruto
    bruto = json.dumps(arvore, ensure_ascii=False)
    bruto = bruto.replace(str(root), "<raiz>").replace(str(antigo), "<antigo>")
    return {"v": 1, "ops": ops, "arvore": json.loads(bruto)}


def _run_estado(caso, diretorio, tmp_path):
    origem = FIX / diretorio / caso
    ent = json.loads((origem / "entrada.json").read_text(encoding="utf-8"))
    obtido = estado_python(ent, tmp_path)
    esperado = origem / "esperado.json"
    if os.environ.get("KF_REGEN") == "1":
        esperado.write_text(json.dumps(obtido, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    assert json.loads(esperado.read_text(encoding="utf-8")) == obtido


ESTADO_BASE_CASOS = sorted(p.name for p in (FIX / "estado-base").iterdir() if p.is_dir())
PAINEL_ESTADO_CASOS = sorted(p.name for p in (FIX / "painel-estado").iterdir() if p.is_dir())
ESTADO_MIGRACAO_CASOS = sorted(p.name for p in (FIX / "estado-migracao").iterdir() if p.is_dir())


@pytest.mark.parametrize("caso", ESTADO_BASE_CASOS)
def test_python_cumpre_o_esperado_estado_base(caso, tmp_path):
    _run_estado(caso, "estado-base", tmp_path)


@pytest.mark.parametrize("caso", PAINEL_ESTADO_CASOS)
def test_python_cumpre_o_esperado_painel_estado(caso, tmp_path):
    _run_estado(caso, "painel-estado", tmp_path)


@pytest.mark.parametrize("caso", ESTADO_MIGRACAO_CASOS)
def test_python_cumpre_o_esperado_estado_migracao(caso, tmp_path):
    _run_estado(caso, "estado-migracao", tmp_path)


def test_estado_tem_fixtures():
    assert len(ESTADO_BASE_CASOS) >= 5
    assert len(PAINEL_ESTADO_CASOS) >= 10
    assert len(ESTADO_MIGRACAO_CASOS) >= 5
