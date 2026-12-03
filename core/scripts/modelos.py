"""Modelo/effort por papel (sp-autor, revisor, michi-*): única fonte em .claude/modelos.json.

Uso: python -I scripts/modelos.py [--config F] list | get <papel> [--json|--cadeia] | michi <nivel> [--json] | args <papel>
                                  | set <papel> <modelo|alias> [--effort low|medium|high|xhigh|max]
                                  | sync [--check] | local status | local use <kaizen|pai>
`sync` escreve model:/effort: no frontmatter dos ficheiros em "alvos" (por papel); `set` corre-o no fim.
`local use` escolhe o perfil dos modelos locais (`locais` em modelos.json): kaizen = kf-* mapeados para os aliases do servidor do pai; pai = todos os que ele serve. Reescreve o provider `basalt` do pi.
rc: 0 ok; 1 sync --check com drift; 2 papel/effort inválido, config ou alvo em falta/ilegível
"""
import argparse
import io
import json
import os
import sys
from pathlib import Path
from collections.abc import Mapping
from typing import Any
from urllib.parse import urlparse

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
import kf_ponte  # noqa: E402

DEFAULT = Path(__import__("os").path.abspath(__file__)).parent.parent / ".claude" / "modelos.json"
EFFORTS = ("low", "medium", "high", "xhigh", "max")


class ModelosError(Exception):
    pass


def load(path: str | Path = DEFAULT) -> dict[str, Any]:
    try:
        data = json.loads(Path(path).read_bytes().decode("utf-8"))
    except FileNotFoundError:
        raise ModelosError(f"config não encontrada: {path}")
    except (ValueError, UnicodeDecodeError) as e:
        raise ModelosError(f"config inválida ({path}): {e}")
    if not isinstance(data.get("papeis"), dict):
        raise ModelosError(f"config sem 'papeis': {path}")
    return dict(data)


def papel(data: dict[str, Any], nome: str) -> dict[str, Any]:
    p = data["papeis"].get(nome)
    if not isinstance(p, dict) or not p.get("model"):
        raise ModelosError(f"papel desconhecido: {nome} (há: {', '.join(data['papeis'])})")
    return p


MICHI_DEFAULT = {"simples": "michi-leve", "default": "michi-exec", "complexo": "michi-complexo"}


def cadeia(data: dict[str, Any], nome: str) -> list[str]:
    """Modelo principal do papel seguido do `fallback` (ordem de tentativa)."""
    p = papel(data, nome)
    out = [p["model"]]
    for m in p.get("fallback") or []:
        if m not in out:
            out.append(m)
    return out


def avisos_ids(data: dict[str, Any]) -> list[str]:
    """Avisos (texto) por modelo de papel/fallback fora de `aliases` e de `conhecidos`; sem nenhuma das listas não avisa."""
    validos = set((data.get("aliases") or {}).values()) | set(data.get("conhecidos") or [])
    if not validos:
        return []
    return [
        f"aviso: papel '{nome}' usa o modelo desconhecido '{m}' (não está em aliases nem em conhecidos)"
        for nome, p in data["papeis"].items()
        if isinstance(p, dict)
        for m in [p.get("model"), *(p.get("fallback") or [])]
        if m and m not in validos
    ]


def michi(data: dict[str, Any], nivel: str) -> tuple[dict[str, Any], str | None]:
    """Resolve o nível do michi (simples|default|complexo|critico) para {model, effort}; effort do papel (defeito low).
    Nível desconhecido ou vazio -> default; devolve (dict, aviso|None)."""
    mapa = {**MICHI_DEFAULT, **(data.get("michi_modelo") or {})}
    aviso = None
    if nivel not in mapa:
        aviso = f"aviso: nível michi '{nivel}' desconhecido ({', '.join(mapa)}); a usar default"
        nivel = "default"
    nome = mapa[nivel]
    if nome not in data["papeis"]:
        aviso = f"aviso: papel '{nome}' em falta em modelos.json; a usar michi-exec"
        nome = "michi-exec"
    p = papel(data, nome)
    return {"model": p["model"], "effort": p.get("effort") or "low"}, aviso


NIVEIS = ("simples", "default", "complexo", "critico")


