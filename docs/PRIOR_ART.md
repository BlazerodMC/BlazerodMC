# Existing projects

162 techniques noted on December 25, 2026 in 18 projects, read in local clones which are not part of this repository. Vanilla remains the reference: a technique that changes an observable behavior is rejected, or could become an option of `blazerod.toml`, disabled by default. That file does not exist yet.

## Limits of this survey

- Static reading, nothing was executed. The gains cited are Java measurements by their authors, to be redone on our side.
- Partly read: Paper's `patches/sources`, Moonrise's algorithms, Lithium's mixins, C2ME's modules. Purpur: patch titles only.
- "To be verified" means that the difference from vanilla was not checked in the code.
- Before each subsystem, reread in full how Paper and another project handle it, then correct the line concerned.

## Licenses

| Allowed use | Projects |
|---|---|
| Reuse possible with credit (MIT) | Alternate Current, FerriteCore, ferrumc, valence, MCHPRS, Purpur |
| Ideas only | Paper (mixed), Folia, Moonrise, Pufferfish, DivineMC, Pumpkin (GPL-3.0), Lithium, ScalableLux, Krypton (LGPL-3.0), SteelMC (AGPL-3.0), Leaf and C2ME (mixed) |

## Paper and its forks

### Tick and regions

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Dynamic regionalization: chunk sections, empty buffer, merge/split, thread pool | Single-threaded tick | Folia `minecraft-patches/features/0001` (ThreadedRegionizer, TickRegions) | not quantified (README: benefits spread-out players, ≥16 cores advised) | Strong: no more global tick, per-region redstone time, commands removed, per-thread RNG | GPL-3.0 | adapt | Reuse the partitioning, with a common tick barrier and deterministic order; disabled if the observable order differs |
| "Regionalized" tick data with merge/split and readjustment of due times | Shared global lists | Folia 0001 (RegionizedData, RegionizedWorldData) | not quantified | none in itself; depends on the model | GPL-3.0 | adopt | In Rust: all tick data owned by the region, without a lock |
| Task queues per section, split/merged with the region | Sending work to the right thread | Folia 0001 (RegionizedTaskQueue) | not quantified | to be verified (task order) | GPL-3.0 | adapt | Necessary as soon as there are regions; keep the FIFO order |
| Deadline-based region scheduler (EDF) | A slow region does not block the others | Folia 0001 (TickRegionScheduler); `paper-patches/features/0001` (scheduler=EDF) | not quantified | Strong: the regions drift (their own TPS) | GPL-3.0 | reject | Per-tick barrier preferable for fidelity; work stealing inside the tick |
| Thread ownership check on every world access | Silent races | Folia 0001 (TickThread.ensureTickThread) | not quantified | none (diagnostic) | GPL-3.0 | adapt | The borrow checker does it at compile time: give each task a `&mut` on its region |
| Block updates to a chunk that is not loaded or not owned | Out-of-region access | Folia 0004 | not quantified | Yes: explicit update removal (the patch says so) | GPL-3.0 | reject | Changes redstone; widen the margin or merge |
| Ticking the worlds in parallel | Dimensions in series | SparklyPaper via Leaf 0174, DivineMC 0040 | not quantified | Yes, possible: portals, inter-dimension order, global state | Leaf: MIT (default); DivineMC: GPL-3.0 | adapt | Simplest parallelism; transfers applied at the barrier, in vanilla order |
| Random chunk ticking by parallel groups | Costly randomTick | DivineMC 0043 | not quantified | Yes: order and RNG | GPL-3.0 | reject | Non-deterministic |
| Process packets and tasks while waiting, without oversleeping | Perceived latency | Paper ("improve tick loop", `sources/.../MinecraftServer`), Moonrise `tick_loop/` | not quantified | to be verified (moment the packets are applied) | GPL-3.0 | adapt | Receive outside the tick, apply at the vanilla point |
| Reduced/configurable TPS catch-up | Speed-up after a hiccup | Moonrise README; Pufferfish 0017 | not quantified | Yes (cadence) | GPL-3.0 | reject | Keep the vanilla rule |
| Optimization of entity schedulers: only iterate over those that have a task | Iteration over all entities | Paper `features/0016` | not quantified | none on the game side (plugin API only) | GPL-3.0 | reject | Bukkit API nonexistent for us; the principle (list of active ones) is reused elsewhere |

