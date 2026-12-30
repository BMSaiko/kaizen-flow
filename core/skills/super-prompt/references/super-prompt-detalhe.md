# super-prompt — detalhe (a pedido)

## Flags do `kf sp-new` (fonte: `kf sp-new --help`)

| Flag | Preenche | Pergunta do grill |
|---|---|---|
| `--project`, `--slug`, `--priority P1\|P2\|P3` | frontmatter | prioridade (default P3) |
| `--modo auto\|manual` | `modo:` (michi não repete a pergunta de arranque) | opção «Manual» da pergunta única (SKILL.md §Gerar 2), sempre com `--merge nunca`; defeito `auto` |
| `--permissoes all\|nenhuma\|commit,push,pr,merge` | `commit:`/`push:`/`pr:`/`merge:` | opção «Personalizado» da pergunta única: `kf perguntar --multipla` com `commit`, `push`, `pr`, `merge`; marcado = `auto`, resto = `nunca`; incoerente (merge sem pr, pr sem push, push sem commit) = erro; vault com tudo `auto` fecha com merge worktree→master, sem PR |
| `--commit`, `--push`, `--pr auto\|pergunta\|nunca` | `commit:`/`push:`/`pr:` | sem `--permissoes`: defeito full auto (`michi-modo-auto.md` §Autorizações do SP); flag para `pergunta` |
| `--restricoes "<texto>"` | `restricoes:` | pastas intocáveis, repos, ações externas |
| `--perfil cauteloso\|normal\|autonomo` + `--max-tentativas/--max-requests/--parar-se` | perfil e limites | recomendado `normal`; `autonomo` só com gates (`michi/references/michi-perfis.md`) |
| `--escopo a/**,b.py`, `--fora-de-escopo x/**` | `escopo:`/`fora_de_escopo:` | derivar de «Relevant files»; sem `escopo` o hook não guarda nada |
| `--gate "<cmd>"` (repetível), `--prova "<cmd>"` | `gates:` (um `- cmd:` por gate), `prova:` | «Como se verifica que está certo?»; propor gates do projeto (`npm test`/`vitest`/lint/build; `scripts/test_*.py`) e confirmar |
| `--permitir "<cmd>"` (repetível) | comandos pré-aprovados | `michi-modo-auto.md` §Autorizações do SP |
| `--decisao "<texto>"` (repetível) | `## Decisões` | decisões do grill, uma por flag |
| `--parent <slug>`, `--depends-on <slug> ...` | `parent:`/`depends_on:` | só em SP filho |
| `--program <slug> --children a,b:a,c:a+b` | SP-mãe (`kind: program`) + filhos | tamanho grande/médio; `b:a` = b depende de a; filho de prova/fecho depende de todos os irmãos (`prova:a+b+c`), senão a fila elege-o primeiro; modo e autorizações vão à mãe e aos filhos |
| `--root` | raiz alternativa | testes |

`kf sp-validate` recusa os comandos irreversíveis (lista em `michi-modo-auto.md`).

**Tamanho:** `kf sp-escalao` propõe partir (pequena = 1 SP; média = pai+filhos; grande = árvore). Todo o SP leva `## Cortes` no formato abaixo.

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

## Cortes

Os três primeiros passos são obrigatórios e respondem-se antes de acelerar ou automatizar. `kf sp-new` já escreve os rótulos vazios; por preencher, o SP é recusado.

```markdown
## Cortes
- requisitos: <o que se pede> (dono: <nome da pessoa>)
- eliminado: <o que se cortou>
- simplificado: <o que ficou mais simples>
- acelerado: <opcional>
- automatizado: <opcional>
```

- Cada um dos três aceita `nenhum: <razão>`; em `requisitos` isso dispensa o dono.
- Um passo pode repetir-se em várias linhas; itens sem rótulo são permitidos.
- Um plano dp não responde por um SP novo. SPs antigos, com `origem:` e `kind: program` seguem a regra antiga (um item ou `- nenhum: <razão>`).
- O gate prova que há resposta e dono escritos, não que o dono é uma pessoa nem que a resposta é boa.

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
modo: auto            # auto | manual
commit: auto          # auto | pergunta | nunca (idem push, pr, merge); restricoes: opcional
perfil: normal        # opcional
```

## Reutilizar numa sessão nova

Colar o corpo (ou passar como objetivo do `/michi`). A sessão nova salta o grill, começa no DP (ou DA se pedido) e trata as secções 1-8 como contrato (desvios só com sinal explícito). **Não pode re-perguntar factos das secções 2/3/4/5**: se o fizer, o SP estava incompleto (registar no post-mortem).

## Onde guardar

`kf sp-new` devolve `<sp_root>/<projeto>/TODO/<projeto>-<nome>-<YYYY-MM-DD>.md` (projeto com repo: pasta central `~/.local/share/kaizen-flow/sps/`, com stub no vault em `knowledge/projects/{{agentSlug}}/<projeto>/sp/`; sem repo: o vault; playbook `sp-pasta-central`; o slug é o nome do ficheiro sem `.md`; o nome curto recebe projeto e data). `<nome>`: minúsculas ascii, hífens, ≤48 caracteres. Done antigos (`<nome>-<data>.md`) continuam resolúveis. SPs fora do padrão: `kf sp-organize` (dry-run; `--apply` só com aprovação).

## Autor
Entradas (semente do painel `kf sp-autor`, ou o principal se escreve direto numa sessão nova): slug, projeto, grill (`## Spec`), factos com fonte, flags (`--michi`/`@nível`: simples = tarefa mecânica, default = normal, complexo = refactor largo ou risco alto), regra «preencher 8 secções, §4 verificável, §7 concreto, validar». Resumo: `Caminhos:` / `Ordem e dependências:` / `michi_modelo:` por SP / `Dúvidas:`. Revisão: mesmas entradas com os caminhos e os ajustes do {{userName}}.
