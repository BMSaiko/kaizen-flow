---
name: verify
description: "Constrói o projeto, usa a alteração como utilizador e tenta parti-la. Usar com «/verify», na fase verificar do michi ou antes do ship de uma alteração de comportamento; não para alterações só de docs ou testes."
version: 1.0.0
---
# verify

Os testes e a revisão do diff não provam que o produto funciona quando é usado. Aqui corre-se o produto para o partir; se é fácil de usar julga-se na skill `dogfood`.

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
- Com SP: guardar a tabela num ficheiro e registá-la com `kf sp-prova <nome> --arquivo <ficheiro>`.
- Arrancar e parar só os processos que a própria verificação criou; apagar os temporários no fim.