### Chunks and tickets

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Ticket level propagator by 64×64 sections, batched updates under an area lock | Single-threaded DistanceManager | Moonrise `scheduling/ThreadedTicketLevelPropagator`; in Paper `features/0003`; Leaf 0187 variant | not quantified | to be verified (moment of the promotions) | GPL-3.0 | adopt | Basis of a concurrent chunk system |
| Dependency graph by status, parallelizable statuses, exclusive write radius (FEATURES 1, LIGHT 2) | Serialized world generation | Moonrise `ChunkTaskScheduler`, `NewChunkHolder` | not quantified | to be verified: compare the chunks generated by seed | GPL-3.0 | adopt | Core of the ×3 world generation target |
| Priorities propagated to neighbors, cancellation and rescheduling | Nearby chunks delayed | Moonrise `PriorityHolder`, `ChunkTaskScheduler` | not quantified | no content; delivery order only (to be verified) | GPL-3.0 | adopt | Low cost |
| Per-player loader with queues (load, generate, send, tick), limited rate and concurrency cap | Spikes on connection and in flight | Moonrise `RegionizedPlayerChunkLoader`; Paper GlobalConfiguration (75 sends/s, 100 loads/s) | not quantified | Yes: sending rate and order, moment of starting to tick | GPL-3.0 | adapt | Fairness between players; tick range strictly vanilla, adjustable limits |
| Delayed unload ticket / cooldown (10 s Paper, 5 s Moonrise) | Repeated reload loops | Moonrise `ChunkHolderManager`; Paper `delayChunkUnloadsBy` | not quantified | Yes: chunks kept longer (vanilla preset = 0 s) | GPL-3.0 | adapt | Memory cache without tick = invisible; otherwise an option |
| Unloading in 3 steps (detach under lock, serialize without lock, remove) | Tick blocked on unloading | Moonrise `ChunkHolderManager`; Paper MC-117075; Leaf 0160/0189 | not quantified | to be verified (order of saves) | GPL-3.0 (Leaf 0189: MIT) | adopt | In Rust: transfer ownership of the chunk to the serialization thread |
| Index of nearby players per chunk, maintained incrementally | Players × chunks/entities iteration | Moonrise `common/misc/NearbyPlayers`, `chunk_tick_iteration/`; Leaf 0149 | not quantified | to be verified (exact distances and iteration order) | GPL-3.0 | adopt | Serves spawn, tracker, despawn, tick |
| Dense lists of randomly ticked chunks/sections and counting of tickable blocks | Useless scanning | Moonrise `block_counting/`, `chunk_tick_iteration/` | not quantified | Yes, possible: selection and RNG order to be verified | GPL-3.0 | adapt | Only if the sequence of vanilla draws is identical |
| Avoid synchronous chunk loads (AI, pathfinding, map, fluids, phantoms, projectiles) | Tick blocked by a load | Paper sources ("Prevent … loading chunks"); Pufferfish 0006/0010/0013; Leaf 0009/0062/0064/0240/0262; DivineMC 0062 | not quantified | Yes: behavior at loaded borders | GPL-3.0 (Leaf: GPL or MIT depending on the header) | reject | Vanilla loads; make loading fast. Possible option |
| World generation: per-thread buffer arenas, density caches, climate R-tree, optimized noise | Allocations and computation of worldgen | Moonrise `chunk_gen/`; DivineMC 0009/0045/0052/0063 (C2ME) | not quantified | to be verified bit by bit (floats, FMA) | Moonrise GPL-3.0; C2ME MIT | adapt | Arenas and caches yes; any rewrite of the noise tested by seed |
| getBiome cache / zoom seed; getMobsAt; structure map | Repeated calls | carpet-fixes via Leaf 0087; Leaf 0206/0207/0209/0216 | "25% to 75% faster" (getBiome, Leaf 0087 header) | to be verified | MIT | adopt | Pure function, memoizable |

### I/O

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| I/O thread(s) with priorities, reads served from the pending write, entity/POI NBT outside the tick | Tick blocked by the disk | Moonrise `io/MoonriseRegionFileIO`, `datacontroller/` | not quantified | no format; loading order of entities to be verified | GPL-3.0 | adopt | Essential |
| Incremental autosave (queue sorted by last save, per-tick cap: 24) | Spike at every autosave | Paper `features/0014`, Moonrise `autoSave` | not quantified | Yes: moment of writing (vanilla preset: 200/tick) | GPL-3.0 | adapt | Not visible in game; keep `/save-all` exact |
| Only write a chunk if it serializes completely; recovery of region files | Corruption | Paper `features/0019`; Moonrise `storage/RegionFileRecovery` | not quantified | writing: none (our interface receives the already serialized bytes); recovery: yes, the header is rebuilt from the sectors whereas vanilla considers the chunk absent | GPL-3.0 | writing: adopted; recovery: rejected for now | The old version remains readable until the header; a rebuild could bring back a stale version |
| Adjustable region file cache | Repeated openings | Paper `regionFileCacheSize` | not quantified | none: 256 is already vanilla's limit (`RegionFileStorage.MAX_CACHE_SIZE`), Paper makes it adjustable | GPL-3.0 | vanilla limit adopted, setting not | No measured need |
| Direct NBT parser/writer, without an intermediate tree | Allocations on loading | Moonrise `nbt_rw/FastNBT*` | not quantified | to be verified (unknown fields to preserve) | GPL-3.0 | adapt | Direct deserialization in Rust |
| Asynchronous saving of player data | Pause on save | Leaf 0148, DivineMC 0068 | not quantified | to be verified (fast reconnection) | Leaf MIT; DivineMC GPL-3.0 | adopt | With reading from the write queue |
| Linear region format (zstd) / io_uring | Disk size and throughput | DivineMC 0050; Leaf 0098, 0228 | not quantified | Linear: incompatible format; io_uring: none (to be verified) | GPL-3.0 / MIT | reject | Vanilla world required; io_uring only if measured |
| Limits on entities saved per chunk; do not save TNT, falling blocks, snowballs | Accumulation | Paper 0020; Leaf 0021/0113/0114; DivineMC 0021 | not quantified | Yes: loss of entities | GPL-3.0 / MIT | reject | Changes the world |
| Maps: fixed tracking of holders and unloading of unused data | Memory leak, duplicate work | Paper `features/0033`, `0034` | not quantified | 0033: yes (sending frequency); 0034: none in game, to be verified | GPL-3.0 | adapt | Unload yes; vanilla cadence |

### Light

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Starlight: BFS with compact queues, 5×5 chunk cache, direction mask, separate sky/block engines | Slow light engine | Moonrise `starlight/light/StarLightEngine`, `Sky`/`Block` | not quantified (ScalableLux `TECHNICAL_DETAILS.md` declares its old measurements stale since 1.20) | Values: to be verified by differential; moment of update to be verified | GPL-3.0 | adopt | Algorithm to be rewritten; compare with vanilla |
| Dual-view nibble arrays (write/read), null / uninitialized / initialized states | Concurrent reads and memory | Moonrise `SWMRNibbleArray` | not quantified | none in values (to be verified: which sections are sent) | GPL-3.0 | adopt | Uniform sections without an array |
| Grouping of changes per chunk, light tasks prioritized and exclusive over a radius of 2 | Repeated recomputations, light on the tick | Moonrise `StarLightInterface.ServerLightQueue`, `ChunkLightTask` | not quantified | to be verified: blocks that read light (growth, spawn) | GPL-3.0 | adapt | Wait for light before the dependent reads |
| Starlight save format (its own tag, chunk marked unlit for vanilla) | Compatibility of its engine | Moonrise `starlight/util/SaveUtil` | not quantified | Yes: the on-disk format changes | GPL-3.0 | reject | Write standard vanilla light |
| Construction of the light/chunk packet rewritten | CPU and allocations | Leaf 0172, 0309 | not quantified | none expected (to be verified byte by byte) | MIT | adopt | Encode directly |

