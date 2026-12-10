# ADR 0008: bibliotecas `kaizen_config`, `modelos`, `sp_disco`: ficam em Python

> **Emendado pelo [ADR 0009](0009-bibliotecas-rust.md)** (2026-11-29): API completa em Rust, medição renovada; módulos in-process mantidos.

**Estado:** aceite (2026-11-29) · **Substituído por [ADR 0014](0014-tudo-para-rust.md)** (2026-12-10: a exceção de caminho quente fica revogada; texto original intacto) · **Contexto:** SP `kaizenflow-rust-remocao-py-bibliotecas-2026-11-28`, fecho da frente das bibliotecas do programa de migração por fronteira de processo (filho de `kaizenflow-rust-migracao-2026-11-27`, decisão final em `docs/rust-migracao-relatorio.md`).

## Decisão
**Ficam em Python** (estado `python` em `docs/rust-migracao.md`). Nada feito nesta frente: **não** marcadas `rust`, **não** convertidas em shim do dispatcher, **não** apagadas. Os crates `kf-config`, `kf-modelos` e `kf-disco` (1451 loc) continuam a servir os comandos `kf` e a fronteira CLI documentada; o `.py` continua a implementação dos importadores Python.

## Critérios
| Critério | Avaliação |
|---|---|
| Scripts | `kaizen_config.py` (232 loc, 13 importadores + 6 testes), `modelos.py` (343, 10 + 1), `sp_disco.py` (305, 8 + 6). |
| Paridade | Só na fronteira CLI acordada (`core/scripts/fixtures/bibliotecas/SCHEMA.md`): `kf config all` (5 casos), `kf modelos all` (2), `kf disco dono` (5), `guardar` com bytes idênticos e concorrência cruzada Python × Rust (`core/scripts/test_bibliotecas_contrato.py`). A **API do módulo não está coberta**: `pi_cmd`, `endpoint_env` e `contexto_efetivo` de `modelos.py` não têm equivalente em `kf-modelos` — o `.py` cresceu desde o porte (280 → 343 loc) e a paridade de módulo é falsa hoje. |
| Caminho quente | `bloqueio`/`guardar`/`ler_json`/`LockSp` (heartbeat em thread) e os leitores de config são chamados várias vezes por processo; cada delegação seria um processo `kf` (~2,0 ms de arranque, mediana de 20) contra uma chamada in-process (~µs). Decisão já registada no SP `kaizenflow-rust-bibliotecas-2026-11-27`. |
| Custo do shim/remoção | Shim do dispatcher = um processo por chamada em ~31 módulos importadores; apagar = partir esses importadores e os 13 testes que os exercitam. |
| Autorização | A decisão final do programa (`docs/rust-migracao-relatorio.md`, §Em aberto) deixa a remoção dos `.py` portados ao BMS e **não autoriza nenhuma remoção**. Sem autorização, nada é apagado. |

## Porquê
Marcar `rust` congela o `.py` (política: «`rust`: não editar o `.py`; corrigir no Rust») e exige sha256 fixo — aplicado a um módulo que é a implementação viva e incompleta do lado Rust, isso congela desenvolvimento Python sem ganhar nada em troca. O shim viola a premissa do programa: a fronteira é o **processo**, e uma biblioteca importada 31 vezes não é um processo. A remoção precisa de autorização que o fecho do programa não deu.

## Consequências
- A tabela de `docs/rust-migracao.md` mantém `python` nas três linhas, agora com nota a dizer porquê e o que delega (`KF_RS=modelos`, só `cli_args`).
- `strict_modules.txt` fica como está (nada foi removido).
- Nenhum `.py` portado é removido por SP futuro sem decisão explícita do BMS; o SP `kaizenflow-rust-remocao-py-bibliotecas-2026-11-28` fecha sem PR de remoção.
- Os crates mantêm-se: são a implementação dos comandos `kf` (`kf sp-prova` usa `kf_config`, por exemplo) e a paridade de contrato continua a ser verificada pelos 12 casos.

## Rever quando
- A API completa dos três módulos passar a ter equivalente Rust e os consumidores Python saírem do caminho quente, ou
- o BMS autorizar explicitamente a remoção de um `.py` portado, ou
- aparecer um consumidor frio (CLI, sem ciclo) a chamar estas funções por argv — caso em que a delegação por `KF_RS` se alarga sem shim do módulo inteiro.
