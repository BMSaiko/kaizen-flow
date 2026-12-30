---
name: analise
description: "Análise ampla de um alvo (repo, app, projeto, vault, máquina, processo) com prova por achado e tabela de cobertura do que foi e não foi visto. Usar com «/analise [alvo]» ou quando pedem «analisa X», «faz uma análise» ou «o que melhoravas/podavas em X»."
version: 1.1.0
---
# analise

Só leitura: não altera o alvo nem escreve ficheiros. O pedido traz a sua própria pergunta; a análise responde a essa. Só perguntar no arranque se a dúvida mudar o resultado; no resto, assumir e dizer.

## 1. Mapa (antes de ler a fundo)

Dizer em poucas linhas a pergunta, o alvo e as dimensões que se aplicam. Em código: correção, segurança, dados, desempenho, UX e acessibilidade, arquitetura, testes e CI, operação, docs, o que cortar. Noutros alvos, derivar as dimensões do alvo. Uma dimensão que não se aplica fica na tabela com o motivo.

## 2. Ver cada dimensão

Dimensão com skill própria usa as regras dela, sem as repetir aqui: `auditar` (erros), `bitter-lesson` (andaime de agentes), `bottlenecks` (tempo em sessões), `verify` (usar o produto). Usar o produto ou correr o comando vale mais do que ler o código.

## 3. Prova

Cada achado tem `ficheiro:linha`, comando com resultado, ou medição. Sem prova é «suspeita» e fica à parte.

## 4. Filtro

Cada achado passa por estes passos, por esta ordem; sem os três primeiros não se acelera nem se automatiza.

1. Medir o estado atual, mostrar o comando e dizer o valor pretendido.
2. Questionar: quem pede (nome de pessoa) e o que se parte sem isto.
3. Apagar.
4. Simplificar.
5. Acelerar e automatizar, só no que sobrar.

## 5. Saída

1. Veredicto em duas linhas, a responder à pergunta.
2. Achados por impacto: `impacto | dimensão | achado | prova | medição | quem pede | ação`.
3. Cortados, cada um com o porquê.
4. **Cobertura**, obrigatória: `dimensão | vista / amostra / não vista | o que se olhou ou porque não`. «Vista» exige prova do que se leu ou correu; «amostra» diz a fração.
5. **Para decidir**: no máximo 4 decisões, a recomendada primeiro. Factos não se perguntam: verificam-se.

## 6. Do achado ao SP

Escolhidos os achados, seguir para `super-prompt` com a semente completa na conversa: cada achado (também os cortados, com o porquê) com prova, medição, quem pede e ação. A semente só existe na conversa: um `/clear` antes do SP obriga a repetir a análise.