### Entities and tracking

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Tracker only considering nearby players (NearbyPlayers), iteration over a dense array | N entities × M players | Moonrise `entity_tracker/`, Paper 0003 `newTrackerTick` | not quantified | to be verified (thresholds, packet order) | GPL-3.0 | adopt | Structural gain |
| Parallel tracker (compute, apply, send with barriers) | Single-threaded tracker | Petal/Airplane via Leaf 0254; DivineMC 0036; issue: Leaf 0308 returns to the "legacy" tick (MC-297196) | not quantified | Yes, possible (order, moment of packets) | GPL-3.0 | adapt | Read-only phase after the tick, per-player order preserved |
| Entity search by chunk then vertical section, separate lists for hard collisions | Slow getEntities | Moonrise `ChunkEntitySlices`, `EntityLookup`; Leaf 0222/0193 | not quantified | to be verified: return order | GPL-3.0 | adopt | Vanilla order to reproduce in the index |
| Activation Range (distant entities: reduced tick, periodic wake-ups) | CPU of distant mobs | Paper `features/0004`; Leaf 0023/0295 | not quantified ("optimizes performance") | Yes, strong (vanilla preset = 0) | GPL-3.0 | adapt | Option disabled by default |
| AI frequency by distance (DAB) and throttling of inactive goals | same | Pufferfish 0009/0015; Leaf 0078/0261; DivineMC 0034 | not quantified | Yes | GPL-3.0 | adapt | Option disabled by default |
| Tracking ranges, configurable despawn, despawn by absolute time | Accumulated entities | Paper TrackingRange/despawnRanges; Leaf 0256 | "60,000 snowballs: ~120 s → 1.5 s" (Leaf 0256 header) | Yes | GPL-3.0 | reject | Vanilla rules; ranges already in server.properties |
| Suffocation tested every 20 ticks or less | Costly isInWall | Pufferfish 0003; Leaf 0018; DivineMC 0023 | not quantified | Yes: vanilla tests every tick (verified `LivingEntity.baseTick`) | GPL-3.0 | reject | Optimize the test itself |
| Skip move() on zero movement, cache climbable/onPos/frozen/fire, dirty synchronized data | Micro-costs per entity | Leaf 0047/0051/0202/0243/0244/0251/0289 | not quantified | to be verified (side effects of move) | MIT | adapt | Based on the profile, with a differential test |
| Indirect passengers without streams, scoreboard disabled for non-players | Costly iterations | Paper `sources/.../Entity` | not quantified | scoreboard: Yes | GPL-3.0 | reject | Java problem; the scoreboard rule changes the game |
| Entity culling by server-side ray casting | Bandwidth | DivineMC 0065 | not quantified | Yes | GPL-3.0 | reject | Anti-cheat, not vanilla |
| Items and XP: merge radius, grouping of orbs, skipping full stacks | Too many entities | Paper mergeRadius/`xpOrbGroupsPerArea`; DivineMC 0039; Leaf 0278/0288 | not quantified | Yes for radii/groups; skipping full stacks to be verified | GPL-3.0 / MIT | reject | Except the short-circuit of full stacks, to be tested |

### Collisions

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Rewritten collisions: direct AABBs, voxels in bitsets, precomputed and interned shapes | move() and shapes dominant | Moonrise `collisions/CollisionUtil`, `shape/`, `ShapeInterner`; Leaf 0245/0246 | not quantified | Moonrise README announces unchanged behavior; to be verified (epsilon, order) | GPL-3.0 | adopt | Static tables per block state generated from the data |
| Fast path for merging shapes (lists with infinite bounds) | Hot IndirectMerger | Paper `features/0006` | not quantified | to be verified | GPL-3.0 | adapt | Included if our shapes are precomputed |
| Player movement: a single new-collision detection | Redundant getCubes | Paper `features/0026`; Leaf 0199 | not quantified | to be verified (movement rejections) | GPL-3.0 / MIT | adopt | Differential on corrective teleports |
| Optimized checkInsideBlocks and block traversal | Cost per entity | Sakura via Leaf 0192, 0224 | JMH benchmark cited without a figure (0192 header) | to be verified: order of blocks traversed | MIT | adapt | Order of callbacks observable |
| Cap on collisions per entity (8) and limited querying of pushable ones | Cramming | Paper `maxEntityCollisions`; Leaf 0300 | not quantified | Cap: yes. Leaf 0300 announces parity (to be verified) | GPL-3.0 (+ attribution for 0300) | adapt | Lazy query yes, cap no |

### AI and pathfinding

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Goal flags as a bitset | Hot EnumSet/stream | Paper `features/0018`; Leaf 0233 | not quantified | none (patch: same set of flags, structure only) | GPL-3.0 / MIT | adopt | Natural in Rust (u8) |
| Asynchronous pathfinding | A* on the tick | Petal via Leaf 0092; DivineMC 0035 | not quantified | Yes: path delivered later | GPL-3.0 | reject | Parallelize per region within the tick; result the same tick |
| Sensors in a read-only parallel phase before the entity tick | Costly sensors | DivineMC 0064 | not quantified | Yes, possible: state read before the movements of the tick | GPL-3.0 | adapt | Only if equivalence is proven |
| Do not scan secondary POIs if the profession has none | 405 reads per villager | Paper `sources/.../SecondaryPoiSensor`; Leaf 0050 | not quantified | none (verified: empty vanilla scan then the same memory erasure) | GPL-3.0 | adopt | Free |
| Configurable cadence of sensors/behaviors (secondary POI 40 ticks) | Villager CPU | Paper `tickRates.sensor`; Leaf 0042/0177 | not quantified | Yes | GPL-3.0 | adapt | Option disabled |
| Cache and reduction of lines of sight | Repeated raycasts | Petal via Leaf 0075/0076 | not quantified | Yes: cache kept longer | GPL-3.0 | adapt | Intra-tick cache only |
| Path recomputation on a targeted block change | All mobs notified | Leaf 0293; DivineMC 0069; Paper `updatePathfindingOnBlockUpdate` | not quantified | filtering: to be verified; disabling: yes | GPL-3.0 / MIT | adapt | Spatial index of active paths |
| Optimized POI search (BFS of sections, same order) | Slow PoiManager | Moonrise `poi_lookup/PoiAccess`; Leaf 0294 | not quantified | none announced by the file ("identical to vanilla"); to be verified | GPL-3.0 | adopt | Reproduce the distance ties |
| Dispatch of game events only if there are listeners | Cost of vibrations | Petal via Leaf 0093 | not quantified | Yes, possible (non-concurrent registry, allay order) | GPL-3.0 | adapt | Test "no listener in the section" first |