def proximo_nivel(nivel: str, data: dict[str, Any] | None = None) -> str | None:
    """Nível michi seguinte (ordem das chaves de `michi_modelo` em modelos.json; sem config, `NIVEIS`).
    Vazio = default; último nível ou nível desconhecido -> None.
    Só para SPs antigos com `michi_modelo`; os novos usam o campo `modelo`."""
    ordem = list((data or {}).get("michi_modelo") or NIVEIS)
    nivel = nivel or "default"
    if nivel not in ordem:
        return None
    i = ordem.index(nivel)
    return ordem[i + 1] if i + 1 < len(ordem) else None


def cli_args(nome: str, path: str | Path = DEFAULT) -> list[str]:
    """Lista de flags para `claude` (ex.: ['--model', 'claude-sonnet-5-5', '--effort', 'medium'])."""
    r = kf_ponte.chamar(["modelos", "args", nome, "--config", str(path), "--json"], {}, chave="modelos")
    if r is not None and isinstance(r.get("valor"), list):
        return [str(x) for x in r["valor"]]  # canário `KF_RS=modelos`; qualquer falha cai no Python abaixo
    p = papel(load(path), nome)
    out = ["--model", p["model"]]
    if p.get("effort"):
        out += ["--effort", p["effort"]]
    return out


def contexto_efetivo(data: dict[str, Any]) -> int | None:
    """Limite de contexto real (tokens) dos modelos locais do pi: `pi.contexto_efetivo`; None se não definido."""
    pi = data.get("pi")
    if not isinstance(pi, dict) or "contexto_efetivo" not in pi:
        return None
    v = pi["contexto_efetivo"]
    if isinstance(v, bool) or not isinstance(v, int) or v <= 0:
        raise ModelosError(f"pi.contexto_efetivo tem de ser um inteiro > 0 (tokens), não {v!r}")
    return v


def local_alias(data: dict[str, Any], nome: str) -> str:
    """Traduz um nome kaizen (kf-rapido...) para o alias real do servidor no perfil local ativo (`locais.ativo`).
    Sem `locais`, nome fora do perfil ou perfil sem mapa (`pai`): devolve o nome tal como veio."""
    locais = data.get("locais") or {}
    perfil = (locais.get("perfis") or {}).get(locais.get("ativo")) or {}
    return str(perfil.get(nome, nome)) if isinstance(perfil, dict) else nome


def pi_cmd(data: dict[str, Any], nome: str = "michi-exec", env: Mapping[str, str] | None = None) -> list[str]:
    """Comando base do `pi` para o papel: `pi.provider` + `pi.papeis.<nome>`; KF_PI_PROVIDER/KF_PI_MODEL sobrepõem.
    Sem perfil falha (nunca cai no modelo por defeito do pi)."""
    e: Mapping[str, str] = os.environ if env is None else env
    raw = data.get("pi")
    pi: dict[str, Any] = raw if isinstance(raw, dict) else {}
    papeis: dict[str, Any] = pi.get("papeis") or {}
    provider = e.get("KF_PI_PROVIDER") or pi.get("provider")
    modelo = e.get("KF_PI_MODEL") or papeis.get(nome)
    if not provider or not modelo:
        raise ModelosError(f"perfil do pi em falta para '{nome}': definir pi.provider e pi.papeis.{nome} em modelos.json "
                           "ou KF_PI_PROVIDER/KF_PI_MODEL")
    if provider == "basalt":
        modelo = local_alias(data, str(modelo))
    return ["pi", "--provider", str(provider), "--model", str(modelo)]


LOOPBACK = ("127.0.0.1", "localhost", "::1")


def endpoint_env(data: dict[str, Any], nome: str | None, modelo: str | None = None) -> dict[str, str]:
    """Variáveis de ambiente do `claude` para o perfil `endpoints.<nome>` (base_url local + modelo mapeado).
    Sem perfil ({}), tudo igual ao atual. Só loopback http(s); o token vem de ANTHROPIC_AUTH_TOKEN já exportado, nunca do ficheiro."""
    if not nome:
        return {}
    perfis = data.get("endpoints") or {}
    if not perfis:
        return {}
    p = perfis.get(nome)
    if not isinstance(p, dict) or not p.get("base_url"):
        raise ModelosError(f"endpoint desconhecido: {nome} (há: {', '.join(perfis)})")
    url = p["base_url"]
    u = urlparse(url)
    if u.scheme not in ("http", "https") or u.hostname not in LOOPBACK:
        raise ModelosError(f"endpoint '{nome}': base_url tem de ser loopback (127.0.0.1/localhost/::1), não {url}")
    env = {"ANTHROPIC_BASE_URL": url}
    alvo = (p.get("models") or {}).get(modelo)
    if alvo:
        env["ANTHROPIC_MODEL"] = alvo
    return env


