# Goals

BlazerodMC is a blazing fast Minecraft: Java Edition server written from scratch in Rust. The version it follows is in [`VERSION.md`](VERSION.md).

## What it must become

1. **Playable.** An official, unmodified Java Edition client connects and plays normally.
2. **Complete and faithful.** It behaves as the vanilla server of the same version does, technical farms included.
3. **Fast.** Multithreaded, with far less memory and processor time than vanilla, shown by measurements.
4. **Configurable.** Vanilla's own settings files, with the same effect.
5. **Lean.** Little code, and clear.

When two of them conflict: fidelity, then performance, then simplicity. An optimization which changes what a player can observe is refused, or left off by default.

## How we know what vanilla does

In this order:

1. the vanilla server, run and observed;
2. the reports it generates, and its code, read locally;
3. the [Minecraft Wiki](https://minecraft.wiki), for the right version.

Memory is not a source: every packet, format, constant or formula is checked. What cannot be checked is said in the issue, not made up.

The behaviour is ported, not the code. What vanilla does is noted, then written our own way.

## Milestones

| | |
|---|---|
| M1 | Connection and flat world |
| M2 | Chunks, saving, light |
| M3 | Blocks, inventories, crafting, survival |
| M4 | Entities, AI, combat, spawning |
| M5 | Redstone, fluids, block entities |
| M6 | Generation of the three dimensions |
| M7 | Commands, datapacks, administration |
| M8 | Remaining features |
| M9 | Optimization and stability |

[`PARITY.md`](PARITY.md) lists every vanilla behaviour and says which ones are done.

## Performance targets

Against vanilla, on the same machine, with the same world, seed and players:

- a quarter of the memory;
- a quarter of the time of the slowest ticks (99th percentile);
- three times the speed of world generation;
- a gain which shows when cores are added.

A target which cannot be reached without losing fidelity is documented, with its figures and the reason. The figures so far are in [`PERF.md`](PERF.md).

## When it is finished

- Every line of the parity list is done, with a test which proves it.
- A new comparison of the list with vanilla finds nothing missing.
- The tests which compare the server with vanilla pass.
- The targets above are reached, or what is missing is explained.
- The server holds 24 hours under load without a crash, a leak or a damaged world.
