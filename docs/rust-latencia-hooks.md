# Latência dos hooks: `.py` vs `kf` (baseline)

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

## Reproduzir

```
python -I core/scripts/kf-bench.py -n 100 "py=python -I core/scripts/da-stop.py sp.md --passo 1 --causa x --tentativas 1" "kf=rust/target/release/kf da-stop sp.md --passo 1 --causa x --tentativas 1"
```
