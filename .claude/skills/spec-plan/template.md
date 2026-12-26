# Plan template

Copy the structure, not the examples. Write everything in the language of the existing specs or, if there are none, the
developer's. If the plan already exists, keep its own wording and columns.

- One row and one section per spec, in the order in which they should be built.
- The link of each topic is the heading as GitHub writes it: lowercase, without `·` or punctuation, accents kept, and one
  hyphen per space. `## 39 · Export to CSV` is `#39--export-to-csv`, with two hyphens after the number.
- Each prompt goes in a `text` block, ready to paste. If it contains a code block, open and close it with four backticks.
- Notes for people, such as a tool to install first, go between the heading and the block.
- Mention `docs/ROADMAP.md` or another document only if it exists.

````markdown
# Specs to create

Prompts ready for `/spec`, in order: paste one, or write `/spec` and its number. Each spec keeps the number it has here.
The versions assume this order.

| Spec | Topic | Version | Status |
| ---- | ----- | ------- | ------ |
| [38](../specs/38-advisor-panel.md) | [Advisor panel](#38--advisor-panel) | v1.3.0 | Implemented |
| 39 | [Export to CSV](#39--export-to-csv) | v1.4.0 | Pending |

## 38 · Advisor panel

```text
/spec Advisor panel (v1.3.0): one sentence with the goal and the limit of this spec.

- First point: what happens, where, and in which cases. Files, texts and values that are already known.
- Second point.

Out of scope: what could be expected and is not included.

Acceptance: how it is proved that it works, with numbers where they exist.
```

## 39 · Export to CSV

```text
/spec Export to CSV (v1.4.0): one sentence with the goal and the limit of this spec.

- First point.

Decide in the spec: technical details that need a deeper study of the code. Never something the developer should have been asked.

Out of scope: what is not included.

Acceptance: how it is proved that it works.
```
````

## Values

| Column | Values |
| --- | --- |
| Spec | The number. `/spec` turns it into a link to the file when it creates the spec |
| Topic | The title, with a link to its section |
| Version | The recommended one, such as `v1.4.0`. `—` if the project has no version, or the part it affects, such as `Web`, if that part has none |
| Status | Pending, Approved, In progress, Implemented, Obsolete. Pending also when the spec does not exist yet |
