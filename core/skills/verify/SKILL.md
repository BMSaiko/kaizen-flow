---
name: verify
description: "Constrói o projeto, usa a alteração como utilizador, tenta parti-la e julga se é fácil de usar. Usar com «/verify» ou «/dogfood», na fase fechar do michi, antes do ship de uma alteração de comportamento ou ao entregar uma ferramenta, comando, skill, ecrã ou doc."
version: 2.0.0
---
# verify

Os testes e a revisão do diff não provam que o produto funciona quando é usado. Aqui corre-se o produto para o partir; depois julga-se se é fácil de usar (§Dogfood).

## Fluxo

1. **Alvo:** ler o diff e listar o comportamento que muda. Sem mudança de comportamento (só docs ou testes) = dizê-lo e parar.
2. **Construir e arrancar:** com `verify` do `kaizen.config.json` do projeto (`{"build": "…", "run": "…", "cwd": "…"}`, tudo opcional). Sem essa chave, deduzir das docs e do manifesto (`Cargo.toml`, `package.json`, `pyproject.toml`) e dizer o que se assumiu. Se não construir ou não arrancar: mostrar o erro e parar.
3. **Isolar** antes de atacar: `HOME`, pastas de dados e repos temporários, portas próprias, dados de teste. Nunca produção, contas reais, envios externos nem migrations. Sem forma de isolar um ataque = não o correr e dizê-lo.
4. **Usar:** o caminho normal do utilizador, primeiro.
5. **Partir:** escolher os ataques que fazem sentido para a alteração.

| Tipo | Ataques |
|---|---|
| todos | entrada vazia, estranha ou enorme; a mesma ação duas vezes; duas ao mesmo tempo; interromper a meio e retomar; opção ou funcionalidade desligada |
| CLI | stdin fechado ou por pipe; flags em conflito, repetidas ou sem valor; caminho relativo, com espaços ou inexistente; modo não interativo |
| web | recarregar; voltar atrás; duplo clique; rede lenta ou em baixo; ecrã de telemóvel; teclado sem rato |
| API | sem autenticação; recurso de outro utilizador; payload inválido; pedidos repetidos ou em paralelo |
| biblioteca | usar a API pública num programa descartável; limites dos tipos; erros devolvidos |

6. **Reportar** numa tabela: o que correu (comando ou ação), o esperado, o que aconteceu, `OK` ou `FALHA`. O que não foi testado fica dito. «Construiu» não é prova.

## Resultado

- Uma `FALHA` causada pela alteração bloqueia o ship: corrigir na origem, acrescentar o teste que a apanha e repetir a linha.
- Uma falha que já existia antes não bloqueia: registar à parte e propor ao {{userName}}.
- Com SP: guardar a tabela e o julgamento do dogfood (com a palavra «Dogfood») num ficheiro e registá-lo com `kf sp-prova <slug>-verify --arquivo <ficheiro>`; o `kf sp-fechar` exige-o.
- Arrancar e parar só os processos que a própria verificação criou; apagar os temporários no fim.

## Dogfood: usar a sério

Com `/dogfood`, ou depois de partir: já não se pergunta se parte, mas se quem vai usar consegue, e sem esforço.

1. **Quem e para quê:** dizer numa linha quem usa (agente, humano) e a tarefa real que quer acabar.
2. **Fazer a tarefa do princípio ao fim** só com o que o utilizador tem: ajuda, docs e mensagens do produto. Sem ler o código para saber o que fazer.
3. **Isolar** o que escreve, apaga ou envia: pastas e dados de teste, nunca produção.
4. **Anotar cada atrito** no momento: não se percebe o passo seguinte, erro que não diz como corrigir, passo repetido ou a mais, saída difícil de ler, espera sem sinal, docs erradas.
5. **Julgar** numa linha por utilizador (agente e humano): usável ou não, e porquê.
6. **Melhorar** o atrito que a alteração criou e repetir a tarefa. O que já existia: propor ao {{userName}}.

| Atrito | Onde | Peso (trava, atrasa, incomoda) | Feito |
|---|---|---|---|

### Resultado do dogfood

- Atrito que trava a tarefa bloqueia o ship.
- Com SP: registar a tabela e o julgamento com `kf sp-prova <nome> --arquivo <ficheiro>`.
- Texto só para agentes (skill, regra): a tarefa é um cenário que o texto deve mudar.
