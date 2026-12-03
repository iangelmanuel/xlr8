# Product

<!-- impeccable:product-schema 1 -->

## Platform

desktop

Native desktop application (Windows first, also Linux and macOS), drawn by its own GPU
toolkit (`wgpu`). Not a web app: there is no DOM, CSS or browser runtime.

## Users

- Developers working with AI coding agents in the terminal (Claude Code, Gemini CLI,
  Codex CLI, OpenCode), dev servers (`pnpm`, `node`) and git, all day.
- General developers who want a modern, fast terminal.
- Power users who live in the terminal: many sessions at once, shells, servers,
  scripts.

## Product Purpose

xlr8 is an all-in-one terminal: command blocks, its own input editor, tabs and a
sidebar of sessions, themes, git, files, a code viewer and usage statistics, in one
fast local application. Success means people keep it open all day as their only
terminal, and it never feels slower than a plain terminal.

## Positioning

- **Speed first:** latency and throughput above everything; zero CPU at rest.
- **All in one, local:** blocks, editor, git, files and AI usage statistics in one app,
  with no account and no cloud.
- **Built around AI agents:** sessions show which agent or tool runs in them, and the
  statistics measure AI usage (tokens, cost, time) per provider.
- **Open and configurable:** MIT, JSON configuration and shareable themes, no
  telemetry.

xlr8 is its own product: project materials do not compare it to or name other
terminals as its reference.

## Operating Context

Used for hours at a time beside an editor, often with several sessions open: an AI
agent in one, a dev server in another, a shell for git. Text output (code, logs, TUIs
like Claude Code) is the main content; the interface frames it and must never compete
with it.

## Capabilities and Constraints

- Rust, single binary; `winit`, `wgpu`, `cosmic-text`, `alacritty_terminal`,
  `portable-pty`.
- Every feature works on Windows, Linux and macOS.
- No blocking work on the UI thread; nothing animates at rest; performance budgets
  are measured with `xlr8 --bench` (see `docs/PERFORMANCE.md`).
- User data is JSON files in the platform config/data directories; no database.
- Work is spec-driven (`specs/`), in Spanish; code and docs in English.

## Brand Commitments

- Name: **xlr8**.
- Logo: a rounded black tile with a `>_` prompt in a cyan-to-violet gradient
  (`assets/logo/`). Use the provided files; do not recolor, outline or redraw it.
- Blue is the interface accent (focus, primary actions); the default look is mostly
  black with dark blue-tinted greys. Tool logos keep their own brand colors.
- Other graphic assets (web, screenshots, Linux and macOS packaging) belong to a future
  spec.

## Evidence on Hand

- Benchmarks in `docs/PERFORMANCE.md`; no testimonials, users, press or pricing exist.

## Product Principles

1. The terminal content is the hero; the interface recedes around it.
2. Speed is a feature: if a design costs latency, the faster option wins.
3. Show what runs: every session says what it is (shell, agent, server) at a glance.
4. Local and honest: no account, no telemetry, statistics that can be exported but not
   edited.
