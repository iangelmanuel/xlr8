---
name: specflow
description: Spec-driven development for coding agents. Agree on what will be built before the code exists, then implement it with one commit per step. Start here to install the whole package and see its commands.
disable-model-invocation: true
allowed-tools: Read, Glob, AskUserQuestion, Bash(ls:*)
---

# SpecFlow

Agree on what will be built before the code exists. Your agent studies the project, asks what is not clear, writes a spec
and, once you approve it, implements it step by step with evidence that it works.

Repository, documentation and examples: [github.com/iangeldm/specflow](https://github.com/iangeldm/specflow)

## Install

This installs all the commands:

```bash
npx skills add iangeldm/specflow --skill '*'
```

If you installed only `specflow`, run `/specflow` and it offers to install the rest.

## Commands

| Command | What it does |
| --- | --- |
| `/spec <idea>` | Studies the project, asks and writes the spec |
| `/spec-approved @spec` | Approves it |
| `/spec-impl @spec` | Implements it, with one commit per step |
| `/spec-plan <many things>` | Splits a long request into ordered specs |
| `/spec-check @spec` | Checks the acceptance criteria |
| `/spec-change @spec <change>` | Changes or extends a spec |
| `/spec-fix @spec <problem>` | Fixes something already implemented |
| `/spec-ask @spec <question>` | Answers, or gives a critical opinion |
| `/spec-list` | Shows what is pending |

## Any agent

- Follow this skill only if the developer asked for it by name, such as `/specflow` or `$specflow`.
  If you loaded it on your own, stop and suggest it instead.
- Some agents do not fill in the data below. If you see a placeholder instead of the arguments, use what the developer wrote
  with the command. If you see a command instead of its result, run it, or its equivalent in your shell, before continuing.
- If you do not have a tool named here, use your equivalent. Without `AskUserQuestion` or a similar one, or if it
  fails, write the questions as a numbered list with lettered options and end your turn. Never answer them yourself.
- Commands are written `/name`. If your agent uses another form, such as `$name` in Codex, write them that way.

## When the developer runs it

Reply in the language the developer uses. Do not write code or specs.

1. Look at the folders next to the one of this skill (`${CLAUDE_SKILL_DIR}`): there must be one for each command of the table.
2. If any is missing, say which ones and ask whether to install them. With a yes, run the command below from the root of the
   project, with the agent in use (`claude-code`, `codex`, `cursor`...). Add `--global` only if this skill is in the
   personal folder of the developer instead of the project.

   ```bash
   npx skills add iangeldm/specflow --skill '*' --agent <agent> --yes
   ```

   Then check that the folders exist, and say that a new session may be needed to see the commands.
3. If they are all there, explain in a few lines the normal order (`/spec`, `/spec-approved`, `/spec-impl`) and suggest one
   next command: `/spec-list` if there are files in `specs/`, `/spec <idea>` if not.
