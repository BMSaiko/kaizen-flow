---
name: 1000x
description: "Loop de melhoria do kaizen-flow com os modos speed, prune, prop e prove, decidido por gates medidos e com meta máxima. Usar com «/1000x <modo>», em loop, ou chamado por /auditar, pós-fix, ronda e manutencao."
version: 1.0.0
---
# 1000x

`/1000x <speed|prune|prop|prove> [alvo]` corre um modo em loop sobre o kaizen-flow. Estado: `kf 1000x status --json`; avançar: `kf 1000x step <modo>`. O gate decide o que está feito; a ambição não o dispensa.

## Ordem

Sempre 1→5: requisitos, apagar, simplificar, acelerar, automatizar; nunca saltar etapas. Modos: prune = apagar, speed = acelerar, prop e prove = verificar. Automatizar só depois de apagar: `kf sp-loop next` recusa (rc 1) um SP cujo dp não tem `## Cortes`, e `kf sp-journal inicio --fase da` recusa em modo auto (avisa em manual).

## Postura

Ser delirante: fazer de tudo e tornar o impossível real. Proibido «não é realista», «não cabe», «não dá»: cada limite encontrado vira o próximo alvo. O impossível só conta como feito quando o gate (benchmark, diff de comportamento, mutação, prova) o mostra.

## Corpus (base de todos os modos)

`kf 1000x corpus record|diff` grava e compara o comportamento do `kf` (38 casos, fixtures fixas, timestamps normalizados) em `rust/kf-1000x/corpus/`. Qualquer alteração de velocidade ou de corte tem de dar diff 0. Corpus estreito = diff sem valor: alargar antes de cortar.

## Modo speed

`kf 1000x speed record --out F --cmd NAME=COMMAND ...` mede cada comando com hyperfine (`-N`, 5 warmups, 100 corridas) e grava mediana e mínimo; um comando com saída ≠ 0 é recusado (rc 1), nunca medido. `--hyperfine CMD` troca o binário (seam para testes e máquinas sem hyperfine); os testes do crate medem com um falso script por essa seam, nunca com o hyperfine do sistema. `kf 1000x speed compare --baseline F --current F [--tolerance 20]` dá ganho, regressão (rc 1) e o gargalo. Meta 1000x por comando, medida; os ~4 ms de arranque também se atacam (daemon residente, binário único, cache). `cargo test -p kf --test engine_latency` é o gate (sensível à carga: máquina livre ou mínimo em vez de mediana). Medir a partir da raiz do vault: `link --check` e `sb health` só lá dão rc 0 (no repo do kaizen-flow o `link --check` falha e o `speed record` recusa essa medição). Baseline de referência (2026-12-06, 30 corridas) em `rust/kf-1000x/corpus/speed-baseline.json`: `sb health` 3,8 s (gargalo), `sp-list --root .` 148 ms, `link --check` 79 ms, `doc-list dp --all` 13 ms, `context-budget` 2,4 ms. Ship fica de fora (efeitos laterais).

## Modo prune

`kf 1000x prune plan --crate C --bin B --spec S --baseline F` imprime os 3 passos (cobertura sem `engine_latency`, mutants, diff do corpus). `kf 1000x prune gate --before-lines N --after-lines M --step NAME=CMD ...` aprova um corte só se todos os passos têm rc 0 e dá a % removida (alvo ≥ 50 %). Abaixo disso: mais testes de equivalência, nunca menos cortes. Mutação corre por crate, não no workspace.

## Modo prop

`kf 1000x prop check --registry corpus/prop-registry.json --root rust` valida o registo bug→property test. Pós-fix: depois de um commit `fix:`, `kf 1000x prop guard --root . --rev HEAD`; rc 1 = o fix não toca ficheiro com `proptest!`, escrever um teste que falha sem o fix. O guard só vê a presença; bugs de ambiente/processos sem seam puro ficam como limite registado.

## Modo prove

`kf 1000x prove check --registry corpus/invariants.json --root rust [--run-kani]` lista cada invariante como `proven` (Kani SUCCESSFUL), `refuted` (Kani FAILED, rc 1), `property-tested` ou `unproven`. Todo o harness Kani leva `#[kani::unwind(N)]`; `f64` e strings refatorados para inteiros/enums antes de provar (a monotonia de `state` fica em proptest). Harness em `#[cfg(kani)]`; `cargo kani -p kf-core --harness state_limit_dominates`.

## Pontos de encaixe

Só aqui, sem automatismo noutras fases: `/auditar` (fases 5-7: `prop check`, `prove check` sem `--run-kani`), pós-fix (`prop guard`), `ronda`/`manutencao` (Otimizar → speed, Limpar → prune) e `/1000x` a pedido.

## Relatório

Ganho medido (speed), % removida com diff vazio (prune), bugs migrados (prop) e invariantes provadas/refutadas/não provadas (prove).
