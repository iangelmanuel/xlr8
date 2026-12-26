---
name: spec-plan
description: Turns a long message with many features into an ordered list of specs. Asks what is not clear, at most 15 questions, and writes or updates docs/SPEC-PLAN.md with a prompt for each spec, ready for /spec. Use it when the request is too large for one spec.
argument-hint: "<everything you want to build>"
disable-model-invocation: true
allowed-tools: Read, Glob, Grep, Edit, Write, AskUserQuestion, Bash(git status:*), Bash(git log:*), Bash(git diff:*), Bash(git show:*), Bash(git branch:*), Bash(ls:*), Bash(cat:*), Bash(date:*), Bash(echo:*), Bash(grep:*), WebSearch, WebFetch
---

# /spec-plan

Turn everything the developer asked for into an ordered list of specs, each with a prompt so clear that `/spec` has little
left to ask. Reply in the language the developer uses. **Do not write code or specs.** The only file you may create or
change is `docs/SPEC-PLAN.md`.

## Any agent

- Follow this skill only if the developer asked for it by name, such as `/spec-plan` or `$spec-plan`.
  If you loaded it on your own, stop and suggest it instead.
- Some agents do not fill in the data below. If you see a placeholder instead of the arguments, use what the developer wrote
  with the command. If you see a command instead of its result, run it, or its equivalent in your shell, before continuing.
- If you do not have a tool named here, use your equivalent. Without `AskUserQuestion` or a similar one, or if it
  fails, write the questions as a numbered list with lettered options and end your turn. Never answer them yourself.
- Commands are written `/name`. If your agent uses another form, such as `$name` in Codex, write them that way.

## Data

Request: $ARGUMENTS

Today:
!`date +%F`

Plan:
!`grep -E "^[|]" docs/SPEC-PLAN.md 2>/dev/null || echo "There is no plan"`

Existing specs:
!`ls specs/ 2>/dev/null || echo "The specs/ folder does not exist yet"`

Recent commits:
!`git log --oneline -15 2>/dev/null || echo "No history"`

If the request is empty and there is a plan, only update the table with the status, version and file of each spec in `specs/`,
say what changed and stop. If there is no plan either, ask what they want to build. If the request is a file, read it.

## 1. List every request

Write down every separate thing the message asks for, however small, including those hidden inside a longer sentence. This
list is your checklist until the end: nothing may disappear without the developer knowing.

Then study the project, in proportion to the request: its instructions and conventions, version, roadmap if there is one,
the last specs, the current plan, and the code each request touches. Mark which ones already exist, contradict each other,
depend on another, or are already in the plan or in a spec.

If everything fits in one spec, say so, recommend `/spec` and stop.

## 2. Ask

Start with the numbered list of what you understood, one line each, and what you found that matters. Then ask with
`AskUserQuestion`:

- **Think about every request, but ask at most 15 questions in total,** counting all the rounds. Fewer is better.
- Up to 4 related questions per round, the ones that change the most first. The next round depends on the answers.
- 2 to 4 concrete options each, the recommended one first with its reason and its real consequence in this project. The
  tool already adds a free answer.
- One question may settle the same doubt for several requests: "Do these three lists get the same filter?" Do not join
  unrelated doubts in one question to stay under the limit.

Ask what changes the result: what it must do exactly, what stays out, existing data, permissions, errors, how it looks,
libraries, priority. Do not ask what the project or the message already answers.

What you do not ask must not stay hidden:

- A small doubt with an obvious answer: decide it and show it as an assumption.
- A technical detail that needs a deeper study of the code: leave it in the prompt as "Decide in the spec".
- If more than 15 doubts are important, ask the 15 that change the most and list the others with your recommendation.

## 3. Propose the split

- One spec per result that can be delivered and checked alone. Join small related changes, and separate what touches
  different parts, has a different risk or is too large to review at once.
- Order: first what others depend on and the urgent fixes, then by value. Say why when it is not obvious.
- Number: continue after the highest one in `specs/` and in the plan.
- Version: recommend each one with SemVer, as if they were published in this order.

Show the table, which requests go in each spec, and the assumptions. Ask for a yes or for corrections before writing. This
confirmation does not count as one of the 15.

## 4. Write the plan

Read `template.md`, in the same folder as this file (`${CLAUDE_SKILL_DIR}`), and write `docs/SPEC-PLAN.md`.

- **Each prompt must work alone,** in a new conversation that did not see this one: include the decisions, names, values and
  limits the developer gave, without summarizing them away. To mention another spec, use its number.
- Write what must happen, not how to program it, unless the developer decided it.
- Never include passwords, keys or personal data. Say where they are configured.

If the plan already exists, it is updated, never written again from zero:

- Entries with a spec, whatever their status, are not edited. For a change in one of them, recommend `/spec-change`, or
  `/spec-fix` if it is implemented.
- Entries without a spec can be extended, split or reordered. Show what changes in step 3. Do not remove one without asking.
- If a number changes, change it everywhere: the row, the link, the heading and the other prompts that mention it.
- Correct the rows that do not match the real status of their spec.

## 5. Review it

Read the file again and correct it:

- Every request of your checklist is in exactly one prompt, or was left out by the developer.
- Every row has its section and its link works. Numbers are not repeated.
- No prompt depends on a later one, contradicts another, or says something vague such as "improve the design" without
  saying what must change.

## 6. Finish

Reply briefly with the number of specs, what was left as an assumption or outside, and the next command: `/spec NN`, with the
first pending number. Do not commit, do not create the specs, and stop.
