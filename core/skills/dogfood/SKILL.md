---
name: dogfood
description: "Usa a sério o que se construiu, numa tarefa real, e melhora o que custa a usar. Usar com «/dogfood», depois do verify na fase verificar do michi ou ao entregar uma ferramenta, comando, skill, ecrã ou doc."
version: 1.0.0
---
# dogfood

A `verify` pergunta se parte. Aqui pergunta-se se quem vai usar consegue, e sem esforço.

## Fluxo

1. **Quem e para quê:** dizer numa linha quem usa (agente, humano) e a tarefa real que quer acabar.
2. **Fazer a tarefa do princípio ao fim** só com o que o utilizador tem: ajuda, docs e mensagens do produto. Sem ler o código para saber o que fazer.
3. **Isolar** o que escreve, apaga ou envia: pastas e dados de teste, nunca produção.
4. **Anotar cada atrito** no momento: não se percebe o passo seguinte, erro que não diz como corrigir, passo repetido ou a mais, saída difícil de ler, espera sem sinal, docs erradas.
5. **Julgar** numa linha por utilizador (agente e humano): usável ou não, e porquê.
6. **Melhorar** o atrito que a alteração criou e repetir a tarefa. O que já existia: propor ao {{userName}}.

| Atrito | Onde | Peso (trava, atrasa, incomoda) | Feito |
|---|---|---|---|

## Resultado

- Atrito que trava a tarefa bloqueia o ship.
- Com SP: registar a tabela e o julgamento com `kf sp-prova <nome> --arquivo <ficheiro>`.
- Texto só para agentes (skill, regra): a tarefa é um cenário que o texto deve mudar.