def resolve(data: dict[str, Any], modelo: str) -> tuple[str, str | None]:
    """Alias -> ID; ID desconhecido devolve-se tal como veio, com aviso se não parecer um ID."""
    aliases = data.get("aliases", {})
    if modelo in aliases:
        return aliases[modelo], None
    if modelo.startswith("claude-"):
        return modelo, None
    return modelo, f"aviso: '{modelo}' não é alias ({', '.join(aliases)}) nem ID claude-*; gravado tal como está"


FREE_ESTADO = Path.home() / ".local/state/omarchy/agents/usage/openrouter-free.json"
FREE_AVISO = 0.95


def uso_free(path: str | Path = FREE_ESTADO) -> float | None:
    """Fração (0-1) do limite diário free do OpenRouter; None se o coletor não tem registo."""
    try:
        return float(json.loads(Path(path).read_text())["limits"][0]["percent"])
    except (OSError, ValueError, KeyError, IndexError, TypeError):
        return None


def resolve_model(data: dict[str, Any], modelo: str) -> tuple[list[str], str | None]:
    """Resolve um nome de modelo (ex.: 'claude-sonnet-5-5', 'openrouter:free:baidu/ernie-5.5-flash-preview:free', 'basalt:kf-qualidade')
    para o comando de lançamento: ['claude', '--model', M, '--effort', E] ou ['pi', '--provider', P, '--model', M].
    Devolve (comando, aviso|None). Modelo desconhecido falha com ModelosError."""
    modelos = data.get("modelos", {})
    if modelo not in modelos and modelo.startswith("basalt:"):
        modelos = {**modelos, modelo: {"harness": "pi", "provider": "basalt", "model": modelo.split(":", 1)[1]}}
    if modelo not in modelos:
        raise ModelosError(f"modelo desconhecido: {modelo} (conhecidos: {', '.join(modelos)})")
    m = modelos[modelo]
    harness = m.get("harness")
    if harness == "claude":
        effort = m.get("effort", "low")
        return ["claude", "--model", m["model"], "--effort", effort], None
    if harness == "pi":
        provider = m.get("provider")
        if not provider:
            raise ModelosError(f"modelo '{modelo}': harness 'pi' requer 'provider'")
        aviso = None
        if m.get("free"):
            uso = uso_free()
            aviso = "aviso: modelo free (OpenRouter)"
            if uso is not None and uso >= FREE_AVISO:
                aviso = f"aviso: quota free do OpenRouter a {uso:.0%} (limite diário perto)"
        alvo = local_alias(data, m["model"]) if provider == "basalt" else m["model"]
        return ["pi", "--provider", provider, "--model", alvo], aviso
    raise ModelosError(f"modelo '{modelo}': harness desconhecido '{harness}' (esperado: claude|pi)")


def save(path: str | Path, data: dict[str, Any]) -> None:
    raw = Path(path).read_bytes()
    eol = b"\r\n" if b"\r\n" in raw else b"\n"
    body = json.dumps(data, indent=2, ensure_ascii=False).encode("utf-8")
    Path(path).write_bytes(body.replace(b"\n", eol) + eol)


def _set_key(fm: bytes, key: str, value: str, eol: bytes) -> bytes:
    """Substitui ou acrescenta `key: value` (nível de topo) no bloco de frontmatter (bytes)."""
    linha = f"{key}: {value}".encode()
    linhas = fm.split(eol)
    for i, l in enumerate(linhas):
        if l.startswith(key.encode() + b":"):
            linhas[i] = linha
            return eol.join(linhas)
    return eol.join([*linhas, linha])


def render(raw: bytes, p: dict[str, Any]) -> bytes:
    """Devolve o ficheiro com `model:`/`effort:` do papel no frontmatter; resto intacto."""
    eol = b"\r\n" if b"\r\n" in raw else b"\n"
    abre = b"---" + eol
    if not raw.startswith(abre):
        raise ModelosError("ficheiro sem frontmatter")
    fim = raw.find(eol + b"---", len(abre) - len(eol))
    if fim < 0:
        raise ModelosError("frontmatter sem fecho")
    fm = raw[len(abre):fim]
    fm = _set_key(fm, "model", p["model"], eol)
    if p.get("effort"):
        fm = _set_key(fm, "effort", p["effort"], eol)
    return abre + fm + raw[fim:]


