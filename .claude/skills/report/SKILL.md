---
name: report
version: 1.0.0
description: Report da fase ship do michi (alterado, verificado, provas, dificuldades, em aberto) montado do SP, dos gates e do git; sem commit.
---
# report

`/report [<SP>]` — fase ship do michi. Monta o report só com fontes duráveis; nunca inventa RC nem resultados.

## Como
1. Na **worktree do SP**: `kf sp-report <slug> --gates` (corre os `gates:` do SP e regista o RC; sem `--gates` o RC fica «não corrido»). `--base` muda a base do diff (omissão: `main`, senão `master`).
2. Rever o output e completar à mão o que o script não sabe: dificuldades reais (ver abaixo) e o que fica em aberto fora dos critérios.
3. Apresentar ao BMS. O report não faz commit nem push. Em `modo: manual`, o commit só depois de o BMS aprovar o report (e do `/reflect`); em auto, seguir sem esperar.

## Formato fixo (`references/report-template.md`)
`Alterado` (diff stat) · `Verificado` (comando + RC) · `Provas` (`## Prova`, caminhos absolutos de `proofs/`) · `Dificuldades` · `Em aberto` (critérios `- [ ]`). Done único: dono `michi/references/michi-gates.md` §Done.

Pacote de provas (SPs de 2026-11-13 em diante): `kf sp-provas <slug>` cria `sp/proofs/<slug>/provas.json` + `diagrama.svg` + `gates.svg`; `--imagem F --tipo antes|depois --legenda L` anexa capturas da app (obrigatório `depois` com `ui: sim`); `--validar provas.json`. O `kf sp-fechar` corre-o e recusa o fecho se for inválido (`--sem-prova "motivo"` dispensa e regista).

## Regras
- **Dificuldades é obrigatória e não vazia.** Vem das linhas `Reflect <fase>:` com causa do `## Reflect` do SP. Sem nenhuma, o script avisa e sai com rc 3: correr `/reflect` ou escrever «nenhuma» com a justificação.
- Dificuldades reais, não higienizadas: o que falhou, quantas rondas custou, o que ficou por resolver.
- Falha de gate = corrigir a causa e repetir; o report só mostra o RC final verde (ou o vermelho, dito).
- Sem sub-agentes. Precisa de um SP como fonte; em sessão livre não há report automático.