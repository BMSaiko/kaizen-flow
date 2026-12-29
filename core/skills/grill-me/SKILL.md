---
name: grill-me
description: Entrevista o user para afinar um plano ou design até haver entendimento partilhado e sai com a lista de decisões. Usar na fase preparar do michi ou quando pedem «grill me» ou «afina o plano».
version: 2.1.0
---
# Grill-me

Entrevista inline (sem skill separada): mapear o plano como **árvore de decisão**, perguntar por **rondas**, sair com **decisões** prontas para o SP. Casos, cenários, Atlas e pitfalls: `references/casos.md`, `references/atlas.md`.

## 1. Semente (antes da 1ª ronda)

A semente (mensagem do user, descrição do card, bloco do plano) é pré-requisito. Vazia, só espaços, `TBD`, `???`, `...`, `<descreve ...>` ou só o esqueleto do template: **parar**, sem ronda nem bloco Q1/Q2. Uma linha com o bloqueio exato e o que colar (2-5 linhas). No chat: plano na mesma mensagem = semente real, avançar. No Atlas: nota de bloqueio (`references/atlas.md`). Construir perguntas sobre intenção assumida é alucinação com verniz socrático.

## 2. Factos são teus

Antes de perguntar, resolver com `Read`/`Grep`/`Glob`/`Bash`/`WebSearch` o que o código, o vault ou a web dizem. Só vão ao user as **decisões** e o contexto que não observas («tens acesso a X?»). Exploração em curso só atrasa as perguntas a jusante: perguntar já o resto.

## 3. Rondas

- **Fronteira** = decisões cujos pré-requisitos estão fechados. Perguntar a fronteira numa ronda, máx. 4 perguntas (as que mais desbloqueiam); sem fronteira limpa, 1 pergunta só.
- Chat interativo: pergunta ao utilizador com `kf perguntar` (protocolo e adaptador: `michi/references/michi-perguntas.md`), uma ronda de cada vez; pergunta autossuficiente; 2-4 opções com a recomendada **primeiro** e a razão; resposta livre sempre aceite (nunca criar opção «Outro»). Pergunta aberta: propor 2-3 candidatos concretos. Headless/Atlas: formato de texto de `references/atlas.md`.
- Toda a pergunta leva recomendação. Nunca «o que achas?».
- As respostas remodelam a árvore: recalcular a fronteira. Pergunta que depende de outra ainda aberta nesta ronda pertence à seguinte; pergunta já feita ou fechada: largar.
- Contestação: no máximo 1 pergunta de contestação por ronda, só sobre critérios de sucesso e limites (ver §5); nunca em rajada.
- Mudança em bloco (rename/refactor/rebrand): a Ronda 1 é o **âmbito** (`references/casos.md`).
- Não propor UI **nova** que o user não pediu: se um campo ou fluxo existente cobre o caso, apontá-lo.
- Mínimo de rondas e `skip grill`: `michi/references/michi-skip-grill-play.md` (skip) e `michi-pitfalls.md` §3; honrar, não reescrever aqui.

## 4. Ronda de cenários

Com o objetivo e o âmbito fechados, há sempre uma ronda de use cases, casos limite, erros e requisitos. És tu que os levantas, o user só decide: nunca perguntar «que edge cases há?».

- Percorrer `references/cenarios.md` contra o pedido e o código; apresentar só o que se aplica a este caso.
- Uma única lista numerada, máx. 8 linhas por impacto (SP simples ou `--quick`: 2-3), cada linha com tipo, cenário com o resultado esperado e `entra` ou `fora` com a razão. Dizer quantos ficaram por mostrar.
- Pergunta única: aceitar as recomendações (primeira opção) ou ajustar pelo número («tira o 3», «o 5 fica para depois»).
- Aceite: vai para `## Decisões` com o teste ou gate que o prova. Recusado: `Fora de âmbito:`, e não volta a ser perguntado neste SP.
- `skip grill`: não perguntar; os `entra` ficam como `Assunção:`.

## 5. Paragem: «alinhado»

Parar quando a fronteira está vazia, a ronda de cenários foi respondida **e** estão fechados os cinco pontos: **quê** (resultado), **porquê** (motivo), **forma** (abordagem), **limites** (âmbito, fora de âmbito, invariantes) e **prova** (como se verifica). Sexto ponto, **Definition of Ready**: um **gate executável** (comando que prova o resultado). Faltando algum dos seis, o SP não passa ao DP: listar o que falta e voltar à ronda. Incerteza técnica de viabilidade: marcar `spike: incerto` no SP (`michi/references/michi-spike.md`). Cada critério de sucesso exige dono e porquê («quem pede isto e por quê?») e a pergunta «e se não existisse?»; critério sem dono nem porquê = proposta de apagar (`references/casos.md`). Sinal do user («ok», «basta», «go») também pára, mas o que ficou aberto vai para `Assunções` em vez de bloquear. `skip grill`: sem contestação; o que ficou por contestar vai para `Assunções`. Nada assumido em silêncio; não agir antes de o user confirmar.

## 6. Saída: decisões

Terminar com a lista de decisões, uma linha cada, afirmativas e com o porquê, pronta para colar em `## Decisões` do SP ou para o `kf sp-new --decisao "<texto>"` (repetível; o script gera `- <texto>`):

```
- Flag `--json` em `kf sp-list`: só leitura, sem alterar o formato de texto (retrocompatível)
- Fora de âmbito: ordenação nova; prova: output parseável por `python -m json.tool`
- Assunção: sem dependências novas
```

Sem pergunta pendente na lista; o que ficou por decidir fica como `Assunção:` ou `Fora de âmbito:`.
