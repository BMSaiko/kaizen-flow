# michi: detalhe das fases 1, 3 e 5

Ler a fase em que se está a entrar.

## Fase 2: Grill

1. `/grill-me <projeto> + ideia`: alinhar o que se constrói, porquê e a forma geral, até os dois lados concordarem; o resto do ciclo assenta nisto.
   - **Super Prompt de 8 secções como input:** grill e DR já estão feitos; começar no DP (ou na DA com «go to DA»). As 8 secções são contrato: não voltar a perguntar factos das secções 2-5; se for preciso, o SP estava incompleto e o user deve sabê-lo.
   - **Ordem:** o DR corre antes do grill por defeito, para as perguntas partirem do que o projeto tem. `/michi skip dr` ou `/michi grill` dá a ordem antiga; sem DR, o grill pode pedir um DR mínimo (um ficheiro lido ou um símbolo mapeado por área tocada).

## Fase 3: DP (TDD)

3. `/dp <objetivo da fase 2 + achados da fase 1>`: assunções, 3-7 fases (o quê, âmbito, done-when), riscos e fora de âmbito, até ao sign-off. Cada fase é um ciclo TDD em forma de plano:
   - **Seams:** as interfaces públicas que a fase testa, confirmadas com o user antes de escrever a fase.
   - **Red:** o teste que falha e prova a lacuna; comportamento, não implementação; valor esperado de um literal ou da spec.
   - **Green:** o código mínimo que o faz passar (YAGNI); mocks só nas fronteiras do sistema (APIs externas, tempo, FS), nunca nas próprias classes.
   - **Tautologia:** o teste tem de poder falhar por uma razão visível ao user; senão, reescrever.
   - **Tabela de auditoria:** `phase | existe hoje | muda depois | redundant?` por fase; `redundant=yes` sai do plano, porque duplica estado que já vive noutro sítio.
   - **Pattern-fit:** antes do sign-off, nomear o padrão (`references/michi-patterns.md`) com a pergunta «que padrão encaixa e porquê?».
   - **Refactor** não faz parte do ciclo: vive no review.

## Fase 5: Gates e prova de done

Detalhe em `michi-gates.md` §Fase 5.
