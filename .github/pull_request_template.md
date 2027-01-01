<!--
Title: type(scope): what changes, in the imperative. Example: feat(commands): add /op and /deop
Labels: one `type:`, one or more `area:`, one `status:` (see "Pull requests" in CLAUDE.md).
Delete the sections which have nothing to say, except Description, Testing and Checklist.
Never write the address of a Claude session (claude.ai/code/...) here, nor in a commit or a comment: it is personal.
-->

## Description

<!-- Two to four plain sentences: what changes, for whom, and why. No class names here. -->

| | |
|---|---|
| **Issue** | Closes #0 |
| **Depends on** | nothing |
| **Visible in game** | yes / no |

## Features

<!-- What is new, one line each. -->

## Fixes

<!-- What was wrong, then what happens now. -->

## Screenshots and evidence

<!-- A picture whenever there is something to see: a map, a graph, a diagram (Mermaid), the real output of a command. Never an invented output. -->

## How to try it

<!-- The steps in game or in the console, with what should happen. -->

## Implementation notes

<!-- How it works and why this way: what a reviewer cannot guess from the code. -->

## Vanilla reference

| Behaviour | Source |
|---|---|
| | `Class.method` |

**Differences from vanilla:** none

## Performance

| Case | Before | After |
|---|---|---|

## Testing

| Check | Result |
|---|---|
| `cargo fmt --check` | |
| `cargo clippy -p <crate> --all-targets -- -D warnings` | |
| `cargo test -p <crate>` | 0 passed, 0 failed, 0 ignored |

<!-- Then the tests which prove the change, and the faults put into the code to check that they fail. -->

## Known limitations

<!-- What is not done or not verified, and where it is followed. -->

## Checklist

- [ ] One subject, about 400 lines, or the reason why it is larger
- [ ] Behaviour checked in the vanilla source, no Mojang code or asset added
- [ ] Tests fail without the change
- [ ] `docs/` updated where the behaviour or a decision changed
- [ ] Type, area and status labels set
