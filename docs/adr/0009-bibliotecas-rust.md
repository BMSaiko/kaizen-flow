# ADR 0009: bibliotecas Python: API completa em Rust, módulos in-process mantidos

**Estado:** aceite (2026-11-29) · **Substituído por [ADR 0014](0014-tudo-para-rust.md)** (2026-12-10: a exceção de caminho quente fica revogada; texto original intacto) · **Emenda:** [ADR 0008](0008-bibliotecas.md) · **Contexto:** SP `kaizenflow-bibliotecas-2026-11-29` (programa `kaizenflow-rust-completa-2026-11-29`: migração completa pedida pelo BMS).

## Medição (mediana de 20, binário `kf` release, fixtures `core/scripts/fixtures/bibliotecas`)
| Chamada | Processo `kf` | In-process (`json.load`, piso) | Razão |
|---|---|---|---|
| `kf config all` | 2,0 ms | — | — |
| `kf modelos list` | 1,5 ms | 0,02 ms | ~70× |
| `kf disco dono` | 1,6 ms | — | — |

A latência por chamada fica abaixo do gatilho de 5 ms do plano, mas é ~70-100× a de uma chamada in-process.

## Decisão
1. **Completar o lado Rust** (API pública por função, com casos de paridade Python vs `kf`): `kf-modelos` (`pi_cmd`, `endpoint_env`, `contexto_efetivo`), `kf-config`, `kf-disco` (+ concorrência cruzada) e um crate novo `kf-engine` para as funções puras de `kaizen_engine`/`sp_indice` (`parse_frontmatter`, `parse_list`, `rewrite_fields`, `parse_permitir`, listagem).
2. **Não converter os módulos em shim de processo** onde há caminho quente (`bloqueio`, `guardar`, `LockSp` com heartbeat, leitores de config em ciclo, 30 importadores de `kaizen_engine`): ficam `python` em `docs/rust-migracao.md`, com a razão.
3. **Ficam Python por natureza:** `kaizen_engine.load` (devolve módulos `importlib`), `relocate`/`autorizacoes` (`git` + `kaizen_config`) e a cache em memória de `sp_indice` (só tem sentido por processo).
4. Só se marca `rust` + sha256 uma biblioteca (ou o seu `__main__`) com paridade de API provada **e** sem importadores em caminho quente.

## Riscos
- Paridade falsa (precedente: `modelos`): um caso por função pública; função sem caso = não marcar.
- Locks Python × Rust: teste multi-processo (≥4 processos cruzados), repetido 3×.
- Congelar scripts em evolução: só marcar quando estável.

## Rever quando
Houver consumidor frio por argv, ou a medição passar o gatilho de 5 ms por chamada.
