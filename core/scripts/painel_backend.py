"""Backends de painéis do modo paralelo (`sp-handoff --spawn`).

Interface única (`Backend`): `abrir(cmd, cwd) -> id`, `estado(id)`, `fechar(id)`; a fila e o handoff só falam com ela.
Três backends: `wezterm`, `tmux` (painéis interativos) e `background` (processo com log em ficheiro, sem terminal gráfico).
`escolher` decide por `painelBackend` do `kaizen.config.json` ou por deteção; sem backend utilizável devolve None e
`falta` explica o que falta (a fila cai para o modo sequencial).

Uso: módulo importado pelo handoff Python que resta; sem execução direta
rc: n/a
"""
import abc
import json
import os
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__import__("os").path.abspath(__file__)).parent))
import contextlib


def ler_json(path, defeito=None):
    """JSON de `path`; ficheiro em falta, ilegível ou inválido devolve `defeito` (leitura tolerante, nunca levanta)."""
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return defeito



class HerdrErro(Exception):
    def __init__(self, code, msg=""):
        super().__init__(f"{code}: {msg}" if msg else code)
        self.code = code
        self.msg = msg


def herdr_cli(run, method, **args):
    """Chama `kf herdr <method> <json>` (único sítio que fala com o HerdrOps em Rust); levanta HerdrErro com o `code` do herdr."""
    argv = [os.environ.get("KF_BIN") or "kf", "herdr", method, json.dumps(args)]
    try:
        r = run(argv, capture_output=True, text=True, encoding="utf-8")
    except OSError as e:
        raise HerdrErro("sem_kf", str(e)) from e
    try:
        d = json.loads(getattr(r, "stdout", "") or "")
    except ValueError:
        raise HerdrErro("resposta_vazia", (getattr(r, "stderr", "") or "").strip()) from None
    if not d.get("ok"):
        raise HerdrErro(d.get("code", "erro"), d.get("message", ""))
    return d.get("result")


NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
try:
    _HOME = Path.home()
except (RuntimeError, KeyError):  # ambiente sem HOME (hooks com env mínimo)
    _HOME = Path(".")
ESTADO_DIR = _HOME / ".claude" / "sp-fila-paineis"
NOMES = ("wezterm", "tmux", "herdr", "background")
# variável que o multiplexer define dentro de cada painel; a ordem é a da deteção automática
VARIAVEIS = {"herdr": "HERDR_PANE_ID", "wezterm": "WEZTERM_PANE", "tmux": "TMUX_PANE"}
SEM_COR = ("NO_COLOR", "FORCE_COLOR")  # variáveis que os painéis do --spawn não devem herdar
LOG_LINHAS = 80 # `ecra` do backend background: cauda do log


class BackendError(Exception):
    pass


_GRUPO = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0)
_FLAGS = {
    "janela": NO_WINDOW,                                              # sem consola
    "grupo": NO_WINDOW | _GRUPO,                                      # sem consola, grupo próprio (DETACHED faria cada filho abrir consola)
    "destacado": NO_WINDOW | _GRUPO | getattr(subprocess, "DETACHED_PROCESS", 0),  # sobrevive à sessão (vigia)
}


def run_hidden(*args: Any, **kwargs: Any) -> subprocess.CompletedProcess[Any]:
    """Único sítio que corre `subprocess.run` sem abrir janela de consola no Windows."""
    kwargs.setdefault("creationflags", NO_WINDOW)
    return subprocess.run(*args, **kwargs)


def run_visivel(*args: Any, **kwargs: Any) -> subprocess.CompletedProcess[Any]:
    """Único sítio que corre `subprocess.run` herdando a consola (CLI interativa: o filho escreve no terminal do utilizador)."""
    return subprocess.run(*args, **kwargs)

def enviar_prompt(backend, pane, texto, run, sleep):
    """Único envio de um prompt a um painel: WezTerm/tmux/herdr esperam o prompt `❯` e enviam com Enter confirmado; os outros pela `enviar`."""
    if backend.nome in ("wezterm", "tmux", "herdr"):
        import handoff_spawn  # tarde: só para painéis reais
        handoff_spawn._wait_prompt(backend.nome, pane, run, sleep)
        handoff_spawn._send_line(backend.nome, pane, texto, run, sleep)
    elif not backend.enviar(pane, texto):
        raise RuntimeError(f"painel {pane}: o envio do prompt falhou")


