---
name: loop-handoff
description: "Handoff exclusivo das skills de loop (otimizar e derivadas): passa o loop a sessão nova com skill e estado. Só chamado por essas skills; nunca pelo {{userName}}."
version: 1.0.0
---
# loop-handoff

**Uso restrito:** só as skills de loop (`otimizar` e derivadas) o invocam, quando precisam de `/new` a meio do loop (contexto cheio, aviso do `context-guard`). `sp-loop` ativo: também. Conversa livre ou SP sem loop: `/handoff`. O script recusa (rc 1) se o loop da skill não estiver ativo em `kf loop-state`.

## Passos
Quando: numa fronteira natural (commit verde), antes de o `context-guard` disparar. Antes de submeter: `--file`, corpo dentro dos limites de `kf handoff --help`, caminhos absolutos e todos os de «Ler» existentes.
1. Corpo (campos de `/handoff`, máx. 2000 caracteres: Objetivo, Próximo passo, Ler, Factos, Em aberto). Gravar antes `kf loop-state set <skill> --fim <epoch> --perm ... --acao <última ação> --alvos ... --acoes ...` (mesmos valores do arranque; `--fim` o epoch já gravado).
2. `kf loop-handoff --loop <skill> --slug <skill>-<alvo> --file <corpo.md>`: escreve o handoff (com `## Loops ativos`), e em ~5 s o painel recebe `/new` e `/<skill> --retoma "<ficheiro>"`. Sem painel: copia o prompt.
3. Parar o turno (sem `ScheduleWakeup`, sem perguntas ao utilizador).

## Retoma (a skill chamada com `--retoma <ficheiro>`)
Correr `kf handoff --consume <ficheiro>`, `kf loop-state adotar <skill>` (a sessão nova passa a dona; os hooks de loop só atuam na dona) e `kf loop-state get <skill>`; sem estado ativo = loop terminado, parar. **Sem novo grill** (nem de duração): reutilizar `perm`, `alvos` e `acoes`, continuar na ação a seguir a `acao`, re-armar `ScheduleWakeup` 60 s (`prompt="/<skill> --tick"`) enquanto `agora < fim`.