### Spawn

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Per-player mob counting (per-player mob spawns) | Global cap monopolized | Paper `features/0027`, `0028` | not quantified | Yes (vanilla preset = disabled) | GPL-3.0 | adapt | Option disabled |
| Spawn: list of eligible chunks, closest player by k-d tree, without synchronous load | Costly naturalSpawn | Leaf 0208 (and 0164/0168); DivineMC 0067; Leaf 0052 | not quantified | to be verified: order and RNG consumption (0208 "reduce random calls") | MIT | adapt | Spatial index yes, same draws |
| Mob counting off-thread | Spawn on the tick | Pufferfish 0004; Leaf 0077 | "up to 15% with thousands of entities" (Pufferfish 0004 header) | Yes: stale counts | GPL-3.0 | reject | Exact incremental counts instead |
| Slow down spawns after failures; space out spawners | Useless attempts | Leaf 0180/0210; DivineMC 0005; Paper `tickRates.mobSpawner`, `mobSpawnRange` | not quantified | Yes | GPL-3.0 / MIT | adapt | Option disabled |
| Random lightning/snow draws replaced by counters | RNG across 30,000 chunks | Pufferfish 0008; Leaf 0012; DivineMC 0061 | "5-10%" (Pufferfish 0008 header) | Yes: distribution and RNG sequence | GPL-3.0 | reject | Vanilla draws for every chunk |

### Block entities and hoppers

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Putting block entities and hoppers to sleep, waking them by tracking inventories and entity movement | Idle ticks | Lithium via Leaf 0281/0282, DivineMC 0057 | not quantified | to be verified; Leaf 0283 restores a "vanilla" hopper | LGPL-3.0 (Lithium); Leaf patch GPL-3.0 | adopt | Major idea; rewrite from the principle |
| Empty/full state computed once, fewer copies and setChanged | Hot hoppers | Paper `features/0031`; Paper issue #392 | #392: "~13%" and "~40% CPU" (measurements from the Java era of the time) | Empty/full test: none (verified `tryMoveItems`). setChanged/comparators: to be verified | GPL-3.0 | adapt | Copies pointless in Rust; keep the vanilla updates |
| Cooldown when the destination/source is full; adjustable quantity and delay | Retries every tick | Paper `hopper.cooldownWhenFull`, `tickRates.hopperTransfer` | not quantified | Yes: vanilla only sets the cooldown on success (verified) | GPL-3.0 | adapt | Option disabled; sleeping covers the need |
| Dense ticker list, grouped removal, cache of position and validity | removeAll and repeated tests | Paper (MC-117075); Leaf 0153/0181/0190/0196 | not quantified | to be verified: tick order | MIT / GPL-3.0 | adopt | Arena with stable insertion order |
| Deferred chest closing callbacks | Updates during an unload | Paper `features/0017` | not quantified | to be verified | GPL-3.0 | reject | Problem specific to their chunk system |
| Limit block entities per chunk packet | Packet too big | Paper `features/0009` | not quantified | Yes: packet splitting | GPL-3.0 | adapt | Only beyond the protocol limit |
| Recipes: last recipe tested first; simplified shapeless comparison | Mass crafting | Paper `CraftingMenu`; Pufferfish 0005; carpet-fixes Leaf 0088 | not quantified | to be verified: priority between overlapping recipes | GPL-3.0 / MIT | adapt | Recipe index, same priority |

### Redstone

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Alternate Current: wire graph, its own update order | Dust cascades | alternate-current via Paper `features/0013` | "many times faster" (patch description) | Yes: order of updates (the patch says so) | MIT | adapt | Option disabled in blazerod.toml |
| Eigencraft (RedstoneWireTurbo) | same | Paper `features/0012` | "many times faster" | Yes: order | MIT | reject | A single alternative is enough |
| Powered rails: propagation from a single rail while keeping the order | Per-rail recursion | RailOptimization via Leaf 0205 | "up to 4×" (0205 header) | Announces vanilla order; to be verified | MIT (Leaf default; upstream license not verified) | adopt | Verify by differential |
| Time-bounded queue of torch toggles | List traversed in O(n) | Paper `RedstoneTorchBlock` | not quantified | to be verified | GPL-3.0 | adopt | VecDeque |
| Cache of collision shapes of retracting pistons | Allocations | Lithium via Leaf 0301, DivineMC 0070 | not quantified | to be verified | LGPL-3.0 | adopt | Static table |
| Grass/snow: cached chunk; adjustable cadence | Repeated getChunk | Paper `features/0007`, `tickRates.grassSpread` | not quantified | cache: to be verified (loading); cadence: yes | GPL-3.0 | adapt | Cache yes, vanilla cadence |

### Explosions

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Block/resistance cache per explosion, precomputed rays | Same blocks reread by thousands of rays | Moonrise, Paper 0003 `ServerExplosion` | not quantified | none (verified: same rays and order, vanilla read-only phase, one nextFloat per ray to keep) | GPL-3.0 | adopt | Direct gain for TNT cannons |
| Exposure cache (getSeenPercent) by position and box | Recomputation per entity | Paper `environment.optimizeExplosions` | "speeds up explosions significantly" (config comment) | Yes: stale value after destruction (default off) | GPL-3.0 | adapt | Option disabled, or exact invalidation |
| Per-tick TNT cap; no fire if cancelled | TNT lag | Paper `maxTntPerTick` | not quantified | Yes | GPL-3.0 | reject | Breaks the machines |

