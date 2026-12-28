---
name: da
description: "Executa um plano DP aprovado passo a passo, com evidência por passo, escalada de falhas por tentativas e rc, checkpoint e rollback. Usar quando pedem para executar ou implementar um plano aprovado (_PLAN_*.md), na fase fazer do michi ou numa tarefa complexa."
version: 3.1.0
---
# Deep Acting (DA)

Executa um plano DP aprovado fase a fase. **Sem «feito» sem evidência (RC/output).** Detalhe (checkpoint em ficheiro, retoma, rollback, LFS, anti-padrões, mapa de ferramentas): `references/da-detalhe.md`.

| Cenário | Aplicar? |
|---|---|
| Plano DP aprovado, tarefa COMPLEX avulsa | Sim |
| STANDARD multi-passo | Recomendado |
| TRIVIAL | Não; executar |

## Arranque

1. Plano com `status: APPROVED` e fases com `Done when`/`Gate`/`Risco` (`kf plan-validate <plano>`, formato do `dp`).
2. Ler do SP `perfil`, `max_tentativas`, `parar_se` (regras em `.claude/skills/michi/references/michi-perfis.md`; não copiar). Sem campos: `normal`.
3. Worktree do SP e `kf michi-checkpoint save --slug <SP>` **antes de cada fase com escrita**.

## Loop por passo

Anunciar → executar → verificar (menor teste que cubra a alteração) → `[OK] Step N.M — <o quê> | Evidence: <RC/output>`. Reportar nas fronteiras de fase. Cada fase fecha com o seu `Gate` e um teste de integração que cubra as fases anteriores (sem ele, as falhas entre fases só aparecem no fim).

## Falha de gate

`kf da-stop <SP> --passo N.M --tentativas K --causa "<texto>" --proximo "<texto>"`:

- rc 0: nova tentativa com outra hipótese, registada na `--causa`; repetir o mesmo comando sem mudar nada não conta como tentativa.
- O mesmo gate falha 2.ª vez com correções da mesma premissa: escrever e testar a premissa diretamente antes de nova correção (ex.: duas correções assumem que `X` vale; testar `X` isolado; registar no journal em 1 linha).
- rc 1: **parar**. O relatório fixo `## Paragem DA` (Passo, Tentativas, Causa, Próximo passo) vai para `## Report modo auto` do SP. Reverter: `kf michi-checkpoint restore` (`michi-modo-auto.md` §Paragem). Não commita nem move para Done (`michi-modo-auto.md` §Paragem).

Outros `parar_se` do perfil (ambiguidade, ficheiro fora de escopo, custo) também param, com o mesmo relatório.

## Refresh de contexto

Antes de nova fase, após uma paragem e sempre que o plano possa ter mudado: reler o plano do disco, `git status` e os ficheiros alterados (o contexto é um snapshot).

**Vagas verdes (retoma ou fase grande).** Antes de escrever código, repartir o que falta em vagas que cabem folgadas numa sessão; cada uma acaba com fmt, lint e testes relevantes verdes e um commit (push se o SP o permitir). Listar as vagas e seguir sem esperar resposta. Handoff só entre vagas: com pouco contexto, acabar ou reverter a edição em curso e commitar o verde antes.

## Feito quando

Todas as fases `[OK]` com evidência, gates e integração verdes, prova registada, sem bloqueios abertos, LFS (`references/da-detalhe.md`). Dogfood (skill `verify` §Dogfood): o artefacto foi usado de facto e julgado usável (agente e humano); difícil de usar = não está feito. Faltando algo: não está feito; reportar o que falta.
