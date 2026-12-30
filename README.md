<p align="center"><img src="docs/images/banner.png" alt="BlazerodMC. Blazing fast. Forged in Rust." width="100%"></p>

<p align="center">
  <a href="https://github.com/BlazerodMC/BlazerodMC/actions/workflows/ci.yml"><img src="https://github.com/BlazerodMC/BlazerodMC/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <img src="https://img.shields.io/badge/Minecraft-26.4.1-3c8527" alt="Minecraft 26.4.1">
  <img src="https://img.shields.io/badge/protocol-779-1f6feb" alt="Protocol 779">
  <img src="https://img.shields.io/badge/Rust-2024_edition-b7410e" alt="Rust, 2024 edition">
  <img src="https://img.shields.io/badge/status-in_development-f9a03f" alt="In development">
</p>

BlazerodMC is a blazing fast Minecraft: Java Edition 26.4.1 server, written from scratch in Rust. The official client joins it without any mod. It aims at three things, in this order:

1. **Fidelity**: the same behaviour as the vanilla server, checked against it by tests.
2. **Performance**: work shared between threads, and every optimization backed by figures.
3. **Simplicity**: small, readable code.

> [!WARNING]
> The project is in development. Keep a backup of any world you open with it.

## Contents

[Status](#status) · [Getting started](#getting-started) · [Configuration](#configuration) · [Commands](#commands) · [Development](#development) · [Documentation](#documentation) · [Legal](#legal)

## Status

| Area | Works today | Not yet |
|---|---|---|
| **Connection** | Online and offline login, encryption, signed chat, resource pack, RCON, query | |
| **World** | Flat worlds, noise terrain with biomes, caves, ores, geodes, plants, trees, coral reefs, snow and ice, lakes, mineshafts, shipwrecks, ocean ruins, igloos, ruined portals, dungeons, light, saving, reading of vanilla 26.4.1 worlds and their world border, rain and thunder, maps which fill as one walks, maps to buried treasure | Most structures (swamp huts, desert pyramids and buried treasures are built, their chests open with their loot; the chests of wrecks and ocean ruins too, with their maps to buried treasure; ruined portals have their loot); Nether and End |
| **Blocks** | Placing and breaking with drops, crops, saplings which grow into trees, bamboo, kelp and vines, chorus, amethyst, leaves, ice and snow which form and melt, fire, water and lava, sand, gravel, anvils and concrete powder which fall, sponges, cauldrons, beds, levers, buttons, redstone wire, torches, repeaters, comparators, observers, lamps and pistons which push items and creatures, doors, trapdoors and fence gates which open by hand or by power, pressure plates, signs which are written on, dyed, lit and waxed, campfires which cook, hoppers, droppers, dispensers which shoot, dress, drop and use buckets, bottles, bone meal and flint and steel, target blocks, TNT which is lit (no explosion yet) | Dispensers which shear, place or summon |
| **Inventory** | Crafting, stonecutter, smithing, loom, cartography table, grindstone, anvil, enchanting table, chests, ender chests, barrels, furnaces, brewing stands, creative menu | Other workstations; on maps: banners, the maps of villagers and of other structures |
| **Player** | Hunger, falls, drowning, fire, lava, cactus and powder snow, armor, death and respawn, experience, sleeping, effects of food, drinks and potions, hits between players with critical hits, sweeping, spears, maces and shields, bows and crossbows whose arrows hurt, tipped and spectral ones too, snowballs, eggs, ender pearls, splash and lingering potions, bottles o' enchanting, tridents thrown and drawn back by Loyalty | Riptide and Channeling of tridents |
| **Creatures** | Cows and pigs, which appear on lit grass far from the players or are made with `/summon`, and zombies, which appear in the dark or are made with `/summon`: they fall, sink, are hurt by falls, fire, lava, water, walls and the void, are hit and die with their drops and experience, stroll, look at players and around them, are saved, and have timed effects (tipped and spectral arrows, splash and lingering potions, `/effect`). Cows and pigs float in water, run when hit or burnt (to water if on fire), follow a player who holds their food (pigs a carrot on a stick too), fall in love or grow faster when fed it, have young which follow the grown ones. Zombies burn in the sun, groan, and some are babies or leaders; they go for the nearest player they see or whoever hit them, call the others and strike. Items and experience orbs on the ground | Other animals and monsters, villagers |

The exact state, behaviour by behaviour, is in [`docs/PARITY.md`](docs/PARITY.md).

## Getting started

### Requirements

- The Rust version of [`rust-toolchain.toml`](rust-toolchain.toml), which `rustup` installs by itself.
- Git, and a clone of the repository: a ZIP download does not build.
- A C compiler, for the encryption libraries. On Windows, the Visual Studio C++ Build Tools.
- Java 25 and `curl` on the `PATH`, used once to fetch and read vanilla's data. The server does not need them to run.
- A network connection the first time: `cargo xtask vanilla` downloads the official server from Mojang and prepares the data on your machine.

### Build

```sh
cargo xtask vanilla
cargo build --profile dist -p blazerod
```

The server is `target/dist/blazerod` (`blazerod.exe` on Windows). Run `cargo xtask vanilla` again when a change says so (label `regenerate data`).

### First start

1. Start the server from an empty folder. It writes `eula.txt` and stops.
2. Read the [Minecraft EULA](https://aka.ms/MinecraftEULA). If you agree, set `eula=true`.
3. Start it again. The whitelist is on by default, so let yourself in from the console:

   ```text
   whitelist add <name>
   op <name>
   ```

4. Join `localhost` with the official 26.4.1 client.

Type `stop` to save and stop.

## Configuration

`server.properties` has vanilla's keys. The ones to know first:

| Key | Use |
|---|---|
| `level-type=flat` | A flat world |
| `level-type=normal` with `experimental-noise-terrain=true` | Real terrain. Set both **before the first start**, in a world you can throw away: most structures are missing, and a chunk keeps what it had when it was made |
| `server-ip=127.0.0.1` | Keeps the server to your own machine |
| `white-list=false` | Lets everybody in |

## Commands

| For | Commands |
|---|---|
| Players | `/help`, `/list`, `/me`, `/msg`, `/random` |
| Operators | `/attribute`, `/clear`, `/clone`, `/damage`, `/effect`, `/enchant`, `/experience`, `/xp`, `/fill`, `/gamemode`, `/gamerule`, `/give`, `/kill`, `/locate biome`, `/particle`, `/playsound`, `/rotate`, `/say`, `/setblock`, `/setworldspawn`, `/spawnpoint`, `/stopsound`, `/summon`, `/tag`, `/teleport`, `/tellraw`, `/time`, `/title`, `/tp`, `/weather`, `/worldborder` |
| Administration | `/op`, `/deop`, `/whitelist`, `/kick`, `/ban`, `/ban-ip`, `/pardon`, `/pardon-ip`, `/banlist`, `/save-all`, `/save-off`, `/save-on`, `/difficulty`, `/defaultgamemode`, `/setidletimeout`, `/seed`, `/stop` |

In the console, name the player: `gamemode creative <name>`.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
```

| Crate | Role |
|---|---|
| `blazerod` | The server: network, settings, console, files |
| `blazerod-game` | The simulation: players, blocks, items, commands |
| `blazerod-world` | Chunks, light, region files |
| `blazerod-worldgen` | Terrain generation, bit-exact with vanilla |
| `blazerod-protocol`, `blazerod-nbt`, `blazerod-text` | Formats and packets |
| `blazerod-data` | Vanilla's registries, generated by `cargo xtask vanilla` |
| `blazerod-bot` | The test client |

[`CONTRIBUTING.md`](CONTRIBUTING.md) explains how a change is made, from the issue to the merge.

## Documentation

| Document | Content |
|---|---|
| [`GOALS.md`](docs/GOALS.md) | What the project must become, and in which order |
| [`ARCHITECTURE.md`](docs/ARCHITECTURE.md) | How it is built, the decisions, the known differences from vanilla |
| [`PARITY.md`](docs/PARITY.md) | Every vanilla behaviour, and which ones are done |
| [`PERF.md`](docs/PERF.md) | Measurements, before and after |
| [`VERSION.md`](docs/VERSION.md) | The exact version of the game which is followed |
| [`PRIOR_ART.md`](docs/PRIOR_ART.md) | Other servers, and what was learnt from them |

## Legal

BlazerodMC is not an official Minecraft product. It is not approved by or associated with Mojang or Microsoft. Minecraft belongs to Mojang.

The repository holds no jar or decompiled code of the game, and one asset of it: the blaze rod of the banner is Mojang's texture, which the MIT license does not cover. The data the build needs is prepared on each machine from the official server, and a server built there holds it.

BlazerodMC is under the [MIT license](LICENSE). The notices of the packages the server is built from, and of what its code takes from other projects, are in [`THIRD-PARTY.md`](THIRD-PARTY.md).
