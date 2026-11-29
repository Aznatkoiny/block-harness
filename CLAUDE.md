# block-harness

This file tells Claude Code how to work in this repository. Every session reads it. Keep it short and correct. When a fact here changes, update this file in the same pull request.

## Status

A Rust Cargo workspace. The crates are in `crates/`:

- `bh-cli`: the `bh` binary (command line tool).
- `bh-core`: agent loop, model provider trait, tool router trait.
- `bh-mcp`: MCP client on `rmcp` (spec 2026-07-28, falls back to 2025-11-25). `examples/free-tool-server.rs` is a local MCP server with free tools.
- `bh-proto`, `bh-pay`, `bh-discover`: stubs for milestone M1.
- `bh-signer`: binary stub. It will hold keys and policy. The model must never reach it.

## Toolchain

- Rust 1.97.0, pinned in `rust-toolchain.toml`. Install `rustup` (https://rustup.rs). It reads the pin and installs that version on first use.
- No other tools are needed.
- `bh` reads `ANTHROPIC_API_KEY` from `.env` or the shell. Optional: `BH_MODEL` (default `claude-opus-5-5`) and `ANTHROPIC_BASE_URL`.

## Commands

Record the exact commands here. A session must be able to copy them and run them without guessing.

| Task | Command |
| ---- | ------- |
| Install dependencies | `cargo fetch --locked` |
| Run the app | `cp .env.example .env` once and set `ANTHROPIC_API_KEY`, then `cargo run -p bh-cli -- run "say hello"` |
| Start the free demo MCP server | `cargo run -p bh-mcp --example free-tool-server` (serves `http://127.0.0.1:8787/mcp`) |
| Run the app with an MCP server | In a second terminal: `cargo run -p bh-cli -- run --mcp http://127.0.0.1:8787/mcp "What is the word of the day?"` |
| Run all tests | `cargo test --workspace` |
| Run one test | `cargo test -p <crate> <test_name>` (example: `cargo test -p bh-core step_limit`) |
| Type check | `cargo check --workspace --all-targets` |
| Lint and format | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings` (fix format: `cargo fmt --all`) |
| Build | `cargo build --workspace --release` (the binary is `target/release/bh`) |

CI (`.github/workflows/ci.yml`) runs the format, lint, and test commands on macOS and Linux for every pull request.

Rules for these commands:

- Each command must work from the repository root on macOS and on Linux.
- Do not put secrets in this file. Read them from a `.env` file that is in `.gitignore`, and commit a `.env.example` with the names only.
- When a command needs a tool (for example Node or Python), write the version here and pin it in the repo (for example `.nvmrc`, `.tool-versions`, or `engines` in `package.json`).

## Where work runs

The owner (Antony) wants to run and test this project on their own Mac, from the Claude project and from Claude Code. Two ways to do this:

1. **Claude Code on the Mac.** Open a terminal in the local clone and run `claude`. That session uses the local tools and sign-ins.
2. **Remote Control from the Claude project.** A project thread starts a Remote Control session in the local clone folder. The session runs the commands above on the Mac and reports back.

Cloud sessions can also run the commands, but anything that needs local tools, local accounts, or a local browser must run on the Mac. See `README.md` for the one-time setup on the Mac.

## Model rule for agents

Use this rule for every subagent, workflow agent, or delegated task in this repository:

- **Fable** for coding and architecture tasks.
- **Opus** for design tasks (UI, UX, visual design, and written design work).
- **Sonnet** for git operations (branches, commits, pushes, pull requests, rebases).

When you start an agent with the Agent tool, set its `model` to match the task: `fable`, `opus`, or `sonnet`.

## Writing rules

For all text that a person reads (docs, comments, commit messages, pull request text, replies):

- Use US English.
- Write plain, simple sentences, close to ASD-STE100 Simplified Technical English. One idea per sentence. Use the active voice.
- Never use em dashes. Use a period, a comma, or parentheses instead.

## Agent skills

This repository uses Matt Pocock's skills (https://github.com/mattpocock/skills). They install as the Claude Code plugin `mattpocock-skills@mattpocock`, which `.claude/settings.json` enables for every session in this repository. The plugin updates itself.

Useful skills: `/grill-me` and `/grill-with-docs` (align on a change before you build it), `/to-spec` and `/to-tickets` (turn a plan into issues), `/tdd` (test-first changes), `/diagnosing-bugs`, `/code-review`, `/improve-codebase-architecture`, and `/triage`.

### Issue tracker

Issues live in GitHub Issues for `Aznatkoiny/block-harness`. See `docs/agents/issue-tracker.md`.

### Triage labels

The default five labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repository root, created when needed. See `docs/agents/domain.md`.
