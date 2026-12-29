# Contributing

Everything is written in English. This page holds the rules for contributors, and [`docs/GOALS.md`](docs/GOALS.md) the goals. [`CLAUDE.md`](CLAUDE.md) holds the rules of the maintainer's AI agents: you do not have to follow them.

## Set up

```sh
cargo xtask vanilla
cargo test --workspace
```

What has to be installed is in the [README](README.md#requirements). `cargo xtask vanilla` needs Java 25. It downloads the official server from Mojang, and is run once per working copy, then again after a change labelled `regenerate data`.

## License

BlazerodMC is under the [MIT license](LICENSE), and what you contribute is given under it.

Never commit:

- the jar of the game, its decompiled code, or its files and copies of its data, extracted or generated (`.ref/`, `data/generated/`). Test vectors, which are results computed by the game's code on inputs of ours, are fine;
- its textures, sounds or other assets, screenshots of the game included. The only exception is the blaze rod of `docs/images/banner.png`, which is Mojang's texture and not under the MIT license;
- code of another project without a compatible license and a credit. What is owed for code or data which is no Cargo package is listed by hand in `xtask/src/notices.rs`.

After a change of `Cargo.lock`, run `cargo xtask notices`, which rewrites [`THIRD-PARTY.md`](THIRD-PARTY.md): a test fails until then.

## From the issue to the merge

1. **Issue.** Look for an existing one, open or closed. What is not done yet is listed in [`docs/PARITY.md`](docs/PARITY.md). A new one uses a form, a title `type(scope): subject`, a `type:` and an `area:` label.
2. **Branch.** `type/<issue>-<name>`, from `main`.
3. **Code.** The behaviour is checked in vanilla, never written from memory. `cargo xtask vanilla` leaves the official server in `.ref/` and its reports in `.ref/generated/`. The server is not obfuscated: any Java decompiler shows what it does, and the result stays on your machine. Vanilla's behaviour is ported, not its code: note what a method must do, then write it our own way, with the decompiled file closed. No code from another project without a compatible license and a credit.
4. **Tests.** They fail without the change. No test may depend on luck or on the speed of the machine.
5. **Checks.** `cargo fmt --check`, and clippy and the tests of the crates you touched, on your machine: put their results in the template. GitHub runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and all the tests on every pull request: they must be green. From a fork, they start once the maintainer has approved the run.
6. **Pull request.** The [template](.github/pull_request_template.md) filled in, and its labels. One subject, about 400 lines.
   From a fork you cannot set labels or a milestone: leave them, and their line of the checklist, to the maintainer.
7. **Review.** By somebody who did not write the code. It ends with `APPROVE` or `REQUEST_CHANGES`.
8. **Merge.** Squashed: the title of the pull request becomes the commit.

## Titles

`type(scope): what changes`, without a final period.

- **Types**: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `chore`, and `parity` for the lists of vanilla behaviours.
- **Scopes**: `blocks`, `commands`, `datapacks`, `entities`, `inventory`, `items`, `lighting`, `network`, `player`, `server`, `storage`, `tooling`, `world`, `worldgen`.

## Labels

| Group | Meaning |
|---|---|
| `type:` | What kind of change it is. Exactly one; `chore` takes the closest, `parity` takes `docs` |
| `area:` | Which part of the server it touches. One or more |
| `status:` | Where a pull request stands: `needs review`, `changes requested`, `approved`, `blocked` |
| `visible in game` | A player can notice it |
| `regenerate data` | `cargo xtask vanilla` must be run again |

## Performance

An optimization comes with figures before and after, in [`docs/PERF.md`](docs/PERF.md): the machine, the build profile, the command, and several runs of each version.
