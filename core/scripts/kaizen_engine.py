"""Motor único do SP: frontmatter (parse/rewrite), leitura do SP (`bloco`/`campos`/`seccao`/`ler`) e carregamento dos scripts com hífen.

Os scripts `sp-*` importam isto em vez de repetirem parsers e `importlib`.

Uso: módulo importado pelos scripts sp-* (`kaizen_engine.load(nome)`); sem execução direta
rc: n/a
"""
from pathlib import Path as _P
import sys as _s
_s.path.insert(0, str(_P(__import__("os").path.abspath(__file__)).parent))
from painel_backend import run_hidden  # noqa: E402
import json
import os
import re
import shutil
import sys
from functools import lru_cache
from collections.abc import Callable, Mapping
from os import PathLike
from pathlib import Path
from types import ModuleType

HERE = Path(os.path.abspath(__file__)).parent
sys.path.insert(0, str(HERE))
import importlib.util  # noqa: E402


def _pastas_irmaos() -> list[Path]:
    """Onde procurar os irmãos: primeiro o `scripts/` de quem chama, depois o `sys.path`, por último o do motor.

    A pasta de `sys.argv[0]` sem `.resolve()`: num repo ligado é o `scripts/` dele (symlink do motor), e é essa
    a raiz que os irmãos expõem (`DEFAULT_ROOT`). O `sys.path` já leva HERE, daí vir depois do chamador.
    """
    entrada = os.path.dirname(os.path.abspath(sys.argv[0])) if sys.argv and sys.argv[0] else ""
    return [Path(d) for d in [entrada, *sys.path] if d] + [HERE]


def load(name: str) -> ModuleType:
    """Carrega `scripts/<name>.py` (nome com hífen incluído) uma só vez por processo, preferindo o irmão de quem chama."""
    ficheiro = f"{name}.py"
    alvo = next((p / ficheiro for p in _pastas_irmaos() if (p / ficheiro).is_file()), HERE / ficheiro)
    return load_path(alvo, name.replace("-", "_"))


def load_path(path: str | PathLike[str], name: str | None = None, *, register: bool = True, fresh: bool = False) -> ModuleType:
    """Carrega o ficheiro `path` como módulo (nomes com hífen não se importam).

    `name`: nome em `sys.modules` (omissão: o nome do ficheiro com `-` trocado por `_`).
    `register`: põe o módulo em `sys.modules` antes de o executar; se falhar, o nome volta ao que era (EC-013).
    `fresh`: volta a executar mesmo que o nome já esteja registado; sem isto, o módulo registado é reutilizado.
    """
    target = Path(path)
    if not target.is_file():
        raise FileNotFoundError(f"script não encontrado: {target}")
    name = name or target.stem.replace("-", "_")
    if register and not fresh and name in sys.modules:
        return sys.modules[name]
    spec = importlib.util.spec_from_file_location(name, target)
    if spec is None or spec.loader is None:
        raise ImportError(f"não é um módulo Python: {target}")
    mod = importlib.util.module_from_spec(spec)
    previous = sys.modules.get(name)
    if register:
        sys.modules[name] = mod
    try:
        spec.loader.exec_module(mod)
    except BaseException:
        if register:
            if previous is None:
                sys.modules.pop(name, None)
            else:
                sys.modules[name] = previous
        raise
    return mod


def relocate(src: str | PathLike[str], dst: str | PathLike[str]) -> None:
    """Move `src` para `dst` (cria a pasta): `git mv` se rastreado, senão `rename`."""
    src, dst = Path(src), Path(dst)
    dst.parent.mkdir(parents=True, exist_ok=True)
    tracked = run_hidden(
        ["git", "-C", str(src.parent), "ls-files", "--error-unmatch", src.name],
        capture_output=True,
    ).returncode == 0
    if tracked:
        run_hidden(["git", "-C", str(src.parent), "mv", str(src), str(dst)], check=True, capture_output=True)
    else:
        src.rename(dst)


def frontmatter_lines(text: str) -> list[str]:
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return []
    out: list[str] = []
    for line in lines[1:]:
        if line.strip() == "---":
            break
        out.append(line)
    return out


def _lf(texto: str) -> str:
    return texto.replace("\r\n", "\n")


def bloco(texto: str) -> str:
    """Texto entre as cercas `---` do frontmatter ("" se não há frontmatter ou não fecha)."""
    m = re.match(r"---\n(.*?)\n---", _lf(texto), re.S)
    return m.group(1) if m else ""


def frontmatter(texto: str) -> dict[str, str]:
    """Campos do frontmatter como dict: sem comentários `# ...` nem aspas; sem frontmatter {}.

    Um frontmatter por fechar lê até ao fim do ficheiro (como o `kaizen_engine` sempre fez)."""
    linhas = texto.splitlines()
    if not linhas or linhas[0].strip() != "---":
        return {}
    fm: dict[str, str] = {}
    for linha in linhas[1:]:
        if linha.strip() == "---":
            break
        chave, sep, valor = linha.partition(":")
        if not sep or not chave.strip():
            continue
        fm[chave.strip()] = re.sub(r"\s+#.*$", "", valor.strip()).strip("'\"")
    return fm


def campos(texto: str) -> dict[str, str]:
    """Campos de topo do frontmatter, valor só com `strip` (aspas e comentários ficam); por fechar dá {}."""
    out: dict[str, str] = {}
    for linha in bloco(texto).splitlines():
        chave, sep, valor = linha.partition(":")
        if sep and not chave.startswith(" "):
            out[chave.strip()] = valor.strip()
    return out


