# super-prompt — detalhe (a pedido)

## Flags do `kf sp-new` (fonte: `kf sp-new --help`)

| Flag | Preenche | Pergunta do grill |
|---|---|---|
| `--project`, `--slug`, `--priority P1\|P2\|P3` | frontmatter | prioridade (default P3) |
| `--modo auto\|manual` | `modo:` (michi não repete a pergunta de arranque) | não perguntar: defeito `auto`; `--modo manual` só se o {{userName}} pedir |
| `--permissoes all\|nenhuma\|commit,push,pr,merge` | `commit:`/`push:`/`pr:`/`merge:` | `AskUserQuestion` `multiSelect: true`, opções `all (commit+push+pr+merge)`, `commit`, `push`, `pr`, `merge`; recomendado = herdado (`michi-modo-auto.md` §Autorizações do SP); marcado = `auto`, resto = `nunca`; incoerente (merge sem pr, pr sem push, push sem commit) = erro; vault: pr `auto` por defeito; merge `nunca` (o fecho fecha com merge worktree→master, sem PR) |
| `--commit`, `--push`, `--pr auto\|pergunta\|nunca` | `commit:`/`push:`/`pr:` | sem `--permissoes`: defeito por destino (`michi-modo-auto.md` §Autorizações do SP); flag para `pergunta` |
| `--restricoes "<texto>"` | `restricoes:` | pastas intocáveis, repos, ações externas |
| `--perfil cauteloso\|normal\|autonomo` + `--max-tentativas/--max-requests/--parar-se` | perfil e limites | recomendado `normal`; `autonomo` só com gates (`michi/references/michi-perfis.md`) |
| `--escopo a/**,b.py`, `--fora-de-escopo x/**` | `escopo:`/`fora_de_escopo:` | derivar de «Relevant files»; sem `escopo` o hook não guarda nada |
| `--gate "<cmd>"` (repetível), `--prova "<cmd>"` | `gates:` (um `- cmd:` por gate), `prova:` | «Como se verifica que está certo?»; propor gates do projeto (`npm test`/`vitest`/lint/build; `scripts/test_*.py`) e confirmar |
| `--permitir "<cmd>"` (repetível) | comandos pré-aprovados | `michi-modo-auto.md` §Autorizações do SP |
| `--decisao "<texto>"` (repetível) | `## Decisões` | decisões do grill, uma por flag |
| `--parent <slug>`, `--depends-on <slug> ...` | `parent:`/`depends_on:` | só em SP filho |
| `--program <slug> --children a,b:a,c:a+b` | SP-mãe (`kind: program`) + filhos | escalão grande/médio; `b:a` = b depende de a; filho de prova/fecho depende de todos os irmãos (`prova:a+b+c`), senão a fila elege-o primeiro; modo e autorizações do destino vão à mãe e aos filhos |
| `--root` | raiz alternativa | testes |

`kf sp-validate` recusa os comandos irreversíveis (lista em `michi-modo-auto.md`).

**Escalão:** `kf sp-escalao` propõe (pequena = 1 SP; média = pai+filhos; grande = árvore); override numa linha; critérios no playbook `kaizen-flow` §Escalões.

## Template das 8 secções (contrato)

`kf sp-new` cria-as vazias; todas obrigatórias, secção vazia = voltar ao grill-me nessa secção.

```markdown
# Super Prompt - <slug> (<YYYY-MM-DD>)

## 1. Role
You are <role>. You operate with <constraints on style, scope, decision authority>.
## 2. Context
- Project / Repo / State (branch, last commit, key facts) / Relevant files
- Números de baseline (falhas, testes, tempo): contá-los na worktree antes de escrever e anotar data e comando (`contado em AAAA-MM-DD com <cmd>`); um número herdado de outro SP desatualiza-se.
- Gate longo (suite completa, ~min): declarar `timeout:` no frontmatter; o defeito de 300 s dá falso vermelho (rc 124).
## 3. Objective (single sentence)
<One sentence. Se não cabe numa frase, restart grill-me.>
## 4. Success criteria (verifiable)
- [ ] <observable thing>
## 5. Constraints / invariants
- Must keep / Must avoid / Performance, size, scope limits
## 6. Seams (public interfaces to test / change)
- `<Module.func>` — <hoje, o que muda>
## 7. Steps (numbered, ordered)
1. <concrete action, file path or command>
## 8. Done-when
<The single observable signal. No "looks good".>
```

## Frontmatter

```yaml
status: TODO          # TODO | Doing | Done
created: <ISO8601>    # igual a updated na criação
updated: <ISO8601>
phase: SP
slug: <slug>
date: <YYYY-MM-DD>
project: <project>
priority: P2
modo: manual          # auto | manual
commit: pergunta      # auto | pergunta | nunca (idem push, pr); restricoes: opcional
perfil: normal        # opcional
```

## Reutilizar numa sessão nova

Colar o corpo (ou passar como objetivo do `/michi`). A sessão nova salta grill + DR, começa no DP (ou DA se pedido) e trata as secções 1-8 como contrato (desvios só com sinal explícito). **Não pode re-perguntar factos das secções 2/3/4/5**: se o fizer, o SP estava incompleto (registar no post-mortem).

## Onde guardar

`kf sp-new` devolve `<sp_root>/<projeto>/TODO/<projeto>-<nome>-<YYYY-MM-DD>.md` (projeto com repo: pasta central `~/.local/share/kaizen-flow/sps/`, com stub no vault em `knowledge/projects/{{agentSlug}}/<projeto>/sp/`; sem repo: o vault; playbook `sp-pasta-central`; o slug é o nome do ficheiro sem `.md`; o nome curto recebe projeto e data). `<nome>`: minúsculas ascii, hífens, ≤48 caracteres. Done antigos (`<nome>-<data>.md`) continuam resolúveis. SPs fora do padrão: `kf sp-organize` (dry-run; `--apply` só com aprovação).

## Autor
Entradas (semente do painel `kf sp-autor`, ou o principal se escreve direto numa sessão nova): slug, projeto, grill (`## Spec`), DR mini, flags (`--michi`/`@nível`: simples = tarefa mecânica, default = normal, complexo = refactor largo ou risco alto), regra «preencher 8 secções, §4 verificável, §7 concreto, validar». Resumo: `Caminhos:` / `Ordem e dependências:` / `michi_modelo:` por SP / `Dúvidas:`. Revisão: mesmas entradas com os caminhos e os ajustes do {{userName}}.
