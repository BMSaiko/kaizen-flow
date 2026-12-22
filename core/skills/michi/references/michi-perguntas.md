# Pergunta ao utilizador

Protocolo neutro: `kf perguntar --pergunta T --opcao A --opcao B [--recomendada A] [--default A --timeout S] [--multipla]`.

- Imprime o bloco de decisão e regista a pergunta. Mostrar o bloco ao {{userName}} e registar a resposta com `kf resposta <número|texto> [--id ID]`; ler com `kf resposta --ler`.
- Sem resposta: com `--default`, o timeout vale como consentimento (`--esperar` bloqueia até lá; `ASK_TIMEOUT_S=0` desliga). Um timeout nunca autoriza apagar: nesses casos sem `--default`.
- Em loop ou com `--auto` devolve logo o defeito (`--default`, senão `--recomendada`); sem nenhum, rc 3 = bloqueado.
- Várias perguntas: um `kf perguntar` por pergunta.
- Adaptador opcional quando a harness tem ferramenta própria de perguntas: `adapter-claude-perguntas.md`.