### Network

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Per-connection send queue, consolidated flush, fewer I/O wake-ups | Syscalls and wake-ups (Paper #6984: 9% of the profile) | Paper `features/0005`; Paper PR 10172 via Leaf 0185, DivineMC 0049 | not quantified | no content; time grouping to be verified | GPL-3.0 | adopt | Write in batches, flush at end of tick |
| Native compression/encryption, adjustable level | zlib/AES CPU | Paper `features/0008`; krypton/Velocity | not quantified | none on the protocol (zlib bytes may differ) | GPL-3.0 | adopt | Native crates, outside the tick |
| VarInt/VarLong: precomputed size and unrolled writing | Hot encoding | Leaf 0072/0073; DivineMC 0028; Paper `VarInt` | not quantified | none expected | MIT | adopt | Trivial |
| Filter useless packets (movement, particles, animations) | Bandwidth | Leaf 0057/0146/0268/0269 | not quantified | Yes or to be verified | MIT / GPL-3.0 | reject | Vanilla stream compared byte by byte |
| Sending chunks/commands off the main thread | Spikes on connection | Leaf 0305; DivineMC `chunk-sending`; Paper async command map | not quantified | no content; order to be verified | MIT / GPL-3.0 | adopt | Encoding in workers, per-connection order |
| Packet limiter and anti-spam | Abuse | Paper `PacketLimiter` | not quantified | Yes (kicks) | GPL-3.0 | adapt | Option |
| More frequent and averaged keepalive | Imprecise ping | Paper `features/0015`; Leaf 0060 | not quantified | Yes (packets, displayed ping) | GPL-3.0 / MIT | reject | Vanilla cadence |
| Anti-Xray | Cheating | Paper `features/0024`; Leaf 0182 | not quantified | Yes | GPL-3.0 | reject | Off topic |

### Memory

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Fast palettes and bit storage (direct read, palette table) | Block get/set | Moonrise `fast_palette/`, `bitstorage/`; Paper `SimpleBitStorage`; Leaf 0235/0238; ModernFix DivineMC 0019 | not quantified | no semantic one; sent layout to be respected | GPL-3.0 / MIT | adapt | Native design: uniform sections without an array |
| Block state properties and tags through an indexed table | Property lookups | Moonrise `blockstate_propertyaccess/`, `typed_instance/`, `fluid/`; Leaf 0203 | not quantified | none | GPL-3.0 | adopt | State = u16 + generated tables |
| Combined update of the heightmaps | 4 separate updates | Lithium via Leaf 0231, DivineMC 0056 | not quantified | to be verified | LGPL-3.0 | adopt | One pass |
| Tracking of equipment and effects on change | Recomputations every tick | Lithium via Leaf 0227, DivineMC 0058; Leaf 0248 | not quantified | to be verified | LGPL-3.0 / MIT | adopt | "Dirty" flags |
| PatchedDataComponentMap comparison and enchantment allocations | Costly ItemStack (Paper #5188) | Leaf 0258/0265/0266 | not quantified | none expected | MIT | adapt | Components comparable by hash in Rust |
| Removal of streams/lambdas/boxing, manual inlining, rewritten DataConverter, "optimized" maps, Java SIMD, virtual threads, logs | GC and JVM | Paper 0002/0010/0011/0023/0025; Pufferfish 0014; Leaf 0016/0040/0107/0117-0136/0154-0155; DivineMC 0072 | not quantified | none sought | GPL-3.0 / MIT | reject | Java-specific problems; the conversion of old worlds remains a feature to be handled separately |

## Lithium, C2ME, redstone, Rust servers

### Chunks and palettes

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Uniform section without an array, then palette + packed indices, then direct IDs | RAM of homogeneous sections (air, stone) | SteelMC `steel-core/src/chunk/paletted_container.rs`; Pumpkin `pumpkin-world/src/chunk/palette.rs`; ferrumc `lib/world/src/chunk/section/{uniform,paletted,direct}.rs` | not quantified | to be verified (network and disk thresholds to take from vanilla) | AGPL-3.0+ / GPL-3.0 / MIT | adopt | Basis of the memory format, common to the three servers |
| Palette with a use counter per entry | Knowing without scanning whether a value still exists, repacking downward | SteelMC `paletted_container.rs`; Pumpkin `palette.rs` | not quantified | to be verified (palette order visible in the network bytes) | AGPL / GPL | adopt | Inexpensive, serves random ticks, POIs, paths |
| "Building" mode (raw cube) during world generation, palette computed at the end | Cost of palette maintenance on every worldgen write | SteelMC `paletted_container.rs` (Building mode, taken from FastNoise) | not quantified | to be verified (differential per chunk) | AGPL | adopt | Invisible if finalized before any paletted read or serialization |
| Palette table faster than the HashMap | Value → index lookup | lithium `common/world/chunk/LithiumHashPalette.java` | not quantified | to be verified (insertion order to keep) | LGPL-3.0 | adapt | Idea only; in Rust, short linear scan then hash (FxHash), to be measured |
| Atomic index of random-tick sections | Ignore inert sections without locking them | SteelMC `chunk/section.rs` | not quantified | to be verified (a block changed during the pass must still be taken into account) | AGPL | adopt | Bitmask per chunk |
| Chunk serializer without an intermediate NBT tree, outside the tick | Allocations on save | C2ME `c2me-rewrites-chunk-serializer`, `c2me-rewrites-chunk-system` (async serialization) | not quantified (option marked experimental) | none expected on the NBT content, to be verified by having vanilla read it back | LGPL-3.0 | adopt | Write the NBT as a stream from a snapshot |
| Unloading POIs with the chunk | Vanilla POI memory leak | C2ME `c2me-rewrites-chunk-system/.../Config.java` (allowPOIUnloading) | not quantified | the author announces no change; to be verified | LGPL-3.0 | adopt | Reload on demand |

### World generation

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Compile density functions from the data into native code | Interpretation of a tree of objects on every sample | SteelMC `steel-worldgen/build/density/` (compile-time transpiler); C2ME `c2me-opts-dfc` (JVM bytecode) | not quantified | to be verified (order of floating-point operations, caches, interpolation) | AGPL / LGPL | adapt | Rust transpiler at build time for vanilla; interpreter as fallback for datapacks (SteelMC excludes them at runtime, we do not) |
| SIMD kernels for noise | CPU worldgen | C2ME `c2me-opts-natives-math` (AVX2; AVX-512 often judged slower in its config) | not quantified | to be verified (bit-for-bit result, no FMA and no reassociation) | LGPL-3.0 | adapt | Only with bit-for-bit tests against the scalar version |
| Aquifer, interpolation and structure weight (Beardifier) caches | Recomputations in the terrain loops | C2ME `c2me-opts-worldgen-vanilla` | not quantified | to be verified | LGPL-3.0 | adapt | After profiling the faithful port |
| OpenCL acceleration of world generation | CPU worldgen | C2ME `c2me-opts-accel-opencl` | not quantified | to be verified | **All Rights Reserved** (this folder) | reject | Non-free license, GPU rare on servers; do not read to take inspiration from it |
| Status pyramid + explicit dependencies, per-chunk tasks on a pool | Single-threaded world generation, cascading loads | SteelMC `chunk/{chunk_pyramid,chunk_generation_task,chunk_scheduler}.rs`; Pumpkin `pumpkin-world/src/chunk_system/{dag,schedule}.rs`; C2ME `c2me-rewrites-chunk-system` | SteelMC: 10,201 overworld chunks in 3.98 s median on 9950X (README, global measurement) | to be verified | AGPL / GPL / LGPL | adopt | Main lever of the ×3 throughput target |
| Generation of a rectangle by steps, conflicting steps in a fixed order | Result depending on thread scheduling | SteelMC `chunk/chunk_map/region_generation.rs` | not quantified | deterministic and equal to one chunk at a time (code comment); vanilla itself depends on the order (MC-55596, cited in the C2ME README) | AGPL | adopt | Reproducibility, pre-generation and differential tests |
| Reproduce the iteration order of Java `HashSet<BlockPos>` | Features and explosions whose result depends on this order | SteelMC `steel-core/src/java_block_pos_set/` | not quantified | reduces the difference; hash ties resolved by its own policy (comment) | AGPL | adopt | Necessary for parity; to be rewritten from OpenJDK's behavior |
| Comparison by hash, per step and per section, over thousands of vanilla chunks | Prove parity and locate the divergence | SteelMC `steel-core/src/worldgen/chunk_stage_hashes.rs`; Pumpkin `proto_chunk_test/stage_parity.rs` | SteelMC: 7,500 chunks identical block for block (README, not rerun) | none (test tool) | AGPL / GPL | adopt | Our parity proof; hashes generated locally, with no Mojang data committed |
| Thread priority and computed parallelism (cores, RAM) | Worldgen starves the tick | C2ME `c2me-base/.../ModuleEntryPoint.java` | not quantified | none expected on the world state, to be verified | LGPL-3.0 | adopt | Worldgen pool at low priority |
| Chunk tasks executed in the middle of the tick | Slow loading when MSPT is high | C2ME `c2me-opts-scheduling` | not quantified; its config warns of a possible MSPT increase | changes the moment a chunk becomes available | LGPL-3.0 | reject | Palliative for Java's main thread; our workers are separate |
| Extended view distance without ticking (>127 with a protocol extension) | Seeing far at low cost | C2ME `c2me-notickvd` | not quantified | non-vanilla extension | LGPL-3.0 | reject | vanilla view-distance and simulation-distance are enough |
| Detection of concurrent access to world RNGs | Non-determinism in parallel world generation | C2ME `c2me-fixes-worldgen-threading-issues` (CheckedThreadLocalRandom) | not quantified | none (diagnostic) | LGPL-3.0 | adapt | In Rust: RNG owned by the task (`&mut`), guaranteed by the type |

### Light

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| "Starlight" BFS propagation: value pushed to the neighbors, compact queue entry with directions to skip | Useless light and block reads | ScalableLux `TECHNICAL_DETAILS.md`; SteelMC `chunk/light/{queue,propagation}.rs` | Document: ~7× fewer reads, 12 to 37× on 1.16.5 (declared obsolete by its notice); README: Starlight ~100% faster than vanilla 1.20 | final result announced identical; to be verified (vanilla already has packed queues, `LightEngine.java`) | LGPL-3.0 / AGPL | adopt | Reference algorithm |
| Engine without global state, updates of distant chunks in parallel | Serialized light, world generation ceiling | ScalableLux (README); SteelMC `chunk/light/{work_gate,workset,cache}.rs`; C2ME `c2me-threading-lighting` | README: "significant" in fast generation, and going beyond 24 threads; no percentage | to be verified (moment the light is sent to the client) | LGPL / AGPL | adopt | 3×3 window reservation; light read by the game up to date at the same points as vanilla |
| Local 5×5 cache of sections in arrays during propagation | Hash table lookups per block | SteelMC `chunk/light/cache.rs` (Starlight idea) | not quantified | to be verified | AGPL / LGPL | adopt | Local positions packed into u32 |

### Entities and collisions

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Own spatial index by cells, query order preserved (section, insertion order) | Entity search without changing the order | SteelMC `entity/manager/{mod,spatial_query}.rs` | not quantified | to be verified (tick and query order) | AGPL | adopt | Observable order made explicit |
| Lists per group of entity classes (boats/shulkers, pushable, collidable projectiles, items by type) | Filtering of all neighboring entities; pearl stacks | lithium `mixin/chunk/entity_class_groups`, `entity/projectile_projectile_collisions`, `entity/collisions/unpushable_cramming`, `experimental/entity/item_entity_merging` | not quantified | to be verified (merge and collision order) | LGPL-3.0 | adapt | Archetypes or secondary lists sorted in vanilla order |
| Fast paths for shapes: specialized full and empty cube, precomputed and shared shapes | Cost of VoxelShapes | lithium `mixin/shapes/*`, `entity/collisions/{movement,intersection}` | not quantified | to be verified (1e-7 epsilon) | LGPL-3.0 | adopt | Static tables per state |
| Approximate free-space search (pose, portals) | Cost of placing an entity | lithium `minimal_nonvanilla/collisions/empty_space` | not quantified | **yes**, documented (surfaces at 1e-7) | LGPL-3.0 | reject | Changes an observable position |
| Subscriptions: entity movement per section, modified equipment, special blocks per section | Repeated polling every tick | lithium `util/{entity_movement_tracking,block_tracking}`, `entity/equipment_tracking` | not quantified | to be verified (a missed subscription = bug) | LGPL-3.0 | adapt | Native change detection from the design |
| Splitting of the entity tick into "islands" with disjoint states, each island in list order, serial fallback if in doubt | Single-threaded entity tick | Pumpkin `pumpkin-core/src/world/entities/entity_islands.rs` | not quantified | aims for equality with the serial order; adjustable margins that can let interactions through (comment in `pumpkin-config/src/world.rs`) | GPL-3.0 | adapt | The most interesting lead, but disabled as long as equality is not proven; shared RNG and IDs to be dealt with |
| Evaluate the explosion exposure randomness with fewer reads and cached boxes | Mass TNT explosions | lithium `world/explosions/entity_raycast` | not quantified | to be verified | LGPL-3.0 | adopt | Cache valid for the duration of one explosion |
| Direct-mapped cache of blocks and resistances during explosion rays | Same blocks reread by 1,352 rays | lithium `world/explosions/block_raycast/ServerExplosionMixin.java` | not quantified | none: `ServerExplosion.calculateExplodedPositions` writes no block and draws one random value per ray (to keep) | LGPL-3.0 | adopt | Simple; keep the order of the HashSet before shuffling |
| Explosions that ignore air | Size of the lists | lithium `world/explosions/block_raycast/skip_air` | not quantified | **yes**, documented (wither roses, floating rails) | LGPL-3.0 | reject | Observable behavior |
| TNT simulation: reference test on vanilla order | Order regressions | SteelMC `test_assets/vanilla_tnt_order.json` | not quantified | none (test) | AGPL | adopt | Same method for redstone and entities |
| Maps in item frames without quadratic scanning of inventories | N maps × N players | lithium `entity/framed_maps` | not quantified | **yes**, documented (marker with a pumpkin) | LGPL-3.0 | reject | Redo a faithful inventory tracking instead |

### AI

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Precomputed path node type per state + "section without danger" | Pathfinding: repeated reads of the neighbors | lithium `common/ai/pathing/PathNodeCache.java` | not quantified | to be verified | LGPL-3.0 | adopt | Table per state, flag per section |
| Fast POI index and block search with early exit ("does the palette contain it?") | Villagers, bees, portals | lithium `mixin/ai/poi`, `ai/non_poi_block_search` | not quantified | to be verified (order of results) | LGPL-3.0 | adopt | Vanilla order in case of a tie |
| Portal search without loading useless chunks | Loads on passing through a portal | lithium `ai/poi/fast_portals` | not quantified | **yes**, documented (entity cannons) | LGPL-3.0 | reject | Observable |
| Tracking of launchable tasks and of brain memory changes | Task prerequisites retested every tick | lithium `ai/task/{launch,memory_changes}` | not quantified | to be verified (task order) | LGPL-3.0 | adapt | Bit mask of present memories |
| Removal of "useless" sensors and behaviors | CPU AI | lithium `ai/useless_sensors`, `useless_behaviors`, `minimal_nonvanilla/ai` | not quantified | yes or to be verified (visibility cache, randomness consumption) | LGPL-3.0 | reject | Small gain, risk on the shared RNG |
| Inactive navigations not notified of block changes | Every block change iterates over all mobs | lithium `entity/inactive_navigations` | not quantified | to be verified | LGPL-3.0 | adopt | Set of active navigations |
| Spawn: reorder the entity iteration for the cache | Cache misses when computing the potential | lithium `minimal_nonvanilla/spawning` | not quantified | **yes**, documented (floating-point sum) | LGPL-3.0 | reject | Observable; contiguous components solve the problem |

### Block entities, hoppers and ticks

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Putting inactive block entities to sleep (furnace, brewing stand, campfire, locked hopper, shulker, sculk, crafter) | Idle ticks | lithium `mixin/world/block_entity_ticking/sleeping/*`, `common/block/entity/SleepingBlockEntity.java` | not quantified | to be verified (waking must keep the place in the order of the tickers) | LGPL-3.0 | adopt | Never reorder the list |
| Hoppers: cache of neighboring inventories, modification counter to skip transfers bound to fail, subscription to entities | Scans every tick | lithium `mixin/block/hopper`, `common/hopper/` | not quantified | to be verified (comparators, cooldown, item order) | LGPL-3.0 | adopt | Big item in farms; differential tests mandatory |
| "Does the block support this block entity" cache | Block reread on every tick | lithium `minimal_nonvanilla/world/block_entity_ticking/support_cache` | not quantified | **yes**, documented (hoppers placed powered) | LGPL-3.0 | reject | The read is cheap for us |
| Scheduled ticks per chunk, packed keys, only the head of the ready queues is examined | Sorting and comparisons of millions of ticks | lithium `common/world/scheduler/OrderedTickQueue.java`; SteelMC `world/tick_scheduler/` | not quantified | none if the key follows `ScheduledTick.DRAIN_ORDER` (due time, priority, sub-order), verified in the code | LGPL / AGPL | adopt | Identical order, compact structure |
| Random ticks: draw the randomness before the lookup, index by mini-section | Section scanning | lithium `world/chunk_ticking/random_block_ticking`, `common/world/section/RandomTickingSectionDataHelper.java` | not quantified | to be verified (same number of draws, `ServerLevel.tickChunk`) | LGPL-3.0 | adapt | Keep the exact RNG sequence |
| Heightmaps of the 4 types updated in a single descent | Redundant scans | lithium `world/combined_heightmap_update` | not quantified | to be verified | LGPL-3.0 | adopt | Trivial |

### Redstone

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Power computed per network (BFS from the sources), one write per wire, deduplicated updates | 42 block updates and up to 22 shape updates per wire | alternate-current `WireHandler.java` | up to 20× less dust MSPT; -20% updates on grids (README, comment) | **yes**: different and non-directional update order | MIT | adapt | `blazerod.toml` option disabled by default; vanilla also has an experimental evaluator to port as a feature |
| Block reads not duplicated in the computation of the vanilla wire | CPU of the default evaluator | lithium `mixin/block/redstone_wire` | not quantified | to be verified (update order announced unchanged) | LGPL-3.0 | adopt | Gain without changing the default mode |
| Redstone compiler: weighted directed graph, optimization passes, compact backend | Search for the inputs on every update | MCHPRS `crates/redpiler/`, `docs/Redpiler.md` | not quantified (qualitative) | **yes**: wires not updated visually, HSS not handled, nodes merged or pruned; issues #281, #284, #265 | MIT | reject | Observable order and states lost; outside the scope of a faithful server |

### Network

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Compression via libdeflate, native AES encryption, without intermediate copies | CPU network | krypton `mod/shared/network/{compression,pipeline}` (velocity-native) | not quantified | different compressed bytes, identical content; vanilla level = Deflater default (`CompressionEncoder.java`) | LGPL-3.0 | adopt | `libdeflater` or `zlib-rs`, `aes`+`cfb8` with AES-NI, to be decided by measurement |
| Grouping of flushes | System calls per packet | krypton `ConfigurableAutoFlush.java` | not quantified | to be verified (one flush per tick must not delay the keepalive) | LGPL-3.0 | adopt | Per-connection buffer drained at end of tick |
| VarInt and frame splitting without useless branches, limit at 21 bits | CPU and "nullping" packets | krypton `Varint21FrameDecoderMixin.java`, `VarIntUtil.java`, `VarIntMixin.java` | not quantified | none expected (same format), to be verified by tests | LGPL-3.0 | adopt | Strict bounds for security too |
| Encoding and sending chunks outside the tick, in parallel per player | MSPT spikes on exploration | SteelMC `player/chunk_sender.rs`; Pumpkin `pumpkin-core/src/server/mod.rs` | not quantified | to be verified (chunk then block updates order) | AGPL / GPL | adopt | Consistent snapshot, a single shared encoding |

### Memory

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Neighbor state (`with`) computed on the state ID, without a table per state | Transition tables | FerriteCore `summary.md` §2 (FastMap) | ~600 MB (Forge 1.16 modpack, hence much less in vanilla) | none: the 37,840 states of `blocks.json` (1,311 blocks) are in contiguous mixed radix, verified | MIT | adopt | `id = base + Σ index × step`, generated at build time |
| Block state properties derived from the ID | One map per state | FerriteCore `summary.md` §3 | ~170 MB (same context) | none (same computation) | MIT | adopt | Same table |
| Deduplicated collision shapes and state caches | Identical objects | FerriteCore `summary.md` §7 | ~200 MB (same context) | to be verified | MIT | adopt | Indexed static tables |
| Concurrent access detector not applicable, model predicates, quads, client strings | Overhead of Java objects and client side | FerriteCore §1, 4–6, 8–9 | 10–15 MB to 400 MB depending on the item | not applicable | MIT | reject | Problems specific to Java or to the client |
| JVM micro-optimizations: fastutil, `Enum.values()`, Streams, inlining, object pools, BlockPos, bounds checking | Java GC and indirections | lithium `alloc/*`, `collections/*`, `math/fast_*`, `chunk/no_validation`, `no_locking`; C2ME `c2me-opts-allocs` | not quantified | not applicable | LGPL-3.0 | reject | Specific to Java; in Rust: do not allocate in the first place, keep bounds checked |
| Reduced sine table | RAM and cache | lithium `math/sine_lut` | not quantified | to be verified (each entry must be bit for bit that of `Mth`) | LGPL-3.0 | adapt | Only with an exhaustive test of the 65,536 values |

### Rust architecture

| Technique | Problem solved | Project and source file | Announced gain | Difference from vanilla | License | Decision | Reason |
|---|---|---|---|---|---|---|---|
| Split workspace: protocol, registry/data, utils/math, worldgen, core, binary | Compile time, boundaries | SteelMC `Cargo.toml` (11 crates); Pumpkin (26 crates); ferrumc (~30); valence (~30) | not quantified | not applicable | AGPL / GPL / MIT | adapt | About 7 crates are enough; avoid the fragmentation of ferrumc/valence |
| Code generation from the data: static typed registries | JSON parsing at startup, magic IDs | SteelMC `steel-registry/build/`, `build/codegen.rs`; Pumpkin `tools/pumpkin-codegen` (88 MB of generated Rust committed) | not quantified | to be verified (datapacks) | AGPL / GPL | adapt | Generate into `OUT_DIR` from `.ref/`, nothing from Mojang committed; dynamic registries for datapacks |
| `codegen-units = 16` on the big generated crates, LTO | Slow build | Pumpkin and SteelMC `Cargo.toml` | not quantified | none | GPL / AGPL | adopt | Free |
| Synchronous game; world generation, light, network, saving on rayon/tokio; one thread per world | Tick blocked by I/O, without breaking the order | SteelMC `server/world_tick_workers.rs`, `AGENTS.md` | not quantified | to be verified (vanilla ticks the dimensions in sequence; inter-world transfers) | AGPL | adapt | Good base; parallel dimensions to be proven |
| Parallelism by regions/islands within a world (MCHPRS: one thread per 512×512 plot) | Scaling | MCHPRS `crates/core/src/plot/` | not quantified | **yes** (isolated plots) | MIT | reject | Plots are not a vanilla world; see Folia regions separately |
| Bevy ECS | Contiguous storage of entities and scheduling | valence (`Cargo.toml`, multi_threaded); ferrumc (`game_loop.rs`, forced `SingleThreaded` tick) | not quantified | risk: non-vanilla iteration order | MIT | reject | Own storage with explicit order; ferrumc does not exploit the ECS parallelism in the tick |
| Split by shared `Arc<dyn …>` objects + locks | Ease of writing | Pumpkin `pumpkin-core` (entities, block entities) | not quantified | not applicable | GPL | reject | Contention, deadlocks (issue #4176 on the worldgen side), poor cache |
