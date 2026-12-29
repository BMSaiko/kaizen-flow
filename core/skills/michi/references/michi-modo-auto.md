# michi — modo auto (2026-10-21)

`/michi --auto <SP>` ou `modo: auto` no frontmatter do SP. Executa as fases obrigatórias sem perguntas e fecha o SP sozinho.

## Proibições (único sítio; SKILL.md e AGENTS.md só apontam para aqui)
- `--force`, `reset --hard`, `clean -f`, `git add -A`/`.` (stage sempre explícito).
- Push, PR e merge só se o SP os autorizar (`push: auto` / `pr: auto` / `merge: auto`, ver «Autorizações do SP»); sem o campo, nunca.
- Apagar ficheiros fora do SP; exceções: o `COMMIT_*.md` que originou o commit e temporários próprios (scratchpad).
- Ler segredos (`.env*`, `*.key`, `*.pem`, … — regra crítica 8 do AGENTS.md).
- Commitar ou mover para Done com gate ou prova a falhar.
- Alterar `user.name`/`user.email`; `Co-Authored-By` ou atribuição a agentes.

## Autorizações do SP (único sítio)
Frontmatter `commit`, `push`, `pr`, `merge` (`auto|pergunta|nunca`; merge só `auto|nunca`) e `restricoes` (texto), gravados por `kf sp-new --commit/--push/--pr/--merge/--restricoes` e validados por `kf sp-validate` (push `auto` exige commit ≠ `nunca`; pr `auto` exige push `auto`; merge `auto` exige pr `auto`).
**Defeito: full auto** em todos os projetos (`modo: auto` e commit, push, pr e merge `auto`; o `kf sp-new` aplica-o sem perguntar). Restringem-no `destinos` em `kaizen.config.json` (`{projeto: vault|repo}` ou valor inválido = merge `nunca`), o método do projeto (commit, push, pr) e as flags explícitas, que ganham sempre; derivados incompatíveis rebaixam. SPs existentes não mudam. Valem no fecho em modo auto **e** manual:
| Valor | Fecho |
|---|---|
| `auto` | commit local (skill `commit`) · push (skill `push`, sem force) · PR via `gh` sem atribuição, sem perguntar |
| `pergunta` | `kf perguntar` como no fluxo normal |
| `nunca` | nem propõe |
- **Método do projeto** (chave `desenvolvimento` em `kaizen.config.json`: `worktree-pr` = commit/push/pr `auto` + vigia e merge do PR se verde por `kf pr-fechar`; `worktree-merge` = commit `auto`, push/pr `nunca`; `direto` = `pergunta`): precedência SP > método > `pergunta`. O merge autónomo exige ainda método `worktree-pr` com `pr_merge: auto-se-verde`: sem método, `merge: auto` no SP não chega e o `kf next` pede o merge ao humano. Autorizações via `kf engine autorizacoes --file <SP> --repo <repo> --ramo <ramo> --json` e `kf engine precisa --file <SP> --acao <acao> --repo <repo> --ramo <ramo> --json`. Guarda: HEAD no `ramo_principal` (ou main/master) volta tudo a `pergunta`. `pr-fechar` nunca usa `--admin`; conflito ou review pedida = SP `bloqueado`, sem merge. **Merge só com gates locais e CI verdes**; vigia sem perguntar ao user. `pr-fechar` rc 13 (check do PR ou gate local vermelho, tentativa < `--max-tentativas`, defeito 3): ler logs (`gh run view --log-failed`), corrigir na worktree, commit+push e repetir `pr-fechar --tentativa n+1`, em ciclo até verde; esgotadas as tentativas = SP `bloqueado` com o URL do PR, sem merge. **Projeto kaizenflow**: o vault usa o clone por symlinks; `sp-fechar` recusa o fecho se `kf link --check` listar pendentes ou o clone estiver sujo (atualizar = `git pull --ff-only` no clone e `kf link --apply`).
- Sem campo (SP antigo): mantém o comportamento antigo (`pergunta`; em modo auto, commit local sem push nem PR).
- **Ship obrigatório** (SP de repo de código com `date` ≥ 2026-12-18): `kf sp-validate` exige `pr: auto`, `merge` explícito e a fase Ship em «7. Steps»; `kf sp-new` grava o merge (defeito `auto`; `--merge` explícito ganha; merge `auto` exige pr `auto`) e imprime-o; `kf sp-fechar` só move para Done com o PR do `## Report` merged (`gh pr view --json state,mergedAt`), senão o SP fica em Doing; `kf ship-proof` falha em SP Done sem PR merged (corre no CI quando há `sps/`).
- `merge: nunca` com PR aberto: regista o URL do PR em `## Report modo auto` e não faz merge. Vault: fecha com merge worktree→master e push, sem PR.
- `permitir` (allowlist, `;`-separada, `kf sp-new --permitir` repetível) e `## Decisões` (`--decisao`, decisões do grill): **consultar antes de perguntar**. Comando em `permitir` corre sem pedir; o resto pergunta. `kf engine precisa --file <SP> --acao <acao> --json` decide (acao = `commit|push|pr` ou o comando). Irreversíveis (`--force`, `reset --hard`, `git add -A`, segredos) perguntam sempre e `kf sp-validate`/`kf sp-new` recusam-nos em `permitir`. Decisão já em `## Decisões`: não repetir a pergunta.
- `restricoes` é lido no arranque e cumprido à letra (pastas intocáveis, repos, ações externas); em dúvida, o mais conservador.

