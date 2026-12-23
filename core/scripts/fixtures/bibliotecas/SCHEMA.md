# Fronteira `kf config|modelos|disco` — JSON v1

Todas as respostas levam `"v": 1`. Python e `kf` produzem, para a mesma fixture, o mesmo objeto `esperado.json`
(compara-se JSON, nunca texto). Caminhos saem relativos à raiz da fixture, com `/`.

- `kf config <leitor> --repo <dir> [--project P] [--ramo R] --json` → `{"v":1,"valor":...}`. `all` junta todos os leitores
  (`destino`/`autorizacoes` por projeto `kaizen-flow|atlas|outro`, `metodo_autorizacoes` por ramo `main|agent/x`).
- `kf modelos <list|get|michi|args|resolve|sync> --config <f> --json` → `{"v":1,"valor":...,"avisos":[...]}`;
  erro de modelos → rc 2 e `{"v":1,"erro":"<msg>"}`.
- `kf disco dono --raiz <dir> --slug <s> --agora <t> --json` → `{"v":1,"valor":{estado,pid,painel,hb,ts}}`.
  `lock tomar|libertar|renovar` recebem `--pid <n>|null` do chamador (o pid do `kf` morre logo e deixaria o lock órfão);
  `tomar` ocupado → rc 3 e `{"v":1,"erro":"LockOcupado","dono":{...}}`.
- Caminho quente (`bloqueio`, `guardar`, `ler_json`, `LockSp` com heartbeat, leitores de config em ciclo) fica em Python;
  confirma-se pela medição do passo 9.

Fixtures: `config/<caso>/`, `modelos/<caso>/.claude/modelos.json` (+ alvos), `disco/<caso>/.kaizen/estado/sp.lock.json`
(`--agora 1050`; pid 2147483647 = morto). `esperado.json` em cada caso (regenerar: `KF_REGEN=1 pytest ...`).
