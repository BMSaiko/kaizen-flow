---
name: cook
description: Modo máximo de completude e correção. Aliases cozinhar e cozinha. Usar com «/cook» (opcionalmente seguido da tarefa) quando o user quer a solução mais completa e correta.
version: 2.1.0
---
# Cook

Tarefa em curso (ou a indicada). Ordem fixa: nunca otimizar nem automatizar o que devia ser apagado.

1. **Lista**: numerar todos os deliverables do pedido, incluindo os implícitos; questionar cada requisito (de quem vem, porquê) e reformular os vagos, contraditórios ou desnecessários.
2. **Apagar**: cortar passo, peça ou código que sobreviva sem justificação; se não houver de que se arrependa depois, apagou-se pouco.
3. **Entregar** o que sobra, simples e depois otimizado; proibido `...`, `// TODO`, esqueletos, ficheiros a meio.
4. **Atacar**: antes de fechar, procurar o que falta ou quebra (casos-limite, erros, regressões, vizinhos afetados) e corrigir.
5. **Provar**: cada item com comando + resultado; sem prova = «não verificado».
6. **Dúvida**: material (muda resultado, irreversível, falta dado) → perguntar; trivial → default dito numa linha.
7. **Acelerar e automatizar**: encurtar o ciclo (menos passos, menos esperas); o que se repete à mão vira script, só depois de apagado e simplificado.
8. **Reportar**: tabela `pedido | feito | prova`; reler o pedido, nada fica de fora.
9. **Sempre**: cozinhar com o mínimo de código possível; melhorar sempre a qualidade e a performance, no mínimo 10x (medir antes e depois, reportar o fator; sem 10x, iterar até lá).
