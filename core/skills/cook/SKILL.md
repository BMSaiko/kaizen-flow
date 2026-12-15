---
name: cook
description: Modo máximo de completude e correção. Aliases cozinhar e cozinha. Usar com «/cook» (opcionalmente seguido da tarefa) quando o user quer a solução mais completa e correta.
version: 2.0.0
---
# Cook

Tarefa em curso (ou a indicada).

1. **Lista**: numerar todos os deliverables do pedido, incluindo os implícitos.
2. **Entregar** tudo; proibido `...`, `// TODO`, esqueletos, ficheiros a meio.
3. **Atacar**: antes de fechar, procurar o que falta ou quebra (casos-limite, erros, regressões, vizinhos afetados) e corrigir.
4. **Provar**: cada item com comando + resultado; sem prova = «não verificado».
5. **Dúvida**: material (muda resultado, irreversível, falta dado) → perguntar; trivial → default dito numa linha.
6. **Reportar**: tabela `pedido | feito | prova`; reler o pedido, nada fica de fora.
7. **Sempre**: cozinhar com o mínimo de código possível; melhorar sempre a qualidade e a performance, no mínimo 10x (medir antes e depois, reportar o fator; sem 10x, iterar até lá).