def sync(path: str | Path, check: bool = False) -> list[str]:
    """Aplica os papéis aos ficheiros em `alvos` (caminhos relativos à raiz do repo).
    Devolve a lista de ficheiros que diferiam (escritos, ou só listados com check)."""
    path = Path(path)
    data = load(path)
    root = path.resolve().parent.parent
    diff = []
    for nome, ficheiros in data.get("alvos", {}).items():
        p = papel(data, nome)
        for rel in ficheiros:
            f = root / rel
            try:
                raw = f.read_bytes()
            except FileNotFoundError:
                raise ModelosError(f"alvo não encontrado: {rel}")
            try:
                novo = render(raw, p)
            except ModelosError as e:
                raise ModelosError(f"{rel}: {e}")
            if novo != raw:
                diff.append(rel)
                if not check:
                    f.write_bytes(novo)
    return diff


PI_MODELS = Path(os.environ.get("PI_MODELS") or Path.home() / ".pi" / "agent" / "models.json")


def local_servidor(data: dict[str, Any]) -> dict[str, Any]:
    locais = data.get("locais")
    if not isinstance(locais, dict) or not locais.get("servidor") or not isinstance(locais.get("perfis"), dict):
        raise ModelosError("modelos.json sem `locais` (servidor + perfis)")
    return locais


def local_listar(url: str, timeout: float = 5.0) -> list[str]:
    """Aliases que o servidor (Basalt, OpenAI-compatível) serve agora; [] se não responde."""
    from urllib.request import urlopen
    try:
        with urlopen(url.rstrip("/") + "/models", timeout=timeout) as r:  # noqa: S310 (LAN, http)
            return [m["id"] for m in json.load(r)["data"]]
    except (OSError, ValueError, KeyError, TypeError):
        return []


def local_pi_provider(locais: dict[str, Any], perfil: str, servidos: list[str]) -> dict[str, Any]:
    """Provider `basalt` do pi para o perfil: kaizen expõe só os kf-* mapeados; `pai` (sem mapa) expõe tudo o que o servidor serve."""
    mapa = locais["perfis"][perfil]
    if isinstance(mapa, dict) and mapa:
        modelos = [{"id": alias, "name": kf} for kf, alias in mapa.items()]
    else:
        modelos = [{"id": a} for a in servidos]
    return {"baseUrl": locais["servidor"], "api": "openai-completions", "apiKey": "local", "models": modelos}


def _cmd_local(ns: argparse.Namespace, data: dict[str, Any]) -> int:
    locais = local_servidor(data)
    perfis = locais["perfis"]
    servidos = local_listar(locais["servidor"])
    if ns.acao == "status":
        print(f"servidor {locais['servidor']}: {'a responder, ' + str(len(servidos)) + ' modelos' if servidos else 'SEM resposta'}")
        for nome, mapa in perfis.items():
            print(f"{'*' if nome == locais.get('ativo') else ' '} {nome}: " + (", ".join(f"{k}={v}" for k, v in mapa.items()) if mapa else "todos os do servidor"))
        falta = [a for mapa in perfis.values() if mapa for a in mapa.values() if servidos and a not in servidos]
        for a in sorted(set(falta)):
            print(f"aviso: alias '{a}' do perfil não existe no servidor", file=sys.stderr)
        return 0
    if ns.perfil not in perfis:
        raise ModelosError(f"perfil desconhecido: {ns.perfil} (há: {', '.join(perfis)})")
    if not servidos and not perfis[ns.perfil]:
        raise ModelosError("perfil sem mapa e servidor sem resposta: não há lista de modelos para o pi")
    locais["ativo"] = ns.perfil
    save(ns.config, data)
    try:
        pim = json.loads(PI_MODELS.read_text(encoding="utf-8"))
    except FileNotFoundError:
        pim = {}
    pim.setdefault("providers", {})["basalt"] = local_pi_provider(locais, ns.perfil, servidos)
    PI_MODELS.parent.mkdir(parents=True, exist_ok=True)
    PI_MODELS.write_text(json.dumps(pim, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"perfil local: {ns.perfil} ({len(pim['providers']['basalt']['models'])} modelos no pi, {PI_MODELS})")
    return 0


def _parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description="Modelo/effort por papel")
    ap.add_argument("--config", default=str(DEFAULT))
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list")
    g = sub.add_parser("get")
    g.add_argument("papel")
    g.add_argument("--json", action="store_true")
    g.add_argument("--cadeia", action="store_true")
    m = sub.add_parser("michi")
    m.add_argument("nivel", nargs="?", default="")
    m.add_argument("--json", action="store_true")
    a = sub.add_parser("args")
    a.add_argument("papel")
    r = sub.add_parser("resolve-model")
    r.add_argument("modelo")
    r.add_argument("--json", action="store_true")
    s = sub.add_parser("set")
    s.add_argument("papel")
    s.add_argument("modelo")
    s.add_argument("--effort")
    lo = sub.add_parser("local", help="perfil dos modelos locais (Basalt): status | use <perfil>")
    lo.add_argument("acao", choices=("status", "use"))
    lo.add_argument("perfil", nargs="?", default="")
    y = sub.add_parser("sync")
    y.add_argument("--check", action="store_true")
    return ap