def popen_sem_janela(argv: Any, modo: str = "janela", run: Any = None, **kwargs: Any) -> Any:
    """Único sítio que lança `Popen` sem janela; `modo`: `janela`, `grupo` ou `destacado`; `run` substitui o Popen (testes)."""
    return (run or subprocess.Popen)(argv, creationflags=_FLAGS[modo], **kwargs)


class Backend(abc.ABC):
    """Contrato: abrir um comando num painel, saber se continua vivo e fechá-lo.

    `interativo`: o painel mostra um terminal onde se pode escrever (wezterm, tmux); o background corre o comando direto.
    """
    nome = ""
    interativo = True

    @abc.abstractmethod
    def abrir(self, cmd, cwd):
        """Corre `cmd` (lista de argumentos) em `cwd` num painel novo e devolve o id (str)."""

    @abc.abstractmethod
    def listar(self):
        """{id: cwd ou None} dos painéis vivos."""

    @abc.abstractmethod
    def fechar(self, id):
        """Fecha o painel; True se existia, False se já não existia (nunca é erro)."""

    @abc.abstractmethod
    def ecra(self, id):
        """Texto visível do painel (ou a cauda do log); '' se não existe."""

    def enviar(self, id, texto):
        """Escreve `texto` e Enter no painel; True se enviou. Defeito: False (backend sem terminal onde escrever)."""
        return False

    def estado(self, id):
        """'vivo' ou 'morto'."""
        return "vivo" if str(id) in self.listar() else "morto"

    def titulo(self, id, texto):
        """Põe `texto` no título do separador do painel; True se pôs. Defeito: False (backend sem separadores)."""
        return False

    def titulos(self):
        """{id: título} dos painéis com título posto. Defeito: {}."""
        return {}

    def foco(self, id):
        """Põe o foco no painel (o utilizador vai escrever nele); True se pôs. Defeito: False."""
        return False


class _Multiplexer(Backend):
    def __init__(self, run=run_hidden):
        self.run = run

    def _out(self, argv):
        return self.run(argv, check=True, capture_output=True, text=True, encoding="utf-8").stdout


class WeztermBackend(_Multiplexer):
    nome = "wezterm"

    def abrir(self, cmd, cwd):
        # o painel herda o ambiente do cli: tirar o NO_COLOR/FORCE_COLOR das ferramentas do Claude Code, senão abre sem cor
        env = {k: v for k, v in os.environ.items() if k not in SEM_COR}
        argv = ["wezterm", "cli", "spawn", "--cwd", str(cwd), "--", *cmd]
        try:
            pane = self.run(argv, check=True, capture_output=True, text=True, encoding="utf-8", env=env).stdout.strip()
        except subprocess.CalledProcessError as erro:
            if "WEZTERM_UNIX_SOCKET" not in env:
                raise
            # socket herdado de uma janela WezTerm entretanto reiniciada: o cli volta a descobrir a janela viva sem ele
            env.pop("WEZTERM_UNIX_SOCKET")
            try:
                pane = self.run(argv, check=True, capture_output=True, text=True, encoding="utf-8", env=env).stdout.strip()
            except subprocess.CalledProcessError as erro2:
                raise subprocess.CalledProcessError(erro2.returncode, erro2.cmd, erro2.output,
                                                    (erro.stderr or "") + (erro2.stderr or "")) from erro2
        origem = os.environ.get("WEZTERM_PANE")
        if origem:  # o spawn foca o painel novo; devolver o foco ao painel que lançou a fila
            self.run(["wezterm", "cli", "activate-pane", "--pane-id", origem], capture_output=True, text=True, encoding="utf-8")
        return pane

    def _lista(self):
        try:
            return json.loads(self.run(["wezterm", "cli", "list", "--format", "json"], capture_output=True, text=True, encoding="utf-8").stdout)
        except (OSError, ValueError, subprocess.SubprocessError):
            return []

    def listar(self):
        return {str(p["pane_id"]): p.get("cwd") for p in self._lista()}

    def titulo(self, id, texto):
        self.run(["wezterm", "cli", "set-tab-title", "--pane-id", str(id), texto], capture_output=True, text=True, encoding="utf-8")
        return True

    def titulos(self):
        return {str(p["pane_id"]): p["tab_title"] for p in self._lista() if p.get("tab_title")}

    def foco(self, id):
        self.run(["wezterm", "cli", "activate-pane", "--pane-id", str(id)], capture_output=True, text=True, encoding="utf-8")
        return True

    def fechar(self, id):
        if str(id) not in self.listar():
            return False
        self.run(["wezterm", "cli", "kill-pane", "--pane-id", str(id)], capture_output=True, text=True)
        return True

    def ecra(self, id):
        return self.run(["wezterm", "cli", "get-text", "--pane-id", str(id)], capture_output=True, text=True, encoding="utf-8").stdout

    def enviar(self, id, texto):
        if str(id) not in self.listar():
            return False
        for parte in (texto, chr(13)):
            self.run(["wezterm", "cli", "send-text", "--pane-id", str(id), "--no-paste", "--", parte], capture_output=True, text=True, encoding="utf-8")
        return True


