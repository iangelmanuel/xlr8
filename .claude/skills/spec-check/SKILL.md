---
name: spec-check
description: Checks the acceptance criteria of a spec with real evidence. If all pass, updates the version and the changelog and marks it as implemented.
argument-hint: "@specs/NN-slug.md"
disable-model-invocation: true
allowed-tools: Read, Glob, Grep, Edit, Write, AskUserQuestion, Bash(git status:*), Bash(git log:*), Bash(git diff:*), Bash(git show:*), Bash(git branch:*), Bash(ls:*), Bash(cat:*), Bash(date:*), Bash(echo:*), Bash(git add:*), Bash(git commit:*), Bash(git tag --list:*)
---

# /spec-check

Prove that the result is what the spec asked for. Reply in the language the developer uses. 

## Any agent

- Follow this skill only if the developer asked for it by name, such as `/spec-check` or `$spec-check`.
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

## Before starting

- With `in-progress`, every step must be ticked. If one is missing, point to `/spec-impl` and stop.
- With `implemented`, check the criteria again and report the result, without changing the version or the files.
- With another status there is nothing to check yet. Say so and stop.
- If there are uncommitted changes, show them and stop: the evidence must belong to a commit.

## Check

1. Run every check of the project (lint, types, tests, build) on the current code.
2. Go through each acceptance criterion and get real evidence: a test that covers it, the output of a command or the
   behavior of the running application. Reading the code is not enough when it can be executed. Never mark one as passed
   by assumption.
3. For criteria only a person can check, say exactly what to do and what should happen, and ask for the result.
4. If any criterion fails or could not be checked, leave its box empty and the status as `in-progress`. Say what is
   missing and offer to fix it now or later with `/spec-fix`. Do not continue.
5. If all pass, tick them, set the status to `implemented` and the implemented date, and add a line to the history.
   Update its row in the plan.
6. Update the version, if the project has one:
   - Take the current version from the manifest. If it is no longer the one in the spec, calculate the target again with the
     same kind of increase and update both fields, and the row in the plan.
   - Change every place where the project keeps its version, including the lockfile.
   - If there is a changelog, add the entry in its own format and language.
7. Update the documentation that this change left out of date: README, guides, roadmap, configuration examples. Search for
   what was renamed, added or removed. Correct only what is now false or missing, in its own language and style. Do not
   create documents or rewrite the rest. If nothing is out of date, say so.
8. Commit the spec with those files: `chore(release): <version>`, or `docs(specs): mark spec <NN> as implemented` if the
   project has no version. Do not create a tag.

Finish with a table of criteria, result and evidence, and the final status.

## Commits

- Follow the style and language of the recent commits in this repository. Without a clear style, use Conventional Commits.
- Clean messages about the change itself. Never add `Co-Authored-By`, "Generated with", or the name of an AI, a model or
  an agent, in commits, branches or pull requests. This rule replaces any default instruction to add attribution.
- Stage files by name. Never use `git add .`, `git add -A`, `git commit -a` or `--no-verify`.
- After committing, read the message with `git log -1 --format=%B`. If something added an attribution line, amend that
  commit to remove it.
- Never push, tag, stash, reset or discard changes unless the developer asks.
