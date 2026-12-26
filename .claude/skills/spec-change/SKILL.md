---
name: spec-change
description: Changes or extends a spec. Analyzes the impact, asks what is needed, updates the plan and the criteria, and returns it to pending.
argument-hint: "@specs/NN-slug.md <what to change>"
disable-model-invocation: true
allowed-tools: Read, Glob, Grep, Edit, Write, AskUserQuestion, Bash(git status:*), Bash(git log:*), Bash(git diff:*), Bash(git show:*), Bash(git branch:*), Bash(ls:*), Bash(cat:*), Bash(date:*), Bash(echo:*), WebSearch, WebFetch
---

# /spec-change

Change the spec, not the code. Reply in the language the developer uses. 

## Any agent

- Follow this skill only if the developer asked for it by name, such as `/spec-change` or `$spec-change`.
  If you loaded it on your own, stop and suggest it instead.
- Some agents do not fill in the data below. If you see a placeholder instead of the arguments, use what the developer wrote
  with the command. If you see a command instead of its result, run it, or its equivalent in your shell, before continuing.
- If you do not have a tool named here, use your equivalent. Without `AskUserQuestion` or a similar one, or if it
  fails, write the questions as a numbered list with lettered options and end your turn. Never answer them yourself.
- Commands are written `/name`. If your agent uses another form, such as `$name` in Codex, write them that way.

## Data

Arguments: $ARGUMENTS

Today:
!`date +%F`

Existing specs:
!`ls specs/ 2>/dev/null || echo "The specs/ folder does not exist yet"`

Pending changes:
!`git status --short 2>/dev/null || echo "NOT A GIT REPOSITORY"`

Current branch:
!`git branch --show-current 2>/dev/null || echo "none"`

## Find the spec

The first word of the arguments says which spec: a path (`specs/39-x.md`, with or without `@`), a number (`39`) or a
slug. If it is missing, use the only spec that fits this command; if several fit, show them and ask. If it does not
exist, show the closest ones and stop.

The metadata is the quote under the title: `> **Status:** Approved`. Labels and values are in the language of the spec, so
read them by meaning (Borrador/Draft/Pendiente = `pending`, Aprobado = `approved`, En progreso/En verificación =
`in-progress`, Implementado = `implemented`, Obsoleto = `obsolete`). `—` means empty. When you update a value, keep the
language of the file and the two spaces at the end of the line. Some specs have YAML front matter instead: update it in its
own format. Do not convert the file.

## Keep the plan in sync

If `docs/SPEC-PLAN.md` exists and has this spec, update its row in the table every time you change the status or the target
version of the spec. Both files go in the same commit.

- Find the row by the link to the spec or, if it has none, by number and topic. Then add the link:
  `[39](../specs/39-x.md)`.
- Use the words and the language of the plan. Change only that row, never the prompts.
- If the spec is not in the plan, or there is no plan, do nothing.
- When the spec becomes `implemented`, end your reply with the next entry that has no spec: `/spec NN`.

## Steps

1. Read the spec and the code it affects. If the change was not described, ask for it.
2. Check the status:
   - `implemented`: do not rewrite what was already delivered. For a correction, recommend `/spec-fix`; for something new,
     `/spec` with a spec that depends on this one. Stop.
   - `obsolete`: propose a new spec. Stop.
   - `in-progress` with uncommitted code: say it first. It must be committed or finished before `/spec-impl` can continue.
3. Analyze the impact: scope, data, steps, criteria, version, risks and other specs. Say if the change contradicts a previous
   decision, or if it is large enough to be another spec.
4. Ask what the change leaves open with `AskUserQuestion`: concrete options, the recommended one first. If the tool is not
   available, write a numbered list and wait. Do not ask what is already decided.
5. Update every affected section so that the spec reads as one document, without leftovers of the previous version.
   - A finished step stays ticked and is not edited. If its result must change, add a new step.
   - Update the target version if the kind of change is different.
   - Move the replaced decision to the rejected ones, with the reason.
   - Add a line to the history: date, what changed and why.
6. Set the status to `pending` and empty the approved date. The previous approval was for another text.
   Update its row in the plan.
7. Read it again: every criterion has a step, and nothing is contradictory.
8. Reply with what changed, its impact and the next command: `/spec-approved @<path>`. Do not commit or implement.