class TmuxBackend(_Multiplexer):
    nome = "tmux"

    def abrir(self, cmd, cwd):
        # -t: divide o painel do agente que lança (sem -t o tmux precisa de um cliente ligado)
        alvo = ["-t", os.environ["TMUX_PANE"]] if os.environ.get("TMUX_PANE") else []
        return self._out(["tmux", "split-window", "-d", "-P", "-F", "#{pane_id}", *alvo, "-c", str(cwd), *cmd]).strip()

    def listar(self):
        try:
            saida = self.run(["tmux", "list-panes", "-a", "-F", "#{pane_id}\t#{pane_current_path}"], capture_output=True, text=True, encoding="utf-8").stdout
        except (OSError, subprocess.SubprocessError):
            return {}
        painéis = {}
        for linha in (saida or "").splitlines():
            id_, _, cwd = linha.partition("\t")
            if id_:
                painéis[id_] = cwd or None
        return painéis

    def foco(self, id):
        if str(id) not in self.listar():
            return False
        self.run(["tmux", "select-pane", "-t", str(id)], capture_output=True, text=True)
        return True

    def fechar(self, id):
        if str(id) not in self.listar():
            return False
        self.run(["tmux", "kill-pane", "-t", str(id)], capture_output=True, text=True)
        return True

    def enviar(self, id, texto):
        if str(id) not in self.listar():
            return False
        self.run(["tmux", "send-keys", "-t", str(id), "-l", "--", texto], capture_output=True, text=True, encoding="utf-8")
        self.run(["tmux", "send-keys", "-t", str(id), "Enter"], capture_output=True, text=True, encoding="utf-8")
        return True

    def ecra(self, id):
        try:
            return self.run(["tmux", "capture-pane", "-p", "-t", str(id)], capture_output=True, text=True, encoding="utf-8").stdout
        except (OSError, subprocess.SubprocessError):
            return ""


MAX_PANES_TAB = 2


