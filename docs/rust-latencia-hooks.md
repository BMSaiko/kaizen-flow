# Latência dos hooks: `.py` vs `kf` (baseline)

> Histórico: o python-zero (SP `kaizenflow-nativo-python-zero-2026-11-29`) removeu todos os `.py`; a seleção por `KF_RS` descrita abaixo já não existe — os hooks chamam `kf` direto.

Medido com `core/scripts/kf-bench.py` (N=100, 3 de aquecimento, mediana e p95 em ms, wall time do processo, Linux, Python 3.1x, `kf` em release).

## Baseline (antes de ligar o Rust)

| Comando | p50 | p95 | Nota |
|---|---:|---:|---|
| `python -I da-stop.py` | 86,8 | 98,8 | CLI da DA, não hook de turno |
| `kf da-stop` | 1,4 | 2,2 | ~60× mais rápido |
| `python -I context-guard.py` (stdin `{}`) | 50,1 | 58,2 | hook por tool call (3 eventos) |
| `node -e 0` (arranque vazio) | 51,7 | 60,3 | piso do dispatcher `bin/kf-dispatch.js` |

## Decisão para a ligação por `KF_RS`

- Passar pelo dispatcher Node (`kf-dispatch.js`) custa no mínimo o arranque do Node (~52 ms): igual ao `context-guard.py` inteiro. **Os hooks de turno não devem usar o dispatcher.**
- O ganho só existe se o hook chamar o binário `kf` diretamente (~1-2 ms). A seleção `.py`/`kf` por `KF_RS` faz-se no próprio comando do hook (`sh`, sem Node).

## Depois (ligado por `KF_RS`)

| Comando | p50 | p95 |
|---|---:|---:|
| `python -I context-guard.py` (PostToolUse, ~10K tokens) | 66,0 | 77,7 |
| `kf context-guard` | 1,6 | 2,4 |

~40× mais rápido, com 28 casos de paridade verdes (`test_kf_context_guard_parity.py`).

Comando do hook (opt-in, `.py` como fallback; sem Node):

```
if [ "$KF_RS" = 1 ] && command -v kf >/dev/null 2>&1; then exec kf context-guard; else exec python -I "$CLAUDE_PROJECT_DIR/scripts/context-guard.py"; fi
```

`tab-title` está em `kf tab-title`.

## Reproduzir

```
python -I core/scripts/kf-bench.py -n 100 "py=python -I core/scripts/da-stop.py sp.md --passo 1 --causa x --tentativas 1" "kf=rust/target/release/kf da-stop sp.md --passo 1 --causa x --tentativas 1"
```
