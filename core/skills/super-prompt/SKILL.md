---
name: super-prompt
description: Constrói um Super Prompt de 8 secções (grill-me e factos com fonte) e guarda-o como SP. Usar para transformar uma ideia num SP pronto para o michi.
version: 2.1.0
model: opus
effort: low
---
# Super Prompt

Constrói um **Super Prompt**: instruções autónomas, prontas a colar, para uma sessão nova (`/michi <conteúdo>`). Funil `grill-me` → factos → montagem. Corre **fora** do ciclo michi; o artefacto é o SP.

## Quando usar / não usar
- Usar: objetivo, bug, refactor, feature ou projeto para outro agente/sessão; autónomo e a frio (sobrevive à fronteira de sessão).
- Não usar: já dentro de um ciclo michi (`/dp`); tarefa trivial de uma linha; execução já (`/michi <ideia>`).

## Invocação
`/super-prompt <objetivo>` ou `--quick <objetivo ≤3 linhas>` (grill-me + DP; secções ≤3 linhas). O grill-me nunca se salta (mínimo 1 ronda; `--quick` e `skip grill` não o dispensam). Sem objetivo: perguntar uma vez.

## Pipeline (por ordem; cada fase aperta a seguinte)
Tudo na sessão principal, sem `Agent`.
Regra de ouro, por ordem: questionar os requisitos (cada um com uma pessoa como dona, contestado no grill-me) → apagar → simplificar → acelerar → automatizar; os dois últimos só depois dos três primeiros. O SP não pede aceleração nem automação do que ainda não foi questionado, cortado e simplificado.
1. **grill-me** (principal) — skill `grill-me` até objetivo, âmbito, sucesso, constrangimentos e não-objetivos ficarem inequívocos; parar em «ok», «basta», «go»; respostas em `## Spec (grill-me output)`. Perguntas já respondidas pelas docs do repo saltam-se e citam a doc; `--decisao` que contradiga ADR aceite é sinalizada e pergunta. Objetivo vazio/placeholder: nota de bloqueio e sair. Domínio conhecido: templates em `references/super-prompt-extra.md`. No mesmo lote de perguntas: prioridade, restrições, perfil, escalão (`kf sp-escalao`), escopo, gates («como se verifica?») e `--decisao`. **Flag a flag: `references/super-prompt-detalhe.md`.**
2. **Factos** — sem skill própria: o mínimo de caminhos, contexto e integração para o §2; cada afirmação ancorada em fonte primária.

**Semente da `analise`** (na conversa): a ronda 1 do grill-me decide que achados entram; o escolhido em «Para decidir» não se repete. A medição de cada achado vira o gate do SP: o mesmo comando, com o valor pretendido.

## Gerar o SP
1. Todo o SP criado ou revisto (por esta skill, `/sp`, `auditar --criar-sps` ou pedido direto) é escrito num painel `sp-autor`: o principal cria o SP vazio (passo 2), grava a semente (grill, factos, flags) e corre `kf sp-autor --sp <SP.md> --semente <ficheiro>` (o painel lê e apaga a semente e, no fim, avisa o painel de origem com o caminho do SP; revisão = painel novo com os ajustes). Exceção: numa sessão nova (1.º pedido, sem trabalho anterior no contexto) o principal escreve direto. Vários SPs (programa): manifesto com linhas `sp|semente` e `kf sp-autor --lote <manifesto>` (um painel de cada vez, o seguinte arranca quando o anterior termina; correr em background). Nunca `Agent` nem `SendMessage`.
2. O principal corre `kf sp-new --project <p> --slug <slug> --priority P1|P2|P3 [flags]` (sem flags nasce em full auto; antes de criar, uma só pergunta com `kf perguntar … --default "Full auto (defeito)"`: «Full auto (defeito)» = sem flags / «Manual» = `--modo manual --merge nunca` (abre o PR, o merge fica para o {{userName}}) / «Personalizado» = `--permissoes <seleção>` com as permissões marcadas; em loops e painéis (`sp-handoff --spawn`) não perguntar) (nunca criar o ficheiro à mão), preenche as **8 secções** a partir do grill e dos factos (`kf sp-new --docs`: §2 Context pré-preenchido com a linha do feature map e ADRs aplicáveis), escolhe o `michi_modelo` de cada SP (`--michi` / `@nível`: simples, default, complexo) e valida com `kf sp-validate` sem avisos. Secção vazia = voltar ao grill-me. Cada passo de §7 toca um só domínio e acaba em commit verde numa sessão; passo maior divide-se. Projeto não inferível: `kf perguntar` antes de criar; nunca inventar pasta. Repo novo: perguntar a visibilidade no grill. Conteúdo e formato do resumo: `super-prompt-detalhe.md` §Autor.
Ao preencher, `## Cortes` responde a `requisitos:` (com `(dono: <pessoa>)`), `eliminado:` e `simplificado:` (formato: `references/super-prompt-detalhe.md` §Cortes).
3. Resumo: `kf sp-resumo <slug>` (1 ecrã: Quê · Porquê · Forma · Limites · Prova · Destino; mãe: + filhos; `ui: sim`: + `## Esboço`, obrigatório); mostrá-lo ao user. rc 1 = falta matéria: voltar ao grill-me nessa secção. SP com `ui: sim` leva `kf sp-new --ui`.
4. Imprimir o «Super Prompt saved» e fazer **uma só ronda** de pergunta ao utilizador (`kf perguntar`, `michi/references/michi-perguntas.md`) com duas perguntas: «Aprovas o resumo?» (Sim / Ajustar) e «Executar já ou fica em TODO?» (sem execução por omissão; usage do plano). Sem «Sim» o SP não entra na fila.
5. «Sim»: `kf sp-aprovar <slug> [--programa] --rondas <n>` (grava `aprovado:` e `grill:`; a fila e o `/michi` em auto recusam SPs por aprovar); depois «executar já» = arranque do michi (skill `michi`), «TODO» = parar. «Ajustar»: aplicar os ajustes (SP já commitado: numa worktree) e repetir o resumo.
6. Exceção única: SP com `origem:` (correção de um veredicto `ajustar`, SP de `auditar`; `kf sp-new --origem`) fica aprovado pela origem, sem grill nem resumo.

## Reutilizar
Colar o corpo no `/michi`: salta o grill, começa no DP e trata as secções 2/3/4/5 como contrato; re-perguntar esses factos = SP incompleto.

## Mais
Templates do grill, helpers e checklist: `references/super-prompt-extra.md`; pitfalls: `references/super-prompt-pitfalls.md`; frontmatter, template e flags: `references/super-prompt-detalhe.md`. Ler a pedido.

## Output ao user (sempre)
```
Super Prompt saved: <abs path>
Sections: 1.Role 2.Context 3.Objective 4.Success 5.Constraints 6.Seams 7.Steps 8.Done-when
Reuse:    /michi <paste body of this file> in a new session
```
O painel `sp-autor` commita e envia só o SP preenchido (em `master`); sem DA; depois, a pergunta de §Gerar 4.
