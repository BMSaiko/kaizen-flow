---
description: Gerar COMMIT_*.md com stage explícito (sem commit)
version: 2
---
Gera o `COMMIT_<YYYYMMDD>_<HHMMSS>.md` (`knowledge/infra/playbooks/git-workflow.md`, Step 9) a partir de `git status --short` e `git diff --stat`.

- Corre `sb commit-check group`: agrupa o stage por tipo (`feat|fix|docs|chore|vault`) e sugere dividir; se sugerir, propõe um `COMMIT_*.md` por grupo.
- Assunto ≤72 caracteres, corpo a explicar o porquê. Stage explícito (`git add <caminho>` um a um), deixa de fora o que não pertence à mudança (diz o quê). Regras de autor, atribuição e segredos: `AGENTS.md` §Commits; o `/commit` aplica-as via `sb commit-check`.
- Antes de terminar: `sb commit-check <ficheiro>` tem de dar rc 0.
- Não fazes `git commit`: mostra o caminho e espera o "commit" do BMS. Âmbito (opcional): $ARGUMENTS

Formato (lido por `/commit`, não mudar os títulos):
- `## Mensagem`: bloco de código com a mensagem completa.
- `## Stage`: bloco de código com um `git add <caminho>` por linha, nada mais.
- `## Fora do commit`: nota livre; remoções do índice (`git rm --cached`) vão aqui como comandos para o BMS.
