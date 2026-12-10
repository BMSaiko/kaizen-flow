#!/usr/bin/env python3
"""Log estruturado (JSONL) das falhas dos scripts do kf.

Uso nos scripts (no fim do ficheiro):
    sys.path.insert(0, str(HERE)); import kf_errlog
    if __name__ == "__main__":
        sys.exit(kf_errlog.executar("sp-move", main))

Cada falha (exceção ou rc != 0) vira uma linha JSON: ts, script, args, tipo, mensagem,
branch, rc (+ contexto, + ec quando há código EC-NNN). Best effort: falhar a gravar nunca
parte o script, e a mensagem, o stdout e o rc do script não mudam. Nunca grava valores de segredos.
Exceção não tratada: sai no formato de `kf_erros` (EC-009, rc 1, sem stack); `KF_DEBUG=1`
ou `--debug` nos argumentos re-levanta a exceção (stack completo).

Local: $KF_ERRLOG, senão %LOCALAPPDATA%\\kaizen-flow\\errors.jsonl, senão
~/.kaizen-flow/errors.jsonl (fora do git). Rotação a 1 MiB (errors.jsonl.1).

Uso: módulo; `sys.exit(kf_errlog.executar("script", main))` no fim de cada script
rc: propaga o rc do script envolvido
"""
import json
from collections.abc import Callable
import os
import re
from pathlib import Path as _P
import sys as _s
_s.path.insert(0, str(_P(__import__("os").path.abspath(__file__)).parent))
from painel_backend import run_hidden  # noqa: E402
import kf_erros  # noqa: E402
import sys
from datetime import datetime, timezone
from pathlib import Path

MAX_BYTES = 1024 * 1024
MAX_MSG = 500
MAX_ARG = 200
REDACTED = "***"

_CREDENTIAL_NAME = re.compile(r"token|secret|passw|api[-_]?key|auth", re.I)
_SECRET_NAME = re.compile(r"(token|secret|passw|pwd|api[-_]?key|auth|credential|cookie|private)", re.I)
_SECRET_VALUE = re.compile(
    r"(sk-[A-Za-z0-9_-]{8,}|gh[pousr]_[A-Za-z0-9]{16,}|xox[abp]-[A-Za-z0-9-]{8,}|AKIA[0-9A-Z]{12,}"
    r"|eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}|-----BEGIN [A-Z ]*PRIVATE KEY-----)"
)
_SENSITIVE_FILE = re.compile(r"(^|[\\/])(\.env(\..*)?|.*\.(key|pem|p12|pfx)|id_rsa.*|secrets\..*|\.secrets.*)$", re.I)


def caminho_log():
    env = os.environ.get("KF_ERRLOG")
    if env:
        return Path(env)
    base = os.environ.get("LOCALAPPDATA")
    if base:
        return Path(base) / "kaizen-flow" / "errors.jsonl"
    return Path.home() / ".kaizen-flow" / "errors.jsonl"


def _limpar_texto(texto, limite):
    texto = _SECRET_VALUE.sub(REDACTED, str(texto))
    texto = re.sub(r"\b([A-Za-z0-9_]+)=\S+", lambda m: m.group(1) + "=" + REDACTED if _CREDENTIAL_NAME.search(m.group(1)) else m.group(0), texto)
    return texto if len(texto) <= limite else texto[:limite] + "…"


def filtrar_args(argv):
    """Cópia de `argv` sem valores de segredos (flags sensíveis, KEY=valor, tokens, ficheiros .env/chaves)."""
    out = []
    esconder_proximo = False
    for a in argv:
        a = str(a)
        if esconder_proximo:
            out.append(REDACTED)
            esconder_proximo = False
            continue
        if _SENSITIVE_FILE.search(a):
            out.append(REDACTED)
            continue
        if a.startswith("-") and "=" in a:
            nome = a.partition("=")[0]
            out.append(f"{nome}={REDACTED}" if _SECRET_NAME.search(nome) else _limpar_texto(a, MAX_ARG))
            continue
        if a.startswith("-") and _SECRET_NAME.search(a):
            out.append(a)
            esconder_proximo = True
            continue
        out.append(_limpar_texto(a, MAX_ARG))
    return out


