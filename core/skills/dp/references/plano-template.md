# Template do `_PLAN_*.md` (contrato DP → DA)

Caminho: `knowledge/projects/<projeto>/plans/_draft/_PLAN_YYYYMMDD_HHMMSS.md`. Validar: `kf plan-validate <plano>`; `--gates` imprime o bloco `gates:` para o SP.

```markdown
---
status: DRAFT
project: <name>
scope-gate: Full/Delta/Skipped
research-brief: <path-to-brief>
created: YYYY-MM-DDTHH:MM:SS
---

# Plan: <goal>

## Executive Summary
{Scope Gate, 2-3 frases}

## Problem Statement
## Context & Analysis
## Assumptions
- {as críticas marcadas ⚠️}

## Phases
### 1. <nome>
- **What:** 1-2 linhas
- **Scope:** caminhos ou sistemas tocados
- **Done when:** critério observável
- **Gate:** `<comando copiável para gates: do SP>`
- **Risco:** <risco> | mitigação: <m> | gatilho: <g>
- **Time-box:** X min
- **Parallel:** [fases independentes]

## Risks
- {top 3, com mitigação e gatilho}

## Out of Scope
## Cortes
- {requisito, fase ou secção do SP apagado antes de planear, com razão; ou «nenhum: <razão>»}
## Rollback Plan
## Open Questions
```

Cada fase é um ciclo TDD (Seams → Red → Green → tautologia). Sem código no corpo.

## Anti-padrões
Planear sem Brief do DR; fase sem Done when/Gate; >7 fases (dividir em sub-planos); código no corpo; iteração infinita; ignorar baixa confiança do Brief; saltar o Quality Gate; caminhos hardcoded (`sb_resolve`); assumir paralelismo sem verificar.

## Adaptação Claude Code
Mapa `sb_*` → ferramentas nativas, `bash find/grep` proibido e `Agent` proibido: dono `AGENTS.md` (§Ferramentas do vault e §Sessão e execução).
