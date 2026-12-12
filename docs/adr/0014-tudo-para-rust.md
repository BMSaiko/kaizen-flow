# ADR 0014: tudo migra para Rust (emenda aos ADR 0008 e 0009)

**Estado:** aceite (2026-12-10) · **Substitui:** a exceção de caminho quente do [ADR 0008](0008-bibliotecas.md) e do [ADR 0009](0009-bibliotecas-rust.md) (textos originais intactos, marcados «Substituído por 0014») · **Contexto:** SP `kaizenflow-rust-adr-emenda-2026-11-30` (programa-mãe `kaizenflow-rust-nativo-2026-11-29`, meta `kaizenflow-nativo-python-zero-2026-11-29`).

## Contexto
Os ADR 0008/0009 mantiveram bibliotecas e módulos em Python por uma única razão: **caminho quente**. Uma delegação por processo `kf` custa ~1,5-2,0 ms de arranque (mediana de 20, ADR 0009) contra ~µs de uma chamada in-process, e havia 30+ importadores Python a chamar essas funções várias vezes por processo. O argumento só se sustenta **enquanto os consumidores forem Python**.

Desde 2026-11-30 os consumidores mudaram de lado:

- Os hooks e adapters chamam `kf` diretamente, sem shim nem fallback (remoção do `kf_shim`, 2026-12-05).
- `kaizen_engine.py` foi portado e apagado (`kf engine`, crate `kf-engine`, ADR 0013); os 30 importadores que sustentavam o argumento do ADR 0009 deixaram de existir como Python.
- O ciclo de vida dos SPs (`sp-estado`, `sp-move`, `sp-resume`, `sp-journal`, `sp-handoff`, `sp-fechar`, …) está em Rust (`kf-sp`, `kf-orq`, `kf-vault`).
- A medição em [`docs/rust-latencia-hooks.md`](../rust-latencia-hooks.md) mostra o lado errado da fronteira: `kf da-stop` p50 1,4 ms contra 86,8 ms do `.py`; `kf context-guard` p50 1,6 ms contra 66,0 ms do hook Python. Para qualquer coisa que arranque um processo, o Rust já é mais rápido que o Python; o «caminho quente» só protegia chamadas in-process **de Python para Python**.
- O BMS autorizou explicitamente «o mais completo e correto, full rust no py» (2026-12-08, registado no ADR 0013), e a regra «todo o código novo do kf é Rust» já vale em `docs/rust-migracao.md`.

Com os consumidores também em Rust, o argumento de caminho quente cai: não resta importador Python em ciclo a chamar estas bibliotecas.

## Decisão
1. **A exceção de caminho quente dos ADR 0008/0009 fica revogada.** Nenhum módulo fica em Python «para sempre» por ser chamado em ciclo.
2. **Tudo migra para Rust.** Cada linha `python` em `docs/rust-migracao.md` é transitória: ou «a portar» com SP dono, ou «remover» quando os consumidores já não a usam. Os donos são os SPs do programa: `kaizenflow-rust-libs-quentes-2026-11-30`, `kaizenflow-rust-ciclo-sp-2026-11-30`, `kaizenflow-rust-paineis-handoff-2026-11-30`, `kaizenflow-rust-ferramentas-2026-11-30`, `kaizenflow-rust-fora-de-scripts-2026-11-30`.
3. **A fronteira de processo mantém-se** (nunca PyO3/FFI, nunca branch longa) e a paridade continua a ser provada antes de marcar `rust` na tabela — este ADR não marca nada como `rust`.
4. **Única exceção remanescente: o que é impossível por natureza.** O carregador dinâmico `kaizen_loader.py` (`importlib` de `.py` irmãos) não tem porta Rust possível e fica até os seus consumidores saírem (ADR 0013). Ferramentas de medição (`kf-bench`, `kf_rust_latencia`, `kf_rust_metricas`) são Python por serem o instrumento que mede a migração; saem quando a migração acabar.
5. **Orçamento de latência:** qualquer porta Rust de comando chamado em ciclo fica dentro do orçamento ≤ 5 ms por chamada (mediana, binário release), como no ADR 0011 e em `rust/kf/tests/engine_latency.rs`.

## Consequências
- 0008 e 0009 ficam no histórico marcados «Substituído por 0014», texto intacto; a regra de «Rever quando» deles deixa de ter objeto.
- As notas «fica em Python (ADR 0008/0009)» em `docs/rust-migracao.md` passam a «a portar — SP <dono>»; o teste `core/scripts/test_rust_migracao.py` continua a validar a tabela (cobertura nos dois sentidos, `rust` congelado por sha256, `python` só fora de `python_legado.txt` para código novo).
- `kaizen_config`, `modelos`, `sp_disco`, `kf_errlog`, `kf_erros`, `avisos_caixa` e as famílias de painéis/handoff deixam de ter estado final `python`: cada uma tem SP dono de porte ou remoção.
- A meta «zero `.py`» (`kaizenflow-nativo-python-zero-2026-11-29`) passa a ter um fundamento documental único, sem notas contraditórias na tabela.

## Emenda (2026-12-13, python-zero)

SP `kaizenflow-nativo-python-zero-2026-11-29` executa a meta deste ADR: todos os `.py` do repo foram removidos e a política passa a **zero `.py`** (guarda `kf-quality::rust_migracao`; tabela `docs/rust-migracao.md` fica histórica, só `rust` vale). A «única exceção remanescente» da Decisão 4 cumpriu-se: `kaizen_loader.py` saiu com os seus consumidores (o vault ficou dono de `kaizen_loader.py`, `painel_backend.py` mínimos e `conftest.py`, fora do repo) e as ferramentas de medição (`kf-bench.py`, `kf_rust_latencia.py`; `kf_rust_metricas.py` já tinha saído) foram removidas quando a migração acabou, como a Decisão 4 previa. O CI passa a correr só `cargo`.

## Rever quando
Aparecer um consumidor **em Rust** que precise de latência in-process real (µs) que a fronteira de processo não dá — caso em que a decisão é reabrir como nova (crate partilhado in-process, não shim), não como restauro da exceção dos ADR 0008/0009.
