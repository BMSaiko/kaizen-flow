# Agent commands

Typed inside Claude Code / Codex, not in the shell. These are skills and prompt files; they call the `kf` commands in [commands](commands.md). In Codex, if your version has no slash commands, say the same words ("run the michi skill on this story") and the agent follows `.agents/skills/<name>/SKILL.md`. The skill text is in Portuguese; the agent answers in your language.

| Command | Arguments | What it does |
|---|---|---|
| `/sp [topic]` | topic of the story | Builds a **Super Prompt** (SP = one user story with 8 fixed sections: role, context, objective, success criteria, constraints, seams, steps, done-when). Chains brainstorm, SWOT, grill-me and deep research, then writes it to `sp/TODO` with `kf sp-new`. |
| `/michi [--auto] <idea or SP file>` | an idea, or the path of an SP | Runs the whole improvement cycle on one story. |
| `/sp-list [flags]` | same flags as `kf sp-list` | Lists open stories, then offers a picker to start one. |
| `/sp-handoff [slug]` | optional slug | Logs progress in the story in Doing, prints the `/michi <path>` to resume, and (if you say yes) clears the context and resumes in the same pane. |
| `/handoff [slug]` | optional short name | Like `/sp-handoff`, for a free conversation with no story: writes an ephemeral handoff (`kf handoff --write`), and (if you say yes) clears the context; the new session runs `kf handoff --consume`, which prints and deletes it. |
| `/auditar [rapido|normal|total]` | optional mode | Read-only audit that detects the context (vault, code, story/PR, UI) and reports what is wrong (`kf auditar`); `--criar-sps` turns findings into fix stories; `kf auditar ciclo` loops fix and re-audit until approved. |
| `/verify` | none | Builds the project, uses the change as a user would and tries to break it in an isolated folder; reports what ran and what happened |
| `/dogfood` | none | Does a real task with what was built, as its user would, and fixes what is hard to use |
| `/pr-fase` | | Used by the Ship phase (`/kf-ship`): opens the PR from the story, the pen test and the review (`kf pr-corpo`), following the story's `pr:` authorization. |
| `/kf-ship` | | Ships the current branch: test-contract guard (`kf ship-testes-guard`), review loop, PR, CI watch and merge only when green and the project method allows it (`kf pr-fechar`). |
| `/sp-loop` | | Runs several stories in sequence until all are Done (`kf sp-loop`); also the target of the session a loop handoff opens. |
| `/loop-handoff` | | Moves a running loop to a fresh session (`kf loop-handoff`); called by loop skills only. |
| `/report [<SP>]` | optional SP | Report phase of michi: assembles what changed, what was verified, real difficulties and what is open from the story, the gates and git (`kf sp-report <slug> --gates`); no commit. |
| `/reflect [phase\|final] [<SP>]` | optional | Reflect phase of michi: friction found and a fix to the workflow itself; `final` consolidates and routes quickfix/critical findings to apply now, the rest to backlog. Works alone or in a free session. |
| `/commit-msg [scope]` | optional scope | Generates `COMMIT_*.md` with an explicit stage and one conventional message; never commits, waits for the `/commit` confirmation. |
| `/commit [file]` | optional COMMIT file | Executes the stage and commit described in `COMMIT_*.md` (validates it first) and deletes the file; never pushes. |
| `/super-prompt` | idea | Builds the Super Prompt behind `/sp` (brainstorm, SWOT, grill-me, short research) and saves it as a story. |
| `/preflight` |  | Checks git, worktree and tools before a story and lists each problem with its safe fix (`kf sp-preflight`). |
| `/release` |  | Assisted release: semver from conventional commits, CHANGELOG, PR with gate proof; the tag is a human decision (`kf release`). |
| `/otimizar` | `<repo> <end time>` | Loop that improves and cleans a repo with before/after measurements, one commit per change and one PR with green CI. |
| `/1000x` | `<mode>` | Improvement loop of kaizen-flow itself (speed, prune, prop, prove), decided by measured gates. |
| `/bitter-lesson` | `[path] [--fix]` | Audits a project for what gains value with better models, what is scaffolding to test and what is broken. |
| `/bottlenecks` | `[--periodo semana\|mes]` | Bottleneck report from session transcripts and one story per bottleneck above the threshold. |
| `/cook` | `[task]` | Maximum completeness and correctness mode, on request. |
| `kf ask-guard`, `kf context-guard`, `kf sp-validate` | direct arguments | Guard commands the agent calls directly: `kf ask-guard (--message TEXT \| --transcript PATH) [--json]`, `kf context-guard [--transcript PATH | --tokens N | --stdin-json | --estimar] [--json]`, `kf sp-validate FILE... [--json]`; `--json` prints `{ok, reason, next}`; rc 0 ok, 1 block for ask-guard and sp-validate, while context-guard always exits 0 and the `ok` field carries the state. The stdin event mode remains as a deprecated alias. |
| `/grill-me`, `/dr`, `/dp`, `/da`, `/brainstorm`, `/swot` | topic | The building blocks michi chains; usable alone. |

## The michi cycle

Five phases. Only doing, verifying and shipping are required (`kf fase-check`); the story lists what it cuts under `## Cortes`. Stop after any step and resume later: `kf next` says the one command that comes next.

| Phase | Required | Skill or command | Done when |
|---|---|---|---|
| `entender` | no | `/dr`, `/grill-me` | what, why and risks are agreed (an 8-section story already has this) |
| `plano` | no | `/dp` | a plan with TDD-shaped steps and its cuts |
| `fazer` | yes | `/da` | the tests of each step pass, with proof saved in `proofs/` |
| `verificar` | yes | `kf sp-gates`, `/verify`, `/dogfood`, `/auditar`, `kf sp-revisor` | gates exit 0, no failure caused by the change and the review approves (`"review": false` in `kaizen.config.json` drops the review) |
| `ship` | yes | docs, `/kf-ship`, `/report`, `/reflect`, `/commit` | docs updated or `Docs: skip — <reason>`, CI green, `kf sp-fechar` |

A Super Prompt given as input usually skips `entender`. Say "skip <phase>" or "go to DA" to jump. If you say the work is wrong or broken, michi restarts at an earlier phase (default: `entender`).

## michi options

| Form | Effect |
|---|---|
| `/michi <idea>` | full cycle, starting by writing the story (`/super-prompt`) |
| `/michi <path/to/sp.md>` | start from an existing story (moved to Doing with `kf sp-move`); runs in auto unless the story sets `modo: manual` |
| `/michi --auto <sp>` (or `mode: auto` in the front matter) | no questions; commit, push, PR and merge follow the authorizations of the story (full auto by default) |
| `/michi help` | usage and supplementary skills |
| `skip <phase>`, `go to DA` | jump phases (the gates cannot be skipped) |

Typical flow: `/sp login page` (write the story) → `/michi <path to the story>` (do it) → review the report → confirm the commit. When the context fills up, `/sp-handoff` moves to a fresh one without losing the thread.
