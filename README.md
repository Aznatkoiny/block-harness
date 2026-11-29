# block-harness

A Rust agent harness that is also a crypto wallet. `CLAUDE.md` holds the commands and the rules for Claude Code sessions.

## Set up on your Mac (one time)

You need `git` and Claude Code (`claude`) on your Mac.

1. Clone the repository:

   ```bash
   cd ~/Documents/01-Projects
   git clone https://github.com/Aznatkoiny/block-harness.git
   cd block-harness
   ```

2. Start Claude Code in the clone:

   ```bash
   claude
   ```

3. When Claude Code asks if you trust this folder, say yes. It then asks to install the `mattpocock` marketplace and the `mattpocock-skills` plugin from `.claude/settings.json`. Say yes.

4. Check that the skills loaded. Run `/plugin` and look for `mattpocock-skills@mattpocock`. You can also type `/grill-me` to see the skill.

   If the prompt does not show, install the plugin by hand:

   ```bash
   claude plugin marketplace add mattpocock/skills --scope project
   claude plugin install mattpocock-skills@mattpocock --scope project
   ```

5. Optional: let Claude project threads run work on your Mac. In the Claude desktop app, add the folder `~/Documents/01-Projects/block-harness` under Settings, Claude Code, Remote Control. A project thread can then start a Remote Control session there to build and test.

## Run and test

Install Rust with `rustup` (https://rustup.rs). The repository pins the version. Then see the "Commands" table in `CLAUDE.md`.