## Pergunta normal → ação auto
| Normal | Auto |
|---|---|
| «go» por fase, pergunta de dúvida | decide sozinho e regista em `## Decisões modo auto`: `- dúvida: … → decisão: … (porquê)` |
| `/sp-handoff` pergunta sim/não; sessão suja pergunta limpar | `--launch --auto` direto |
| Prova em falta: bloquear e perguntar | prova alternativa e «sem prova» no SP |
| Propor commit com `kf perguntar` | fecho automático (abaixo) |

## Fases com evidência (auto)
Os comandos que provam (`gate --full`, `auditar`, `ci-watch`, `pr-fechar`) registam sozinhos; as fases sem comando usam `kf sp-journal done --fase F --evidencia E`. Em `modo: auto` cada fase fecha com `kf sp-journal evidencia --fase <F> --cmd "<comando>" --rc <n> --ref <pr#N|run#ID>` (em `verificar`, a review regista-se à parte com `--passo review`; comando real, rc, referência de PR ou CI); nunca `skip` silencioso. Fecho com prova: PR fundido + `kf gate --full` rc=0 + CI verde → `kf sp-fechar <slug> --auto-evidencia` regista as fases em falta como `auto-evidencia: cmd=… rc=… ref=…` (rastreável); sem PR fundido ou CI verde recusa. `--sem-fases "motivo"` continua só do BMS. Com wakeup armado (`kf sp-loop wait --id X --delay N` ou `tick-arm`) o Stop hook `sp-loop check` não pede o michi.