class HerdrBackend(_Multiplexer):
    """herdr (https://github.com/herdrdev/herdr): painéis pela CLI `herdr pane ...` (saída JSON).

    Regra workspace-por-projeto: cada repo tem um workspace herdr (label = nome do repo, reutilizado se existir,
    senão `workspace create --cwd <raiz>`). Uma worktree git usa o workspace do repo principal (`--git-common-dir`),
    sem `herdr worktree open`: o cwd do painel já é a worktree. Sem resposta do herdr: comportamento anterior.
    Layout: no máximo `max_panes` (defeito MAX_PANES_TAB) panes por tab; `workspace_por_projeto=False` ignora o workspace do projeto. `abrir` divide à direita só se a origem (HERDR_PANE_ID) está
    no workspace do projeto e a sua tab tem menos que isso; senão cria tab nova nesse workspace. Origem ausente ou
    não listada (servidor em baixo): tab nova, nunca split às cegas."""
    nome = "herdr"

    def __init__(self, run=run_hidden, max_panes=MAX_PANES_TAB, workspace_por_projeto=True):
        super().__init__(run)
        self.max_panes = max_panes
        self.workspace_por_projeto = workspace_por_projeto

    def _paineis(self):
        try:
            return herdr_cli(self.run, "paineis") or []
        except HerdrErro:
            return []

    def abrir(self, cmd, cwd, projeto=None):
        args = {"cwd": str(cwd), "max_panes": self.max_panes, "workspace_por_projeto": self.workspace_por_projeto}
        if projeto:
            args["projeto"] = projeto
        if os.environ.get("HERDR_PANE_ID"):
            args["origem"] = os.environ["HERDR_PANE_ID"]
        pane = (herdr_cli(self.run, "painel_novo", **args) or {}).get("pane")
        if not pane:
            raise BackendError("herdr não devolveu o id do painel novo (o servidor está a correr? `herdr status`)")
        herdr_cli(self.run, "correr", pane=pane, cmd=list(cmd))
        return pane

    def listar(self):
        return {p["pane_id"]: p.get("cwd") for p in self._paineis() if p.get("pane_id")}

    def titulo(self, id, texto):
        self.run(["herdr", "pane", "rename", str(id), texto], capture_output=True, text=True, encoding="utf-8")
        return True

    def titulos(self):
        return {p["pane_id"]: p["label"] for p in self._paineis() if p.get("label")}

    def foco(self, id):
        tab = next((p.get("tab_id") for p in self._paineis() if p.get("pane_id") == str(id)), None)
        if not tab:
            return False
        self.run(["herdr", "tab", "focus", tab], capture_output=True, text=True, encoding="utf-8")
        return True

    def fechar(self, id):
        if str(id) not in self.listar():
            return False
        self.run(["herdr", "pane", "close", str(id)], capture_output=True, text=True, encoding="utf-8")
        return True

    def ecra(self, id):
        try:
            return self.run(["herdr", "pane", "read", str(id), "--source", "visible"], capture_output=True, text=True,
                            encoding="utf-8").stdout
        except (OSError, subprocess.SubprocessError):
            return ""

    def enviar(self, id, texto):
        if str(id) not in self.listar():
            return False
        import handoff_spawn  # Enter confirmado: logo a seguir ao send-text o Claude Code trata-o como paste e perde-o
        handoff_spawn._send_line("herdr", str(id), texto, self.run, time.sleep)
        return True


def painel_atual(env=None):
    """(backend, id) do painel onde este processo corre (herdr, WezTerm ou tmux); (None, None) fora de painéis."""
    env = os.environ if env is None else env
    for nome, var in VARIAVEIS.items():
        if env.get(var):
            return nome, env[var]
    return None, None


def _arranque_sistema():
    """Instante (epoch) em que o sistema arrancou, ou None se não der para saber."""
    try:
        if os.name == "nt":
            import ctypes
            k32 = ctypes.windll.kernel32
            k32.GetTickCount64.restype = ctypes.c_ulonglong
            return time.time() - k32.GetTickCount64() / 1000
        if sys.platform == "darwin":
            saida = run_hidden(["sysctl", "-n", "kern.boottime"], capture_output=True, text=True, timeout=5).stdout
            return float(saida.split("sec =")[1].split(",")[0])  # "{ sec = 1699999999, usec = 0 } ..."
        return time.time() - float(Path("/proc/uptime").read_text().split()[0])
    except (OSError, ValueError, IndexError, AttributeError, subprocess.SubprocessError):
        return None


