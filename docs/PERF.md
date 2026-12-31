# Performance

The commits named before the project was opened are not in this repository: they say which version was measured.

Method: measure, optimize, measure again. The results are below, by subject; the comparison with vanilla on the scenarios of this page is still to be made.

## Protocol

In the results, "agents" are AI coding agents which were building and testing on the same machine, and "the reviewer" is whoever reviewed that change. Programs said to be outside the repository were temporary ones, not published.

- Same machine, same world, same seed, same bots, same view and simulation distance.
- Reference machine: i9-13900H (14 cores, 20 threads), 32 GB of RAM, Windows 11. Plugged into mains power, performance mode, no other load.
- Hybrid processor: note the split between P and E cores, and compare at identical affinity.
- Servers: vanilla 26.4.1, Paper if it supports the target version (otherwise note it), BlazerodMC in `release`.
- Vanilla and Paper: Java 25, `-Xms4G -Xmx4G`. RAM recorded: private memory of the process, and heap after GC for Java, so as not to inflate the gap with an oversized heap.
- Warm-up until MSPT is stable (JIT), then 5 runs. Publish median and range.
- A difference smaller than the range of the measurements is not a gain.
- The bots run on reserved cores, distinct from the server's.

## Scenarios

| ID | Scenario | Main measurement |
|---|---|---|
| S1 | Idle, 1 motionless player | RAM, CPU |
| S2 | Exploration of never-generated terrain | chunks per second |
| S3 | 100 simulated players, spread out then grouped | MSPT, network |
| S4 | 5,000 entities | MSPT |
| S5 | Big redstone | MSPT |
| S6 | Startup, existing world | seconds until the first connection |

Recorded for each: MSPT p50, p95, p99, CPU, RAM. S3 and S4 are also measured with 1, 2, 4, 8 and 14 cores.

## Tools

`cargo xtask load [bots] [seconds]` (100 and 30 by default) loads our server with bots that come and go, and fails if a bot is lost, a ping goes unanswered or the world time stops arriving for 3 s. Ping latency does not measure the tick: the response leaves from the network thread. `cargo xtask compare <scenario|all>` compares the packets received with vanilla's (`crates/blazerod-bot/src/diff.rs`). Vanilla is only played if the user accepted the EULA in `.ref/vanilla/eula.txt`, offline, with Mojang's services pointed at a closed local port. It prints the known gaps with their issue (`gaps.rs`) apart from the new differences, and fails on the latter. `blazerod-bot load <bots> <seconds> --vanilla <folder> --jar <jar>` loads vanilla the same way. `cargo xtask world` compares what the world files hold: vanilla creates a world, our server changes it, vanilla reopens it, and the same play runs on vanilla alone (`crates/blazerod-bot/src/world.rs`); the differences go to `target/world/`. `blazerod-bot world-diff <world> <world>` compares any two. `blazerod-bot twin <act,...> --server <binary> --vanilla <folder> --jar <jar> --out <folder>` plays named acts (`crates/blazerod-bot/src/twin.rs`) on our server and then on vanilla, under the same accepted EULA, and writes both packet traces to read side by side; it judges nothing.

## Targets against vanilla

RAM divided by 4, MSPT p99 divided by 4, world generation throughput multiplied by 3, visible scaling with the cores.

## Results

### View and chunk sending, 100 players at distance 10 (#327)

Without network or encoding: view, counting of loaded chunks, production of the flat chunk and selection of batches. First measurement, with no "before" and no vanilla equivalent. Reference machine, `release`, cores not pinned, median and range of 5 runs. Command: `cargo test --release -p blazerod-game --test chunk_view -- --ignored --nocapture`.

| Measurement (the 100 players together) | Grouped (473 loaded chunks) | Spread out (47,300) |
|---|---|---|
| Entry of all 100 in the same tick | 3.3 ms (1.9 to 5.2) | 47 ms (35 to 53) |
| Tick of the first send (20 ticks at 25 chunks per player) | 0.55 ms (0.32 to 0.59) | 0.65 ms (0.38 to 0.88) |
| Motionless tick, p50 / p99 | 1.9 / 2.8 µs | 1.7 / 1.8 µs |
| Tick with a one-chunk step per player, p50 | 0.67 ms (0.37 to 0.76) | 4.6 ms (3.1 to 4.8) |
| Same tick, p99 | 0.81 ms (0.50 to 0.96) | 5.9 ms (4.6 to 6.2) |

The one-chunk step per tick is an extreme case (320 blocks per second). The spread-out entry is mostly the production of the 47,300 chunks: `FlatGenerator::generate` alone takes 31 to 41 ms there (0.7 to 0.9 µs per chunk, which allocates the section list and the four heightmaps), the choice of the first batch less than 1 ms. These lists have been shared since #333 (below); #14 can also spread out the entries.

### Shared flat chunks (#333)

Before: 3de858db. After: a `Chunk`'s section list and four heightmaps are each behind a copy-on-write `Arc`, as the sections already were. Starting profile: the spread-out entry of #327, made mostly of chunk production.

Reference machine, `release`, a single thread pinned to a P core (affinity 0x4, high priority), about 5% foreign load. Before and after runs alternated in the same session. Median and range of 9 runs (reads: 15, each keeping the fastest of 15 passes; memory: 5).

Commands (binaries of the two commits launched in turn):

```
cargo test --release -p blazerod-world --test chunk_cost -- --ignored --nocapture --test-threads=1
cargo test --release -p blazerod-game --test chunk_view -- --ignored --nocapture
```

| Measurement | Before | After |
|---|---|---|
| Entry of 100 spread-out players (47,300 chunks) | 33 ms (33 to 55) | 6.4 ms (6.0 to 7.7) |
| Entry of 100 grouped players (473 chunks) | 2.0 ms (2.0 to 6.5) | 1.7 ms (1.7 to 2.0), within noise |
| Spread-out tick, a one-chunk step per player, p50 | 2.9 ms (2.8 to 3.7) | 0.67 ms (0.66 to 0.69) |
| Generating a flat chunk | 608 ns (591 to 974) | 48 ns (46 to 50) |
| Destroying an untouched chunk | 414 ns (402 to 711) | 33 ns (32 to 34) |
| Private memory per untouched chunk (`Arc<Chunk>`) | 1,647 B | 75 B |
| Private memory per chunk after a write | 3,936 B | 3,998 B |
| First write to a chunk, heights unchanged | 788 ns (743 to 1,058) | 1,240 ns (1,208 to 1,514) |
| First write to a chunk, height raised | 775 ns (759 to 947) | 1,272 ns (1,237 to 1,407) |
| Following write, heights unchanged | 34 ns (33 to 50) | 41 ns (40 to 48) |
| Following write, four maps changed | 143 ns (136 to 203) | 191 ns (186 to 197) |
| Read, a single chunk, untouched | 10.1 ns (9.0 to 11.0) | 10.1 ns (9.3 to 14.6) |
| Read, a single chunk, modified | 10.0 ns (9.5 to 11.5) | 10.0 ns (9.2 to 14.4) |
| Scattered read, 47,300 untouched chunks | 74 ns (69 to 101) | 33 ns (30 to 58) |
| Scattered read, 47,300 modified chunks | 350 ns (338 to 398) | 293 ns (284 to 441) |

Writes are slower: the first one now copies the list and the maps (which world generation did before; generation then first write go from 1.38 to 1.32 µs), the following ones check that these two `Arc`s are unique.

Rejected, measured in the same session:

