# CLAUDE.md — xlr8

GPU-accelerated terminal emulator in Rust. Priorities: **latency and throughput first**, then features.

## Stack

- `winit` (window/input), `wgpu` (GPU), `glyphon` (text), `alacritty_terminal` (VT parser + grid), `portable-pty` (ConPTY on Windows, Unix PTY elsewhere).
- Edition 2024, MSRV 1.85. Single binary crate for now; split into a workspace only when a spec says so.

## Workflow (spec-driven)

- No feature code without an approved spec in `specs/`.
- `/spec` writes specs (status `Borrador`). Human sets `Aprobado`. `/spec-impl NN` implements directly on `main` (no feature branches, no PRs: two-person project).
- Implement exactly what the spec says. Out-of-scope ideas go to `docs/ROADMAP.md`, not into code.
- After the last step: verify acceptance criteria, set status `Implementado`, update `CHANGELOG.md`.

## Conventions

- Specs in Spanish. Status words: `Borrador`, `En revisión`, `Aprobado`, `Implementado`, `Obsoleto`.
- Code, comments, README, commit messages in English.
- Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `perf:`). SemVer tags `vX.Y.Z`.
- No `unwrap()` in non-test code paths that can fail at runtime; log and degrade instead.
- No blocking work on the event loop thread (PTY I/O lives on its own thread).

## Commands

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo run
cargo build --release
```

CI (`.github/workflows/ci.yml`) runs fmt, clippy, release build and tests on Windows and Ubuntu.
