# {projeto}: design system

Fonte de verdade dos valores: `design/tokens.json` (W3C DTCG). Este ficheiro diz o porquê e o como; nunca repete valores.
Validar: `kaizen ds validate`. Exportar: `kaizen ds export` (gera `design/tokens.css` e `design/tailwind.preset.js`).

## Princípios
- (3 a 5 frases curtas que decidem conflitos de design: ex. clareza antes de ornamento)

## Voz e tom
- (como o produto fala: pessoa, registo, o que nunca diz)

## Layout
- Espaçamento só da escala `space.*` (múltiplos de 4px); sem valores soltos.
- Breakpoints `breakpoint.*`; desenhar do mais pequeno para o maior.
- Cor só por papel semântico (`color.light|dark.*`), nunca pela paleta crua.

## Acessibilidade (WCAG 2.2 AA)
- Texto >= 4.5:1; componentes de UI e foco >= 3:1; os pares estão em `$extensions.kaizen.contrast` e `ds-validate` falha se algum cair.
- Foco visível em todos os controlos; alvo de toque >= 24x24px; respeitar `prefers-reduced-motion`.

## Componentes
Para cada componente: finalidade, variantes, estados (repouso, hover, foco, ativo, desativado, erro, a carregar), tokens usados, regras de a11y.

| Componente | Variantes | Estados | Tokens |
|---|---|---|---|
| Botão | primário, secundário, fantasma | todos | `primary`, `on-primary`, `radius.md`, `space.2/4` |
| Campo de texto | normal, erro | todos | `border`, `text`, `danger`, `radius.md` |
| (acrescentar) | | | |
