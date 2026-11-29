# block-harness

This file tells Claude Code how to work in this repository. Every session reads it. Keep it short and correct. When a fact here changes, update this file in the same pull request.

## Status

The repository has no application code yet. When the first stack is added (language, package manager, framework), fill in the "Commands" section below in the same pull request.

## Commands

Record the exact commands here. A session must be able to copy them and run them without guessing.

| Task | Command |
| ---- | ------- |
| Install dependencies | _not set yet_ |
| Run the app | _not set yet_ |
| Run all tests | _not set yet_ |
| Run one test | _not set yet_ |
| Type check | _not set yet_ |
| Lint and format | _not set yet_ |
| Build | _not set yet_ |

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
