# Baseline kf bottlenecks (2026-12-12..)

```
sessions 341
model 11h40
tools 40h25
total 261h07
polls 278
tool errors 905

errors by cause
   231  other
   196  push-guard
   161  approval
    87  killed
    86  ask-refused
    67  worktree-guard
    56  tool-missing
    11  edit-without-read
    10  inodes

hooks by time
   271     13506 ms  if command -v study >/dev/null 2>&1; then study due --all | awk -F'\t' '{n[$1]++} END {for (t in n) print "study due: " t " " n[t]}'; fi
    52     12994 ms  python -I "$CLAUDE_PROJECT_DIR/scripts/health.py" --hook
   221     12231 ms  kf health --hook
   212     11856 ms  kf wt-curator --hook
     5     10675 ms  kf notes-hook --hook
     8     10046 ms  kf sp-envelhecer --hook
   520      9805 ms  kf ask-timeout pre pre
   131      4237 ms  kf slow-cmd
    21      3932 ms  python -I "$CLAUDE_PROJECT_DIR/scripts/wt-curator.py" --hook
    40      3876 ms  kf sp-loop check

tool calls
  8265  Bash
   614  AskUserQuestion
   227  Read
   223  Skill
   128  Write
   115  Edit
    50  WebSearch
    37  ScheduleWakeup
    36  Monitor
    32  Grep
inodes /tmp: 29%
kf-* entries in /tmp: 9831
```