def _cmd_list(ns: argparse.Namespace, data: dict[str, Any]) -> int:
    for nome, p in data["papeis"].items():
        print(f"{nome:<12} {p.get('model', ''):<22} {p.get('effort', '')}")
    return 0


def _cmd_get(ns: argparse.Namespace, data: dict[str, Any]) -> int:
    p = papel(data, ns.papel)
    if ns.cadeia:
        print(chr(10).join(cadeia(data, ns.papel)))
    else:
        print(json.dumps(p) if ns.json else p["model"])
    return 0


def _cmd_michi(ns: argparse.Namespace, data: dict[str, Any]) -> int:
    r, aviso = michi(data, ns.nivel)
    if aviso:
        print(aviso, file=sys.stderr)
    print(json.dumps(r) if ns.json else r["model"])
    return 0


def _cmd_args(ns: argparse.Namespace, data: dict[str, Any]) -> int:
    print(" ".join(cli_args(ns.papel, ns.config)))
    return 0


def _cmd_set(ns: argparse.Namespace, data: dict[str, Any]) -> int:
    p = papel(data, ns.papel)
    if ns.effort is not None and ns.effort not in EFFORTS:
        raise ModelosError(f"effort inválido: {ns.effort} (válidos: {'|'.join(EFFORTS)})")
    model, aviso = resolve(data, ns.modelo)
    if aviso:
        print(aviso, file=sys.stderr)
    p["model"] = model
    if ns.effort:
        p["effort"] = ns.effort
    save(ns.config, data)
    print(f"{ns.papel}: {model} / {p.get('effort', '')}")
    for rel in sync(ns.config):
        print(f"sync: {rel}")
    return 0


def _cmd_sync(ns: argparse.Namespace, data: dict[str, Any]) -> int:
    diff = sync(ns.config, check=ns.check)
    for rel in diff:
        print(f"{'difere' if ns.check else 'sync'}: {rel}")
    if ns.check and diff:
        print("frontmatter diverge de modelos.json: correr `modelos.py sync`", file=sys.stderr)
        return 1
    return 0


def _cmd_resolve_model(ns: argparse.Namespace, data: dict[str, Any]) -> int:
    cmd, aviso = resolve_model(data, ns.modelo)
    if aviso:
        print(aviso, file=sys.stderr)
    print(json.dumps(cmd) if ns.json else " ".join(cmd))
    return 0


_COMANDOS = {
    "list": _cmd_list,
    "get": _cmd_get,
    "michi": _cmd_michi,
    "args": _cmd_args,
    "resolve-model": _cmd_resolve_model,
    "set": _cmd_set,
    "sync": _cmd_sync,
    "local": _cmd_local,
}


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if isinstance(stream, io.TextIOWrapper):
            stream.reconfigure(encoding="utf-8")
    ns = _parser().parse_args(argv)
    try:
        data = load(ns.config)
        for aviso in avisos_ids(data):
            print(aviso, file=sys.stderr)
        return _COMANDOS[ns.cmd](ns, data)
    except ModelosError as e:
        print(e, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
