---
name: bitter-lesson
description: "Audita um projeto (app, CLI, vault, workflow de agentes) pela bitter lesson: o que ganha valor com modelos melhores, o que é andaime a testar e o que está partido. Usar com «/bitter-lesson [caminho]» ou «/bitter-lesson --fix»."
version: 1.0.0
---
# Bitter lesson

Sutton (2019): métodos gerais que aproveitam mais computação (pesquisa, aprendizagem) acabam por vencer o conhecimento embutido à mão. Aplicado a um projeto, para cada peça perguntar: **com um modelo 10x melhor, isto vale mais ou menos?**

Uso: `/bitter-lesson [caminho]` (defeito: repo atual) só audita; `--fix` corrige também o balde **Partido**. Corre na sessão principal.

## 1. Inventário (medir antes de opinar)

Só as peças que existem no projeto:

| Alvo | Onde procurar |
|---|---|
| Instruções de agente | `CLAUDE.md`, `AGENTS.md`, memórias, skills, comandos, hooks |
| Código que decide pelo modelo | prompts no código, parsers de resposta, heurísticas, regexes, routing por modelo, pipelines de passos fixos |
| Verificação | testes, gates, lint, CI, evals, revisões, métricas |
| Produto com IA | funcionalidades que chamam um modelo: regras à mão antes e depois da chamada |

Registar tamanho (ficheiros, linhas, bytes), crescimento (`git log`) e o que há de métricas de resultado. Projeto sem qualquer peça ligada a modelos: dizê-lo em uma linha e auditar só regras à mão onde pesquisa ou aprendizagem serviriam.

## 2. Classificar

| Balde | Critério | Ação |
|---|---|---|
| **Manter** | verifica resultados, dá acesso ao mundo, guarda estado, protege dados ou segurança, traz factos que o modelo não pode adivinhar | reforçar |
| **Testar** | ensina a raciocinar: fases obrigatórias, formatos fixos, listas de casos, modelo ou limites presos a uma geração | ablação antes de cortar |
| **Partido** | comando ou ficheiro que não existe, contradição, afirmação sem prova, medição que não grava, código morto | corrigir já |

Cada linha cita o ficheiro e a prova (comando e resultado). «Partido» sem prova não entra. Requisitos legais, de segurança e decisões do dono nunca são andaime.

## 3. Verificar o que se chama partido

- Comandos citados nas instruções: existem mesmo? (`--help`, `which`).
- Caminhos e ligações citados: existem?
- Métricas: fazer uma corrida e ver a linha gravada, não confiar na documentação.
- Números repetidos (limites, custos): iguais ao código?

## 4. Ablação (para o balde Testar)

Propor, sem correr sem o dono pedir: a tarefa real, o braço atual, o braço sem a peça, a métrica (gates à 1.ª, veredicto da revisão, custo, defeitos reabertos) e a regra de saída (sem diferença = sai). Repetir a cada modelo novo. Sem métrica de resultado, o primeiro trabalho é criá-la.

## 5. Corrigir (só com `--fix`)

Só o balde Partido, na origem, pelas regras do repo (worktree, gates, commit). Correção de código leva teste que falha antes. Nada do balde Testar é apagado sem ablação ou ordem do dono.

## Saída

1. Resultado em duas linhas: o que passa, o que falha.
2. Tabela `peça | balde | prova | ação`.
3. O que a auditoria não prova (amostragem, sem grupo de controlo).
4. Próximos passos, no máximo três, o mais alavancado primeiro.
