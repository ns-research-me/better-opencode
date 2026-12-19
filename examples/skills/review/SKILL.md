---
name: review
description: Review code for bugs, missing tests and house-style issues. Use when asked to review a diff, file or pull request.
---

# Review

1. Read the diff (`git_diff`) and every touched file in full.
2. Load `references/checklist.md` with the `load_skill` tool
   (`name: "review"`, `resource: "references/checklist.md"`)
   and check each item.
3. Report findings by severity (bug / risk / nit), each with
   `file:line` and a concrete suggested fix. Say plainly when
   a category has no findings instead of inventing some.
