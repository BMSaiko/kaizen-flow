---
description: Passar uma conversa livre (sem SP) para uma sessão nova: escreve um handoff efémero no vault, faz /new e a sessão nova lê-o e apaga-o
version: 1.1.0
---
Para conversas sem SP (qual usar: `handoff-launch.md` §Qual usar). Passos, por esta ordem (português europeu). Núcleo comum (corpo, `--launch`, modo automático): `handoff-launch.md` do vault, se existir.

1. Escrever o corpo conforme o núcleo comum (máx. 15 linhas, `Rótulo: valor`: `Objetivo` (1 linha), `Próximo passo` (comando ou ficheiro:linha exato), `Ler` (máx. 5 ficheiro:linhas), `Factos` (o que já descobriste e evita reler), `Em aberto`). Trabalho fechado não entra; sem próximo passo não há handoff. O `kf` recusa o resto. `$ARGUMENTS` = nome curto opcional da conversa (slug).
2. `kf handoff --write --slug <slug> --file <corpo.md>`. Imprime o caminho `<spRoot>/handoffs/<data>-<HHMM>-<slug>.md` (limpa também `handoffs/*.md` com mais de 7 dias).
3. Imprimir sempre este bloco, com o caminho absoluto do passo 2:

   ```
   Continua a conversa anterior: corre `kf handoff --consume "<caminho>"`. Executa logo o Próximo passo: lê só os ficheiros em Ler, sem explorar o repo; lê mais só quando o passo o exigir.
   ```

4. Lançar: núcleo comum com `<script>` = `kf handoff` e `<alvo>` = o caminho. O script escreve `/new` e depois o prompt acima.

A sessão nova corre `kf handoff --consume <caminho>`, que imprime o handoff e só depois o apaga, e a seguir `kf tab-title <slug>` (slug do ficheiro, sem data/hora). Nunca apagar o ficheiro à mão antes disso; o ficheiro é efémero: não o incluir em commits.

**No pi**: `--agent pi` (defeito num painel pi) escreve `/new`; o prompt de continuação (com `--consume`) é o mesmo.
