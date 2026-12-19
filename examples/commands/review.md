---
description: Review a file for bugs (read-only)
argument-hint: "[path]"
mode: plan
---
Review @$1 for correctness bugs, edge cases and unclear code.
Read the file and anything it directly depends on, then report
findings ordered by severity with file:line references.
Do not edit anything — this command runs in plan mode.
Extra context from me: $ARGUMENTS
