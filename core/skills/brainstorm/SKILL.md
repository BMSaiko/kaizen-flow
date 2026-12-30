---
name: brainstorm
description: Gera ideias e testa-as com um SWOT, com saída fixa e curta; o SWOT sozinho decide (go/no-go) ou otimiza. Usar com «/brainstorm» ou «/swot», quando pedem ideias («dá-me ideias para…»), nomes, abordagens ou uma decisão.
version: 3.1.0
---
# Brainstorm

Tema dado após `/brainstorm`. Gerar, agrupar, filtrar. Sem prosa de enchimento.

Responder no formato abaixo e terminar com os Picks.

## Passos
1. **Gerar** 8-10 ideias, sem filtro; 1 linha cada.
2. **Agrupar** em 2-5 temas (só se ajudar).
3. **Filtrar** com uma rubrica de 3-6 critérios gradáveis definida antes de comparar (ex.: esforço, ganho, risco) e um SWOT de 1 linha por ideia candidata (detalhe: §SWOT).
4. **Escolher** 1-3 Picks; justificar em 1 linha; dar o Next (menor ação concreta).

## Formato (fixo)

```
# Brainstorm: <tema>

## Ideias
- <ideia> — <1 linha>          (≤ 10)

## Picks
1. <ideia> — <porquê, 1 linha>
   - Next: <ação>
```

Limites: ≤ 10 ideias, ≤ 3 Picks, 1 linha por item.

Exemplo e variante com clusters: `references/formato.md`.

## SWOT

Com `/swot`, ou quando há que decidir sobre um assunto. Por defeito modo **Decisão** («devemos fazer isto?»). Se o pedido for melhorar algo existente («está lento», «processo partido») → modo **Otimização**: `references/swot-optimization.md`.

### Passos
1. **Enquadrar** numa frase: o que se decide e em que contexto.
2. **Quadrantes:** ≤ 4 linhas cada, específicas e com evidência («entregou 2 projetos com esta stack», não «boa equipa»). S e W internos; O e T externos.
3. **Cruzar:** SO (força agarra oportunidade) e WT (fraqueza + ameaça = o que mata).
4. **Recomendar:** 1 recomendação — constrangimento dominante + movimento mais alavancado.

### Formato (fixo)

```
# SWOT: <assunto>

| S | W |
|---|---|
| ... (≤4) | ... (≤4) |
| **O** | **T** |
| ... (≤4) | ... (≤4) |

**SO (fazer):** <1 linha>
**WT (evitar):** <1 linha>
**Recomendação:** <1-2 frases>
```

Parar nos 4 quadrantes: é um quadro de decisão, não um tratado.

Exemplos: `references/swot-examples.md`.