def _pid_vivo(pid):
    """True se o processo `pid` existe e não terminou."""
    if os.name == "nt":
        import ctypes
        k32 = ctypes.windll.kernel32
        k32.OpenProcess.restype = ctypes.c_void_p
        handle = k32.OpenProcess(0x1000, False, int(pid))  # PROCESS_QUERY_LIMITED_INFORMATION
        if not handle:
            return False
        try:
            codigo = ctypes.c_ulong()
            return bool(k32.GetExitCodeProcess(ctypes.c_void_p(handle), ctypes.byref(codigo))) and codigo.value == 259  # STILL_ACTIVE
        finally:
            k32.CloseHandle(ctypes.c_void_p(handle))
    try:
        os.kill(int(pid), 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


class BackgroundBackend(Backend):
    """Processo destacado com saída em `<dir>/<pid>.log` e registo `<dir>/<pid>.json` {pid, cwd, log}; o id é o PID."""
    nome = "background"
    interativo = False

    def __init__(self, estado_dir=None, popen=subprocess.Popen):
        self.dir = Path(estado_dir or ESTADO_DIR)
        self.popen = popen
        self._filhos = {}

    def abrir(self, cmd, cwd):
        if not Path(cwd).is_dir():
            raise BackendError(f"cwd inexistente: {cwd}")
        self.dir.mkdir(parents=True, exist_ok=True)
        self._limpar()
        provisorio = self.dir / f"novo-{os.getpid()}-{time.time_ns()}.log"
        extra = {} if os.name == "nt" else {"start_new_session": True}
        erro = None
        with open(provisorio, "ab") as log:
            try:
                proc = popen_sem_janela([str(c) for c in cmd], "grupo", run=self.popen, cwd=str(cwd), stdin=subprocess.DEVNULL,
                                        stdout=log, stderr=subprocess.STDOUT, close_fds=True, **extra)
            except OSError as e:
                erro = e
        if erro is not None:  # fora do `with`: no Windows o ficheiro só se apaga depois de fechado
            provisorio.unlink(missing_ok=True)
            raise BackendError(f"não consegui lançar {cmd[0]!r}: {erro}") from erro
        id_ = str(proc.pid)
        log_final = self.dir / f"{id_}.log"
        try:
            os.replace(provisorio, log_final)  # no Windows o `with` já fechou o ficheiro; o filho mantém o seu handle
        except OSError:
            log_final = provisorio
        (self.dir / f"{id_}.json").write_text(json.dumps({"pid": proc.pid, "cwd": str(cwd), "log": str(log_final), "inicio": time.time()}), encoding="utf-8")
        self._filhos[id_] = proc
        return id_

    def _registo(self, id):
        try:
            return ler_json(self.dir / f"{int(id)}.json")
        except ValueError:  # id que não é inteiro
            return None

    def _limpar(self, dias=2):
        """Apaga registos e logs de processos mortos há mais de `dias` dias."""
        limite = time.time() - dias * 86400
        for f in self.dir.glob("*.json"):
            try:
                if f.stat().st_mtime < limite and not self._vivo(f.stem):
                    reg = self._registo(f.stem) or {}
                    Path(reg.get("log", f.with_suffix(".log"))).unlink(missing_ok=True)
                    f.unlink(missing_ok=True)
            except (OSError, ValueError):
                continue

    def _vivo(self, id):
        filho = self._filhos.get(str(id))
        if filho is not None:
            return filho.poll() is None  # também recolhe o zombie
        reg = self._registo(id)
        arranque = _arranque_sistema()
        if reg and arranque and reg.get("inicio", 0) < arranque:
            return False  # registo anterior ao arranque: o PID pode ser de outro processo
        return _pid_vivo(id)

    def listar(self):
        vivos = {}
        for f in self.dir.glob("*.json") if self.dir.is_dir() else []:
            reg = self._registo(f.stem)
            if reg and self._vivo(reg["pid"]):
                vivos[str(reg["pid"])] = reg.get("cwd")
        return vivos

    def estado(self, id):
        return "vivo" if self._registo(id) and self._vivo(id) else "morto"

    def fechar(self, id):
        if self.estado(id) != "vivo":
            return False
        pid = int(id)
        if os.name == "nt":
            run_hidden(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True, text=True)
        else:
            try:
                os.killpg(os.getpgid(pid), signal.SIGTERM)
            except OSError:
                os.kill(pid, signal.SIGTERM)
        filho = self._filhos.get(str(id))
        if filho is not None:
            with contextlib.suppress(subprocess.TimeoutExpired):
                filho.wait(timeout=5)
        return True

    def ecra(self, id):
        reg = self._registo(id)
        if not reg:
            return ""
        try:
            texto = Path(reg["log"]).read_text(encoding="utf-8", errors="replace")
        except OSError:
            return ""
        return "\n".join(texto.splitlines()[-LOG_LINHAS:])


def _disponivel(nome, env, which, fixo=False):
    """True se o backend `nome` pode ser usado: o executável existe e, na deteção automática, o agente corre nele.

    Com `fixo` (nome pedido na config) basta o executável; o background não precisa de nenhum."""
    if nome == "background":
        return True
    variavel = VARIAVEIS[nome]
    return which(nome) is not None and (fixo or bool(env.get(variavel)))


def abrir_painel(backend, cmd, cwd, projeto=None):
    """`backend.abrir`; só o herdr usa o `projeto` (workspace do repo de código do projeto)."""
    if isinstance(backend, HerdrBackend):
        return backend.abrir(cmd, cwd, projeto=projeto)
    return backend.abrir(cmd, cwd)


def por_nome(nome, run=run_hidden, estado_dir=None, herdr=None):
    """Instancia o backend `nome` (sem verificar o ambiente); `herdr` = dict {maxPanesPorTab, workspacePorProjeto} de `kf config herdr`."""
    if nome == "wezterm":
        return WeztermBackend(run)
    if nome == "tmux":
        return TmuxBackend(run)
    if nome == "herdr":
        h = herdr or {}
        return HerdrBackend(run, h.get("maxPanesPorTab", MAX_PANES_TAB), h.get("workspacePorProjeto", True))
    if nome == "background":
        return BackgroundBackend(estado_dir)
    raise BackendError(f"backend desconhecido: {nome!r} (válidos: {', '.join(NOMES)})")


def escolher(config="auto", env=None, which=shutil.which, run=run_hidden, estado_dir=None, herdr=None):
    """Backend a usar ou None.

    `config` vem de `painelBackend`: um nome fixo manda (None se estiver indisponível); `auto` deteta o multiplexer
    onde o agente corre (herdr, depois WezTerm, depois tmux). O background nunca é automático: tem de ser pedido na config.
    """
    env = os.environ if env is None else env
    if config in NOMES:
        return por_nome(config, run, estado_dir, herdr) if _disponivel(config, env, which, fixo=True) else None
    for nome in VARIAVEIS:
        if _disponivel(nome, env, which):
            return por_nome(nome, run, estado_dir, herdr)
    return None


def _kf_bin():
    """Caminho do binário `kf`: PATH primeiro, senão o build do repo (release, senão debug); None se não existir."""
    caminho = shutil.which("kf")
    if caminho:
        return caminho
    raiz = Path(__file__).resolve().parents[2]
    exe = "kf.exe" if os.name == "nt" else "kf"
    for perfil in ("release", "debug"):
        local = raiz / "rust" / "target" / perfil / exe
        if local.is_file():
            return str(local)
    return None


def _kf_config(leitor, repo):
    """Valor de `kf config <leitor> --repo <dir> --json`; levanta se não há binário, rc≠0, timeout ou JSON inválido."""
    caminho = _kf_bin()
    if caminho is None:
        raise FileNotFoundError("kf não está no PATH nem em rust/target/")
    resultado = subprocess.run([caminho, "config", leitor, "--repo", str(repo), "--json"],
                               capture_output=True, text=True, timeout=10, check=True)
    return json.loads(resultado.stdout)["valor"]


def config_efetiva(backend="auto", repo=None):
    """Nome a passar a `escolher`/`falta`: um `--backend` explícito manda; `auto` ou vazio usa `painelBackend` da config do repo (via `kf config`)."""
    if backend and backend != "auto":
        return backend
    try:
        return _kf_config("painel_backend", repo or Path.cwd())
    except Exception:  # noqa: BLE001 - sem kf ou config ilegível: deteção automática
        return "auto"


def escolher_por_config(backend="auto", repo=None, **kw):
    """`escolher` com a config efetiva e as opções do herdr do repo (o ponto único para scripts com `--backend`)."""
    try:
        herdr = _kf_config("herdr", repo or Path.cwd())
    except Exception:  # noqa: BLE001 - sem kf ou config ilegível: sem opções de herdr
        herdr = None
    return escolher(config_efetiva(backend, repo), herdr=herdr, **kw)


def falta(config="auto", env=None, which=shutil.which):
    """Mensagem de uma linha: o que falta para haver backend (para o aviso do fallback sequencial)."""
    env = os.environ if env is None else env
    if config in VARIAVEIS:
        return f"painelBackend={config} mas o executável `{config}` não está no PATH"
    return ("sem backend de painéis: correr dentro do herdr, do WezTerm ou de uma sessão tmux, ou pôr "
            '`"painelBackend": "background"` no kaizen.config.json (processos sem terminal gráfico)')
