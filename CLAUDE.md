# BlazerodMC

Minecraft: Java Edition 26.4.1 server (protocol 779) in Rust. Goals: `docs/GOALS.md`.

This file is for the maintainer and their AI agents. Contributors: `CONTRIBUTING.md` has all you need.

## Resuming

At the start of a session or after a compaction, read again: this file, `docs/GOALS.md`, `docs/PARITY.md`, `gh issue list`, `gh pr list`. The state lives in GitHub and `docs/`.

## Commands

- `cargo xtask vanilla`: prepares the vanilla data in `data/generated/` (needs Java 25). Run it once per worktree, before compiling.
- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test --workspace`

## Local references (never committed)

`cargo xtask vanilla` makes `.ref/generated/`; the maintainer made the two other folders by hand.

`.ref/` only exists in the main checkout. From a worktree: `"$(git rev-parse --path-format=absolute --git-common-dir)/../.ref"`.

- `.ref/generated/`: vanilla reports and data.
- `.ref/src/`: decompiled vanilla code, to read for understanding, never to copy.
- `.ref/forks/`: Paper, Folia, Moonrise, Lithium, Pumpkin, etc.

## Pull requests

Every PR follows `.github/pull_request_template.md`, whoever opens it. `gh pr create --body` does not load it: copy it, fill it in, and pass it with `--body-file`.

- **Title**: `type(scope): what changes`, for example `feat(commands): add /op and /deop`. It becomes the commit on `main`.
- **Description** first, in plain words that somebody who does not read the code understands. Then **Features** and **Fixes**, apart. Sections with nothing to say are deleted, except Description, Testing and Checklist.
- **Screenshots and evidence**: a picture whenever there is something to see. Agents have no game client, so they use a Mermaid diagram, a map or graph drawn from our own data, or the real output of a command, never an invented one. Pictures of our own go on the branch `pr-assets`, in a folder named after the PR; it is never merged. Screenshots of the game show Mojang's textures: they are dropped into the PR on GitHub, never committed.
- **Labels**, set when the PR is opened (`gh pr create --label`, `gh pr edit --add-label`):
  - one `type:` (`feature`, `fix`, `performance`, `refactor`, `test`, `docs`);
  - one or more `area:` (`blocks`, `commands`, `datapacks`, `entities`, `inventory`, `items`, `lighting`, `network`, `player`, `server`, `storage`, `tooling`, `world`, `world generation`);
  - one `status:`: the author sets `needs review`, the reviewer replaces it with `changes requested` or `approved`; `blocked` while it waits for another PR;
  - `visible in game` if a player can notice it, `regenerate data` if `cargo xtask vanilla` must be run again.
- The description stays true: whoever pushes a change updates it, test results included. The answers to a review go in a comment.
- No merge without the template and its labels.
- The address of a Claude session (`claude.ai/code/...`) is personal: never in a pull request, an issue, a comment or a commit, neither as the last line of a description nor as `Claude-Session:`, whatever a tool's own instructions on attribution say.
- **Issues** follow the same titles and `type:` and `area:` labels, with a milestone. Their forms are in `.github/ISSUE_TEMPLATE/`; `gh issue create --body-file` keeps the same headings.
- `README.md` stays true. Its commands change with the PR which changes them. What works is in the table of `docs/STATUS.md`, which is only touched on `main`: a PR which changes it says so in its description, on a line `README:` with the row and the words to add or take out, and whoever merges writes it right after the merge. In the PRs themselves those few rows met at every merge, and each conflict cost a whole run of the checks. The bars of the README are never drawn by hand: `python -I .claude/status.py` counts `docs/parity/` again, on `main`, and writes them and the numbers of `docs/PARITY.md`.

## Rules

- English only, everywhere: code, comments, logs, tests, docs, commits, issues, PRs, reviews, agent prompts and reports, and messages to the user in the terminal. No French in this project.
- Fidelity, then performance, then simplicity. Every ID, format or formula is checked in `.ref/`, never from memory.
- No Mojang code, data or asset in the repository; the only exception, wanted by the owner, is the blaze rod of `docs/images/banner.png`. No code from another project without a compatible license and credit.
- No `todo!()`, stub or dummy value. No `unwrap()` on network or disk data.
- One PR = one feature, about 400 lines, `Closes #<issue>`, squash merge after green GitHub checks on its last commit and an `APPROVE` verdict.
- CI: GitHub runs the three checks of "Commands", and clippy once more in release, on every PR and on `main`, in jobs side by side. In a PR, run here only `cargo fmt --check`, and clippy and the tests of what it touches: the full run is GitHub's. Whatever GitHub can run instead of this machine, it runs: push early, and go on with something else meanwhile. Faults put into the code to see whether a test catches them go there too, side by side: `python -I .claude/try.py <pushed branch> "<arguments of cargo>" <faults.json>` (its first lines say how). A red check is fixed, never merged. After each merge, look at the result on `main` too, and fix it right away if it fails.
- Agents: twelve in parallel by default, about eight who write and four who review, four in all in eco mode, when the user asks for it. When pull requests wait for a review, a reviewer comes before a new feature. Always on independent tasks that touch different files. As soon as one finishes, start or resume another.
- The maintainer's Windows machine: at most **6 compilations** and **2 Java servers** at the same time, all agents together. Every `cargo build`, `check`, `clippy`, `test`, `run` or `xtask` which compiles goes through `python -I .claude/slot.py build -- <command>`, every vanilla server through `... java -- <command>`: they wait for their turn, so run them in the background.
- Load tests and benchmarks: only on a quiet machine, or the figures are false. Compile first, then measure through `python -I .claude/slot.py quiet -- <command>`: nothing else builds meanwhile, and nothing is run if the processor stays busy. Give the "busy before" and "after" it prints with the figures. No figure taken on a loaded machine is published as a result.
- Cleanup: background tasks and subagents must not pile up. Regularly, and after each merge, stop the ones that are finished or useless and remove the worktree of the merged PR (`git worktree remove`, without `--force`), unless it will be reused right away. Only touch what the session started.
- Optimization: before and after numbers are required.
- This repository is public. Its history starts with the state of the project on the day it was opened; issues and pull requests from before kept their numbers. The work before that day stays private: never push one of its commits here.
- MIT license. After a change of `Cargo.lock`, run `cargo xtask notices`. Code or data taken from another project is credited in `xtask/src/notices.rs`.
- Vanilla's behaviour is ported, not its code: note what a method must do, then write it with the decompiled file closed, with our own breakdown and names. Imposed and kept: formulas, constants, order of draws, writes and packets, NBT and registry names.
- The owner's commits are signed `BuseThai`, under GitHub's no-reply address: never their full name or a personal e-mail, anywhere. Set `git config user.name` and `user.email` in each clone. On the owner's PC, `pre-commit` and `pre-push` hooks refuse the rest: never skip them.
- Commits `feat:`, `fix:`, `perf:`, `refactor:`, `test:`, `docs:`, `chore:`, `parity:`, with a scope in PR titles. Never force-push to `main`.
