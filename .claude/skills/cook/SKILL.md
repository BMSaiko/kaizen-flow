---
name: cook
description: Em qualquer área, decide pela solução mais simples que fica completa e correta. Usar com «/cook», «cozinhar» ou «cozinha» (opcionalmente seguido da tarefa).
version: 3.0.0
---
# Cook

Aplica-se à tarefa em curso (ou à indicada), em qualquer área: código, texto, estudo, máquina, vault, processo, decisão pessoal.

## Regra de decisão

Em cada escolha, tomar a opção mais simples que é completa e correta:

1. **Correta**: faz o que foi pedido e há como o provar.
2. **Completa**: nada do pedido fica de fora, incluindo o implícito.
3. **Simples**: das que passam 1 e 2, a que tem menos peças, passos e código.

Simples nunca justifica perder correção ou completude. Decidir e avançar: não listar alternativas que não vão ser seguidas.

## Ciclo

Ordem fixa: nunca otimizar nem automatizar o que devia ser apagado.

1. **Lista**: numerar os deliverables, incluindo os implícitos; questionar cada requisito (de quem vem, porquê).
2. **Apagar** o que não tem justificação.
3. **Entregar** o que sobra, inteiro: sem `...`, `// TODO`, esqueletos nem trabalho a meio.
4. **Atacar**: procurar o que falta ou quebra (casos-limite, erros, vizinhos afetados) e corrigir.
5. **Provar**: cada item com a prova da área (comando e resultado, fonte, cálculo, teste feito); sem prova = «não verificado».
6. **Dúvida**: material (muda o resultado, irreversível, falta um dado) → perguntar; trivial → default dito numa linha.
7. **Acelerar e automatizar**, só depois: o que se repete à mão vira script.
8. **Reportar**: tabela `pedido | feito e prova`; reler o pedido.

Se o pedido for de performance, medir antes e depois e reportar o fator; a meta 10x+ vive no `kf 1000x`.
