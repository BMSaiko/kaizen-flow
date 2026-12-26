# Benchmark checklist

Antes de reportar uma medição (`speed record`/`speed compare`, `prove`, `prop`), passar pelas 7 perguntas por ordem. Se alguma falhar, o número não se reporta: corrige-se a medição.

1. **Limitador** — o que limita o tempo medido: o código, o ambiente ou o próprio comando? Se for o ambiente, o número não representa o código.
2. **Afinado** — a medição está aquecida e estável? hyperfine com `-N` e 5 warmups; máquina livre, ou mínimo em vez de mediana quando a carga não permite.
3. **Limites** — onde a medição é válida? `speed record` só na raiz do vault (`KF_ROOT` ou a pasta mais próxima com `AGENTS.md` + `.claude`); fora daí a baseline não é válida e o record recusa.
4. **Erros** — algum comando saiu ≠ 0? Comandos com rc ≠ 0 são recusados, nunca medidos; uma medição que esconde erros não é medição.
5. **Repetível** — há mínimo de amostras? Por defeito 100 corridas; uma corrida única não é medição (`speed compare` avisa). Comparar medianas e confirmar com o mínimo.
6. **Relevante** — mede o que o utilizador realmente corre? Comandos reais, com argumentos reais, não atalhos sintéticos.
7. **O trabalho aconteceu?** — o número corresponde a uma alteração real? Diff 0 do comportamento no corpus, ou prova de que a alteração tem o efeito pretendido.