def _branch():
    try:
        r = run_hidden(
            ["git", "rev-parse", "--abbrev-ref", "HEAD"], capture_output=True, text=True, timeout=2
        )
        return r.stdout.strip() if r.returncode == 0 else ""
    except Exception:
        return ""


def _rodar(path):
    try:
        if path.exists() and path.stat().st_size >= MAX_BYTES:
            os.replace(path, path.with_name(path.name + ".1"))
    except Exception:
        pass


def registar(script, erro, contexto=None, rc=None, args=None, ec=None):
    """Grava uma linha no log (com `ec`, ou o 1.º EC-NNN da mensagem). Devolve True se gravou; nunca levanta."""
    try:
        if isinstance(erro, BaseException):
            tipo, mensagem = type(erro).__name__, str(erro)
        else:
            tipo, mensagem = "mensagem", str(erro)
        linha = {
            "ts": datetime.now(timezone.utc).isoformat(timespec="seconds"),
            "script": str(script),
            "args": filtrar_args(sys.argv[1:] if args is None else args),
            "tipo": tipo,
            "mensagem": _limpar_texto(mensagem, MAX_MSG),
            "branch": _branch(),
            "rc": rc,
        }
        ec = ec or next(iter(kf_erros.ecs_em(mensagem)), None)
        if ec:
            linha["ec"] = ec
        if contexto:
            linha["contexto"] = _limpar_texto(contexto, MAX_MSG)
        path = caminho_log()
        path.parent.mkdir(parents=True, exist_ok=True)
        _rodar(path)
        with open(path, "a", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(linha, ensure_ascii=False) + "\n")
        return True
    except Exception:
        return False


class _Tee:
    """Passa tudo ao stream real e guarda a cauda, para usar como mensagem."""

    def __init__(self, real):
        self.real = real
        self.cauda = ""

    def write(self, s):
        self.cauda = (self.cauda + str(s))[-2000:]
        return self.real.write(s)

    def __getattr__(self, nome):
        return getattr(self.real, nome)


def _ultima_linha(texto):
    linhas = [l.strip() for l in texto.splitlines() if l.strip()]
    return linhas[-1] if linhas else ""


def _msg_inesperado(script, e, gravou):
    detalhe = _limpar_texto(f"{type(e).__name__}: {e}", 200)
    estado = (f"nada foi desfeito; detalhe gravado em {caminho_log()}" if gravou
              else "nada foi desfeito; log de erros não gravado (pasta sem escrita)")
    return kf_erros.erro(kf_erros.EC_INESPERADO, f"{script} falhou com um erro inesperado ({detalhe})",
                         "exceção não tratada no script", estado,
                         "repetir com `KF_DEBUG=1` para ver o stack e reportar com a linha do log")


def executar(script: str, main: Callable[[], int | None], argv: list[str] | None = None) -> int | None:
    """Corre `main()` (lê `sys.argv`; `argv` só serve para o log) com stdout/stderr em UTF-8 e regista exceções e rc != 0 sem mudar o resultado (re-raise, mesmo rc)."""
    for stream in (sys.stdout, sys.stderr):  # pipe no Windows: sem isto os acentos saem em cp1252
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    real = sys.stderr
    tee = _Tee(real)
    sys.stderr = tee
    args = sys.argv[1:] if argv is None else argv
    try:
        rc = main()
    except SystemExit as e:
        code = e.code
        if code not in (None, 0):
            msg = code if isinstance(code, str) else _ultima_linha(tee.cauda)
            registar(script, msg or f"SystemExit({code})", rc=code if isinstance(code, int) else 1, args=args)
        raise
    except Exception as e:
        sys.stderr = real
        gravou = registar(script, e, rc=1, args=args, ec=kf_erros.EC_INESPERADO)
        if os.environ.get("KF_DEBUG") or "--debug" in [str(a) for a in args]:
            raise
        print(_msg_inesperado(script, e, gravou), file=real)
        raise SystemExit(1) from None
    finally:
        sys.stderr = real
    if rc not in (None, 0):
        registar(script, _ultima_linha(tee.cauda) or f"rc={rc}", rc=rc, args=args)
    return rc
