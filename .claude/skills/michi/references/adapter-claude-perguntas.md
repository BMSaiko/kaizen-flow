# Adaptador claude: perguntas

Só quando a ferramenta `AskUserQuestion` existe na sessão; substitui `kf perguntar` e `kf resposta` para a mesma decisão.

- Uma chamada por ronda, até 4 perguntas; `header` ≤12 car.; `question` autossuficiente.
- 2-4 opções, a recomendada primeiro com «(Recommended)»; `description` com a razão; resposta livre via «Other» (nunca criar «Outro»).
- `--multipla` = `multiSelect: true`.
- Os hooks `kf ask-guard`, `kf ask-loop-block` e `kf ask-timeout` aplicam-se a esta ferramenta.