def seccao(texto: str, titulo: str, *, maiusculas: bool = True) -> str:
    """Corpo (sem `strip`) da primeira secção `## <titulo>...` até ao próximo `## `; "" se não existe.

    `titulo` casa por prefixo; `maiusculas=False` ignora a caixa."""
    flags = re.S | re.M | (0 if maiusculas else re.I)
    m = re.search(rf"^##\s+{re.escape(titulo)}[^\n]*\n(.*?)(?=^##\s|\Z)", texto, flags)
    return m.group(1) if m else ""


def ler(caminho: str | PathLike[str]) -> tuple[dict[str, str], str]:
    """`(frontmatter, texto)` do ficheiro `caminho` (UTF-8; o `read_text` já devolve o texto com LF)."""
    texto = Path(caminho).read_text(encoding="utf-8")
    return frontmatter(texto), texto


def parse_frontmatter(text: str) -> dict[str, str]:
    return frontmatter(text)


def parse_list(value: str | None) -> list[str]:
    return [item.strip() for item in (value or "").strip("[]").split(",") if item.strip()]


def rewrite_fields(raw: bytes, fields: Mapping[str, object], error: Callable[[str], BaseException]) -> bytes:
    """Reescreve no frontmatter os campos de `fields` (todos têm de existir); `raw` e retorno são bytes.

    Falhas levantam `error(mensagem)`; o resto do ficheiro e o fim de linha ficam intactos.
    """
    lines = raw.decode("utf-8").splitlines(keepends=True)
    if not lines or lines[0].strip() != "---":
        raise error("SP sem frontmatter")
    seen: set[str] = set()
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            break
        name = lines[i].partition(":")[0]
        if name in fields and lines[i].startswith(f"{name}:"):
            eol = lines[i][len(lines[i].rstrip("\r\n")):]
            lines[i] = f"{name}: {fields[name]}{eol}"
            seen.add(name)
    else:
        raise error("frontmatter sem fecho")
    if seen != set(fields):
        raise error("frontmatter sem " + "/".join(fields))
    return "".join(lines).encode("utf-8")


def parse_permitir(value: str | None) -> list[str]:
    """Allowlist `permitir:` (uma linha, comandos separados por `;`)."""
    return [c.strip() for c in (value or "").split(";") if c.strip()]


def _kf() -> str:
    exe = os.environ.get("KF_BIN") or shutil.which("kf")
    if not exe:
        raise RuntimeError("kf binary not found on PATH (set KF_BIN)")
    return exe


@lru_cache(maxsize=128)
def _gates_info(text: str) -> tuple[tuple[str, ...], tuple[str, ...]]:
    r = run_hidden([_kf(), "sp-gates-parse", "-"], input=text, capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"kf sp-gates-parse rc={r.returncode}: {r.stderr.strip()}")
    doc = json.loads(r.stdout)
    return tuple(doc["cmds"]), tuple(doc["problems"])


def gate_cmds(text: str) -> list[str]:
    """Comandos dos gates do SP (delegado em `kf sp-gates-parse`)."""
    return list(_gates_info(text)[0])


def gate_problems(text: str) -> list[str]:
    """Problemas dos gates do SP: vazio, duplicado ou proibido (delegado em `kf sp-gates-parse`)."""
    return list(_gates_info(text)[1])


@lru_cache(maxsize=512)
def forbidden(cmd: str) -> str | None:
    """Nome da proibição em que `cmd` cai, ou None (delegado em `kf sp-forbidden`)."""
    r = run_hidden([_kf(), "sp-forbidden", cmd], capture_output=True, text=True)
    if r.returncode == 0:
        return None
    if r.returncode == 1:
        return r.stdout.strip() or None
    raise RuntimeError(f"kf sp-forbidden rc={r.returncode}: {r.stderr.strip()}")


def _ramo(repo: str | PathLike[str]) -> str:
    r = run_hidden(["git", "-C", str(repo), "rev-parse", "--abbrev-ref", "HEAD"],
                       capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else ""


def autorizacoes(fm: Mapping[str, str], repo: str | PathLike[str] | None = None, ramo: str | None = None) -> dict[str, str]:
    """Autorizações commit/push/pr efetivas: frontmatter do SP > método do projeto (com guarda do ramo principal) > `pergunta`."""
    base: Mapping[str, str] = {}
    if repo is not None:
        cfg = load("kaizen_config")
        base = cfg.metodo_autorizacoes(repo, _ramo(repo) if ramo is None else ramo) or {}
    return {k: fm.get(k) or base.get(k, "pergunta") for k in ("commit", "push", "pr")}


def precisa_perguntar(fm: Mapping[str, str], acao: str, repo: str | PathLike[str] | None = None, ramo: str | None = None) -> bool:
    """True se `acao` ainda exige pergunta ao utilizador.

    `acao` = commit|push|pr|merge (só `auto` dispensa) ou um comando (só dispensa se estiver em
    `permitir` e não for irreversível: o que `sp-gates.forbidden` apanha pergunta sempre).
    Com `repo`, as ações commit|push|pr herdam do método `desenvolvimento` (precedência: SP > método > pergunta).
    """
    if acao in ("commit", "push", "pr"):
        return autorizacoes(fm, repo, ramo)[acao] != "auto"
    if acao == "merge":
        return fm.get("merge") != "auto"
    cmd = acao.strip()
    if forbidden(cmd):
        return True
    return cmd not in parse_permitir(fm.get("permitir"))