## Fecho (só com gates e prova verdes)
1. `kf sp-fechar <slug>` (antes do commit) — comando canónico, num só passo: gates (ou `test-fast` se o SP não declara gates) → docs → prova/pacote de provas → `context-budget` → move para Done → limpa `.kaizen/estado/<slug>` → gera `COMMIT_*.md` com stage explícito (não executa). Falha = não move e deixa o SP em Doing; recusa SP fora de Doing e clone/`kf link` dessincronizado. Opções: `--next` (avança a mãe em vez de fechar), `--sem-commit` (com `commit: nunca`), `--sem-testes`, `--sem-prova "motivo"`, `--msg "<assunto>"`, `--commit-dir <repo>` (repo de código). `kf sp-move <slug> done` é a alternativa parcial — só move, sem gates, prova nem commit.
2. Se `commit` ≠ `nunca`: executar o `COMMIT_*.md` gerado no passo 1 (skill `commit`: stage explícito, commit local, autor {{userFullName}}) e apagar o `COMMIT_*.md`.
3. Repo de código: commit local por fase (assunto ≤72). Push/PR só conforme «Autorizações do SP».
4. **Continuar sozinho, nunca parar para perguntar «sigo?»** (2026-10-25): fechado um SP em auto, `kf sp-list --status todo` e executar já o próximo elegível (dependências em Done), até não haver nenhum; a mãe com todos os filhos Done fecha também. Parar só por paragem/gate falhado. Se foi lançado por `sp-handoff --spawn`: só reporta feito/falhado com `kf sp-estado <SP> done|falhou --msg "<texto>"` (também na paragem) e fecha o painel; sem `sp-list` nem `sp-handoff --launch`. Fora da fila, com filho seguinte: `sp-handoff --launch --auto`. Num painel `sp-autor`: nem SP seguinte nem `sp-handoff --launch`; grava `kf sp-estado <slug> done` e fecha.
4b. **Obrigatório: fechar o painel do SP fechado** (2026-11-23): se foi lançado com `sp-handoff --spawn`, fechar o seu painel (`kf pane close <ID>`) e gravar `done` no estado (`sp-fechar` limpa `.kaizen/estado/<slug>`, não fecha painéis). Painel aberto de SP já fechado ocupa vaga e aparece como ativo em `kf sp-estado --listar`.
5. `git rev-parse --abbrev-ref HEAD` = `master` (SB-VERIFY).

## Paragem
Só para quem: ação irreversível ou externa não autorizada, gate/prova falhada após 2 tentativas, ou dúvida que invalida a §3 do SP (spec). Não commita, não move para Done, regista em `## Report modo auto` reverte ao checkpoint e para.
Checkpoint (opcional): antes de fazer, `kf michi-checkpoint save --slug <SP>`. Na paragem: `restore --slug <SP>` mostra o plano; em auto, `--apply` e regista a reversão no Report; em manual, `kf perguntar` antes de `--apply` (recusa se o HEAD mudou).
Escalada de modelo (paragem por gate, `escalar: sim`, nível acima em `modelos.json`, uma só vez): `kf perguntar` «Relançar em <modelo seguinte>?» e, com sim, `kf sp-handoff --launch <SP> --auto --nivel <seguinte>` (`- escalado: <de> → <para>` no Report). Retoma escalada (prompt «Escalada de modelo»): ler primeiro `## Paragem DA` do SP (passo, tentativas, causa) e retomar desse passo.

## Report (`## Report modo auto` no SP + resumo curto no chat)
correu bem · correu mal · corrigido · commits (hash + assunto) · próximo passo.

## Modo de arranque (único sítio da regra)
Em ciclo novo (`/michi <SP|ideia>`), decidir por esta ordem; a primeira que se aplica ganha:
1. `--auto` explícito → auto, sem pergunta (inclui relançamentos `sp-handoff --launch --auto` e `[context-guard]`).
2. `modo: auto` no frontmatter do SP → auto, sem pergunta; `modo: manual` → sem auto, sem pergunta (definido pelo `/super-prompt`/`sp-new --modo`). Sem o campo: segue para 3-5.
3. `help`, `skip <fase>`, `go to DA` → sem pergunta (não é arranque de ciclo).
4. SP em Doing com modo já registado (`## Decisões modo auto` ou `## Progresso`) → retomar nesse modo, sem repetir.
5. Caso contrário: auto, sem pergunta. Manual só com `modo: manual`, definido na criação do SP.

Sessão suja: em auto, relançar com `--launch --auto` sem perguntar; em manual, `kf perguntar` «limpar sessão?» (sim/não).
