---
description: Executar o stage e o commit descritos no COMMIT_*.md e apagá-lo
version: 2.1.0
---
Escrever `/commit` é o "commit" explícito do BMS, só para esta invocação. Não fazes push (isso é `/push`).

1. `git rev-parse --abbrev-ref HEAD` tem de dar o ramo principal do repo (`master`/`main`) ou `agent/<slug>` numa worktree (commits do vault fazem-se na worktree, o `worktree-guard` bloqueia o checkout principal); se não, recusa e explica.
2. Ficheiro: `$ARGUMENTS` se vier um nome; senão o único `COMMIT_*.md` na raiz. Se não existir, executa o `/commit-msg` e segue com o ficheiro gerado (recusa só se não houver nada para commitar). Vários e sem nome: lista-os e pede o nome.
3. Valida: no vault, `sb commit-check <ficheiro>`; noutro projeto, valida à mão (blocos `## Mensagem`/`## Stage`, tipo convencional, assunto ≤72 caracteres, caminhos existentes, segredos, atribuições a agentes). rc≠0 = recusa e mostra cada linha `ERRO:`. Não leias segredos.
4. Mostra `ASSUNTO:` e os `CAMINHO:`; corre `git add -- <caminho>` por cada um (nunca `.`/`-A`; o `COMMIT_*.md` nunca entra). `pathspec` de caminho já em stage como remoção (`D`/`R` em `git diff --cached --name-status`): ignora; outra falha: pára.
5. Mensagem para um temp (scratchpad) e `git commit -F <temp>`. Nunca `-a`, `--amend`, `--no-verify`. Hook falhou: pára, mostra o erro, o `COMMIT_*.md` fica.
6. Só com commit bem-sucedido: apaga o `COMMIT_*.md`.
7. Prova: `git log -1 --format='%h %s | %an <%ae>'` e `git rev-parse --abbrev-ref HEAD` (=a do passo 1).