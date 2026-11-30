---
description: Registar o progresso no SP atual (Doing), imprimir o /michi pronto a copiar e fazer sempre, sem perguntar, /clear e continuar o michi neste painel do WezTerm
version: 1.1.0
---
Para um SP (sem SP: `/handoff`; ver `handoff-launch.md` §Qual usar). Passos, por esta ordem (português europeu). Núcleo comum (corpo, `--launch`, modo automático): `handoff-launch.md` do vault, se existir.

1. `python -I scripts/sp-handoff.py --resolve $ARGUMENTS` (`$ARGUMENTS` = slug opcional). Devolve o caminho absoluto do SP em Doing (se o slug for de um programa, o filho em Doing). Se falhar por haver vários Doing, usar AskUserQuestion com os slugs listados e repetir com o escolhido.
2. `python -I scripts/sp-estado.py <caminho>` (passos, gates e ficheiros alterados numa só leitura: base de **Último passo/Gates por correr/Ficheiros tocados**, sem reler SP nem git). Escrever o corpo conforme o núcleo comum (campos: Estado, Último passo, Próximo passo, Ficheiros tocados, Gates por correr, Decisões).
3. `python -I scripts/sp-handoff.py --write <caminho> --file <progresso.md>` (acrescenta ou substitui `## Progresso (sessão <data>)` e atualiza `updated`). Se o SP tem `parent:`, atualiza também o `state` desse filho no SP-mãe e imprime o próximo filho elegível: dizer-o ao {{userName}}. Se imprimir `programa completo: <mãe>`, fazer AskUserQuestion sim/não "Programa completo, fechar o mãe?"; só com "sim" correr o comando impresso (`sp-move.py --project <P> <mãe> done`). Para fechar o filho e abrir o próximo: `sp-move.py <filho> done --next` (só com ordem do {{userName}}).
4. Imprimir sempre este bloco, com o caminho absoluto do passo 1:

   ```
   /michi <caminho absoluto do SP>
   ```

5. Lançar: núcleo comum com `<script>` = `python -I scripts/sp-handoff.py` e `<alvo>` = o caminho; `--auto` aceita SP em TODO (não o move; o michi da sessão nova faz `sp-move doing`) ou Doing e recusa Done. O script escreve `/clear` e depois `/michi <caminho>`.

`--launch` reutiliza a sessão (mantém o modelo; o michi avisa se ≠ `michi-exec`); `--spawn` abre `claude --model … --effort …` do papel `michi-exec` (`modelos.py`; o `--dry-run` mostra o comando). A sessão nova arranca com `/michi`, que renomeia a tab (`scripts/tab-title.py`). Nunca mover o SP de pasta nem mudar o `status` (para isso, `scripts/sp-move.py`), nunca editar as secções 1-8 do SP.

**No pi** (painel que corre pi; deteção por `PI_CODING_AGENT`, ou `--harness pi`): escreve `/new` e um prompt que manda ler `.claude/skills/michi/SKILL.md` e executar o michi sobre o SP (no pi não há `/michi`); `--nivel` e `--spawn` não se aplicam. O aviso de contexto vem da `kf-context.ts`.
