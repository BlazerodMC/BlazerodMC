# Parity: Spawn

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| SPN-0001 | `biome` variant condition | reports/registries.json (spawn_condition_type) | #170 | todo | | |
| SPN-0002 | `moon_brightness` variant condition | reports/registries.json (spawn_condition_type) | #170 | todo | | |
| SPN-0003 | `structure` variant condition | reports/registries.json (spawn_condition_type) | #170 | todo | | |
| SPN-0004 | Chunk eligible if a non-spectator player is less than 128 blocks horizontally from the center | server/level/ChunkMap.java playerIsCloseEnoughForSpawning | #170 | done | | `the_middle_of_a_chunk_less_than_128_blocks_away_makes_it_close` |
| SPN-0005 | Count of spawn chunks around players used for the caps | server/level/DistanceManager.java getNaturalSpawnChunkCount | #170 | done | | `a_spectator_counts_its_chunks_but_brings_none_to_spawn_in` |
| SPN-0006 | Zombified piglins spawning from portals according to difficulty | world/level/block/NetherPortalBlock.java randomTick | #174 | todo | | |
| SPN-0007 | Spawner: activation by proximity, delay, attempts and limit of nearby entities | world/level/BaseSpawner.java serverTick | #173 | done | | `it_counts_down_only_with_a_living_player_within_its_range`, `it_makes_no_more_than_may_be_nearby` |
| SPN-0008 | Spawner: spawn rules and mob finalization according to the configuration | world/level/BaseSpawner.java serverTick | #173 | wip | no equipment, no riders, mobs of our species only | `the_dungeon_of_a_zombie_makes_zombies_around_it_and_waits_again` |
| SPN-0009 | Spawner: weighted potentials and custom light rules | world/level/BaseSpawner.java setNextSpawnData | #173 | done | | `a_wait_draws_the_delay_then_the_next_by_weight`, `its_own_light_limits_replace_the_dark_and_peaceful_keeps_monsters_away` |
| SPN-0010 | Trial spawner: state machine and cooldown | world/level/block/entity/trialspawner/TrialSpawnerState.java tickAndGetNext | #1109 | done | | `a_won_fight_opens_the_shutter_rewards_and_cools_down`, `it_does_not_work_where_spawners_and_creatures_are_barred` |
| SPN-0011 | Trial spawner: detection of players in line of sight and total according to their number | world/level/block/entity/trialspawner/TrialSpawnerStateData.java tryDetectPlayers | #1109 | done | | `those_within_range_of_its_block_are_found`, `the_first_must_be_in_sight_which_glass_and_bars_do_not_hide`, `a_second_player_brings_more_of_them` |
| SPN-0012 | Trial spawner: Bad Omen converted into Trial Omen | world/level/block/entity/trialspawner/TrialSpawnerStateData.java transformBadOmenIntoTrialOmen | #174 | todo | | |
| SPN-0013 | Trial spawner: ominous mode | world/level/block/entity/trialspawner/TrialSpawner.java applyOminous | #174 | todo | | |
| SPN-0014 | Trial spawner: reward ejection | world/level/block/entity/trialspawner/TrialSpawner.java ejectReward | #1109 | done | | `a_won_fight_opens_the_shutter_rewards_and_cools_down`, `each_player_of_a_fight_is_rewarded` |
| SPN-0015 | Ominous trial spawner: items falling on targets | world/level/block/entity/trialspawner/TrialSpawnerState.java spawnOminousOminousItemSpawner | #174 | todo | | |
| SPN-0016 | Trial spawner: mobs too far away forgotten | world/level/block/entity/trialspawner/TrialSpawner.java shouldMobBeUntracked | #1109 | done | | `one_taken_too_far_is_counted_no_more` |
| SPN-0017 | Mob categories with a cap per category (70/10/15/5/5/5/20), friendly/persistent flags and despawn distance (128, 64 for water_ambient) | world/entity/MobCategory.java MobCategory | #171 | wip | #906, #911 | game::spawning::tests, mob::despawn::tests::beyond_the_distance_of_its_kind_a_creature_is_gone_at_once (missing: only creatures and monsters are spawned) |
| SPN-0018 | Mob count per category on each tick, excluding persistent or self-persisting mobs and the misc category | world/level/NaturalSpawner.java createState | #173 | done | | `the_kept_counts_are_those_of_a_count_made_anew` |
| SPN-0019 | Global cap per category = max × spawn-eligible chunks / 289 | world/level/NaturalSpawner.java SpawnState.canSpawnForCategoryGlobal | #173 | done | | `at_the_cap_no_chunk_is_looked_at` |
| SPN-0020 | Local cap per player: a chunk can spawn if at least one nearby player has not reached the category max | world/level/LocalMobCapCalculator.java canSpawn | #173 | done | | `a_player_at_the_cap_brings_no_chunk` |
| SPN-0021 | Spawn cost per biome (charge/energy budget) limiting density through a potential in 1/distance | world/level/PotentialCalculator.java getPotentialEnergyChange | #174 | todo | | |
| SPN-0022 | spawn_mobs gamerule cutting off natural spawning and custom spawners; persistent categories (creatures) attempted only every 400 ticks | server/level/ServerChunkCache.java tickChunks | #170 | done | | `creatures_are_tried_every_400_ticks_and_under_both_rules_monsters` |
| SPN-0023 | Filtering of hostile categories when enemy spawning is disabled (peaceful difficulty) | world/level/NaturalSpawner.java getFilteredSpawningCategories | #173 | done | | `creatures_are_tried_every_400_ticks_and_under_both_rules_monsters` |
| SPN-0024 | Random starting point in the chunk (uniform x,z, y between minY and surface+1), abandoned if redstone conductor block | world/level/NaturalSpawner.java getRandomPosWithin | #173 | done | | `cows_appear_on_grass_far_from_the_player_and_the_spawn_up_to_the_cap` |
| SPN-0025 | Three groups per position, random drift ±5 in x/z, group size drawn from the biome | world/level/NaturalSpawner.java spawnCategoryForPosition | #173 | done | | `cows_appear_on_grass_far_from_the_player_and_the_spawn_up_to_the_cap` |
| SPN-0026 | Maximum cluster size per call (getMaxSpawnClusterSize) and group interruption by isMaxGroupSizeReached | world/level/NaturalSpawner.java spawnCategoryForPosition | #173 | partial | | `game::spawning::place::tests::cows_appear_on_grass_far_from_the_player_and_the_spawn_up_to_the_cap` (4 for every species, which is what those here have; wolves, horses, fish and ghasts differ) |
| SPN-0027 | Spawning forbidden at 24 blocks or less from a player or the world respawn point, and outside chunks that allow entities | world/level/NaturalSpawner.java isRightDistanceToPlayerAndSpawnPoint | #173 | done | | `cows_appear_on_grass_far_from_the_player_and_the_spawn_up_to_the_cap`, `a_pack_may_wander_into_a_chunk_which_does_not_tick` |
| SPN-0028 | Spawn refused beyond the despawn distance for types without canSpawnFarFromPlayer | world/level/NaturalSpawner.java isValidSpawnPostitionForType | #174 | done | #911, #975 | game::spawning::place::tests::a_monster_takes_no_glass_and_does_not_appear_far |
| SPN-0029 | Final mob validation: removeWhenFarAway, checkSpawnRules and absence of obstruction | world/level/NaturalSpawner.java isValidPositionForMob | #174 | done |  | `a_monster_takes_no_glass_and_does_not_appear_far` |
| SPN-0030 | Weighted choice of the mob in the biome or structure list; water_ambient rejected 98% of the time in biomes with reduced spawn (rivers) | world/level/NaturalSpawner.java getRandomSpawnMobAt | #174 | partial | | biome lists only (missing: the lists of structures, the witches and cats of a swamp hut among them, and the refusal of river fish) |
| SPN-0031 | Nether fortress spawn list when a monster appears on Nether bricks in the structure | world/level/NaturalSpawner.java isInNetherFortressBounds | #174 | todo | | |
| SPN-0032 | Valid empty spawn block: not a full cube, no redstone source, no fluid, no preventing tag, not dangerous for the type | world/level/NaturalSpawner.java isValidEmptySpawnBlock | #174 | done | | `a_place_needs_grass_two_free_blocks_light_and_nobody_in_it` |
| SPN-0033 | Creature population at chunk generation according to biome probability, 4 attempts per mob, scattering bounded to the chunk | world/level/NaturalSpawner.java spawnMobsForChunkGeneration | #174 | done | | `a_chunk_read_before_spawn_gets_its_animals_once_and_is_full`, `four_chunks_are_filled_in_a_tick_at_most` |
| SPN-0034 | Surface position at generation: descent below the ceiling in the Nether then adjustment according to placement | world/level/NaturalSpawner.java getTopNonCollidingPos | #174 | partial | the descent below a ceiling comes with the Nether | |
| SPN-0035 | on_ground placement: ground valid for spawn, two free blocks, within the world border, downward adjustment | world/entity/SpawnPlacementTypes.java ON_GROUND | #171 | partial | | `game::spawning::place::tests::a_place_needs_grass_two_free_blocks_light_and_nobody_in_it` (missing: the world border for the block itself) |
| SPN-0036 | in_water (water and non-conductor above), in_lava and unrestricted placements | world/entity/SpawnPlacementTypes.java IN_WATER/IN_LAVA/NO_RESTRICTIONS | #171 | todo | | |
| SPN-0037 | Table per type: placement, heightmap and spawn rule predicate; types forbidden in peaceful rejected | world/entity/SpawnPlacements.java checkSpawnRules | #171 | partial | | two rules, for animals and for monsters, on the ground (missing: the other placements and the heightmap by type) |
| SPN-0038 | Distinct spawn reasons modifying the rules (spawner, trial spawner ignores light, generation, etc.) | world/entity/EntitySpawnReason.java isSpawner/ignoresLightRequirements | #170 | todo | | |
| SPN-0039 | Custom spawner ticks in the order phantoms, patrols, cats, sieges, trader (overworld) | server/MinecraftServer.java createLevels | #170 | todo | | |
| SPN-0040 | Village cats: every 1200 ticks, more than 4 occupied beds within 48 blocks and fewer than 5 cats | world/entity/npc/CatSpawner.java spawnInVillage | #173 | todo | | |
| SPN-0041 | Persistent cat in witch huts (cats_spawn_in structures) if there is none within 16 blocks | world/entity/npc/CatSpawner.java spawnInHut | #173 | todo | | |
| SPN-0042 | Wandering trader: saved 24000-tick delay, chance 25→75% in steps of 25, then 1 chance in 10, dedicated gamerule | world/entity/npc/wanderingtrader/WanderingTraderSpawner.java tick | #173 | todo | | |
| SPN-0043 | Wandering trader placed near a meeting point within 48 blocks, free space, allowed biome, with 2 leashed llamas | world/entity/npc/wanderingtrader/WanderingTraderSpawner.java spawn | #173 | todo | | |
| SPN-0044 | Wandering trader: despawn after 48000 ticks, wander target and 16-block restriction area | world/entity/npc/wanderingtrader/WanderingTraderSpawner.java spawn | #173 | todo | | |
| SPN-0045 | Patrols: interval 12000+0..1199 ticks, daytime, 1 chance in 5, outside village, 24-47 blocks from a player, gamerule and environment attribute | world/level/levelgen/PatrolSpawner.java tick | #174 | todo | | |
| SPN-0046 | Patrol: size according to effective difficulty, leader with banner and patrol target, members scattered ±5 | world/level/levelgen/PatrolSpawner.java spawnPatrolMember | #174 | todo | | |
| SPN-0047 | Phantoms: player without rest for 72000 ticks, night, sky visible above sea level, probability according to difficulty | world/level/levelgen/PhantomSpawner.java tick | #174 | todo | | |
| SPN-0048 | Phantoms: group of 1 to 1+difficulty, 20-34 blocks above the player, interval 60-119 s, gamerule | world/level/levelgen/PhantomSpawner.java tick | #174 | todo | | |
| SPN-0049 | Village siege: 1/10 draw at the night time marker, on a player in a village outside excluded biomes | world/entity/ai/village/VillageSiege.java tick | #171 | todo | | |
| SPN-0050 | Siege: 20 zombies, one every 2 ticks, 32 blocks from the center, position in village validated by monster rule | world/entity/ai/village/VillageSiege.java trySpawn | #171 | todo | | |
| SPN-0051 | Immediate despawn in peaceful of disallowed types | world/entity/Mob.java checkDespawn | #170 | done | | `peaceful_removes_the_kinds_it_does_not_allow` |
| SPN-0052 | Immediate despawn beyond the category distance from the nearest player, unless persistent | world/entity/Mob.java checkDespawn | #170 | done | | `beyond_the_distance_of_its_kind_a_creature_is_gone_at_once` |
| SPN-0053 | Random despawn 1/800 after 600 ticks of inaction beyond 32 blocks; counter reset within 32 blocks | world/entity/Mob.java checkDespawn | #170 | done | | `an_idle_creature_goes_by_chance_between_the_two_distances` |
| SPN-0054 | Implicit persistence of passenger or leashed mobs (and per-type cases through requiresCustomPersistence) | world/entity/Mob.java requiresCustomPersistence | #170 | todo | | |
| SPN-0055 | Common finalizeSpawn: random follow_range bonus (triangle 0.11485) and 5% left-handed | world/entity/Mob.java finalizeSpawn | #170 | done | | `a_cow_is_written_with_its_chunk_and_read_back` |
| SPN-0056 | Armor on spawn: 15% × special difficulty multiplier, drawn material, random stop per piece (stricter in hard) | world/entity/Mob.java populateDefaultEquipmentSlots | #170 | todo | | |
| SPN-0057 | Enchantment of the weapon (25%) and armor (50%) × special multiplier, through the mob_spawn_equipment provider | world/entity/Mob.java enchantSpawnedEquipment | #170 | todo | | |
| SPN-0058 | Equipment on spawn and despawn through equipment tables (EquipmentTable + drop chances) | world/entity/Mob.java equip | #170 | todo | | |
| SPN-0059 | Spawn refused if the walk value of the position is negative (PathfinderMob) | world/entity/PathfinderMob.java checkSpawnRules | #171 | todo | | |
| SPN-0060 | Animal group spawn: from the 2nd one, 5% (or type-specific chance) of babies | world/entity/AgeableMob.java finalizeSpawn | #170 | done | | `the_first_of_a_pack_is_an_adult_and_one_in_twenty_of_the_others_a_baby` |
| SPN-0061 | Monster darkness rule: random sky light, block light limit and per-dimension light test, thunderstorm | world/entity/monster/Monster.java isDarkEnoughToSpawn | #172 | done | overworld only | `a_monster_wants_the_dark_of_vanillas_draws`, `a_thunderstorm_darkens_the_day_for_the_monsters` |
| SPN-0062 | Cold variants (stray): sky visible through powder snow except cold underground biomes | world/entity/monster/Monster.java checkColdVariantSpawnRules | #172 | todo | | |
| SPN-0063 | Surface monsters (husk, parched) requiring visible sky | world/entity/monster/Monster.java checkSurfaceMonstersSpawnRules | #172 | todo | | |
| SPN-0064 | Slimes: slime chunks below y=40 according to the seed (1/10) and swamps between 50 and 70 according to attribute and light | world/entity/monster/cubemob/Slime.java checkSlimeSpawnRules | #172 | todo | | |
| SPN-0065 | Random size of slimes/magma cubes according to difficulty, derived health/damage | world/entity/monster/cubemob/AbstractCubeMob.java setSpawnSize | #172 | todo | | |
| SPN-0066 | Magma cube: dedicated spawn rules and longer jump | world/entity/monster/cubemob/MagmaCube.java checkMagmaCubeSpawnRules | #172 | todo | | |
| SPN-0067 | Zombie: 5% baby, chicken jockey (5% existing, 5% new) | world/entity/monster/zombie/Zombie.java finalizeSpawn | #172 | wip | #923 | `a_new_zombie_takes_its_draws_in_vanillas_order` (missing: no chicken jockey) |
| SPN-0068 | Zombie: item pickup 55% and ability to break doors 10% × multiplier | world/entity/monster/zombie/Zombie.java finalizeSpawn | #172 | wip | | (missing: nothing is picked up and no door is broken) |
| SPN-0069 | Zombie: rare weapons on spawn (sword, spear, shovel) | world/entity/monster/zombie/Zombie.java populateDefaultEquipmentSlots | #173 | todo | | |
| SPN-0070 | Zombie: random knockback/follow_range bonuses and zombie leader (reinforcements, health) | world/entity/monster/zombie/Zombie.java handleAttributes | #173 | todo | | |
| SPN-0071 | Halloween pumpkins according to the real date | world/entity/monster/zombie/Zombie.java finalizeSpawn | #173 | todo | | |
| SPN-0072 | Drowned: 1/15 frequent rivers, 1/40 at depth elsewhere, nautilus shell 3%, zombie nautilus mount | world/entity/monster/zombie/Drowned.java checkDrownedSpawnRules/finalizeSpawn | #172 | todo | | |
| SPN-0073 | Spider: skeleton rider 1/100, permanent potion effect in hard | world/entity/monster/spider/Spider.java finalizeSpawn | #172 | wip | #1039 | `game::mobs::spider_tests::the_spiders_of_a_pack_share_the_effect_of_a_hard_world` (missing: skeleton rider) |
| SPN-0074 | Silverfish/endermite: spawn refused near a player; endermite disappears after 2400 ticks | world/entity/monster/Endermite.java checkEndermiteSpawnRules | #172 | todo | | |
| SPN-0075 | Ghast: 1 chance in 20 and clear space | world/entity/monster/Ghast.java checkGhastSpawnRules | #172 | todo | | |
| SPN-0076 | Guardian: underwater spawn rules (sky/depth) | world/entity/monster/Guardian.java checkGuardianSpawnRules | #172 | todo | | |
| SPN-0077 | Piglin: golden armor and random weapon on spawn | world/entity/monster/piglin/Piglin.java populateDefaultEquipmentSlots | #172 | todo | | |
| SPN-0078 | Pillager: spawn rule (block light ≤ 8), enchanted crossbow possible | world/entity/monster/PatrollingMonster.java checkPatrollingMonsterSpawnRules | #172 | todo | | |
| SPN-0079 | Warden: alert level per player (shriekers), cooldown and decay | world/entity/monster/warden/WardenSpawnTracker.java tryWarn | #172 | todo | | |
| SPN-0080 | Animals: "animals_spawnable_on" ground and raw light > 8 | world/entity/animal/Animal.java checkAnimalSpawnRules | #171 | done | | `a_place_needs_grass_two_free_blocks_light_and_nobody_in_it` |
| SPN-0081 | Animals never despawn by distance | world/entity/animal/Animal.java removeWhenFarAway | #171 | done | | `beyond_the_distance_of_its_kind_a_creature_is_gone_at_once` |
| SPN-0082 | Variant selection by priority and conditions (biome, structure, moon phase) | world/entity/variant/PriorityProvider.java select | #173 | todo | | |
| SPN-0083 | Variants passed on to babies and shared within the spawn group | world/entity/variant/VariantUtils.java selectVariantToSpawn | #173 | todo | | |
| SPN-0084 | Cold/temperate/warm variants of farm animals according to biome | world/entity/animal/TemperatureVariants.java | #171 | todo | | |
| SPN-0085 | Sound variant drawn on spawn (wolf, cat, cow, chicken, pig) | world/entity/animal/wolf/WolfSoundVariants.java pickRandomSoundVariant | #172 | todo | | |
| SPN-0086 | Wolf: variant per biome and pack of the same variant, dedicated ground | world/entity/animal/wolf/Wolf.java finalizeSpawn | #172 | todo | | |
| SPN-0087 | Ocelot: jungle rules (above sea level, on grass/leaves), kittens on spawn | world/entity/animal/feline/Ocelot.java checkOcelotSpawnRules | #171 | todo | | |
| SPN-0088 | Horse: random coat and markings, shared within the group | world/entity/animal/equine/Horse.java finalizeSpawn | #171 | todo | | |
| SPN-0089 | Rabbit: variant according to biome, ground rule | world/entity/animal/rabbit/Rabbit.java finalizeSpawn | #172 | todo | | |
| SPN-0090 | Polar bear, fox, turtle, mooshroom: own ground/biome spawn rules | world/entity/animal/polarbear/PolarBear.java checkPolarBearSpawnRules | #171 | todo | | |
| SPN-0091 | Armadillo: own ground rule | world/entity/animal/armadillo/Armadillo.java checkArmadilloSpawnRules | #171 | todo | | |
| SPN-0092 | Axolotl: rare 1/1200 variant when breeding, groups | world/entity/animal/axolotl/Axolotl.java useRareVariant | #171 | todo | | |
| SPN-0093 | Bucketed fish not despawnable; others despawn normally | world/entity/animal/fish/AbstractFish.java removeWhenFarAway | #171 | todo | | |
| SPN-0094 | Tropical fish: common or random patterns/colors | world/entity/animal/fish/TropicalFish.java finalizeSpawn | #171 | todo | | |
| SPN-0095 | Surface water creatures: between sea level and the depth limit, water above and below | world/entity/animal/fish/WaterAnimal.java checkSurfaceWaterAnimalSpawnRules | #171 | todo | | |
| SPN-0096 | Iron golem: dedicated spawn obstruction and support | world/entity/animal/golem/IronGolem.java checkSpawnObstruction | #171 | todo | | |
| SPN-0097 | Bat: below the surface, random light 0-3, 50% | world/entity/ambient/Bat.java checkBatSpawnRules | #171 | todo | | |
| SPN-0098 | Ominous banner and ominous bottle on a killed patrol leader | world/entity/monster/PatrollingMonster.java finalizeSpawn | #172 | todo | | |
| SPN-0099 | Wither construction: invulnerable 220 ticks with health at one third, explosion 7 at the end, gradual healing | world/entity/boss/wither/WitherBoss.java makeInvulnerable/customServerAiStep | #172 | todo | | |
| SPN-0100 | Spawn-eligible chunks: entity ticking by the loading level (view distance, not simulation distance) and a non-spectator player less than 128 horizontal blocks from the chunk center | server/level/ChunkMap.java collectSpawningChunks/playerIsCloseEnoughForSpawning | #170 | done | | `a_player_has_the_square_of_17_chunks_and_the_ticking_ones_near_them_are_tried`, `the_chunks_of_a_round_reach_beyond_the_simulation_distance` |
| SPN-0101 | Spawn lists replaced by structures (piece or box: witch hut, monument, outpost, fortress) | world/level/chunk/ChunkGenerator.java getMobsAt | #174 | todo | | |
| SPN-0102 | Local difficulty: base, total play time, chunk inhabited time, moon phase, special multiplier | world/DifficultyInstance.java calculateDifficulty | #170 | done | | `game::mobs::habits::tests::the_difficulty_multiplier_is_vanillas`, `game::mobs::habits::tests::the_multiplier_of_a_place_follows_the_world`, `game::mobs::habits::tests::the_time_lived_near_a_chunk_is_counted_and_kept` |
| SPN-0103 | Thunderstorm: skeleton horse trap according to effective difficulty, except under a lightning rod | server/level/ServerLevel.java tickThunder | #170 | todo | | |
| SPN-0104 | Assisted summoning (golem, warden, reinforcements): position attempts with support and collision strategy | util/SpawnUtil.java trySpawnMob | #170 | todo | | |
| SPN-0105 | Non-persistent skeleton horse trap: disappears after 18000 ticks | world/entity/animal/equine/SkeletonHorse.java aiStep | #171 | todo | | |