- **A single `Arc` over the list and the maps**, proposed by #333: better in world generation (38 ns), memory (60 B) and map writing (153 ns), but it adds an indirection on read. On modified chunks read at random, it is slower than before in 24 runs out of 30 (median +4 to +6%).
- **Copying the maps only if a height changes**: the first write without a height change comes down to 830 ns, but the following writes gain nothing from it (46 and 228 ns; the review of #340 measures 44 and 222 ns, against 48 and 215 ns). To be revisited if the first write becomes a hot spot.

### Tickets and chunk levels (#20)

Nothing is loaded: only the tickets and the levels. Same work on both sides, identical final levels: BlazerodMC applies the changes then `update`; vanilla is its real `DistanceManager` (with its tracking of spawn areas at 8 chunks and the creation of the `ChunkHolder`s, but without loading), run until at rest. Its limiter of 4 tickets at a time is unthrottled for the measurement, which favors it. View and simulation 10, players 100 chunks apart; "one step" moves each player by one chunk in the same tick (320 blocks per second, an extreme case).

Reference machine, `release`, cores not pinned, with other agents active (20% foreign load recorded, more at times). At 100 players, the two programs alternated: median of the runs (BlazerodMC 3, vanilla 2) and range of all the steps. At 500, vanilla only ran once.

| Measurement | BlazerodMC | Vanilla |
|---|---|---|
| Entry of 100 players | 107 ms (106 to 166) | 1.1 to 2.0 s |
| 100 players, one step each | 83 ms (53 to 295) | 950 to 1,040 ms (525 to 1,461) |
| One teleport among 100 | 3.6 ms (1.8 to 4.8) | 49 to 50 ms (40 to 58) |
| View 10 → 32, 100 players (return to 10 included) | 1.8 s (1.4 to 2.7) | 15 to 17 s (5.9 to 17.7) |
| View 10 → 32 → 10, 1 player | 7.1 ms (5.1 to 9.4) | 78 to 79 ms (54 to 141) |
| Entry of 500 players | 0.75 to 1.2 s | 52 s |
| 500 players, one step each | 745 ms (408 to 1,041) | 7.6 s (5.6 to 8.1) |
| One teleport among 500 | 2.9 ms (1.9 to 4.3) | 71 ms (58 to 75) |

Less loaded machine, 500 players, one step each: 342 to 428 ms, that is 0.7 to 0.9 µs per changed level (priority sort included). A player crossing a chunk therefore costs on the order of 1 ms: 500 sprinting players (about 7 chunk changes per tick) would take about 10 ms of a tick (deduced, not measured). To be reduced if the profile of the full server shows it.

Where the gain comes from (review of #348, 100 players, one step): the propagation alone is not faster than vanilla's (simulation: about 29 ms against 26.5 ms); it is the per-chunk counter, in place of the player ticket tracking and its limiter (274 ms), that makes the difference.

Commands: `cargo test --release -p blazerod-game --test chunk_tickets measures -- --ignored --nocapture`; on the vanilla side, a Java program outside the repository on the jar's classes.

### Chunk loading outside the tick (#20)

Flat world without a region file, view 10, `release`, machine shared with other agents. A measurement program outside the repository drives the tick side of the connections (`Players`) in process: without network or compression, one tick every 50 ms, client acknowledging at 64 chunks per tick. "Before" is world generation in the tick (#349), "after" the tickets and the loading threads. The duration of a tick covers reception, game and distribution. Scenarios: simultaneous entry, 200 ticks of running at one block per tick each in its own direction, then three times the teleport of everyone on the same tick, to 1,600 blocks apart from each other (extreme case). One run before, four after (two with the region reading of the following PR, with no file to read); the intervals are the extremes.

| Measurement | Before | After |
|---|---|---|
| 1 player, running tick, p50 / p99 | 27 µs / 198 µs | 30 to 43 µs / 1.0 to 2.0 ms |
| 1 player, last chunk after a teleport | 403 ms | 453 to 455 ms |
| 100 players, last chunk on entry | 555 ms | 655 ms |
| 100 players, tick on entry, max | 11.9 ms | 9.2 to 15.4 ms |
| 100 players, running tick, p50 / p99 | 4.1 / 7.6 ms | 3.9 to 4.6 / 5.6 to 7.5 ms |
| 100 players teleported, max tick | 17 to 28 ms | 83 to 505 ms |
| 100 players teleported, last chunk | 403 ms | 539 to 962 ms |
| 100 players, memory added after the teleports | 11 to 13 MiB | 33 to 59 MiB |

The only notable regression is the tick of a mass teleport: it is almost entirely in `ChunkTickets::update` (61 to 470 ms depending on the machine load, for 226,000 to 442,000 changed levels, including the partial generation rings beyond level 33; applying the requests: 6 to 14 ms). An isolated teleport costs a few milliseconds (see above). Vanilla spreads this work through its ticket limiter, absent here. The added memory comes from the ticket margin (radius 12 kept for a view of 10, against the view alone before).

### Block light (#21)

Compared with the same work done by the vanilla 26.4.1 classes (`LevelLightEngine` on fake chunks, Java 25, `-Xms2G -Xmx2G`, without a server), same terrain and same operations. Chunk 384 blocks tall: stone up to y = 63, a fifth of caves between 0 and 47, lava at the bottom, scattered glowstone. "Before" is the first version of the engine (two queues with flagged entries), replaced before entering `main`.

Reference machine, `release`, alternated runs, high priority, BlazerodMC pinned to a thread of a P core (affinity 0x4), Java on one thread of each of the six P cores (0x555). Each run gives the median after as much warm-up. Before and after: median (minimum to maximum) of 25 runs. Vanilla: 9 runs from a series on the same day. Light computation time only.

| Operation | Before | After | Vanilla |
|---|---|---|---|
| Lighting an isolated chunk | 140 µs (134 to 260) | 143 µs (136 to 298) | 375 µs (348 to 735) |
| Same chunk, eight lit neighbors | 180 µs (170 to 270) | 178 µs (169 to 361) | not measured |
| Placing then removing a torch | 161 µs (155 to 293) | 166 µs (161 to 321) | 256 µs (228 to 542) |
| Removing a lake of 4,800 lava blocks | 1.75 ms (1.66 to 2.91) | 1.56 ms (1.47 to 3.08) | 3.8 ms (3.5 to 8.2) |

Lava gains 11% over before. The torch loses about 3% (5 µs, minimum included); the chunk is within 2%. The maxima, roughly double, come from the machine load; for the torch, the ranges against vanilla overlap.

Commands: `cargo test --release -p blazerod-world --test light_perf -- --ignored --nocapture --test-threads=1`. The Java program is not in the repository.

Traversal of a section with a palette of 29 states (source search, only caller): 4,096 `get` in 11.1 µs (7.8 to 11.1), `Container::unpack` in 3.1 µs (2.4 to 4.3).

### Sky light (#22)

Same machine, same world of nine chunks and same protocol as above. Adding the sky must not slow down blocks: "before" is `main` without the sky, 15 alternated runs of each binary, median (minimum to maximum).

| Blocks | Before | After |
|---|---|---|
| Lighting an isolated chunk | 161 µs (142 to 303) | 166 µs (145 to 344) |
| Same chunk, eight lit neighbors | 196 µs (179 to 391) | 205 µs (185 to 389) |
| Placing then removing a torch | 183 µs (171 to 351) | 182 µs (166 to 366) |
| Removing a lake of 4,800 lava blocks | 1.83 ms (1.59 to 3.33) | 1.76 ms (1.59 to 3.06) |

The machine was used for other work: the same binary measured against its copy gives medians within 11% of each other and minimums within less than 1%. The minimums of the two chunks rise by 2 and 3%. A first version, which shared the neighbor loop with the sources through a mask, lost 10 to 20% on this path.

| Sky | BlazerodMC (9 runs) | Vanilla (3 runs) |
|---|---|---|
| Lighting an isolated chunk | 14 µs (11 to 23) | 130 µs (130 to 142) |
| Placing then removing a block above the ground | 23 µs (21 to 42) | 56 µs (50 to 66) |
| Placing then removing a 40 × 40 roof | 9.4 ms (9.1 to 17.4) | 24 ms (20 to 25) |

`SkySources::new` takes 3 µs per chunk. Command: `cargo test --release -p blazerod-world --test light_perf -- --ignored --nocapture --test-threads=1`.

Arrival of a chunk, when the pull of the neighbors' light moves from `initialize` to `light` (`pull_from`): same protocol, 15 alternated runs, median (minimum to maximum).

| Arrival | Before | After |
|---|---|---|
| Blocks, isolated chunk | 197 µs (158 to 345) | 161 µs (146 to 351) |
| Blocks, eight lit neighbors | 258 µs (216 to 439) | 198 µs (180 to 402) |
| Sky, isolated chunk | 12 µs (11 to 24) | 13 µs (12 to 28) |
| Sky, eight lit neighbors | 20 µs (19 to 40) | 20 µs (19 to 42) |

With neighbors, blocks gain about 20% (minimum included): the pull now only looks at the designated chunks, once the sources are placed. The isolated chunk pulls nothing either before or after; its difference gives the order of the noise of this series.

Throughput of `LightStore` on one thread, measured by the reviewer of PR #398 on an idle machine (load from 1 to 24%): 14 pairs of alternating runs, one core, high priority, medians. "Before" (`a53bf35`) only lit from all their neighbors those of a departed chunk, "after" (`53c9232`) lights each chunk from scratch (`ARCHITECTURE.md`).

| Chunks read per second | Before | After |
|---|---|---|
| Flat | 17,600 | 14,100 (-20%) |
| Stone and caves (the one above) | 3,500 | 3,200 (-10%) |

Read back with light is unchanged. The rates are per chunk read (729 for view distance 10, 625 of them lit): a player arriving there takes about 52 ms on flat world, 0.23 s on terrain. Source: review of #398.

A hundred players at view distance 10, each with their own area (62,500 wanted chunks, 72,900 read), loaded machine, 5 runs, high priority, one core (one run by the reviewer on an idle machine, after: 47 ms and 0.92 s):

| Operation | Before (heap with duplicates, `retain` on every departure) | After |
|---|---|---|
| `set_centers`, all chunks arrived and none lit | 62 ms (58 to 100) | 36 ms (28 to 45) |
| Departure of all hundred at once | 1.41 s (1.39 to 1.62) | 0.70 s (0.61 to 0.81) |

Command: `cargo test --release -p blazerod-world --test light_perf -- store_timings departure_timings --ignored --nocapture --test-threads=1`.

Light layers of zeros without an array (`ARCHITECTURE.md`): a flat chunk, compressed with zlib. It has four, three of blocks and one of the sky; the one of the sky is written.

| Written | Size of the saved chunk |
|---|---|
| All four | 576 bytes |
| The one of the sky (what the server writes) | 545 bytes (-31) |
| None (what vanilla writes) | 530 bytes (-46) |

Light of a chunk read back, before and after a single-level array becomes `Uniform(n)` (packet: the light arrays before compression):

| 24-section chunk | Arrays in memory | Arrays in the packet |
|---|---|---|
| Flat | 6 (12 KiB) then 1 (2 KiB) | 6 (12,300 B) then 2 (4,100 B) |
| Stone and caves, sky and blocks | 20 (40 KiB) then 3 (6 KiB) | 20 (41,000 B) then 4 (8,200 B) |

Cost when reading a chunk (`saved_chunk::read`, median of 4,001, then median of 7 alternating runs, loaded machine): 56 then 55 µs on flat world, 81 then 81 µs on terrain. The check cannot be measured: the runs vary from 30 to 90 µs.

Light memory of a chunk of 24 sections (26 layers per type), excluding the two arrays at 0 and at 15 shared by all chunks; the sources add 512 bytes.

| Chunk | Sky | Blocks |
|---|---|---|
| Flat (default generator) | 1 array (2 KB) | none |
| Stone and closed caves, lava and glowstone | none | 3 arrays (6 KB) |
| 225 chunks of a vanilla world (median, maximum) | 1 and 1 (2 KB) | 4 and 7 (8 to 14 KB) |

Light thread wired in (#22), before (`2ae1a686`, one flat light shared by every chunk) and after (light computed per chunk, flat terrain included): `release`, i9-13900H laptop, other work on the machine, 3 alternated runs, one server at a time. 25 bots join a flat world and fly apart for 60 s at 1 block per tick, view distance 10. Tick times are the median over the run of the p50, p95 and p99 of each 100-tick window.

| Run by run | Before | After |
|---|---|---|
| Tick p50 (ms) | 0.55, 0.68, 0.60 | 0.63, 0.65, 0.58 |
| Tick p95 (ms) | 0.83, 1.67, 1.00 | 1.26, 1.78, 0.87 |
| Tick p99 (ms) | 1.03, 5.78, 3.05 | 2.21, 4.89, 2.11 |
| Login to first chunk, median (ms) | 278, 279, 280 | 271, 284, 277 |
| Peak working set (MiB) | 33, 32, 32 | 94, 99, 96 |

Each run sends about 65,000 chunks, without a disconnection. The machine was shared with other builds and servers: processor load read just before each run, before/after, 48/60, 77/74 and 76/8%. Tick times cannot be told apart from the noise. Memory grows by about 63 MiB: each loaded chunk now has its own light, on the light thread and in the game, where all shared one. Measured with temporary changes, not in the repository: bots that fly, and a log line with `TickTimes::percentiles` every 100 ticks.

Light of block changes (#22, D), `LightStore::change` alone on a flat world (7 x 7 chunks wanted), release build, one thread, processor load 13%, median of 31 runs. It runs on the light thread: the tick only records what it writes.

| Change | Time | Chunks whose light changed |
|---|---|---|
| A torch placed against a border, then broken | 0.12 then 0.10 ms | 6 |
| One block of a roof of 3 x 3 chunks opened to the sky, then closed | 1.22 then 1.34 ms | 4 |
| 1,000 stone blocks in one command, then removed | 0.61 then 0.56 ms | 6 |
| 1,000 torches in one command, then removed | 1.87 then 1.60 ms | 16 |

Laying the roof itself, 2,304 blocks in one command, took 16.6 ms (once).

Equal light arrays kept once (`light/shared.rs`, #22). `LightStore` alone, 625 chunks lit of 729 held, counted by the allocator:

| Terrain | Arrays allocated | Bytes held per chunk |
|---|---|---|
| Flat | 626 then 2 | 3,592 then 1,825 (-49%) |
| Stone and caves | 2,025 then 2,025 | 7,432 then 7,435 |

On rough terrain the arrays all differ: nothing is gained there, and nothing is lost. Chunks per second of `store_timings`, 11 alternated runs, one core, high priority, loaded machine, median (minimum to maximum):

| Chunks read per second | Before | After |
|---|---|---|
| Flat, computed | 9,907 (7,666 to 14,616) | 10,041 (7,497 to 14,499) |
| Flat, read back | 15,925 (14,310 to 23,550) | 21,417 (13,868 to 26,835) |
| Stone and caves, computed | 2,337 (2,013 to 2,839) | 2,674 (1,907 to 3,499) |
| Stone and caves, read back | 30,028 (27,308 to 53,661) | 30,432 (26,356 to 53,597) |

The ranges overlap: no change can be told from the noise.

Server, the run with 25 flying bots above, on the reviewed light thread (`858521e`) and with the arrays shared, 7 alternated runs of 60 s, median (minimum to maximum). The machine was shared with builds and tests: processor load read before each run from 1 to 51%.

| | Before | After |
|---|---|---|
| Peak working set, MiB | 94 (93 to 96) | 68 (66 to 68) |
| Tick p50, ms | 0.37 (0.35 to 0.52) | 0.36 (0.35 to 0.40) |
| Tick p95, ms | 0.86 (0.83 to 0.89) | 0.82 (0.75 to 0.99) |
| Tick p99, ms | 1.16 (1.05 to 1.31) | 1.20 (0.91 to 1.25) |
| Login to first chunk, median, ms | 274 (268 to 284) | 273 (269 to 284) |

Processor time of the server varies too much from run to run to compare (2.5 to 11.6 s before, 1.6 to 10.8 s after).

Shared light arrays on a running server (#22): `main` (`7874718e`) as it is, and with the sharing switched off by a temporary change (every array of one level and every equal array its own allocation; a section of one level still holds no array). `release`, i9-13900H laptop, one server at a time on a flat world, view distance 10, creative bots flying apart from the spawn at 0.5 block per tick for 60 s, so about 8,000 chunks are held at the end. Processor load from other builds 19 to 100%. Each run; 2 runs per case.

| | 100 players, shared | 100, not shared | 300 players, shared | 300, not shared |
|---|---|---|---|---|
| Peak working set (MiB) | 63, 62 | 98, 95 | 85, 86 | 124, 122 |
| Light thread per chunk lit, mean (µs) | 85, 92 | 101, 76 | 96, 93 | 102, 101 |
| Tick p50 (ms) | 3.0, 3.4 | 3.0, 3.0 | 16.4, 19.1 | 16.5, 16.7 |
| Tick p95 (ms) | 4.6, 7.4 | 6.1, 5.1 | 28.9, 46.3 | 52.5, 45.6 |

Sharing saves 33 to 39 MiB, about 4.5 KiB a chunk held. Neither the light of a chunk nor the tick can be told apart from the noise. Tick times are the median over the run of the percentiles of each 100-tick window.

### Tracking of walking players (#351)

Starting profile (temporary counters in the code, 500 grouped players walking): `reconsider` takes about 9 tenths of the tick. It modified the tracking for every pair of players while almost nothing changes (about half of its time), then came the sorted list of candidates and the sending of the announcements.

After: the tracking is only modified for the pairs whose visibility changes; the candidates come from the cells, only those tracked beyond them being added; each recipient of a player's announcements is only looked up once. Same packets in the same order: 600 random sequences of 800 ticks (movements, arrivals, departures, view distances, chunk acknowledgements, game modes on entry) give the same 524 MB of outputs, player by player and tick by tick.

Reference machine, `release`, one thread pinned to a P core (affinity 0x4, high priority), 1 to 8% foreign load recorded. `Game` in process: packets received, `update_view`, then `tick`; view 2, players grouped in a 16-block square or spread every 100 blocks, 60 ticks per pass. Alternated passes before (4d42c1be) and after: median of the 6 passes (each the median of its ticks) and range. "Total" also counts draining the outputs.

| Case | Before, total | After, total |
|---|---|---|
| 500 grouped, walking | 72 ms (68 to 93) | 28 ms (26 to 32) |
| 500 grouped over four tracking cells, walking | 70 ms (68 to 116) | 30 ms (28 to 51) |
| 100 grouped, walking | 2.8 ms (2.5 to 4.2) | 0.96 ms (0.91 to 1.55) |
| 500 spread out, walking | 1.55 ms (1.29 to 2.53) | 0.76 ms (0.73 to 1.38) |
| 500 grouped, position resent every 20 ticks | 4.2 ms (3.0 to 6.2) | 0.99 ms (0.88 to 1.82) |
| 500 grouped, no packet | 0.086 ms (0.079 to 0.171) | 0.097 ms (0.087 to 0.166), within noise |
| 100 grouped, no packet | 0.010 ms (0.009 to 0.019) | 0.010 ms (0.009 to 0.011) |

For 500 grouped players walking, the time of `tick` alone (the announcements) goes from 12.1 ms (11.6 to 12.7) to 8.5 ms (7.9 to 10.4) in its median.

Rejected: a stable sort of the candidates, which would benefit from already sorted runs (difference within noise). Not tried: iterating over the player table instead of looking it up for each candidate, which would make spread-out players pay.

### Who sees whom, many players in range (#511)

Profile (temporary timers, 300 players): `reconsider` is more than half of the tick. Inside it, about 60% goes to comparing each candidate with what is tracked, 35% to listing the candidates from the cells (sorting, then one lookup each), and next to nothing to the pairs which change (a few hundred a tick at most).

Vanilla looks on every accepted movement, at every tracked entity, and for the mover at every player (`ChunkMap.move`, `TrackedEntity.updatePlayer`). We look as often, at the same pairs. Changed: the cells around are listed in one pass which gives up once they hold more than half of the players; the player table is then walked in id order, and a player too far to see or be seen, and not tracked, is left before any other test. Same packets in the same order: a kept test compares the pairs, in order, with those of asking every player.

The half is measured: listing and looking up beats the walk up to about a third of the players around, the walk wins from a half on. With a quarter, tried first, the step was up to 30 % slower than before between a quarter and a half.

The step alone, in process (`changed_pairs` once for every player), `release`, view distance 10, part of the players in one 16-block square and the rest 1,000 blocks from each other, no chunks sent, fastest of 41, load 70 to 100%. Before → now, in ms:

| Players | None together | 26% | 51% | 75% | All |
|---|---|---|---|---|---|
| 100 | 0.052 → 0.054 | 0.084 → 0.088 | 0.19 → 0.19 | 0.44 → 0.40 | 0.62 → 0.50 |
| 300 | 0.17 → 0.17 | 0.56 → 0.57 | 1.66 → 1.60 | 3.6 → 3.0 | 7.5 → 5.5 |
| 600 | 0.37 → 0.37 | 2.2 → 2.3 | 7.0 → 6.5 | 21 → 16 | 47 → 38 |
| 2,000 | 1.9 → 1.9 | 24 → 24 | 154 → 141 | 330 → 254 | 855 → 687 |

What stays slower: where the players are listed (half of them or fewer around), 0 to 5 % in most rows, and up to 14 % in a few (600 players at view distance 32, chunks sent at view distance 2, 2,000 players at 49%) which did not repeat from one run to the next on this machine. Above the half, no row is slower by more than that.

The whole tick below was measured on the first version, which walked from a quarter on. Grouped players are walked in both; players flying apart are now listed until more than half are around each other, so their gain may be smaller than shown (not measured again).

`release`, i9-13900H laptop, flat world, view distance 10, creative bots of `cargo xtask load` for 60 s, grouped (walking at the spawn) or flying apart from it at 0.5 block per tick (temporary option of the bot). 3 runs before (`3d93e014`) and after, alternated; per run the median and p95 of the ticks after the first 200; then the median of the 3 runs (range). Processor load from other builds, read before and after each run: 1 to 100%, mostly high.

| Milliseconds per tick | p50 before | p50 after | p95 before | p95 after |
|---|---|---|---|---|
| 100 grouped | 3.0 (2.2 to 3.2) | 2.5 (2.4 to 2.5) | 5.0 (3.3 to 6.8) | 4.1 (3.5 to 4.9) |
| 100 apart | 3.2 (2.8 to 3.4) | 2.8 (2.5 to 3.0) | 5.4 (5.1 to 6.8) | 4.7 (3.9 to 6.0) |
| 300 grouped | 22.2 (18.9 to 27.2) | 14.7 (14.0 to 15.6) | 40.3 (33.4 to 49.4) | 21.4 (19.2 to 25.5) |
| 300 apart | 17.1 (12.7 to 21.5) | 10.7 (10.6 to 11.2) | 56.8 (27.7 to 64.0) | 22.2 (18.2 to 35.3) |

At 100 the ranges overlap: no gain can be told from the noise. At 300 they do not (p50), or barely (p95 apart).

Rejected: walking the player table always, which is simpler and deletes the cells, but grows with the square of the players when they are far apart.

### Network compression (#272)

Before: 0713ed7b (`miniz_oxide`, one compressor per thread in play but a new one for every compressed frame before play, one decompressor per connection, send buffer never released, nothing bounding the connections not yet in play). After: `zlib-rs`, one compressor and one decompressor per thread, buffers released, common bound.

**Libraries**, level 6, one thread pinned to a P core (affinity 0x4, high priority), packets recorded on the server (chunks of a world generated by vanilla 26.4.1, seed 272, then read back by BlazerodMC). Time per packet, median (range) of 9 alternated runs; average size after compression.

| Packets (average size) | `miniz_oxide` | `zlib-rs` | `libdeflater` |
|---|---|---|---|
| Flat chunk (7,260 B) | 40 µs (32 to 49), 109 B | 24 µs (20 to 29), 119 B | 44 µs (38 to 50), 112 B |
| Rugged chunk (34,257 B) | 1.32 ms (1.02 to 1.59), 5,344 B | 0.70 ms (0.55 to 0.74), 5,490 B | 0.62 ms (0.50 to 0.65), 5,383 B |
| Registries and tags (9,131 B) | 243 µs (146 to 258), 1,429 B | 146 µs (103 to 162), 1,440 B | 135 µs (93 to 155), 1,441 B |
| Small, 256 to 1,024 B (572 B) | 24 µs (20 to 26), 173 B | 22 µs (18 to 24), 174 B | 18 µs (17 to 19), 172 B |
| Decompression of the rugged chunk | 141 µs (114 to 169) | 87 µs (62 to 94) | 74 µs (52 to 80) |

| | `miniz_oxide` | `zlib-rs` | `libdeflater` |
|---|---|---|---|
| Memory of a compressor and a decompressor | 354 KiB | 417 KiB | 863 KiB (844 + 19) |
| License | MIT, Zlib or Apache-2.0 | Zlib | MIT, like the libdeflate it links |
| `unsafe` | none | a lot, inside; safe API used | binding to C |
| C dependency | no | no | yes (C compiler) |

`zlib-rs` is chosen: it meets the target of 0.7 ms per generated chunk (barely, in median) without C. Memory no longer weighs, being per thread.

**Private memory added by connections**, server in `release`, clients on the same machine, median (range) of 3 alternated runs. "Configuration": stopped there after a compressed packet. "At rest": in play, flat world, view 3. "Large batches": in play after sending generated terrain (view 10, 8 and 5 for 1, 100 and 1,000). The loaded chunks, which are common, are counted.

| | Before | After |
|---|---|---|
| Configuration, 1 | 0.15 MiB (0.1 to 0.2) | 0.1 MiB |
| Configuration, 100 | 6.7 MiB (6.6 to 6.7) | 2.4 MiB (2.4 to 2.5) |
| Configuration, 1,000 | 61.7 MiB (61.4 to 62.3) | 20.3 MiB (20.2 to 20.5) |
| At rest, 1 | 1.3 MiB | 1.3 MiB, no change |
| At rest, 100 | 20.1 MiB (19.2 to 20.7) | 15.3 MiB (15.3 to 16.9) |
| At rest, 1,000 | 130 MiB (128 to 130) | 80 MiB (79 to 92) |
| Large batches, 1 | 34 MiB (34 to 35) | 35 MiB (34 to 36), within noise |
| Large batches, 100 | 91 MiB (91 to 91) | 47 MiB (41 to 52) |
| Large batches, 1,000 | 631 MiB (630 to 632) | 201 MiB (97 to 223, depending on the clients' lag) |
| 1,000 unfinished 2 MiB frames in configuration | 2,029 MiB (2,029 to 2,030), none closed | 67 MiB, 968 closed |

**Sending**, from entry into play to the first 433 chunks (view 10), 7 alternated runs, median (range). On the flat world, the batch pace dominates.

| | Before | After |
|---|---|---|
| Generated terrain, first entry | 643 ms (581 to 684) | 485 ms (479 to 488) |
| Generated terrain, second entry | 565 ms (499 to 653) | 487 ms (483 to 504) |
| Flat world | 453 ms (452 to 455) | 452 ms (451 to 454), within noise |

A chunk's frame was already shared between players and built outside the tick (`LoadedChunk::frame`, #327): nothing changes there. Decompression and errors were compared with the real `CompressionDecoder` on 7,874 frames, valid or damaged: same packets and same refusals. The only known difference with `miniz_oxide` (a stream with a wrong checksum and longer than announced, which vanilla accepts) disappears.

Rejected:

- **`libdeflater`**: 11% faster on the rugged chunk (overlapping ranges), but slower on the flat chunk, and C.
- **`miniz_oxide`**: nearly twice as slow on terrain, below target.
- **`zlib-rs` through the `flate2` feature**: it would also have changed the engine of the world files.

### Movements of a hostile client (#369)

Before: `main` (9f5453b0). Starting profile: `gather` collects the obstacles of the whole swept volume (up to 287,000 cells) and a player gets up to 129 moves processed per tick. Sprint jumps make the server keep a velocity of 63 on one axis in 40 ticks (`hostile_speed_is_inflated_by_jumps`).

Two remedies: large areas are read on demand (same result), and moves have a price, derived from what they ask for and not from the world, bounded per player (12,000) and for everyone (200,000) per tick; the surplus waits (deviation described in ARCHITECTURE.md).

100 players each send the same case on every tick, the inflated velocity given back before the tick. "small": paths under the threshold of the long ones, of which each player's first always goes through; the cost of these cases therefore grows with the number of players. `Game` in process, without network. i9-13900H, `release`, a single pinned thread (affinity 0x4, high priority), shared machine. Command: `cargo test --release -p blazerod-game --lib hostile_moves -- --ignored --nocapture` (`TICKS`, `ONLY`). Median and range of 3 passes of the tick p50 (before: 1 tick per pass; after: 200 ticks, **load of 54 to 100%**). "Worst tick": the longest of the 600 ticks after.

| Case | Before | After | Worst tick after |
|---|---|---|---|
| air | 12 s (11 to 13) | 0.52 ms (0.30 to 0.65) | 0.8 ms |
| pillars | 19 s (16 to 19) | 0.64 ms (0.40 to 0.73) | 0.9 ms |
| plants | 17 s (15 to 20) | 0.71 ms (0.42 to 0.77) | 0.9 ms |
| stone | 209 ms (204 to 292) | 0.97 ms (0.75 to 1.4) | 1.9 ms |
| stone, survival | 208 ms (205 to 225) | 0.98 ms (0.78 to 1.4) | 2.1 ms |
| fences | 258 ms (253 to 284) | 1.6 ms (1.3 to 2.2) | 3.2 ms |
| stairs | 240 ms (240 to 277) | 1.2 ms (1.0 to 1.7) | 2.4 ms |
| edge, sneaking | 3.1 s (3.0 to 4.0) | 11 ms (8.9 to 13) | 14 ms |
| walking in the pillars | 837 ms (832 to 849) | 2.1 ms (1.9 to 3.1) | 3.7 ms |
| walking 64 in the pillars | 69 ms (66 to 73) | 5.8 ms (4.1 to 5.9) | 7.4 ms |
| edge 64, pillars | 126 ms (126 to 146) | 11 ms (8.3 to 12) | 14 ms |
| 64 in air, pillars | 417 ms (414 to 452) | 0.27 ms (0.25 to 0.43) | 0.7 ms |
| one block under the sneaking player | 98 ms (98 to 99) | 9.1 ms (6.0 to 9.8) | 19 ms |
| one stone per section, flush | 493 ms (491 to 531) | 0.46 ms (0.44 to 0.48) | 0.6 ms |
| powder snow | 459 ms (454 to 479) | 0.56 ms (0.55 to 0.60) | 0.8 ms |
| scaffolding, sneaking | 4.0 ms (3.9 to 4.2) | 12 ms (8.6 to 14) | 16 ms |
| stairs on the ground, 63 blocks | 291 ms (288 to 306) | 13 ms (9.8 to 13) | 16 ms |
| composters | 272 ms (266 to 329) | 1.4 ms (1.3 to 1.7) | 2.8 ms |
| hoppers | 349 ms (342 to 407) | 1.6 ms (1.4 to 2.3) | 7.1 ms |
| snow layers, on the ground | 40 ms (40 to 47) | 0.64 ms (0.58 to 0.98) | 1.2 ms |
| small, powder snow | 131 ms (129 to 234) | 7.7 ms (7.2 to 11) | 13 ms |
| small, stone | 198 ms (191 to 360) | 15 ms (14 to 22) | 25 ms |
| small, stairs | 267 ms (255 to 468) | 22 ms (22 to 29) | 39 ms |
| small, composters | 467 ms (453 to 634) | 49 ms (32 to 55) | 62 ms |
| small, hoppers | 499 ms (488 to 529) | 38 ms (34 to 53) | 65 ms |
| small, fences | 300 ms (297 to 301) | 31 ms (22 to 31) | 34 ms |
| small, sneaking on a block | 30 ms (29 to 30) | 8.2 ms (6.0 to 8.6) | 9.9 ms |
| varied steps | 26 ms (16 to 31) | 22 ms (17 to 23) | 31 ms |
| small, sneaking over the void | 587 ms (581 to 618) | 28 ms (21 to 28) | 41 ms |
| normal walking | 0.26 ms (0.26 to 0.27) | 0.79 ms (0.49 to 0.87) | 1.1 ms |

These are the shapes tried, with no promise beyond them. The most expensive are the small paths in composters and hoppers (five boxes per cell): 27 to 34 ms on passes at 3 to 10% load, 49 to 55 ms (worst tick 65 ms) at 60 to 100%. The 50 ms are therefore not met for them on a saturated machine.

"Before" was measured on a quiet machine and "after" on a loaded one: the two columns do not compare for small differences. The "normal walking" line is not a regression, see the alternated passes further down. Quiet measurements from the review (load of 3 to 8%), same benchmark: composters, worst tick 42 to 46 ms; hoppers, 39 to 47 ms; the most expensive variant found (hoppers, reach 5, velocity 10), 35, 38 and 49 ms, and 52 ms between 20 and 49% load.

An honest player behind 100 players at the cap waits for no action of an official client at a rate of one per tick (test `an_honest_player_never_waits_behind_hostile_ones`). Price: step 290, sneaking sprint-jump 390, fall at terminal velocity 340, trident 590, elytra with rocket 750, explosion knockback 5/3/5 850, sneaking launched at 4 blocks per axis 1,330; the threshold of the long ones is 1,500.

Normal case: `blazerod-bot load 100 30` passes on both sides (one pass each), with no loss or correction. The "100 walkers" benchmark, 10 alternated passes per binary on a loaded machine: median 0.69 ms before and 0.68 ms after, ranges 0.33 to 0.79 and 0.30 to 0.82. No measurable difference.

Same results to the bit: 1.2 million moves of `Collider::movement` and 180,000 packets replayed by `Game` on randomly drawn worlds give the same fingerprints with the old code and the new (programs outside the repository).

### Bot load, 100 players (#16)

Not a comparison: used to check that the bot costs little. `release`, cores not pinned, one 30 s run of `cargo xtask load`, flat world: 100 in, 0 lost, 25,008 chunks, ping p95 1.2 ms. Cumulative CPU: bots 5.9 s, server 5.6 s. Memory: 27 MB each.

### Mass arrivals and teleports (#355)

Before: 365952dc. Starting profile, 100 spread-out players teleported on the same tick (441,800 changed levels, temporary counters): loading propagation 40 to 170 ms, sorting of the changes 27 to 59 ms, their list 13 to 34 ms, simulation 6 to 30 ms, requests 9 to 20 ms. Grouped or lone players: 2 to 3 ms, no problem.

After: levels are recomputed by 32 × 32 tiles from the sources (no more step-by-step propagation), changes are merged and stored without comparison sorting, only those that cross level 33 consult the chunks, and beyond 196,608 cells loading is spread out (`docs/ARCHITECTURE.md`). For the same inputs, the levels at rest are identical (vanilla vectors unchanged), and none is ignored beyond 33.

Without network: player movement, `ChunkTickets::update` and requests (`take_chunk_requests`); the requested chunks arrive between two ticks. Players spread 100 chunks apart from each other, grouped in 2 × 2 chunks, view and simulation 10. Reference machine, `release`, cores not pinned, shared with other agents (load recorded before each pass: 0 to 63%). 6 alternated passes; each pass does 8 arrivals, 32 teleports of all players and 64 one-chunk steps of all players. For each event, we keep its worst tick: median over the 6 passes of the p50 and p95 of each pass, then the worst tick of all passes.

| Worst tick of the event, ms (p50 / p95 / max) | Before | After |
|---|---|---|
| 100 spread out, arrival | 129 / 141 / 210 | 26 / 31 / 53 |
| 100 spread out, teleport | 288 / 393 / 574 | 30 / 43 / 75 |
| 100 spread out, one step | 94 / 118 / 203 | 10 / 14 / 25 |
| 100 grouped, arrival | 1.4 / 1.5 / 1.7 | 0.29 / 0.32 / 0.44 |
| 100 grouped, teleport | 2.5 / 2.8 / 3.3 | 0.50 / 0.56 / 0.88 |
| 100 grouped, one step | 0.68 / 0.78 / 1.0 | 0.11 / 0.15 / 0.22 |
| 1 player, arrival | 1.3 / 1.4 / 2.5 | 0.26 / 0.31 / 0.61 |
| 1 player, teleport | 2.4 / 2.7 / 3.5 | 0.42 / 0.52 / 11 |
| 1 player, one step | 0.77 / 0.92 / 1.2 | 0.11 / 0.12 / 0.44 |

Above 50 ms after: isolated ticks of the loaded passes (teleport p95 at 51, 57 and 65 ms in three passes, loaded at 2, 50 and 15% at launch; 28 to 36 ms in the three others, where the maximum is 39 ms). Load is only recorded at the start of a pass. An arrival finishes in 2 ticks, a teleport in 3 (48 ms of total computation in median, against 288 before), a step in 2 (the second almost empty). A player's chunk is requested on the first tick, as before.

A last pass with the final code, free machine (0%): worst tick of the whole pass at 19 ms (arrival), 27 ms (teleport) and 9 ms (step) for the 100 spread out.

Review of #400, quieter machine (load at launch from 1 to 40%), one pinned core, 4 alternated passes, worst tick p50 / p95 / max in ms: arrival of the 100 spread out 101 / 112 / 182 → 21 / 22 / 30; teleport 216 / 293 / 461 → 22 / 27 / 44; one step 68 / 77 / 142 → 7.9 / 9.9 / 14. This is the measurement on which the 50 ms criterion rests. Measured afterwards with `Loader::request` included: 42 ms at the worst tick for the 100 spread out teleported together (3 passes, load of 6 to 7% on two passes, not recorded on the first; without network tasks, chunk sending partial).

Not counted above: `Loader::request`, on the tick thread (temporary measurement program, 19 repetitions): 11 ms in median (maximum 20) for 125,000 requests and cancellations, that is about 5 ms for the 62,500 of the first tick of a teleport. Since mass teleport has no command yet, the tick of the full server, with network tasks and whole chunk sending, was not measured.

Other scenarios of #20 (`measures`, run until at rest, median of the 6 passes), total time and not worst tick: 100 players, one step, 97 → 11 ms; view 10 → 32, 100 players (return to 10 included), 1.4 s → 134 ms; 500 players, one step, 510 → 55 ms; one teleport among 100, 2.9 → 0.26 ms; view 10 → 32 → 10, 1 player, 7.6 → 1.5 ms. The entry of 500 players, now spread out, is no longer a single tick.

**Mass forced chunks: known regression.** The cost follows the sources in range times the recomputed area, and the budget only counts the area. No path of the server forces a chunk today; to be revisited with `/forceload`. Review of #400, ms per tick (p50 / p95 / max), before → after: 1 player changing chunk within 100 × 100 forced, 0.10 / 0.19 / 0.36 → 2.5 / 2.6 / 2.8; 25 players in 200 × 200, 5.0 / 5.5 / 7.0 → 38 / 51 / 58. Both scenarios are in `measures` (here, 5 loaded passes: 3.4 and 47 ms). Tried and rejected: giving only its own chunk a source whose eight neighbors are enough for the others; 25 players go from 47 to 30 ms, but 1 player from 3.4 to 6 ms, and we remain far from before. It would take a per-tile distance transform.

Rejected:

- **Tile recomputation without spreading**: 100 spread-out players teleported, 43 to 54 ms in median, under 50 ms only on a free machine and without `Loader::request`.
- **Spreading per player**: the last of the 100 would wait several ticks for their chunk. **Spreading the sources by rings** with step-by-step propagation: each ring lowers again the levels of the 13 following ones (read, not measured). The tiles recompute each cell only once.
- **Not going beyond level 33**: useless, and a difference from vanilla's levels.

Command (about one minute, compilation included): `cargo test --release -p blazerod-game --test chunk_tickets mass_moves -- --ignored --nocapture`. For "before", the same measurement on 365952dc with this test, `follow` replaced by the old loop of `take_chunk_requests` and `is_settled` always true.

### Saving during play (#23)

Before: a070a078 (nothing is written as long as the chunks stay loaded). After: #23. 1,960 loaded chunks, 100 changed on every tick by test `set_block` (nothing in the game changes a block yet), 2,000 ticks at 20 TPS, forced full save every 400 ticks, `sync-chunk-writes` active. Measured duration: the 100 changes, `receive` and `tick`. Reference machine, `release`, cores not pinned, median (range) of 3 runs. Command: `cargo test --release -p blazerod -- tick_cost_with --ignored --nocapture`.

| Measurement | Before | After |
|---|---|---|
| Tick p50 | 175 µs (165 to 182) | 257 µs (229 to 260) |
| Tick p95 | 273 µs (252 to 331) | 586 µs (560 to 603) |
| Longest tick | 1.3 ms (1.2 to 4.5) | 1.5 ms (1.4 to 2.6) |
| Full save on the tick (15 saves) | none | 0.57 ms (0.41 to 1.17) |
| Shutdown, writing of the rest included | 4.2 s (2.3 to 4.3) | 2.2 s (2.0 to 3.2) |

The overhead comes from the handovers to writing and from copying a chunk changed while its write is waiting. The shutdown time gives the order of magnitude of what writing the 1,960 chunks would cost the tick if it did it.

**Players.** 100 players each having 63 stacks with components, `release`, 15 full saves of one run, median (range): 11.2 ms (9.0 to 14.8) on the tick when the NBT was built there, 0.09 ms (0.06 to 0.18) since the tick only copies the player, read file and inventory shared, and the file thread builds the NBT. Measurement made by a temporary test, not kept.

Saved light (#22, C), the same test: `main` (`144dec1d`), the change as first reviewed (`f00b058`) and as merged, a second at most for the light. Optimised build **with debug assertions** (`CARGO_PROFILE_DEV_OPT_LEVEL=3`, not `--release`), 3 alternated runs, processor load from other builds 9 to 66%, median (range).

| | `main` | First review | Merged |
|---|---|---|---|
| Tick p50, µs | 339 (301 to 360) | 374 (334 to 377) | 367 (352 to 413) |
| Tick p95, µs | 944 (757 to 1,150) | 958 (742 to 967) | 868 (833 to 1,876) |
| Full save, ms | 0.6 to 2.4 | 1.3 to 5.1 | 2.6 to 5.2 |
| Chunks handed to the file thread | 22,640 (21,960 to 22,920) | 22,264 (22,000 to 22,392) | 22,733 (22,353 to 23,493) |

The tick cannot be told apart from the noise. A full save takes longer: a chunk still waiting for its light is copied to be written without it.

### Noises, one point at a time (#192)

**Conditions.** i9-13900H, Windows 11, one thread pinned to logical core 4 (a P-core; its hyper-threading sibling was not reserved), high priority, shared machine (global CPU load read before each run: 0 to 44%). Five passes, each running both benches one after the other, in alternating order. Ours: `release`, default target. Vanilla: the same classes called from a Java program (JDK 25). On both sides: a 64 × 64 × 384 block grid walked x, z, y, a single `float` sum consuming the results, sixth round timed. Noises are sampled at `block × 0.25`, `BlendedNoise` at the block. The sums are identical on both sides.

Median of the five passes (min to max), ns per point:

| Noise | BlazerodMC, point | Vanilla, point | Vanilla, volume (`addToVolume`) |
|---|---|---|---|
| `PerlinNoise` alone | 26.3 (24.5 to 26.8) | 23.5 (21.5 to 37.4) | 11.9 (10.4 to 18.7) |
| `cave_cheese` | 392 (374 to 624) | 319 (307 to 391) | 120 (117 to 158) |
| `continentalness` | 500 (473 to 508) | 410 (397 to 456) | 155 (149 to 162) |
| overworld `old_blended_noise` | 803 (779 to 852) | 613 (601 to 716) | not measured |

Vanilla is ahead at a point: by 12% on Perlin, 22 to 23% on the normal noises and 31% on `BlendedNoise`. No simple cause explains it: building with `target-cpu=x86-64-v2` or `x86-64-v3` (inline `floor`) gains at most about 10%, within the spread between runs.

Bench: `cargo test --release -p blazerod-worldgen --test noise -- --ignored bench --nocapture`.

Next, by expected gain: volume evaluation (cell and gradients reused along a column), which makes vanilla 2 to 3 times faster above and has to be reproduced anyway; then profiling the point path.

### Loot tables (#85)

New code, nothing to compare with before, and not yet called by the server. `release`, shared development machine with other builds running, one run: order of magnitude only. A diamond pickaxe with fortune III, one million rolls of the same table.

| Table | ns per roll |
|---|---|
| `blocks/oak_leaves` | 190 to 240 |
| `blocks/stone` | 200 to 230 |
| `blocks/diamond_ore` | 280 to 410 |
| `blocks/wheat` (two pools, ripe) | 470 to 670 |

`block_drops` of stone mined with that pickaxe (correct tool check, sequence lookup, roll): 760 to 780 ns, one call per broken block.

Loading the vanilla tables: 20 to 30 ms. Command: `cargo test -p blazerod-game --release -- --ignored --nocapture cost_of_one_roll`.

### Items on the ground (#139)

Cost of the entity part of a tick, `release`, shared development machine with other builds running, one run: order of magnitude only. Worst case on purpose: 10,000 items at rest on 40 by 40 blocks (6 per block, stacks of 40, which look for each other every 40 ticks and never merge), every player in range. "Moving": the visibility pass of a tick in which all players moved.

| Items | Players | Items tick and announcements | All players moving | Packets queued per tick |
|---|---|---|---|---|
| 1,000 | 1 | 1.1 ms | 0.09 ms | 73 |
| 1,000 | 100 | 1.3 ms | 6.8 ms | 7,424 |
| 10,000 | 1 | 25 ms | 1.2 ms | 761 |
| 10,000 | 100 | 28 ms | 136 ms | 76,064 |

The last figure is over the 50 ms of a tick: the pass visits every item for every player that moved, as `ChunkMap.move` does. To be reduced by one pass over the items for all moved players (#451). Command: `cargo test --release -p blazerod-game --lib cost_of_items -- --ignored --nocapture`.

### `final_density` at one block (#193)

A reference point before volume evaluation, not an optimised figure. Same machine, one thread pinned to logical core 6, high priority, shared machine (global CPU load 4 to 54%), five alternated passes. 20,000 blocks within the height of each dimension, a quarter of them on cell corners. Vanilla: `RandomState.sampleBlockValueUncached`, no caches.

The vanilla column was measured by a Java program calling that method on the decompiled classes at the same blocks with seed 42; it is not in the repository, so this column cannot be rerun from it.

| Dimension | BlazerodMC, median (min to max) | Vanilla, last of four rounds (min to max over the passes) |
|---|---|---|
| overworld | 113 µs (105 to 121) | 61 to 689 µs |
| nether | 5.9 µs (5.5 to 6.6) | 6.4 to 12 µs |
| end | 48 µs (44 to 57) | 28 to 40 µs |

**We are slower than vanilla where it matters most: overworld `final_density` costs 113 µs per block, against about 58 µs for vanilla at its best**; on the end, 48 µs against 27 to 28. Vanilla is very unstable on the overworld (rounds from 58 µs to 2.9 ms), probably because of its per-call buffer allocations (not measured).

What should change it, without a figure until it is measured: here every value recomputes the eight corners of every interpolated function and every shared node. The volume path computes a whole box of blocks at once, so that the corners of a cell are shared by all its blocks, and caches will reuse them between blocks and columns.

Bench: `cargo test --release -p blazerod-worldgen --test density bench -- --ignored --nocapture`.

### `final_density` over whole chunks (#193)

Volume evaluation. 64 chunks over the height of each dimension, seed 42, one thread, not pinned, release build. The machine is shared and was never quiet: global CPU load 36 to 70%, read before each round. Four rounds, each of them: the binary before, the current one, then vanilla's `sampleVolume` of the same chunks through its own classes (ten passes over the 64 chunks, median of the last five so that the compiler of the JVM has warmed up). Medians (min to max), in milliseconds per chunk.

| Dimension | Before (#455) | After | Vanilla with its caches | Vanilla without |
|---|---|---|---|---|
| overworld | 10.0 (8.2 to 13.3) | **3.2** (2.8 to 4.0) | 4.8 (4.0 to 6.7) | 9.9 (8.8 to 10.9) |
| nether | 1.10 (1.05 to 1.22) | **0.42** (0.38 to 0.44) | 0.85 (0.68 to 1.06) | 0.92 (0.82 to 1.03) |
| end | 0.86 (0.64 to 1.17) | **0.36** (0.29 to 0.43) | 0.65 (0.50 to 0.69) | 0.58 (0.41 to 0.84) |

**This does not show that we are faster than vanilla.** The load costs the JVM more than it costs us: at 8 to 29% load, vanilla with its caches took 2.6, 0.48 and 0.35 ms (16 chunks, less warm-up). Against those, the best it has been measured at, our loaded figures are about 1.2, 0.9 and 1.0 times its time.

What each change brought, in pairs of binaries alternated at the time (overworld, nether, end): noises filled column by column 11.3, 1.31, 1.02 to 6.7, 0.99, 0.85 ms; the discarded limit noise left out, 4.25, 0.55, 0.46 against 3.95, 0.48, 0.41 ms; results written over their operand 6.36, 0.80, 0.75 to 5.11, 0.64, 0.48 ms; upscale columns filled run by run 5.07, 0.59, 0.50 to 4.42, 0.56, 0.45 ms. Sharing structurally identical nodes was left out: it would spare one noise volume, under 5% of a chunk.

What remains in an overworld chunk (instrumented, 5.4 ms under load): upscales 1.4 ms, range choices 1.1 ms (before their operand stopped being copied), blended noise 0.9 ms, noises 0.8 ms, the rest 1.2 ms.

The vanilla figures come from a Java program which is not in the repository. Ours: `cargo test --release -p blazerod-worldgen --test density_volume bench -- --ignored --nocapture`.

### Signatures sent as ids (#491)

What each recipient of a player message costs: framing and zlib as before (the whole packet), then the signature cache, framing and zlib. 20 signatures seen is the most a message names. Reference machine, `release`, one thread pinned to logical core 2 (a P core), high priority, **shared with other builds (load 100%)**: compare the two columns, not these figures with another day's. 10,000 messages, a name component with its click and hover events, median of three runs, each of nine alternated passes.

| Case | Before | After | Bytes on the wire, before and after |
|---|---|---|---|
| 20 seen, all cached | 133 µs | 57 µs | 5691 and 533 |
| 20 seen, none cached | 134 µs | 153 µs | 5691 and 5691 |
| nothing seen | 39 µs | 48 µs | 513 and 513 |

The case which loses needs 20 signatures the reader never got (it just joined, or had hidden chat), so it does not last. It first cost 173 µs: most of the excess was the thousands of comparisons of whole signatures, now settled by their first eight bytes. The rest is the decoding of the packet and the shifting of the 128 entries, which vanilla shifts too.

Command: `cargo test --release -p blazerod --bin blazerod cost_of_compaction -- --ignored --nocapture`.

### First step of a chunk: `final_density` and aquifers (#195)

`Terrain::chunk` against vanilla's `NoiseChunk` and `prepareColumn` on every column, the same 64 chunks of seed 1, one thread, not pinned. Rust in `release`; vanilla's classes on JDK 25, the median of the last 6 of 12 rounds in both. Reference machine with a foreign load of 20 to 90%, so the figures are ranges of 8 runs alternated in one session. "Before" is the same code with nothing kept between the probes of a surface search; "after" keeps the last value of each `cache`, as vanilla does. Command: `cargo test --release -p blazerod-worldgen --test terrain bench_chunks -- --ignored --nocapture`; vanilla's side is a Java program outside the repository.

| Milliseconds per chunk, median (range) | Before | After | Vanilla |
|---|---|---|---|
| Overworld | 12.0 (10.5 to 14.5) | 10.2 (7.8 to 12.2) | 9.6 (8.4 to 11.3) |
| Nether | 0.65 (0.58 to 0.83) | 0.67 (0.50 to 0.94) | 1.3 (1.2 to 1.7) |
| End | 0.61 (0.50 to 0.82) | 0.65 (0.44 to 0.87) | 1.0 (0.85 to 1.05) |

The Overworld is on par with vanilla, not ahead of it: `final_density` is about half of it and the aquifers the rest. A single point of `preliminary_surface_level`, which the aquifers read for some hundreds of columns per chunk, went from 22 to 13 µs.

## Whole chunks: the material rules (#195)

`Terrain::blocks` against vanilla 26.4.1 (`NoiseChunk`, then
`ChunkTerrainBuilder.fillColumn` on a `ProtoChunk`), 64 chunks of seed 1, one biome, one
thread, JDK 25. Median of three alternating runs (range), on a machine with other work
(24 to 94 % of processor load). The two do not store the same thing: vanilla writes
paletted sections and heightmaps, `Terrain::blocks` two flat arrays.

| ms per chunk, whole | vanilla | BlazerodMC |
| --- | --- | --- |
| Overworld, plains | 15.7 (15.7-17.4) | 15.5 (13.4-17.9) |
| Overworld, badlands | 15.4 (15.3-21.4) | 14.7 (13.0-14.7) |
| Nether | 6.9 (5.4-7.3) | 2.7 (2.5-3.3) |
| End | 0.84 (0.82-1.26) | 0.65 (0.56-0.88) |

The Overworld is on par with vanilla, not clearly ahead. Block names compared at each
placed block were the first version's largest cost; computed once when the rules are
loaded, the rule step went from 10.9 to 6.6 ms in the Overworld and from 5.4 to 2.6 ms in
the Nether (one run each).

`cargo test -p blazerod-worldgen --release --test material -- --ignored --nocapture`

## The twelve centres of the aquifers (#195)

One Overworld chunk, release, profiled with counters in the code (machine at 96 % of
processor load, 21 ms per chunk then): `final_density` 6.2 ms, the walk of the material
rules 8.6 ms (of which the two ore vein volumes 3.7 ms), the aquifers and their walk
5.9 ms, of which finding the four closest of the twelve centres of each block 1.6 to
1.9 ms (8,420 blocks). That search was cut without changing a block: the twelve centres
are gathered once for the blocks which share them, and the four closest kept without a
branch.

First step only (`Terrain::chunk`, Overworld), median of 300 rounds of 8 chunks, six
alternating runs of the two builds, load about 90 %: before 9.15 ms (8.8 to 11.6), after
8.4 ms (7.7 to 9.2). The later build was faster in each of the six pairs.
`cargo test -p blazerod-worldgen --release --test terrain -- --ignored --nocapture`

Whole chunks against vanilla warmed up (24 rounds of 64 chunks, the last 12 counted),
five alternating runs, JDK 25, load 16 to 99 %. Median (range), ms per chunk:

| | vanilla | before | after |
| --- | --- | --- | --- |
| Overworld, plains | 16.4 (14.1-20.9) | 16.7 (10.8-18.6) | 14.4 (12.4-19.4) |
| Overworld, badlands | 20.6 (15.2-22.6) | 16.2 (10.0-18.0) | 16.6 (10.5-21.6) |
| Nether | 7.6 (5.9-10.2) | 3.9 (2.3-5.1) | 3.7 (2.1-4.3) |
| End | 1.15 (0.98-1.41) | 0.64 (0.54-0.78) | 0.77 (0.61-1.00) |

On whole chunks the gain, under a millisecond, is smaller than the noise of this machine:
the ranges overlap, and the End, which has no aquifer, moves as much. No claim beyond the
first step.

## The biomes of a chunk (#195)

Overworld, seed 1, chunks around the origin, one thread, release, JDK 25. Vanilla: 40 rounds of 100
chunks (64 for the zoom), the last 20 counted. BlazerodMC: 12 rounds of 64, the last 6.
Three alternating runs on a shared machine at 41 to
100 % of processor load. Median of each run, ms per chunk:

| | vanilla | BlazerodMC |
| --- | --- | --- |
| Quarts from the climate (`noise_biomes`) | 0.73, 0.75, 0.76 | 0.49, 0.65, 0.83 |
| Zoom to blocks (`biomes`) | 0.96, 0.99, 1.02 | 0.33, 0.43, 0.57 |

On the first step the runs cross: no claim. The zoom was faster in each pair, but the two
do not do the same work: vanilla writes paletted containers, BlazerodMC a plain array which
still has to be packed when the chunk is sent.
`cargo test -p blazerod-worldgen --release --test biome_chunk -- --ignored --nocapture`

## `opt-level = 1` for the world crates in tests (#532)

`[profile.test.package]` of `blazerod-world` and `blazerod-worldgen`. `cargo test --workspace -j 4`
on ea20c380 with the grouped end-to-end tests of #555, i9-13900H, machine shared with other agents.
Order of the runs: main, #555, #555 with the level, then the reverse (load 20 to 100 %). Median of
the two runs, both values in brackets. "Cold": `cargo clean -p` of every workspace crate,
dependencies kept. "Change": one unused function added to `blazerod-game`.

| Build and run | main | #555 | #555, level 1 |
| --- | --- | --- | --- |
| Cold | 931 s (955, 906) | 703 s (650, 756) | 588 s (603, 573) |
| of which build | 211 s (233, 189) | 159 s (117, 200) | 213 s (212, 213) |
| After a change | 643 s (707, 578) | 502 s (527, 477) | 388 s (398, 378) |
| of which build | 29 s (35, 23) | 24 s (28, 19) | 19 s (23, 14) |

The first build costs more (213 s against 117 and 200 s, medians 54 s apart); the run pays for it.
A level for every crate was rejected: the build of the workspace went from about 160 s to 340 to
420 s. Only the `test` profile changes.

Frames are smaller at this level, so the three tests of `blazerod-worldgen` which guard the stack
of the recursions run on smaller stacks, which keep their margin over a debug build.

## The end-to-end tests of the binary in one program (#532)

`crates/blazerod/tests` was 23 programs, run one after another, each waiting for its longest
test (some wait 30 s, as vanilla's timeouts do). It is now one. Three alternating runs of
`cargo test -p blazerod --test '*'` on 4d3bf610, i9-13900H, machine shared with other agents
(load 2 to 100 %), median (range). The same 148 tests.

| | 23 programs | one program |
| --- | --- | --- |
| Run | 275 s (249 to 278) | 109 s (99 to 110) |
| Build after `cargo clean -p blazerod` | 48 s (30 to 52) | 29 s (22 to 33) |

At most one test per two cores runs servers at once. Without this bound, on a loaded machine,
13 of the 148 tests failed because a server took more than 10 s to stop.

Run time of one program at a time before this, per test program of the whole workspace: 586 s
in all, of which `status` 34, unit tests of the binary 40, unit tests of `blazerod-world` 34,
`login` 31.

## The carving mask of a chunk (#214)

`Terrain::carving_mask`, one thread, `release`, median of 200 rounds of 4 chunks (25th and 75th percentiles of the run shown). Reference machine shared with other agents. Command: `cargo test --release -p blazerod-worldgen --test carver bench -- --ignored --nocapture`. There was no mask before; vanilla's side not measured.

| ms per chunk | load about 99%, three runs | one earlier run, lighter load |
|---|---|---|
| Overworld | 5.6 to 6.5 (4.9 to 7.9) | 4.5 (4.2 to 4.9) |
| Nether | 0.67 to 0.68 (0.51 to 1.01) | 0.52 (0.41 to 0.64) |

Most of the Overworld is the climate of the 289 source chunks: with a `fixed` biome source the same mask takes 0.50 ms. Vanilla samples each once and keeps it on the source chunk (`ChunkAccess.carverBiome`); doing as much across our chunks is the next gain to take.

### Whole chunks, without carvers and carved

Before and after the carvers: `Terrain::blocks` against `carving_mask` then `carved_blocks`, the nine noise biomes of each chunk recomputed every time (a server keeps them), one thread, `release`, median of 100 rounds of 4 chunks, the two alternated within a run. Reference machine shared with other agents, load 37 to 91%, three runs. Command: `cargo test --release -p blazerod-worldgen --test carver bench_chunks -- --ignored --nocapture`.

| ms per chunk, median of each run | without carvers | carved |
|---|---|---|
| Overworld | 25.2, 30.1, 30.9 (p25 22.6 to p75 34.6) | 29.8, 35.9, 36.1 (27.1 to 40.0) |
| Nether | 5.1, 5.5, 5.9 (4.5 to 7.3) | 5.9, 6.3, 7.0 (5.0 to 8.4) |

Carving costs about a fifth of a chunk, nearly all of it the mask (above).

The noise biomes are computed again each time here, which hides part of that share: with them kept, as the server keeps them, the reviewer of #570 measured 54 chunks a second without carvers against 41.5 carved on one thread, and 186 against 141 on four.

## Random ticks, 100 players over plains (#35)

One tick of `ServerLevel.tickChunk`'s random ticks at speed 3, 100 players 1,600 blocks apart over a flat plain (bedrock, two of dirt, grass), view and simulation distance 10: 62,500 chunks loaded, 44,100 ticked, each with one section to draw in. Reference machine, `release`, cores not pinned, other agents active (processor load 51 to 100% before and after the runs). Two series of 600 ticks in one run. No vanilla equivalent measured.

Command: `cargo test --release -p blazerod-game --lib random_ticks_of_100_players -- --ignored --nocapture`.

| Random ticks alone | Looked up once a section (24 a chunk), load 77 to 100% | Once a ticking section, load 51 to 73% |
|---|---|---|
| p50 | 24.0 and 28.5 ms | 11.4 and 8.0 ms |
| p99 | 55.1 and 62.6 ms | 40.1 and 18.7 ms |

The two columns ran under different loads. A whole tick without random ticks (speed 0) is 0.02 to 0.05 ms p50 there. A chunk without a block which ticks at random is left out by its own count, without reading its sections.

With the growth rules (grass now has one) and the wait for the 8 neighbouring chunks, same command and scenario: looking the neighbours up for every chunk gave p50 28.6 and 30.3 ms (load 40 to 50%); looking them up only once a draw of the chunk hits, p50 19.5 and 12.5 ms, p99 29.0 and 24.8 ms (load up to 100%).

## Release build options (#281)

Source f4521026, i9-13900H, rustc 1.101.0, `-j 4`, machine shared with seven other agents (load 25 to 100 %). The `dist` profile (`lto = "fat"`, `codegen-units = 1`) comes out of this: `release` is unchanged, unwinding and overflow settings too.

**Build and size**, `cargo build -p blazerod`, 2 runs of each profile in opposite orders, with `CARGO_PROFILE_RELEASE_LTO` and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS`. "After a change": `blazerod-game` touched. CPU is that of the whole build.

| `lto`, `codegen-units` | Clean, wall (s) | Clean, CPU (s) | After a change, wall (s) | After a change, CPU (s) | `blazerod.exe` |
| --- | --- | --- | --- | --- | --- |
| default, 16 (`release`) | 314 and 321 | 807 and 844 | 64 and 78 | 164 and 173 | 14.05 MB |
| `thin`, 16 | 237 and 246 | 698 and 766 | 96 and 110 | 291 and 314 | 14.13 MB |
| `fat`, 16 | 332 and 365 | 652 and 670 | 191 and 207 | 219 and 230 | 12.80 MB |
| default, 1 | 304 and 311 | 683 and 692 | 141 and 174 | 124 and 139 | 12.74 MB |
| `thin`, 1 | 257 and 303 | 681 and 743 | 134 and 140 | 231 and 233 | 12.90 MB |
| `fat`, 1 (`dist`) | 375 and 410 | 690 and 715 | 226 and 254 | 209 and 220 | 12.36 MB |

**Workloads**, test binaries, performance cores only (affinity 0xFFF, high priority), 5 rounds alternating the profiles. Median (range) of the 5 runs. A run is already a minimum or a median of many passes: fastest pass for CFB8, chunk paths and block reads, median for light, terrain and ticks. The load moved between rounds, so a gain is claimed only where the profile wins against `release` **in the same round** in all 5.

| Measurement | `release` | 1 codegen unit | `dist` | `dist` against `release`, same round |
| --- | --- | --- | --- | --- |
| CFB8 decryption, 1 MiB (MiB/s) | 237 (211 to 406) | 429 (398 to 661) | 406 (402 to 574) | +71 % (41 to 91) |
| CFB8 decryption, 32 B (MiB/s) | 200 (190 to 322) | 333 (307 to 491) | 330 (311 to 448) | +59 % (39 to 65) |
| CFB8 encryption, 1 MiB (MiB/s) | 50 (49 to 65) | 50 (49 to 51) | 49 (47 to 61) | none |
| Chunk packet encoding (µs) | 3.6 (1.9 to 4.0) | 3.0 (1.5 to 3.9) | 2.6 (1.7 to 3.0) | -25 % time (-33 to -11) |
| Chunk packet compression (µs) | 227 (134 to 240) | 220 (125 to 228) | 223 (209 to 235) | none |
| Chunk NBT writing (µs) | 530 (295 to 555) | 505 (295 to 532) | 417 (264 to 461) | -17 % time (-21 to -11) |
| Chunk NBT reading (µs) | 335 (168 to 365) | 278 (155 to 297) | 260 (144 to 279) | -22 % time (-24 to -14) |
| Region file write / read (µs) | 832 / 125 | 810 / 126 | 819 / 122 | none |
| Block read, one chunk (ns) | 14.3 (14.0 to 15.0) | 14.1 (11.6 to 14.4) | 9.2 (7.1 to 9.7) | -38 % time (-51 to -31) |
| Block read, 47,300 chunks (ns) | 71 (49 to 153) | 51 (43 to 64) | 48 (40 to 53) | within noise |
| Random ticks, 100 players, p50 (ms) | 11.1 (8.2 to 16.4) | 10.7 (7.0 to 17.5) | 11.4 (4.7 to 15.5) | none |
| Light of a chunk (µs) | 318 (171 to 332) | 305 (292 to 320) | 286 (156 to 319) | within noise, as the other light cases |
| Terrain, overworld (ms) | 7.5 (5.1 to 8.0) | 7.3 (5.4 to 7.6) | 7.2 (5.9 to 7.5) | none |
| Terrain, nether (ms) | 0.57 (0.36 to 0.66) | 0.65 (0.39 to 0.70) | 0.67 (0.37 to 0.68) | +12 % time (-6 to +18), see below |
| Terrain, End (ms) | 0.54 (0.33 to 0.57) | 0.60 (0.38 to 0.62) | 0.57 (0.34 to 0.64) | +13 % time (-2 to +19), see below |

The `thin` and `fat` profiles with 16 codegen units and `thin` with 1 ran the network, NBT, region and block read workloads in 5 rounds of their own. `thin`, 16 units, shows no gain anywhere. `fat`, 16 units, has a block read gain (-35 % in median, in 4 rounds of 5 for a chunk left as generated) and part of the decryption one (+34 % on 1 MiB, +12 % on 32 B), not the NBT reading one. `thin`, 1 unit, behaves like 1 unit alone (decryption +80 and +74 %, block reads within noise). So the block reads need `fat`, the NBT reading needs 1 codegen unit, and `dist` takes both.

Not kept: `thin` (no gain of its own), either option alone (only part of the gains), and `dist` as the `release` profile (a change in the game would take 4 minutes to rebuild instead of 70 s). Nothing shows on a whole tick: the random tick measurement does not move, and `cargo xtask load`, which builds `release`, was not compared. The Nether and End terrain is about 10 % slower: the review ran `bench_chunks` in 10 more alternated rounds, `dist` was slower in all 10 for both (Nether 0.62 to 0.68 ms, End 0.56 to 0.63 ms) and 4.5 % faster in all 10 for the overworld.

Workloads (`--release`, or `--profile dist` in its place): `cargo test --release -p blazerod-game --test release_profile -- --ignored --nocapture` (16 chunks of hills and caves), `cfb8_throughput`, `cost_of_block_reads`, `light_timings`, `random_ticks_of_100_players`, `bench_chunks`.

## Noise terrain served (#554)

`release`, i9-13900H laptop, other agents active (processor load 99 to 100 %), 4 chunk workers. A new world of seed 1 and one client in creative mode which joins it, `simulation-distance=10`, no packet compression; two runs, the second one below. Before #554 no player could enter a world of type normal: the flat world is there for scale, not as the same work. No vanilla equivalent measured.

| view distance | 10, flat | 10, noise | 32, flat | 32, noise |
|---|---|---|---|---|
| chunks sent | 473 | 473 | 3,725 | 3,725 |
| first chunk | 0.30 s | 0.79 s | 0.30 s | 0.96 s |
| all chunks | 0.69 s | 5.1 s | 3.6 s | 38.9 s |
| server memory added | 9 MB | 49 MB | 57 MB | 318 MB |
| per chunk sent | 19 KB | 104 KB | 15 KB | 85 KB |
| longest gap between two time packets (1 s apart) | 1.02 s | 1.02 s | 1.01 s | 1.03 s |

The first run gave 7.5 and 37.1 s for all chunks of the noise world. Generation alone, one thread: 17 to 18 ms a chunk (`bench_generation`). The time packets show that no tick was held back: generation is on the chunk workers.

## Noise chunks faster (#582)

i9-13900H laptop (6 performance cores, 8 efficient ones, 20 threads), shared with other agents and a player: the load is given where it was read.

### Where the time of a chunk went

Before the changes: one thread, `release`, a sampling profiler over about 100 s of the noise generator alone (3,262 samples, about 30 ms a chunk, loaded machine).

| part | share |
|---|---|
| material rules (much of it the plumbing of the density volumes) | 28 % |
| `final_density` | 19 % |
| carving mask (the biomes of the 17x17 chunks around) | 18 % |
| aquifers | 12 % |
| sections (biome and block containers) | 10 % |
| 3x3 noise biomes | 6 % |
| biome zoom | 2 % |
| heightmaps | under 1 % |

In the server, with a player joining at view distance 32 and 4 chunk workers: the workers busy the whole time and waiting on no lock, the light thread about 19 % busy, the tick thread mostly waiting, little time in compression (one run).

### What changed

- The climate where the carvers of a chunk start is kept (65,536 slots, about 4 MB; 99.4 % of the askings answered from it while a player joins at 32, 99.6 % while one flies in a line): 1.15 times the chunks a second on one thread (1.06 to 1.29), 1.17 on four.
- Sections are built without reading the chunk back cell by cell: 2.41 to 0.97 ms a chunk. On the whole generator, 1.10 on one thread (0.94 to 1.39), within the noise.
- Chunk workers are half the processors, 12 at most, instead of 4 at most.

### Chunk workers

`release`, a player joining at view distance 32, 3 runs each, the middle pass in reverse order.

| workers | 2 | 4 | 6 | 8 | 12 | 16 |
|---|---|---|---|---|---|---|
| all chunks, median | 49.3 s | 36.8 s | 20.2 s | 15.0 s | 12.2 s | 10.6 s |
| tick p99, median | 3.9 ms | 6.8 ms | 4.1 ms | 5.3 ms | 8.9 ms | 6.0 ms |

A flat world takes 8.0 s with 4 workers as with 10: there the client's 25 chunks a tick are the bound. No machine of 2, 4 or 32 threads was measured.

### Joining, before and after

`dist`. A new noise world of seed 1, `level-type=normal`, `simulation-distance=10`, packet compression 256, one local bot in creative mode which joins, on loopback. Before: the branch of #594 (26767706), so the climates are already kept, 4 workers. After: `main` (ee8205a5) with the two other changes, 10 workers. What keeping the climates gave is therefore not in this table; it is the first figure above. The two builds also differ by about twenty other commits of `main` merged in between (features, saving), so the table compares two versions of the server and not these two changes alone. 5 pairs, the order swapped from one pair to the next; median (range). The load read before each run was 5 to 100 %, with medians of 69 to 91 %.

| | 10, before | 10, after | 32, before | 32, after |
|---|---|---|---|---|
| chunks sent | 473 | 473 | 3,725 | 3,725 |
| first chunk, s | 0.80 (0.73 to 0.87) | 0.51 (0.47 to 0.61) | 1.02 (0.80 to 1.12) | 0.55 (0.49 to 0.64) |
| all chunks, s | 5.62 (3.56 to 8.37) | 2.35 (2.01 to 2.65) | 27.3 (21.0 to 30.4) | 14.7 (13.4 to 16.6) |
| chunks a second | 84 (57 to 133) | 201 (178 to 235) | 137 (122 to 177) | 253 (225 to 277) |
| tick p50, ms | 0.42 (0.25 to 0.54) | 0.41 (0.17 to 0.51) | 0.85 (0.84 to 0.87) | 0.86 (0.85 to 0.89) |
| tick p99, ms | 3.4 (0.7 to 7.8) | 3.0 (1.8 to 3.9) | 4.6 (1.4 to 7.9) | 7.8 (6.8 to 9.5) |
| private memory after, MB | 51 (49 to 56) | 54 (53 to 55) | 231 (226 to 238) | 243 (241 to 247) |
| peak working set, MB | 69 (67 to 71) | 80 (78 to 82) | 245 (241 to 250) | 258 (255 to 263) |
| stop, s | 0.15 (0.10 to 0.66) | 0.10 (0.10 to 0.18) | 0.20 (0.20 to 0.30) | 0.30 (0.25 to 0.36) |

All chunks arrive 2.4 times sooner at view distance 10 (1.7 to 3.2 by pair) and 1.9 times sooner at 32 (1.3 to 2.0). The p99 of the tick at 32 is higher, under a fifth of a tick in every run: probably because about twice as many chunks are sent in each tick and the workers take more of the processor (not profiled).

## Orb pickup, 100 players among 40,000 orbs (#578)

`pick_up_orbs` alone, the orbs not ticking and seen by no one, 30 ticks a scene. Before: ed6be26, every orb walked for every player and each emptied orb swept on its own. After: only the orbs of the sections around the pickup box, unless they are more than an eighth of all, and one sweep a tick. Same harness for both, `release`, cores not pinned, other agents active (processor load 24 to 97% around the series). Three series before and two after, alternated; ranges of p50. No vanilla equivalent measured.

Command: `cargo test --release -p blazerod-game --lib pickup_of_100 -- --ignored --nocapture`.

| Scene | Before | After |
|---|---|---|
| No orbs | 100 ns | 100 ns at most |
| Spread out, 8 blocks apart, each player on one | 13.9 to 14.0 ms | 46 to 109 µs |
| All orbs and players on one spot | 17 to 26 ms | 19 to 31 ms |
| Spread out, each player takes the last of an orb | 274 to 378 ms | 3.0 to 5.9 ms |
| One spot, each player takes the last of an orb | 101 to 125 ms | 23 to 36 ms |

On one spot every orb is in reach of every player, so both walk them all: no gain there. That scene holds 40,000 orbs which have not merged; ticking ones of one value and group would.

## Features of a chunk (#213)

The terrain of a chunk, then the same with its decoration (`Features::decorate`, where only the ores are written), in one program, one thread, a terrain chunk and a decoration in turn. Twelve far-apart places of seed 1: 108 chunks of terrain, 12 decorated. Median of 5 runs (minimum to maximum), `release`, shared loaded machine. Before: the terrain alone, which is what the server does. After: with the features, which it does not run yet.

| Dimension | Before (terrain) | Decoration | After |
|---|---|---|---|
| Overworld | 19.2 ms (17.7 to 31.6) | 1.25 ms (1.06 to 2.08) | 20.4 ms |
| Nether | 4.7 ms (4.0 to 9.1) | 0.40 ms (0.35 to 0.75) | 5.1 ms |

The terrain counts one set of noise biomes, the zoom, the carvers without the climates a server keeps, and the blocks. Vanilla was not timed. Command: `cargo test --release -p blazerod-worldgen --test decoration decoration_cost -- --ignored --nocapture`.

## Scheduler of generation (#599)

Time the scheduler itself takes, all under one owner, for players who join far apart: jobs take no time and 12 are under way. `release`, `cargo test --release -p blazerod-game cost_of_a_join -- --ignored --nocapture`, Windows, machine shared with other work. "Before" walked all that was pending or wanted at each job.

| requests | decorations | before | after | a job or a result, after |
|---|---|---|---|---|
| 1 player, view 10 (529) | 625 | 0.08 s | 0.013 s | 3.2 us |
| 1 player, view 32 (4,489) | 4,761 | 2.9 s | 0.09 s | 3.1 us |
| 10 players, view 10 | 6,250 | 3.3 s | 0.12 s | 3.0 us |
| 4 players, view 32 | 19,044 | 38 s | 0.38 s | 3.2 us |

"After" leaves out taking the requests themselves, done once: 3 ms for a player at view 10, 18 ms at view 32 (about 4 us a chunk).

## Features of a noise world, in the server (#599)

Before: `729b830b`, noise terrain without features. After: `dfcf07f6`, the server runs them, which `main` has (but for powder snow). Both `dist`, with a temporary probe which logs the median and p99 of the last 100 ticks every second (there is no `/tick query`). A new world of seed 1, one bot, the server held to 4 logical processors, on a machine shared with other work (processor load from 20 to 100 %). Three alternated runs of each build; every value is given, in the order run. "p99" is the worst of the seconds, "median" the median of their medians, "CPU" the processor time of the server from its start to the end of the run.

| View 10, join only (473 chunks) | before | after |
|---|---|---|
| Whole view | 7.8, 11.5, 5.6 s | 9.5, 9.3, 12.6 s |
| CPU | 18, 17, 18 s | 31, 31, 31 s |
| Peak working set | 83, 79, 78 MB | 149, 135, 136 MB |
| World on disk after the stop | 0.0 MB | 6.5 MB |

| View 10, join then 20 s east at 20 blocks/s | before | after |
|---|---|---|
| Whole view | 8.0, 8.3, 9.8 s | 19.9, 13.5, 10.4 s |
| Chunks received in the flight | 552, 552, 552 | 539, 539, 552 |
| CPU | 35, 36, 35 s | 63, 64, 61 s |
| Tick in flight, median | 0.81, 0.86, 0.72 ms | 1.04, 0.86, 0.86 ms |
| Tick in flight, p99 | 67, 44, 115 ms | 79, 68, 21 ms |
| Peak working set | 87, 88, 87 MB | 132, 140, 143 MB |
| World on disk | 0.1 MB | 12.8, 12.9, 12.9 MB |
| Stop | 0.2, 0.2, 0.2 s | 0.3, 0.2, 0.2 s |

| View 32, asked by the bot, 50 s for the join then the flight | before | after |
|---|---|---|
| Chunks of the 3,725 received in 50 s | 3,696, 3,725, 3,725 | 1,576, 1,877, 2,975 |
| Whole view | over 50, 46.9, 27.0 s | over 50 s each time |
| Chunks received in the flight | 1,525, 1,608, 1,608 | 1,056, 1,456, 2,058 |
| CPU | 157, 160, 144 s | 121, 150, 203 s |
| Tick in flight, median | 1.19, 1.09, 1.01 ms | 1.83, 2.48, 2.08 ms |
| Tick in flight, p99 | 132, 87, 103 ms | 117, 52, 53 ms |
| Peak working set | 270, 283, 275 MB | 298, 368, 485 MB |
| World on disk | 0.2, 0.1, 0.1 MB | 28, 35, 51 MB |
| Stop | 0.8, 0.4, 1.0 s | 13.5, 12.8, 16.7 s |

**The features were a large loss at view 32** (half the chunks in the same time, a stop of 13 s and more) and cost about 75 % more processor time at view 10. A profile found most of the cause at view 32: the features save every chunk their decorations change, one writer does it, and 15,501 writes for 7,425 chunks left 5,866 to write at the stop; the region write lock, held while a chunk was compressed, made the loads wait (77 s summed over the workers). `sync-chunk-writes=false` did not remove it. What the 60 MB more of peak memory at view 10 are made of was not measured.

A join while another player has been flying for 15 s, view 10, before and after the chunks a spawn search waits for went ahead of the backlog (`94c09728`, `dfcf07f6`):

| | `94c09728` | `dfcf07f6` |
|---|---|---|
| First chunk | 10.3, 6.2, 0.7 s | 0.6, 0.4, 12.0 s |
| Whole view | 19.8, 13.3, 10.6 s | 3.9, 2.5, 15.0 s |
| CPU | 118, 112, 107 s | 94, 95, 110 s |
| Stop | 1.4, 0.2, 6.3 s | 1.4, 3.7, 6.5 s |

Two runs of three are far quicker; the third is not, and why is not known.

## Saving what the features change (#684)

Three changes: a chunk is compressed before the region write lock is taken, not under it; the writes waiting one after the other are encoded and compressed together; and both, groups included, on up to 4 threads.

"Before" is `fadabb18`, "after" this change, both `release` with a temporary probe (counters), view 32 asked by the bot, server held to 4 logical processors, three alternated runs of each, processor load 100 % from other work. The counters are steadier than the durations. The machine has 20 logical processors, and the number of threads is taken from it, not from the 4 the server is held to: "after" encodes on 4 threads where a machine of 4 processors would use 2.

| View 32, join of 50 s then 20 s of flight | before | after |
|---|---|---|
| Chunks of the 3,725 received in 50 s | 2,826, 2,566, 2,645 | 3,248, 3,510, 3,568 |
| Stop | 22.2, 21.1, 22.8 s | 19.6, 12.7, 15.2 s |
| Chunks left to write at the stop | 4,679, 4,825, 5,097 | 5,731, 5,474, 5,196 |
| Chunk writes for each distinct chunk | 2.4, 2.3, 2.2 | 2.2, 2.1, 2.3 |
| In the region writes | 43, 47, 49 s | 23, 27, 24 s |
| Loads waiting for the write lock, summed | 70, 74, 77 s | 60, 56, 54 s |
| CPU | 154, 175, 171 s | 195, 229, 196 s |
| Peak working set | 459, 475, 440 MB | 529, 591, 543 MB |

More chunks are generated and saved in the same time, hence the higher processor time and memory. At view 10 the join takes 17.9, 9.5, 15.3 s before and 9.3, 14.4, 12.4 s after. In the end-to-end test which kills a server (`debug`, view 3), the stops take 2.4 to 3.6 s before and 0.4 to 1.4 s after.

**The stop at view 32 is still long**, and `main` at `729b830b`, which saved no generated chunk, stops in under 1 s. Where it goes: the loaded chunks, saved one by one for the light computed since their first write, and the region writes, which wait for the disk twice for each chunk (`sync-chunk-writes`).

Tried and left out:

- **The writer waits 2 s before writing**, to write once a chunk changed by several decorations: the writes did not go down (14,627 for 6,471 chunks), the pending groups already merge into a batch every few seconds.
- **At most 64 decorations not written**, past which the generation waits: the stop falls to 0.7 to 1.5 s and the peak memory to 230 MB, but the join at view 32 gets 1,236, 1,192, 1,294 chunks in 50 s instead of 2,608 to 3,510, and each chunk is written 4 times.

## Flushes of a journalled batch (#684)

With `sync-chunk-writes`, every chunk written waited for the disk twice, after the chunk and after the region header. A batch under one journal (the groups of the decorations, and the single writes waiting together) waits for its journal, then for its chunks, then for the headers, for each region file written.

Measured on this version: the synced writes of a writer alone are about 5 times faster, and the stop after a join at view distance 10 goes from about 0.30 to 0.20 s; the join is not faster. The stop of several seconds brought to 0.3 s, at view distance 32, was measured on an earlier version only (second table).

Reference machine (i9-13900H, 32 GB, Windows 11), release builds, one `slot.py quiet` run (processor 3 % busy before, 5 % after), before and after alternated, three times each. The servers are held to 4 logical processors.

| Case | Before | After |
|---|---|---|
| 1,024 synced single writes, writer alone, two series a run | 730/687, 799/703, 728/715 ms | 137/161, 143/147, 144/154 ms |
| Join at view distance 10, 473 chunks | 5.05 / 5.17 / 5.24 s | 5.17 / 5.22 / 5.27 s |
| Stop after that join | 0.30 / 0.31 / 0.25 s | 0.20 / 0.21 / 0.20 s |
| World size after that join | 7.6 / 7.5 / 7.6 MB | 9.4 / 9.5 / 9.4 MB |

At view distance 32 (3,725 chunks, a join then a flight of 20 s), measured on a quiet machine on an earlier version of this change, before the fixes which followed its review and not measured since:

| Case | Before | After |
|---|---|---|
| Stop after the flight | 1.96 / 7.65 / 3.22 s | 0.30 / 0.30 / 0.36 s |
| Join | 31.5 / 28.3 / 29.0 s | 30.4 / 28.7 / 30.3 s |
| Peak private memory | 532 / 754 / 633 MB | 512 / 510 / 507 MB |
| World size | 58.1 / 58.5 / 58.3 MB | 61.6 / 61.7 / 61.7 MB |

A sector which a batch frees is only free once the headers of that batch are on disk, so the chunks of a batch go to other sectors: hence the larger worlds. It does not add up: over 256 chunks of two sectors written six times in batches of 64, the region file takes 513 sectors after the first round and 641 from the second on (515 when each write publishes itself): one batch of free sectors, used again each time (`a_file_written_over_and_over_by_batches_stops_growing`). After a join the last batches leave holes with nothing to fill them yet, which is the 24 % at view distance 10.

## Order of generation (#670)

The players take turns in the generation thread, each turn taking what is nearest to that player.

Reference machine (i9-13900H, 32 GB, Windows 11), release builds, three runs of each version in two `slot.py quiet` calls (before, after; then after, before, before, after; processor 19 and 20 % busy before, 10 and 8 % after). Server held to 4 logical processors, noise world of seed 1, view distance 32. One player flies east; after 12 s another, saved far from there, joins and stays still for 25 s.

| For the player who joins | Before | After |
|---|---|---|
| Time to the 9 nearest chunks | 18.9 s, 23.6 s, not reached | 2.2 s, 3.1 s, 2.3 s |
| Chunks of the view after 25 s, of 3,725 | 25, 25, 0 | 1,482, 941, 1,250 |

Neither version reaches the whole view in 25 s.

| For the server, over the same 25 s | Before | After |
|---|---|---|
| Chunks received by the player who flies | 3,251, 2,695, 2,670 | 1,581, 829, 1,357 |
| Chunks received by both, per second | 131, 109, 95 | 122, 71, 104 |
| Tick, median of the medians of each second | 2.20, 2.13, 1.37 ms | 2.91, 3.08, 3.23 ms |
| Tick, median of the worst of each second | 20.7, 28.5, 14.7 ms | 22.5, 22.0, 26.2 ms |
| Tick, worst | 44, 61, 61 ms | 66, 55, 60 ms |

The one who flies gets about half of what they got: the two now share. The total rate is about 11 % lower on average (99 against 112), with runs which differ more than that; the usual tick is about 1 ms longer; the worst ticks are the same in both.

Cost of the order in the scheduler alone (`cost_of_a_join`), all requests pending:

| Players, view | Scheduler's jobs, before / after | Taking a player's requests, before / after | Reordering all, after |
|---|---|---|---|
| 1, 10 | 1.0 / 1.2 us a call | 0.8 / 1.1 ms | 1.0 ms |
| 1, 32 | 1.4 / 1.5 us | 6.6 / 11.2 ms | 7.5 ms |
| 10, 10 | 1.5 / 1.4 us | 1.1 / 1.6 ms | 10.4 ms |
| 4, 32 | 1.4 / 1.5 us | 7.5 / 11.1 ms | 32.2 ms |

### Release of the chunks held by save-off (#255)

A square of flat chunks, one decoration of 3x3 chunks per inner chunk, handed over while saving is off, then released by `save-on`: time until all is on disk, and the largest journal. Reference machine, release builds, one `slot.py quiet` run (processor 7 % busy before, 9 % after), before and after alternated, three rounds. No `sync`. Before is the first version of `save-off`, which released everything as one group.

| Chunks | Before | After | Largest journal, before | after |
|---|---|---|---|---|
| 900 | 90 / 98 / 108 ms | 94 / 110 / 98 ms (within noise) | 5.2 MiB | 1.5 MiB |
| 3,600 | 0.51 / 0.51 / 0.55 s | 0.33 / 0.36 / 0.34 s | 21 MiB | 1.5 MiB |
| 14,400 | 4.64 / 4.61 / 4.71 s | 1.27 / 1.45 / 1.32 s | 84 MiB | 1.5 MiB |

### Thousands of items falling at once (#818)

`/fill` breaks 32 by 32 by 32 blocks of dirt: 32,768 items, 3,762 left 40 ticks later, one player, in process (no network). A tick here is `tick_entities` alone. Profile first, with temporary timers around each part of it (one run, machine in use, so only the shares count):

| Part of the 40 ticks (5.47 s) | Time |
|---|---|
| Merging: finding the neighbours | 4,431 ms (81%) |
| Movement and collisions | 494 ms |
| Announcing and sending | 202 ms |
| Moving in the index, removing the merged, ordering, trying the merges | 163 ms |

A search walked every item of the same kind in the 16 by 16 by 16 sections around it: 96,508 searches walked 198 million items to list 39,704. From 256 items on (down to 128) they are now also kept by block (`entities/by_block.rs`), and a search looks in the blocks around it, unless these hold a good part of the section, whose list is then the shorter walk. It lists the same items in the same order.

Keeping the blocks must not cost a pile which falls together: all its items leave the same blocks in the same ticks. A first version took each out of the list of its block by walking it, and 20,000 full stacks falling from one point went from 0.35 to 1.7 s for the 40 ticks. Each item now knows its place in that list. Two ways of following the moves were measured (3 alternated runs, medians, 40 ticks of the pile of 20,000): at once, 383 ms; only noted, and filed when a search reads the blocks, 356 ms; `main`, 343 ms. The second was kept. Full stacks look for no neighbour, so such a pile is never filed.

`release`, `main` at `3c4d4211` against this change, one `slot.py quiet` run (processor 5 % busy before, 7 % after), before and after alternated, median and range of 7 runs. Commands: `cargo test --release -p blazerod-game --lib falling_items -- --ignored --nocapture`, and the same with `falling_pile` and `distinct_stacks`.

| Case | Before | After |
|---|---|---|
| 32,768 items, worst of 40 ticks | 302 ms (288 to 370) | 43 ms (41 to 56) |
| Same, the 40 ticks in all | 2.66 s (2.52 to 2.89) | 0.61 s (0.59 to 0.63) |
| 100 items, mean tick of the 40 (200 drops in a run) | 32 us (30 to 33) | 32 us (31 to 34), within noise |
| 2,000 full stacks falling from one point, the 40 ticks | 25 ms (21 to 28) | 24 ms (23 to 25), within noise |
| 10,000 full stacks, the same | 152 ms (141 to 196) | 150 ms (145 to 159), within noise |
| 20,000 full stacks, the same | 362 ms (346 to 418) | 354 ms (343 to 375), within noise |
| 20,000 and 50 single ones which merge with nothing | 459 ms (439 to 603) | 481 ms (437 to 483), within noise |
| 10,000 stacks with distinct components in one block (#460), worst tick | 1.67 s (1.58 to 1.79) | 1.68 s (1.62 to 1.85), within noise |

The packets sent and the items left (place, velocity, count, age) of the two `/fill` cases are the same before and after, by a digest the benchmark prints. One run of seven had a tick of 56 ms: what is left of the worst tick is the first one, where all the items move at once. The pile of #460 is not helped: its stacks all stand in the same blocks.

### Containers held, found by their position (#847)

The containers of a chunk whose items are held (read by a menu, a hopper or a command, and every furnace of a chunk which arrives) were a list: taking one searched it, and replacing any block of the chunk first passed over it to write those which changed, then again to drop the one of that block. Temporary timers, `/fill` with dirt over 32,768 held chests (four chunks, 461 ms): 279 ms in the drop, 90 ms in the pass which writes, against 79 ms in all when nothing is held; reading them spent 152 of 200 ms searching.

They are now found by position, and those which changed are listed apart. The order they tick and are written in is that of before.

`release`, `main` at `defd5d83` against this change, one `slot.py quiet` run (processor 15 % busy before and after), before and after alternated, median and range of 5 runs. Command: `cargo test --release -p blazerod-game --lib held_containers -- --ignored --nocapture --test-threads=1`.

| Case, 32,768 blocks over four chunks | Before | After |
|---|---|---|
| Chests held: reading them all | 105 ms (90 to 121) | 24 ms (24 to 27) |
| Chests held: an entry put back in each, as `/clone` does | 324 ms (294 to 380) | 41 ms (39 to 53) |
| Chests held: filled with dirt | 336 ms (315 to 440) | 63 ms (61 to 77) |
| Furnaces held: reading them all | 108 ms (94 to 122) | 24 ms (23 to 43) |
| Furnaces held: an entry put back in each | 758 ms (675 to 881) | 66 ms (63 to 90) |
| Furnaces held: filled with dirt | 343 ms (312 to 389) | 70 ms (66 to 125) |
| Chests never read: filled with dirt | 56 ms (53 to 65) | 52 ms (48 to 78), within noise |
| 8 lit furnaces, one tick | 0.48 us (0.37 to 0.76) | 0.38 us (0.33 to 0.84), within noise |
| 10,000 lit furnaces, one tick | 0.54 ms (0.51 to 0.78) | 0.55 ms (0.52 to 0.80), within noise |
| 10,000 lit furnaces, written to their entries | 22 ms (21 to 24) | 23 ms (20 to 28), within noise |

### A wear of a heavy stack (#819)

A stack is immutable: a hit which wears armour builds a new one. The whole entry of the file was copied and hashed for it. Stages of one wear before the change, 200,000 strings in `custom_data`: about 20 ms in the deep copy, 4 ms in the hash. A compound of 256 tags and bytes or more among the components is now held in common by the old stack and the new one, and hashed once.

`release`, `main` at `0a1e61cf` against this change, one `slot.py quiet` run (processor 13 % busy before and after), before and after alternated, median and range of 5 runs. Commands: `cargo test --release -p blazerod-game --lib heavy_wear -- --ignored --nocapture` and `cargo test --release -p blazerod-nbt --test binary chunk_nbt -- --ignored --nocapture`.

| Case | Before | After |
|---|---|---|
| Hit and tick, chestplate with 200,000 `damage_resistant` types | 12.1 ms (11.9 to 14.4) | 15 us (13 to 17) |
| Same, 400,000 `enchantments` keys | 62 ms (60 to 66) | 15 us (14 to 16) |
| Same, 200,000 strings in `custom_data` | 18.8 ms (18.2 to 22.7) | 6.2 ms (6.2 to 6.5) |
| Hit and tick, no components | 18.8 us (16.7 to 19.2) | 18.9 us (18.3 to 20.4), within noise |
| Hit and tick, three enchantments | 164 us (152 to 180) | 167 us (157 to 231), within noise |
| Stack built, three enchantments | 3.2 us (3.1 to 3.5) | 3.1 us (3.0 to 3.2), within noise |
| Chunk of 169 kB of NBT, read | 624 us (601 to 641) | 611 us (601 to 683), within noise |
| Same, copied and looked up | 576 us (561 to 592) | 563 us (538 to 623), within noise |
| Same, written | 113 us (105 to 116) | 114 us (102 to 124), within noise |

What is left of the `custom_data` case is what is worked out of it at each send to the client (written to network NBT and read back against the quota), not the wear.

### The tick of many cows (#887)

About 1.1 to 1.5 us a cow and tick, linear up to 3,000; moving and colliding is more than half of it. The figures are in the issue. The first thing fixed: whether a block can be climbed was looked up by name among all the block tags, at every tick of every creature (about 8 % of the tick by temporary timers). Creatures now read the table players read, which holds doors and fences too, asked for while walking in a block with a shape.

`release`, `main` at `da99d670` against this change, one `slot.py quiet` run (processor 12 % busy before, 4 % after), before and after alternated, median and range of 5 runs of the median tick. Command: `cargo test --release -p blazerod-game --lib cow_bench -- --ignored --nocapture --test-threads=1`.

| Cows, spread out | Before | After | After in each pair |
|---|---|---|---|
| 1,000, 1 player | 1.66 ms (1.46 to 1.77) | 1.39 ms (1.27 to 1.72) | 3 to 24 % less |
| 3,000, 1 player | 4.59 ms (3.73 to 4.74) | 3.27 ms (3.10 to 3.74) | 17 to 31 % less |
| 1,000, 16 players | 2.09 ms (1.68 to 2.15) | 1.75 ms (1.56 to 1.88) | |
| 3,000, 16 players | 5.40 ms (4.88 to 6.18) | 4.38 ms (4.09 to 5.54) | |

The ranges overlap: the machine varies by a quarter from one run to the next, and the 16 player rows are within that spread. After is the faster of the two in every pair of the 1 player cases, but the size of the gain is less sure than its sign: the timers put it at 8 %, the pairs go to 31 %.
