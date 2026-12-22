---
description: Registar o progresso no SP atual (Doing), imprimir o /michi pronto a copiar e fazer sempre, sem perguntar, /new e continuar o michi neste painel
version: 1.1.0
---
Para um SP (sem SP: `/handoff`; ver `handoff-launch.md` §Qual usar). Passos, por esta ordem (português europeu). Núcleo comum (corpo, `--launch`, modo automático): `handoff-launch.md` do vault, se existir.

1. `kf sp-handoff --resolve $ARGUMENTS` (`$ARGUMENTS` = slug opcional). Devolve o caminho absoluto do SP em Doing (se o slug for de um programa, o filho em Doing). Se falhar por haver vários Doing, perguntar ao {{userName}} (`kf perguntar`) com os slugs listados e repetir com o escolhido.
2. Opcional: `kf dossier --sp <caminho> --fase <fase> --draft` (rascunho de passos, ficheiros e gates; sem gerador próprio) e `kf sp-estado <caminho>` (passos, gates e ficheiros alterados numa só leitura: base de **Último passo/Gates por correr/Ficheiros tocados**, sem reler SP nem git). Escrever o corpo conforme o núcleo comum (uma linha `Rótulo: valor` por campo, sem cabeçalhos: **Fase**, Estado, Último passo, **Próximo passo** (comando exato), **Jobs em fundo** (nenhum, ou pid e log; vivos precisam de linha em `## Verify`), Ficheiros tocados, Gates por correr, Decisões; `--write` recusa sem `Fase:`, `Próximo passo:` e `Jobs em fundo:`).
3. `kf sp-handoff --write <caminho> --file <progresso.md>` (substitui qualquer `## Progresso (sessão …)` anterior pelo da sessão atual e atualiza `updated`). Se o SP tem `parent:`, atualiza também o `state` desse filho no SP-mãe e imprime o próximo filho elegível: dizer-o ao {{userName}}. Se imprimir `programa completo: <mãe>`, confirmar os critérios da mãe e correr o comando impresso (`kf sp-move --project <P> <mãe> done`) sem perguntar; só com `modo: manual` na mãe, pergunta sim/não (`kf perguntar`) "Programa completo, fechar o mãe?" antes. Para fechar o filho e abrir o próximo: `kf sp-move <filho> done --next` (só com ordem do {{userName}}).
4. Imprimir sempre este bloco, com o caminho absoluto do passo 1:

   ```
   /michi <caminho absoluto do SP>
   ```

5. Lançar: núcleo comum com `<script>` = `kf sp-handoff` e `<alvo>` = o caminho; `--auto` aceita SP em TODO (não o move; o michi da sessão nova faz `sp-move doing`) ou Doing e recusa Done. O script escreve `/new` e depois `/michi <caminho>`.

`--launch` reutiliza a sessão (mantém o modelo; o michi avisa se ≠ `michi-exec`); `--spawn` abre `claude --model … --effort …` do papel `michi-exec` (`kf modelos`; o `--dry-run` mostra o comando). A sessão nova arranca com `/michi`, que renomeia a tab (`kf tab-title`). Nunca mover o SP de pasta nem mudar o `status` (para isso, `kf sp-move`), nunca editar as secções 1-8 do SP.

**No pi** (painel que corre pi; deteção por `PI_CODING_AGENT`, ou `--harness pi`): escreve `/new` e um prompt que manda ler `.claude/skills/michi/SKILL.md` e executar o michi sobre o SP (no pi não há `/michi`); `--nivel` e `--spawn` não se aplicam. O aviso de contexto vem da `kf-context.ts`.
