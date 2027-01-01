# Parity: World

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| WLD-0001 | `audio/ambient_sounds` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0002 | `audio/background_music` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0003 | `audio/firefly_bush_sounds` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0004 | `audio/music_volume` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0005 | `gameplay/baby_villager_activity` environment attribute | reports/registries.json (environment_attribute) | #28 | wip |  | `mob::brain::tests::the_schedule_of_the_grown_and_of_children` (lacks: hours written in the code, not read from the timeline or dimension) |
| WLD-0006 | `gameplay/bed_rule` environment attribute | reports/registries.json (environment_attribute) | #28 | wip |  | `game::sleeping::tests::a_bed_cannot_be_slept_in_by_day_but_keeps_its_point` (lacks: overworld rule written in the code, the attribute is not read (no exploding bed elsewhere)) |
| WLD-0007 | `gameplay/bees_stay_in_hive` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0008 | `gameplay/can_pillager_patrol_spawn` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0009 | `gameplay/can_start_raid` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0010 | `gameplay/cat_waking_up_gift_chance` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0011 | `gameplay/creaking_active` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0012 | `gameplay/creature_world_gen_spawn_probability` environment attribute | reports/registries.json (environment_attribute) | #28 | done |  | `game::spawning::first::tests::the_cows_of_a_chunk_are_where_the_seed_puts_them` |
| WLD-0013 | `gameplay/eyeblossom_open` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0014 | `gameplay/fast_lava` environment attribute | reports/registries.json (environment_attribute) | #28 | wip |  | `fluid::tests::whole_flows_are_vanillas_step_by_step` (lacks: nothing sets the flag from the attribute) |
| WLD-0015 | `gameplay/increased_fire_burnout` environment attribute | reports/registries.json (environment_attribute) | #28 | done |  | `game::fire::tests::only_the_swamps_and_their_like_damp_a_fire`, `game::fire::tests::a_damp_biome_changes_how_a_fire_burns` |
| WLD-0016 | `gameplay/monsters_burn` environment attribute | reports/registries.json (environment_attribute) | #28 | wip |  | `game::mobs::habits::tests::the_sun_sets_a_zombie_alight_for_eight_seconds` (lacks: dawn and dusk written in the code, the attribute is not read) |
| WLD-0017 | `gameplay/natural_mob_spawns` environment attribute | reports/registries.json (environment_attribute) | #28 | done |  | `game::spawning::place::tests::the_list_of_a_biome_and_the_draws_from_it` |
| WLD-0018 | `gameplay/nether_portal_spawns_piglin` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0019 | `gameplay/piglins_zombify` environment attribute | reports/registries.json (environment_attribute) | #28 | wip | #1307 | `game::mobs::hoglin_tests::outside_the_nether_it_turns_into_a_zoglin_after_300_ticks`, `game::mobs::hoglin_tests::a_piglin_drops_what_it_admired_and_a_brute_keeps_its_own` (lacks: decided in the code, the attribute is not read) |
| WLD-0020 | `gameplay/respawn_anchor_works` environment attribute | reports/registries.json (environment_attribute) | #28 | wip | #1338 | `game::anchors::tests::a_charged_anchor_brings_back_to_the_nether_and_loses_a_charge` (lacks: decided in the code, the attribute is not read) |
| WLD-0021 | `gameplay/sky_light_level` environment attribute | reports/registries.json (environment_attribute) | #28 | wip |  | `game::weather::tests::a_storm_is_dark_enough_to_sleep_by_day_where_rain_is_not` (lacks: overworld day track written in the code, not read per dimension) |
| WLD-0022 | `gameplay/snow_golem_melts` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0023 | `gameplay/straw_bed_rule` environment attribute | reports/registries.json (environment_attribute) | #28 | wip |  | `game::sleeping::tests::a_straw_bed_breaks_when_left_and_sets_no_point` (lacks: rule written in the code, the attribute is not read) |
| WLD-0024 | `gameplay/surface_slime_spawn_chance` environment attribute | reports/registries.json (environment_attribute) | #28 | todo | | |
| WLD-0025 | `gameplay/turtle_egg_hatch_chance` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0026 | `gameplay/villager_activity` environment attribute | reports/registries.json (environment_attribute) | #29 | wip |  | `mob::brain::tests::the_schedule_of_the_grown_and_of_children` (lacks: hours written in the code; work and meeting do nothing without a job or bell) |
| WLD-0027 | `gameplay/water_evaporates` environment attribute | reports/registries.json (environment_attribute) | #29 | done | #1250 | `game::nether_rules_tests::water_evaporates_and_lava_is_fast_in_the_nether_alone` |
| WLD-0028 | `visual/ambient_light_color` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0029 | `visual/ambient_particles` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0030 | `visual/block_light_tint` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0031 | `visual/cloud_color` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0032 | `visual/cloud_fog_end_distance` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0033 | `visual/cloud_height` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0034 | `visual/default_dripstone_particle` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0035 | `visual/fog_color` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0036 | `visual/fog_end_distance` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0037 | `visual/fog_start_distance` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0038 | `visual/has_sky_occluder` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0039 | `visual/moon_angle` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0040 | `visual/moon_phase` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0041 | `visual/night_vision_color` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0042 | `visual/sky_color` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0043 | `visual/sky_fog_end_distance` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0044 | `visual/sky_light_color` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0045 | `visual/sky_light_factor` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0046 | `visual/star_angle` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0047 | `visual/star_brightness` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0048 | `visual/sun_angle` environment attribute | reports/registries.json (environment_attribute) | #29 | todo | | |
| WLD-0049 | `visual/sunrise_sunset_color` environment attribute | reports/registries.json (environment_attribute) | #30 | todo | | |
| WLD-0050 | `visual/water_fog_color` environment attribute | reports/registries.json (environment_attribute) | #30 | todo | | |
| WLD-0051 | `visual/water_fog_end_distance` environment attribute | reports/registries.json (environment_attribute) | #30 | todo | | |
| WLD-0052 | `visual/water_fog_start_distance` environment attribute | reports/registries.json (environment_attribute) | #30 | todo | | |
| WLD-0053 | `dragon` chunk ticket | reports/registries.json (ticket_type) | #30 | todo | | |
| WLD-0054 | `ender_pearl` chunk ticket | reports/registries.json (ticket_type) | #30 | todo | | |
| WLD-0055 | `forced` chunk ticket | reports/registries.json (ticket_type) | #30 | done |  | `chunk_tickets::matches_vanilla`, `game::commands::forceload_tests::chunks_are_forced_listed_and_released_in_their_dimension` |
| WLD-0056 | `player_loading` chunk ticket | reports/registries.json (ticket_type) | #30 | done |  | `chunk_tickets::matches_vanilla` |
| WLD-0057 | `player_simulation` chunk ticket | reports/registries.json (ticket_type) | #30 | done |  | `chunk_tickets::matches_vanilla` |
| WLD-0058 | `player_spawn` chunk ticket | reports/registries.json (ticket_type) | #30 | done |  | `chunk_tickets::matches_vanilla`, `game::tests::an_entry_waits_for_its_chunks_and_learns_of_a_failed_one` |
| WLD-0059 | `portal` chunk ticket | reports/registries.json (ticket_type) | #30 | done | #1303, #1317 | `chunk_tickets::matches_vanilla`, `game::portal_entities::tests::two_hundred_items_are_one_search_and_none_is_lost` |
| WLD-0060 | `spawn_search` chunk ticket | reports/registries.json (ticket_type) | #30 | todo | | |
| WLD-0061 | `unknown` chunk ticket | reports/registries.json (ticket_type) | #30 | todo | | |
| WLD-0062 | `block` position source | reports/registries.json (position_source_type) | #30 | todo | | |
| WLD-0063 | `entity` position source | reports/registries.json (position_source_type) | #30 | todo | | |
| WLD-0064 | `block_activate` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0065 | `block_attach` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0066 | `block_change` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0067 | `block_close` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0068 | `block_deactivate` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0069 | `block_destroy` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0070 | `block_detach` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0071 | `block_open` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0072 | `block_place` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0073 | `bounce` game event | reports/registries.json (game_event) | #30 | todo | | |
| WLD-0074 | `container_close` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0075 | `container_open` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0076 | `drink` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0077 | `eat` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0078 | `elytra_glide` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0079 | `entity_action` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0080 | `entity_damage` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0081 | `entity_die` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0082 | `entity_dismount` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0083 | `entity_interact` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0084 | `entity_mount` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0085 | `entity_place` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0086 | `equip` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0087 | `explode` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0088 | `flap` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0089 | `fluid_pickup` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0090 | `fluid_place` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0091 | `hit_ground` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0092 | `instrument_play` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0093 | `item_interact_finish` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0094 | `item_interact_start` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0095 | `jukebox_play` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0096 | `jukebox_stop_play` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0097 | `lightning_strike` game event | reports/registries.json (game_event) | #31 | todo | | |
| WLD-0098 | `note_block_play` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0099 | `prime_fuse` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0100 | `projectile_land` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0101 | `projectile_shoot` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0102 | `resonate_1` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0103 | `resonate_10` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0104 | `resonate_11` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0105 | `resonate_12` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0106 | `resonate_13` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0107 | `resonate_14` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0108 | `resonate_15` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0109 | `resonate_2` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0110 | `resonate_3` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0111 | `resonate_4` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0112 | `resonate_5` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0113 | `resonate_6` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0114 | `resonate_7` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0115 | `resonate_8` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0116 | `resonate_9` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0117 | `sculk_sensor_tendrils_clicking` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0118 | `shear` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0119 | `shriek` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0120 | `splash` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0121 | `step` game event | reports/registries.json (game_event) | #32 | todo | | |
| WLD-0122 | `swim` game event | reports/registries.json (game_event) | #33 | todo | | |
| WLD-0123 | `teleport` game event | reports/registries.json (game_event) | #33 | todo | | |
| WLD-0124 | `unequip` game event | reports/registries.json (game_event) | #33 | todo | | |
| WLD-0125 | `activity` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0126 | `ambient_particles` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0127 | `ambient_sounds` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0128 | `angle_degrees` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0129 | `argb_color` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0130 | `background_music` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0131 | `bed_rule` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0132 | `boolean` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0133 | `float` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0134 | `integer` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0135 | `mob_spawn_settings` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0136 | `moon_phase` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0137 | `particle` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0138 | `rgb_color` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0139 | `tri_state` environment attribute type | reports/registries.json (attribute_type) | #33 | todo | | |
| WLD-0140 | Exact order of the phases of a dimension tick: border, weather, sleep, sky, time/timers, block ticks, fluid ticks, raids, chunks, block events, entities, block entities, entity management and tracking | server/level/ServerLevel.java tick | #34 | wip |  | (lacks: raids and scheduled functions phases; no test pins the order) |
| WLD-0141 | Tick freeze (/tick freeze): border, weather, time, scheduled ticks, raids, chunks, block events and block entities stop, tracking and broadcasting continue | server/level/ServerLevel.java tick | #34 | todo | | |
| WLD-0142 | Empty dimension: after 300 ticks without an active ticket, entities and block entities are no longer ticked; an active ticket resets the counter | server/level/ServerLevel.java tick | #34 | todo | | |
| WLD-0143 | Morning wake-up: clock advanced to the wake-up marker, rain reset after enough deep sleep | server/level/ServerLevel.java tick | #34 | done |  | `game::night::tests::the_night_is_skipped_after_a_hundred_ticks_by_enough_sleepers`, `game::weather::tests::a_night_slept_through_ends_the_rain` |
| WLD-0144 | Server order: tick functions, clocks, time sync every 20 ticks, dimensions in order, connections, players, gametests, chunk sending | server/MinecraftServer.java tickChildren | #34 | wip |  | `game::level::tests::a_second_dimension_is_ticked_beside_the_first_and_apart_from_it` (lacks: tick functions; no test of the whole order) |
| WLD-0145 | Adjustable tick rate (/tick rate) with broadcast to clients and newcomers | server/ServerTickRateManager.java setTickRate | #34 | done | | `game::commands::tick_tests::the_rate_is_set_told_to_everyone_and_to_who_joins` |
| WLD-0146 | Stepping a frozen game (/tick step) and stopping the step | server/ServerTickRateManager.java stepGameIfPaused | #34 | todo | | |
| WLD-0147 | Tick sprinting (/tick sprint): run without waiting, final report and return to the previous state | server/ServerTickRateManager.java requestGameToSprint | #34 | wip | | `game::commands::tick_tests::a_sprint_is_stopped_or_replaced_by_another` (lacks: nothing freezes, so no frozen state to restore) |
| WLD-0148 | Chunk tick order: ticket purge, level propagation, chunk ticking, entity tracking, unloading, cache clearing | server/level/ServerChunkCache.java tick | #34 | wip |  | (lacks: levels are propagated outside the level tick, no cache clearing, no test of the order) |
| WLD-0149 | Chunk inhabited time incremented while a player is near; lightning only in entity ticking area | server/level/ServerChunkCache.java tickSpawningChunk | #34 | done | #1003, #1175 | `the_time_lived_near_a_chunk_is_counted_and_kept`, `game::storms::tests::only_the_chunks_which_tick_may_be_struck` |
| WLD-0150 | Broadcast of modified blocks at the end of the tick, per section (single block or grouped update) | server/level/ServerChunkCache.java broadcastChangedChunks | #34 | done |  | `game::blocks::tests::a_tick_tells_the_watchers_what_changed_and_what_broke`, `game::blocks::tests::a_section_is_written_as_vanilla_writes_it` |
| WLD-0151 | Sending of block entity and light updates with block changes | server/level/ChunkHolder.java broadcastChanges | #34 | wip |  | `game::blocks::tests::a_light_change_is_only_told_to_those_at_the_edge_of_whom_it_is` (lacks: block entity data follows a change only for some kinds (not skulls, beacons, decorated pots, ...)) |
| WLD-0152 | Ticket levels: ≤31 ticked entities, 32 ticked blocks, 33 full chunk, beyond that inaccessible or partial generation | server/level/ChunkLevel.java fullStatus | #34 | done | #348 | `chunk_tickets::matches_vanilla` |
| WLD-0153 | Generation status required around a full chunk derived from the distance to level 33 | server/level/ChunkLevel.java generationStatus | #34 | done | #348 | `chunk_tickets::matches_vanilla` |
| WLD-0154 | Incremental propagation of ticket levels to neighboring chunks (+1 per distance) | server/level/ChunkTracker.java computeLevelFromNeighbor | #34 | done | #348 | `chunk_tickets::matches_vanilla` |
| WLD-0155 | Update of loading and simulation levels after ticket changes | server/level/DistanceManager.java runAllUpdates | #34 | done | #348 | `chunk_tickets::matches_vanilla` |
| WLD-0156 | Player loading and simulation tickets following their section, with distinct distances | server/level/DistanceManager.java addPlayer | #33 | done |  | `chunk_tickets::matches_vanilla` |
| WLD-0157 | Simulation distance adjustable live | server/level/DistanceManager.java updateSimulationDistance | #34 | done | #348 | `chunk_tickets::matches_vanilla` |
| WLD-0158 | Limit on the number of simultaneous player chunk tasks, prioritized by distance | server/level/ThrottlingChunkTaskDispatcher.java popTasks | #35 | wip |  | `generation::schedule::tests::the_chunks_beside_a_player_come_before_a_backlog` (lacks: no cap on the number of player chunk tasks under way) |
| WLD-0159 | Priority of chunk tasks recomputed when the level changes | server/level/ChunkTaskPriorityQueue.java resortChunkTasks | #34 | wip |  | `generation::schedule::tests::what_a_near_chunk_waits_for_is_as_urgent_as_it` (lacks: reordered by player distance when players move, not by ticket level) |
| WLD-0160 | Ticket types with loading, simulation, persistence, dimension keeping and expiry flags | server/level/TicketType.java register | #35 | wip |  | `chunk_tickets::matches_vanilla` (lacks: persistence and dimension-keeping flags do nothing) |
| WLD-0161 | Portal ticket: expires after 300 ticks and keeps the dimension active | server/level/TicketType.java register | #33 | wip | #1317 | `game::portal_entities::tests::two_hundred_items_are_one_search_and_none_is_lost` (lacks: ender pearls) |
| WLD-0162 | Ender pearl ticket: 40 ticks, with simulation | server/level/TicketType.java register | #33 | wip |  | `chunk_tickets::matches_vanilla` (lacks: only duration and flags; ender pearls do not add it) |
| WLD-0163 | Spawn search and player spawn tickets with short expiry | server/level/TicketType.java register | #33 | wip |  | `chunk_tickets::matches_vanilla`, `game::tests::an_entry_waits_for_its_chunks_and_learns_of_a_failed_one` (lacks: nothing adds the spawn_search ticket) |
| WLD-0164 | Countdown and expiry of tickets; no expiry while the chunk is not ready (unless a flag says otherwise) | world/level/TicketStorage.java purgeStaleTickets | #37 | done | #348 | `chunk_tickets::matches_vanilla` |
| WLD-0165 | Adding an identical ticket: delay refreshed without duplication | world/level/TicketStorage.java addTicket | #37 | done | #348 | `chunk_tickets::matches_vanilla` |
| WLD-0166 | Forced chunks (/forceload) persistent with full tick | world/level/TicketStorage.java updateChunkForced | #37 | done | #1329 | `game::commands::forceload_tests::chunks_are_forced_listed_and_released_in_their_dimension`, `game::commands::forceload_tests::forced_chunks_are_saved_as_vanilla_saves_them_and_read_back` |
| WLD-0167 | Deferred chunk unloading with per-tick budget and queue cap | server/level/ChunkMap.java processUnloads | #34 | todo | | |
| WLD-0168 | Synchronous loading of a chunk from the main thread by running pending tasks | server/level/ServerChunkCache.java getChunk | #34 | todo | | |
| WLD-0169 | Asynchronous search for a spawn point within the spawn radius, without collision or liquid | server/level/PlayerSpawnFinder.java findSpawn | #34 | wip |  | `spawn::tests::vanilla_vectors`, `storage::tests::a_search_under_way_holds_neither_a_save_nor_another_login` (lacks: respawn_radius game rule not read (fixed at 10); respawn after death searches on the tick) |
| WLD-0170 | World respawn point (dimension, position, angle), adjusted to the border | server/level/ServerLevel.java setRespawnData | #34 | wip |  | `game::commands::spawn::tests::every_player_is_told_of_a_new_world_spawn_once` (lacks: not adjusted to the world border) |
| WLD-0171 | Sleep: percentage of players required and count announcement | server/level/ServerLevel.java updateSleepingPlayerList | #34 | done | #615 | `game::night::tests::the_share_of_sleepers_needed_leaves_spectators_out` |
| WLD-0172 | Breaking progress broadcast to nearby players, except the breaker | server/level/ServerLevel.java destroyBlockProgress | #35 | wip |  | `game::breaking::tests::a_stop_is_accepted_from_seventy_percent_and_the_cracks_are_shown` (lacks: a test of the 32-block reach of the breaking progress) |
| WLD-0173 | Level events (sounds, particles) broadcast within a 64-block radius | server/level/ServerLevel.java levelEvent | #35 | done |  | `game::blocks::tests::particles_reach_64_blocks` |
| WLD-0174 | Global events according to the global_sound_events gamerule | server/level/ServerLevel.java globalLevelEvent | #35 | wip | #1237 | `game::end_frame::tests::without_the_game_rule_only_those_near_hear_the_portal` (lacks: only the End portal opening is heard by all) |
| WLD-0175 | Server particles sent according to the player's distance | server/level/ServerLevel.java sendParticles | #35 | done | #872 | `game::commands::particle::tests::only_those_near_enough_are_shown_and_counted` |
| WLD-0176 | Sounds broadcast with seed, radius according to volume | server/level/ServerLevel.java playSeededSound | #35 | wip |  | `game::place::tests::the_place_sound_carries_16_blocks`, `game::commands::sound::tests::who_is_too_far_hears_nothing_or_the_least_volume_from_their_side` (lacks: a test of the radius of a game sound louder than 1 and of its seed (the volume radius is tested for /playsound only)) |
| WLD-0177 | Change of collision shape causing mob paths to be recomputed | server/level/ServerLevel.java sendBlockUpdated | #35 | todo | | |
| WLD-0178 | Locator bar: tracking of transmitting waypoints according to range, locator_bar gamerule | server/waypoints/ServerWaypointManager.java updatePlayer | #35 | todo | | |
| WLD-0179 | Local difficulty according to difficulty, clock, chunk inhabited time and moon phase | server/level/ServerLevel.java getCurrentDifficultyAt | #35 | done | #1003 | `the_difficulty_multiplier_is_vanillas`, `a_chunk_long_lived_in_is_harder` |
| WLD-0180 | Vertical and horizontal world limits for every write | world/level/Level.java isInWorldBounds | #37 | wip |  | `world_change::tests::a_write_outside_the_height_leaves_a_shared_chunk_alone` (lacks: horizontal 30,000,000 limit is checked by commands only, not by every write) |
| WLD-0181 | Scheduled ticks: order by priority then insertion order, all chunks together | world/ticks/LevelTicks.java drainContainers | #38 | done |  | `blazerod_world::ticks::tests::vanilla_vectors` |
| WLD-0182 | Cap of 65536 scheduled ticks per type and per tick; block ticks before fluid ticks | server/level/ServerLevel.java tick | #35 | wip |  | `loaded_chunks::tests::a_game_tick_takes_at_most_65536_block_ticks`, `game::fluids::tests::a_game_tick_takes_at_most_65536_fluid_ticks` (lacks: a test that block ticks run before fluid ticks) |
| WLD-0183 | Ticks of a non-tickable chunk kept and run on its return | world/ticks/LevelTicks.java sortContainersToTick | #38 | done | #507 | `loaded_chunks::tests::ticks_come_from_the_file_run_once_due_and_go_back_to_it`, `game::tests::a_block_tick_runs_once_due_and_only_where_blocks_tick` |
| WLD-0184 | A single scheduled tick per position and type pair; the first one wins | world/ticks/LevelChunkTicks.java schedule | #38 | done | #507 | `ticks::tests::vanilla_vectors`, `ticks::tests::a_chunk_gives_every_copy_of_its_file_and_a_parked_tick_stays_in_it` |
| WLD-0185 | Seven scheduled tick priorities | world/ticks/TickPriority.java byValue | #38 | done | #507 | `ticks::tests::vanilla_vectors` |
| WLD-0186 | Copy and clearing of the scheduled ticks of an area (/clone) | world/ticks/LevelTicks.java copyAreaFrom | #38 | wip | #838 | `game::commands::clone::tests::the_ticks_waiting_in_the_source_are_copied`, `blazerod_world::ticks::tests::a_copied_area_keeps_the_delays_priorities_and_order_of_its_ticks` (lacks: the clearing of the scheduled ticks of an area (only game tests use it in vanilla)) |
| WLD-0187 | Scheduled tick ignored if the block changed type | server/level/ServerLevel.java tickBlock | #35 | done | #513 | `game::tests::a_block_tick_runs_once_due_and_only_where_blocks_tick`, `game::column_tests::a_column_without_its_foot_breaks_one_block_a_tick_and_drops` |
| WLD-0188 | Scheduled tick ignored if the fluid changed type | server/level/ServerLevel.java tickFluid | #35 | wip |  | (lacks: a test (the check is in tick_fluid)) |
| WLD-0189 | Random ticks: random_tick_speed draws per tickable section, block then fluid | server/level/ServerLevel.java tickChunk | #35 | done | #548 | only_chunks_near_a_player_with_something_to_tick_are_ticked, warts_grow_at_the_speed_of_the_game_rule, lava_lights_fires_as_vanilla_does, a_random_tick_of_lava_runs_its_fluid_twice |
| WLD-0190 | Precipitation: one chance in 48 per unit of tick speed and per chunk | server/level/ServerLevel.java tickChunk | #35 | done | #672 | a_ticking_chunk_is_covered_by_the_snow |
| WLD-0191 | Random tick positions from a linear generator of the level (x*3+1013904223), distinct from the RNG | world/level/Level.java getBlockRandomPos | #37 | done | #548 | positions_follow_the_generator_of_vanilla |
| WLD-0192 | Freezing of exposed water in cold biomes | server/level/ServerLevel.java tickPrecipitation | #35 | done | #672 | water_freezes_where_it_is_cold_unless_water_is_all_around |
| WLD-0193 | Snow accumulation in layers up to max_snow_accumulation_height, entities pushed back | server/level/ServerLevel.java tickPrecipitation | #35 | wip | #672 | snow_falls_and_piles_up_to_the_height_of_the_game_rule, `game::precipitation::tests::snow_falls_and_piles_up_to_the_height_of_the_game_rule` (lacks: entities are not lifted out of a new layer) |
| WLD-0194 | Block entities ticked in registration order; additions during the tick wait for the next one | world/level/Level.java tickBlockEntities | #37 | wip |  | (lacks: no single list in registration order (pistons, containers and others tick in separate passes)) |
| WLD-0195 | Block entity ticker tied to the block state, replaced without changing its place in the order | world/level/chunk/LevelChunk.java updateBlockEntityTicker | #38 | todo | | |
| WLD-0196 | Weather cycle: random durations of rain, thunderstorm and clear weather, advance_weather gamerule | server/level/ServerLevel.java advanceWeatherCycle | #35 | done | #666 | `game::weather::tests::the_timers_draw_their_durations_and_flip_when_they_end` |
| WLD-0197 | Transition of rain and thunder levels of 0.01 per tick with associated packets | server/level/ServerLevel.java advanceWeatherCycle | #35 | done | #666 | `game::weather::tests::rain_starts_once_its_level_passes_a_fifth` |
| WLD-0198 | Dimensions without weather | world/level/Level.java canHaveWeather | #37 | wip |  | `game::level::tests::the_weather_and_the_queue_of_the_overworld_are_moved_once` (lacks: decided by dimension rank, not dimension type; no test that another dimension gets no rain) |
| WLD-0199 | Weather reset | server/level/ServerLevel.java resetWeatherCycle | #35 | done | #666 | `game::weather::tests::a_night_slept_through_ends_the_rain` |
| WLD-0200 | Lightning: 1/100000 per chunk and per tick during a thunderstorm, at a spot exposed to rain | server/level/ServerLevel.java tickThunder | #35 | done | #1175 | `game::storms::tests::each_chunk_of_a_storm_draws_once_in_its_tick`, `game::storms::tests::a_chunk_which_draws_its_chance_is_struck` |
| WLD-0201 | Lightning target: lightning rod within 128 blocks, otherwise living entity under the sky, otherwise surface | server/level/ServerLevel.java findLightningTargetAround | #35 | done | #1175 | `game::storms::tests::a_rod_with_nothing_over_it_draws_the_bolt`, `game::storms::tests::a_creature_under_the_sky_draws_the_bolt` |
| WLD-0202 | "Is it raining here" test: sky visible, heightmap, biome precipitation according to altitude | world/level/Level.java precipitationAt | #37 | done | #652 | `game::weather::tests::it_rains_where_the_sky_is_open_in_a_biome_warm_enough` |
| WLD-0203 | Sky darkening derived from environment attributes (time, weather) | world/level/Level.java updateSkyBrightness | #37 | done | #652 | `game::weather::tests::a_storm_is_dark_enough_to_sleep_by_day_where_rain_is_not` |
| WLD-0204 | Multiple world clocks with fractional ticks, rate and pause, advance_time gamerule | world/clock/ServerClockManager.java tick | #36 | done |  | `game::night::tests::the_clocks_of_a_world_are_run_and_written_back`, `game::commands::time::tests::everyone_is_told_of_a_change_and_the_clocks_run_at_their_rate` |
| WLD-0205 | Named and periodic time markers; moving to the next marker | world/clock/ServerClockManager.java moveToTimeMarker | #36 | done |  | `game::commands::time::tests::each_form_changes_the_clock_and_answers_as_vanilla`, `game::night::tests::the_night_is_skipped_after_a_hundred_ticks_by_enough_sleepers` |
| WLD-0206 | Clock modification (/time: set, add, pause, rate) with resynchronization | world/clock/ServerClockManager.java modifyClock | #36 | done |  | `game::commands::time::tests::each_form_changes_the_clock_and_answers_as_vanilla`, `game::commands::time::tests::everyone_is_told_of_a_change_and_the_clocks_run_at_their_rate` |
| WLD-0207 | Data-driven timelines: attribute tracks interpolated over a clock period | world/timeline/Timeline.java createTrackSampler | #38 | wip |  | `game::commands::time::tests::queries_read_the_clock_and_its_timelines` (lacks: only periods and markers are read; attribute tracks are not interpolated from data) |
| WLD-0208 | Layered environment attributes: dimension, biome, timelines, weather | world/attribute/EnvironmentAttributeSystem.java addDefaultLayers | #33 | wip |  | (lacks: no layering; single biome attributes are read and weather is applied to sky light only) |
| WLD-0209 | Positional value with biome modifiers and spatial interpolation | world/attribute/EnvironmentAttributeSystem.java computeValuePositional | #36 | todo | | |
| WLD-0210 | Cache of non-positional values invalidated on each tick | world/attribute/EnvironmentAttributeSystem.java invalidateTickCache | #36 | todo | | |
| WLD-0211 | Weather modifies attributes according to rain and thunder levels | world/attribute/WeatherAttributes.java addBuiltinLayers | #36 | wip |  | `game::weather::tests::a_storm_is_dark_enough_to_sleep_by_day_where_rain_is_not` (lacks: only sky_light_level follows the weather) |
| WLD-0212 | Gameplay attributes applied server-side (bed, water evaporation, fast lava, piglins, bees, creakings, etc.) | world/attribute/EnvironmentAttributes.java register | #33 | wip |  | `game::fire::tests::a_damp_biome_changes_how_a_fire_burns` (lacks: most gameplay attributes unread (bed, fast lava, water evaporation, piglins, bees, creaking, ...)) |
| WLD-0213 | Persistent real-time stopwatches (/stopwatch) | world/Stopwatches.java add | #36 | todo | | |
| WLD-0214 | Registry of typed gamerules with bounds, default values and persistence (game_rules) | world/level/gamerules/GameRules.java registerBoolean | #38 | wip |  | `game::rules::tests::each_rule_is_read_under_its_name`, `game::rules::tests::a_number_out_of_its_bounds_leaves_the_default` (lacks: only about 29 of vanilla rules are typed) |
| WLD-0215 | Live gamerule change with notification of effects | world/level/gamerules/GameRules.java set | #38 | wip |  | `game::commands::gamerule::tests::a_rule_is_queried_and_set_under_both_names`, `game::commands::gamerule::tests::stopping_the_time_tells_the_clocks` (lacks: clients are not told of immediate_respawn, limited_crafting, reduced_debug_info) |
| WLD-0216 | Heightmaps maintained on every block change | world/level/chunk/LevelChunk.java setBlockState | #38 | done | #305 | `flat_chunk::random_writes_match_vanilla` |
| WLD-0217 | Game events: broadcast to listeners of the sections within the event radius | world/level/gameevent/GameEventDispatcher.java post | #33 | todo | | |
| WLD-0218 | "By distance" listeners served from the closest to the farthest | world/level/gameevent/GameEventDispatcher.java handleGameEventMessagesInQueue | #38 | todo | | |
| WLD-0219 | Adding and removing listeners during a visit deferred | world/level/gameevent/EuclideanGameEventListenerRegistry.java register | #38 | todo | | |
| WLD-0220 | Entity listener re-registered on section change | world/level/gameevent/DynamicGameEventListener.java move | #38 | todo | | |
| WLD-0221 | Explosion: rays over the surface of a 16³ grid, attenuation by resistance, power drawn per ray | world/level/ServerExplosion.java calculateExplodedPositions | #37 | done | #990, #1057 | `game::explosion::tests::a_ray_goes_as_far_as_its_strength_takes_it`, `game::explosion::tests::the_rays_and_the_shuffle_draw_from_the_level`, `game::explosion::tests::hard_blocks_and_water_hold` |
| WLD-0222 | Entity exposure by ray sampling | world/level/ServerExplosion.java getSeenPercent | #37 | done | #1025 | `a_wall_shelters` |
| WLD-0223 | Destruction in shuffled order, drops merged up to 16 | world/level/ServerExplosion.java interactWithBlocks | #37 | done | #990 | `game::explosion::tests::the_blocks_go_in_an_order_drawn`, `game::explosion::tests::no_stack_of_the_drops_holds_more_than_16` |
| WLD-0224 | Incendiary explosion: fire with a 1 in 3 chance | world/level/ServerExplosion.java createFire | #37 | todo | | |
| WLD-0225 | Explosion modes according to source and gamerules (drop decay, griefing) | server/level/ServerLevel.java explode | #35 | done | #990 | `game::explosion::tests::each_kind_of_explosion_decays_by_its_own_rule`, `game::explosion::tests::the_game_rules_say_what_each_kind_takes` |
| WLD-0226 | Explosion packet to nearby players with individual knockback | server/level/ServerLevel.java explode | #35 | done | #990, #1025 | `game::explosion::tests::those_near_are_told`, `game::explosion::entity_tests::a_player_in_the_open_is_hurt_and_thrown` |
| WLD-0227 | Wind charges triggering blocks without destroying them | world/level/ServerExplosion.java canTriggerBlocks | #37 | todo | | |
| WLD-0228 | Explosion calculators specific to some entities | world/level/EntityBasedExplosionDamageCalculator.java getBlockExplosionResistance | #36 | wip | #1200 | (lacks: only the wind charge has its own resistance; no other entity calculator, no test of the immune blocks) |
| WLD-0229 | Border: center, size and absolute limits | world/level/border/WorldBorder.java setSize | #37 | done | | `game::border::tests::the_border_grows_hurts_and_holds_as_vanillas_does`, `game::commands::world_border::tests::what_changes_nothing_or_goes_too_far_is_refused` |
| WLD-0230 | Gradual shrinking and growing of the border | world/level/border/WorldBorder.java lerpSizeBetween | #37 | done | | `game::border::tests::the_border_grows_hurts_and_holds_as_vanillas_does` |
| WLD-0231 | Collision with the border | world/level/border/WorldBorder.java getCollisionShape | #37 | todo | | |
| WLD-0232 | Distance to the border for damage, safe zone and warnings | world/level/border/WorldBorder.java getDistanceToBorder | #37 | done |  | `game::border::tests::the_border_grows_hurts_and_holds_as_vanillas_does`, `game::breathing::tests::past_the_safe_zone_of_the_border_the_damage_grows` |
| WLD-0233 | Detection of a Nether portal frame and its valid dimensions | world/level/portal/PortalShape.java findEmptyPortalShape | #38 | done | #1230 | `game::nether_frame_tests::every_size_from_the_smallest_to_the_largest_lights_and_none_past_it`, `game::nether_frame_tests::the_corners_may_lack_and_a_side_may_not` |
| WLD-0234 | Exit portal by POI (radius 16 Nether side, 128 Overworld side), the closest then the lowest | world/level/portal/PortalForcer.java findClosestPortalPosition | #38 | done | #1303 | `game::portal_exit::tests::without_a_portal_one_is_made_on_the_nearest_ground_and_found_again`, `through_a_portal_and_back_a_player_arrives_where_they_left` |
| WLD-0235 | Creation of a portal by spiral search with a fallback platform | world/level/portal/PortalForcer.java createPortal | #38 | done | #1275, #1303 | `game::portal_exit::tests::a_portal_is_made_where_vanilla_makes_it`, `game::portal_exit::tests::with_no_ground_it_is_made_in_the_air_on_a_platform` |
| WLD-0236 | Coordinate scaling between dimensions and clamping to the border | world/level/block/NetherPortalBlock.java getPortalDestination | #37 | done | #1303 | `through_a_portal_and_back_a_player_arrives_where_they_left` |
| WLD-0237 | Portal exit position without collision | world/level/portal/PortalShape.java findCollisionFreePosition | #38 | done | #1275, #1303 | `game::portal_exit::tests::who_would_stand_in_a_block_is_put_clear_of_it` |
| WLD-0238 | Traversal delay according to the creative and survival gamerules | world/level/block/NetherPortalBlock.java getPortalTransitionTime | #37 | done | #1303 | `game::portals::tests::the_delay_is_that_of_the_game_rule` |
| WLD-0239 | End portal: obsidian platform on the way there, return to the respawn point | world/level/block/EndPortalBlock.java getPortalDestination | #37 | todo | | |
| WLD-0240 | End gateway: search or generation of the exit | world/level/block/entity/TheEndGatewayBlockEntity.java getPortalPosition | #37 | todo | | |
| WLD-0241 | End gateway: cooldown and age | world/level/block/entity/TheEndGatewayBlockEntity.java portalTick | #37 | todo | | |
| WLD-0242 | Dimension transition: sound, portal ticket, effects after teleport | world/level/portal/TeleportTransition.java then | #38 | done | #1303 | `game::portals::tests::they_arrive_in_a_portal_keep_their_motion_and_hear_it_and_do_not_bounce` |
| WLD-0243 | Resuming the fight on an existing world | world/level/dimension/end/EnderDragonFight.java scanState | #38 | todo | | |
| WLD-0244 | Re-summoning of the dragon with crystals | world/level/dimension/end/EnderDragonFight.java tryRespawn | #38 | todo | | |
| WLD-0245 | Server boss bars and updates | server/level/ServerBossEvent.java addPlayer | #34 | wip | #1337 | `game::wither::tests::what_takes_it_away_takes_its_bar` (lacks: only the wither has a bar; no /bossbar) |
| WLD-0246 | Block traversal in a deterministic order for searches | world/level/blockscan/BlockScanUtils.java findBlocks | #37 | todo | | |
| WLD-0247 | Lightning: multiple strikes, damage in the area, fire according to difficulty and spread rule | world/entity/LightningBolt.java tick | #36 | wip | #986 | `game::bolts::tests::the_first_flash_strikes_twice_and_lights_around`, `game::bolts::tests::a_bolt_lights_fires_on_normal_unless_the_rule_forbids`, `game::bolts::tests::a_bolt_is_seen_harms_those_around_and_goes` (lacks: a test of the further flashes of a bolt) |
| WLD-0248 | Lightning: activation of lightning rods | world/entity/LightningBolt.java powerLightningRod | #36 | done | #1175 | `game::storms::tests::a_struck_rod_of_any_facing_powers_what_it_stands_on_for_eight_ticks` |
| WLD-0249 | Lightning: cleaning of copper oxidation around the impact point | world/entity/LightningBolt.java clearCopperOnLightningStrike | #36 | todo | | |
| WLD-0250 | Lightning: advancement criteria, visual-only mode | world/entity/LightningBolt.java tick | #36 | wip | #1175 | `game::storms::tests::a_bolt_which_is_only_seen_harms_and_lights_nothing_but_powers_a_rod` (lacks: advancement criteria) |
| WLD-0251 | Search for a free position in an area (anti-stuck) | world/level/CollisionGetter.java findFreePosition | #36 | done | #926 | `collision::free::tests::the_nearest_of_the_places_left_is_taken` |
| WLD-0252 | Free space test: blocks, entities, world border | world/level/CollisionGetter.java noCollision | #36 | wip |  | (lacks: no single test of free space (blocks, entities, border); callers check parts of it) |
| WLD-0253 | Raycast stopped by the world border | world/level/CollisionGetter.java clipIncludingBorder | #36 | done |  | `raycast::tests::the_face_of_the_border_is_taken_before_the_line_is_brought_within` |
| WLD-0254 | Nearest player with filters (spectator, creative, range) | world/level/EntityGetter.java getNearestPlayer | #36 | wip |  | `game::vaults::tests::it_looks_for_players_once_a_second_and_not_for_spectators` (lacks: no shared search; each user filters on its own) |
| WLD-0255 | Voxel shapes: union, subtraction, intersection of boxes | world/phys/shapes/Shapes.java join | #38 | todo | | |
| WLD-0256 | Per-axis collision resolution (limiting a movement against shapes) | world/phys/shapes/Shapes.java collide | #38 | done |  | `collision::tests::the_vectors_of_vanilla_match_to_the_bit`, `collision::tests::a_slab_is_climbed_from_the_ground_and_a_full_block_stops` |
| WLD-0257 | AABB: expansion, deflation, intersection, ray test | world/phys/AABB.java clip | #38 | done |  | `raycast::tests::lines_meet_what_vanillas_meet`, `collision::tests::the_vectors_of_vanilla_match_to_the_bit` |
| WLD-0258 | Shape: closest point and constituent boxes | world/phys/shapes/VoxelShape.java closestPointTo | #38 | todo | | |
| WLD-0259 | Rotation of shapes according to a block's orientation | world/phys/shapes/Shapes.java rotateHorizontal | #38 | todo | | |
| WLD-0260 | Block raycast: collision, outline, visual and fluid modes | world/level/ClipContext.java getBlockShape | #36 | wip |  | `raycast::tests::lines_meet_what_vanillas_meet` (lacks: visual mode) |
| WLD-0261 | Raycast: cell traversal and priority interaction shape | world/level/BlockGetter.java traverseBlocks | #36 | done |  | `raycast::tests::lines_meet_what_vanillas_meet` |
| WLD-0262 | Traversal of blocks between two positions (effects of blocks passed through) | world/level/BlockGetter.java forEachBlockIntersectedBetween | #36 | done |  | `game::hazards::tests::what_is_passed_through_between_two_ticks_acts`, `game::traversal::tests::a_tie_goes_to_the_later_axis_and_each_step_covers_its_cells` |
| WLD-0263 | Floor height of a block (dismount, spawning) | world/level/BlockGetter.java getBlockFloorHeight | #36 | done |  | `respawn::tests::every_state_is_stood_on_or_in_as_vanilla_says` |
| WLD-0264 | Water bucket: evaporation in hot dimensions | world/item/BucketItem.java emptyContents | #36 | done | #1250 | `game::nether_rules_tests::water_evaporates_and_lava_is_fast_in_the_nether_alone`, `game::buckets::tests::water_evaporates_where_the_dimension_says` |
| WLD-0265 | Goat horn: ranged sound, cooldown, vibration | world/item/InstrumentItem.java use | #36 | todo | | |
| WLD-0266 | Empty map: creates a map (global identifier) | world/item/EmptyMapItem.java use | #36 | done | #873 | `game::maps::tests::an_empty_map_becomes_a_filled_one`, `players::tests::maps_and_their_ids_survive_a_stop_of_the_server` |
| WLD-0267 | Map: enlargement, locking, banners, biome preview | world/item/MapItem.java onCraftedPostProcess | #36 | wip | #932, #905 | enlargement and locking (#905), biome preview (#932); no banners (lacks: banners cannot be marked on a map (only kept from the file)) |
