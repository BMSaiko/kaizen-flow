# ADR 0013: `kaizen_engine.py` apagado (emenda aos ADR 0008 e 0009)

Estado: aceite (2026-12-08, autorização explícita do BMS no SP `kaizenflow-port-rust-engine-callers-handoff-remocao-2026-12-05`, «o mais completo e correto, full rust no py»).

## Decisão
- `kaizen_engine.py` foi apagado com `test_kaizen_engine.py`. A sua API já tinha porta completa no `kf engine` (crate `kf-engine`: `frontmatter`, `frontmatter-lines`, `campos`, `bloco`, `seccao`, `list`, `permitir`, `rewrite`, `autorizacoes`, `precisa`, `relocate`); o contrato fica congelado em `core/scripts/test_kf_engine_golden.py` + `core/scripts/fixtures/golden-kf-engine/` (118 casos, `{rc, stdout, ficheiros}` gerados com o Python vivo e verificados caso a caso contra `kf engine --json` antes de congelar).
- `test_kf_engine_paridade.py` (paridade `.py` vs `kf`) foi apagado com o motor: sem Python não há dois lados a comparar, e a cobertura de caso passa para os golden. Entrada justificada em `core/scripts/testes_aposentados.txt`; EC-013 repontado para `test_kaizen_loader.py::test_erro_no_modulo_nao_deixa_nome_registado`.
- `doc_ops.py` foi apagado: sem importadores no repo nem no vault, já coberto por `rust/kf-doc` (`kf doc-list`/`kf doc-move`) e `kf-vault::cmd::doc_ops` (`relocate`).
- O carregador dinâmico (`load`, `load_path`, `_pastas_irmaos`) saiu antes para `kaizen_loader.py`, que **fica em Python**: é um importador de módulos `.py` irmãos e não tem porta Rust possível (ADR 0009 §3).
- Os consumidores do vault migraram na mesma vaga: `from kaizen_engine import load_path` → `from kaizen_loader import load_path`; `health.py` e `test_e2e_kaizen_sp.py` passaram para `kf engine frontmatter`/`precisa`. Sem shim de compatibilidade.

## Porquê
- O ADR 0009 §2 justificava manter o motor Python pelo caminho quente (~0,02 ms in-process vs ~1,3 ms por chamada `kf engine`, mediana de 100 chamadas em `rust/kf/tests/engine_latency.rs`, orçamento ≤ 5 ms). A medição continua abaixo do gatilho de 5 ms e o motor passou a ter um só dono: com os callers fora dele, a duplicação py↔rust deixou de pagar-se.
- Uma biblioteca partilhada entre o repo e o vault é uma fronteira: enquanto os dois lados existiam, qualquer mudança de API partia 39 scripts do vault sem teste no repo que o apanhasse.
- O precedente já estava aberto pelo ADR 0011 (`kaizen_engine.py` deixa de ser «fica em Python» como destino final, sai por fatias): este ADR fecha a última fatia.

## Consequências
- `docs/rust-migracao.md`: `kaizen_engine.py` e `doc_ops.py` passam a `rust` (sha `-`, precedente `handoff.py`/`handoff_resume.py`); `python_legado.txt` e `strict_modules.txt` perdem as duas linhas.
- `core/scripts/python_portado.txt` não lista ficheiros apagados (`test_portado_coerente` exige que o `.py` exista em `core/scripts`): a remoção fica registada em `testes_aposentados.txt` e na tabela de `docs/rust-migracao.md`.
- `docs/contratos-orquestracao.md` e `CONTRIBUTING.md`: as referências ao motor passam ao `kf engine`/`kaizen_loader`; `architecture.svg` regenerado.
- O ADR 0009 e o 0011 não são reescritos (históricos): a emenda é esta entrada.
- `kaizen_loader.py` é agora o único ponto de import partilhado em `core/scripts`; `test_kaizen_loader.py::test_motor_apagado_sem_importadores` nega a existência do motor e a ausência de importadores.

## Rever quando
- Alguém propor reimplementar `load`/`load_path` em Rust: só faz sentido quando `core/scripts` deixar de ter módulos `.py` irmãos a carregar (SP `kaizenflow-sb-scripts-to-rust-2026-12-06`).
- Um golden falhar depois de uma mudança no `kf engine`: é o contrato a morder — ou se aceita a mudança de saída e regeneram-se os golden, ou a mudança é regressão.
