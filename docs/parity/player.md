# Parity: Player

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| PLR-0001 | Effect class `AbsorptionMobEffect`: absorption | world/effect/AbsorptionMobEffect.java | #118 | wip |  | game::effects::tests::absorption_hearts_go_before_health_and_the_effect_with_them, game::effects::tests::absorption_goes_with_its_effect (missing: creatures get no absorption hearts) |
| PLR-0002 | Effect class `BadOmenMobEffect`: bad_omen | world/effect/BadOmenMobEffect.java | #118 | todo | | |
| PLR-0003 | Effect class `FreezingMobEffect`: freezing | world/effect/FreezingMobEffect.java | #119 | todo | | |
| PLR-0004 | Effect class `HealOrHarmMobEffect`: instant_health, instant_damage | world/effect/HealOrHarmMobEffect.java | #119 | done | #1106 | `mob::effects::tests::instant_effects_are_the_reverse_for_the_undead`, `the_undead_are_harmed_by_healing_and_healed_by_harm`, `a_tipped_arrow_of_healing_harms_the_undead` |
| PLR-0005 | Effect class `HungerMobEffect`: hunger | world/effect/HungerMobEffect.java | #119 | done | #609 | `game::effects::tests::hunger_tires_and_saturation_feeds`, `game::effects::tests::effects_apply_on_vanillas_ticks` |
| PLR-0006 | Effect class `InfestedMobEffect`: infested | world/effect/InfestedMobEffect.java | #119 | todo | | |
| PLR-0007 | Effect class `MobEffect`: speed, slowness, haste, mining_fatigue, strength, jump_boost (+20) | world/effect/MobEffect.java | #119 | wip | #621, #624 | player::attributes::tests::effects_change_attributes_as_vanilla_does, game::breaking::tests::haste_conduit_power_and_mining_fatigue_change_the_speed (missing: a creature falls with a safe distance of 3 and a multiplier of 1, whatever its attributes and Jump Boost) |
| PLR-0008 | Effect class `OozingMobEffect`: oozing | world/effect/OozingMobEffect.java | #120 | todo | | |
| PLR-0009 | Effect class `PoisonMobEffect`: poison | world/effect/PoisonMobEffect.java | #120 | done | #609 | `game::effects::tests::poison_stops_at_one_and_wither_kills`, `game::effects::tests::effects_apply_on_vanillas_ticks` |
| PLR-0010 | Effect class `RaidOmenMobEffect`: raid_omen | world/effect/RaidOmenMobEffect.java | #120 | todo | | |
| PLR-0011 | Effect class `RegenerationMobEffect`: regeneration | world/effect/RegenerationMobEffect.java | #120 | done | #609 | `game::effects::tests::regeneration_and_instant_health_give_health_back`, `game::effects::tests::effects_apply_on_vanillas_ticks` |
| PLR-0012 | Effect class `SaturationMobEffect`: saturation | world/effect/SaturationMobEffect.java | #120 | done | #609 | `game::effects::tests::hunger_tires_and_saturation_feeds` |
| PLR-0013 | Effect class `WeavingMobEffect`: weaving | world/effect/WeavingMobEffect.java | #120 | todo | | |
| PLR-0014 | Effect class `WindChargedMobEffect`: wind_charged | world/effect/WindChargedMobEffect.java | #120 | todo | | |
| PLR-0015 | Effect class `WitherMobEffect`: wither | world/effect/WitherMobEffect.java | #120 | done | #609 | `game::effects::tests::poison_stops_at_one_and_wither_kills`, `game::effects::tests::effects_apply_on_vanillas_ticks` |
| PLR-0016 | `absorption` effect | reports/registries.json (mob_effect) | #117 | done | #621 | `game::effects::tests::absorption_hearts_go_before_health_and_the_effect_with_them`, `game::effects::tests::absorption_goes_with_its_effect` |
| PLR-0017 | `bad_omen` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0018 | `blindness` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0019 | `breath_of_the_nautilus` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0020 | `conduit_power` effect | reports/registries.json (mob_effect) | #117 | done | #624 | game::breaking::tests::haste_conduit_power_and_mining_fatigue_change_the_speed, game::breathing::tests |
| PLR-0021 | `darkness` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0022 | `dolphins_grace` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0023 | `fire_resistance` effect | reports/registries.json (mob_effect) | #117 | done | #609 | `game::effects::tests::resistance_takes_a_fifth_a_level_and_fire_resistance_all_of_fire` |
| PLR-0024 | `freezing` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0025 | `glowing` effect | reports/registries.json (mob_effect) | #117 | done | #607 | `game::effects::tests::others_see_particles_invisibility_and_glowing_but_no_effect` |
| PLR-0026 | `haste` effect | reports/registries.json (mob_effect) | #117 | done | #624 | `game::breaking::tests::haste_conduit_power_and_mining_fatigue_change_the_speed`, `player::attributes::tests::effects_change_attributes_as_vanilla_does` |
| PLR-0027 | `health_boost` effect | reports/registries.json (mob_effect) | #117 | done | #621 | `game::effects::tests::health_boost_raises_the_maximum_and_takes_its_health_back` |
| PLR-0028 | `hero_of_the_village` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0029 | `hunger` effect | reports/registries.json (mob_effect) | #117 | done | #609 | `game::effects::tests::hunger_tires_and_saturation_feeds` |
| PLR-0030 | `infested` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0031 | `instant_damage` effect | reports/registries.json (mob_effect) | #117 | done | #1106 | `game::effects::tests::instant_damage_hurts_and_kills`, `mob::effects::tests::instant_effects_are_the_reverse_for_the_undead`, `the_undead_are_harmed_by_healing_and_healed_by_harm`, `a_tipped_arrow_of_healing_harms_the_undead` |
| PLR-0032 | `instant_health` effect | reports/registries.json (mob_effect) | #117 | done | #1106 | `game::effects::tests::regeneration_and_instant_health_give_health_back`, `mob::effects::tests::instant_effects_are_the_reverse_for_the_undead`, `the_undead_are_harmed_by_healing_and_healed_by_harm`, `a_tipped_arrow_of_healing_harms_the_undead` |
| PLR-0033 | `invisibility` effect | reports/registries.json (mob_effect) | #117 | done | #607, #963 | game::effects::tests::others_see_particles_invisibility_and_glowing_but_no_effect, mob::target::tests::visibility_shortens_the_range_down_to_two_blocks, game::mobs::attack::tests::sneaking_invisibility_armor_and_peaceful_are_told_to_the_creatures |
| PLR-0034 | `jump_boost` effect | reports/registries.json (mob_effect) | #117 | done | #624 | `game::effects::tests::jump_boost_adds_a_tenth_a_level_to_a_jump`, `player::attributes::tests::effects_change_attributes_as_vanilla_does` |
| PLR-0035 | `levitation` effect | reports/registries.json (mob_effect) | #117 | done | #624 | `game::effects::tests::the_speed_check_follows_a_rise_by_levitation` |
| PLR-0036 | `luck` effect | reports/registries.json (mob_effect) | #117 | wip | #621 | `player::attributes::tests::effects_change_attributes_as_vanilla_does` (missing: no test of a loot table rolled with the luck of a player) |
| PLR-0037 | `mining_fatigue` effect | reports/registries.json (mob_effect) | #117 | done | #624 | `game::breaking::tests::haste_conduit_power_and_mining_fatigue_change_the_speed`, `player::attributes::tests::effects_change_attributes_as_vanilla_does` |
| PLR-0038 | `nausea` effect | reports/registries.json (mob_effect) | #117 | todo | | |
| PLR-0039 | `night_vision` effect | reports/registries.json (mob_effect) | #118 | todo | | |
| PLR-0040 | `oozing` effect | reports/registries.json (mob_effect) | #118 | todo | | |
| PLR-0041 | `poison` effect | reports/registries.json (mob_effect) | #118 | done | #609 | `game::effects::tests::poison_stops_at_one_and_wither_kills` |
| PLR-0042 | `raid_omen` effect | reports/registries.json (mob_effect) | #118 | todo | | |
| PLR-0043 | `regeneration` effect | reports/registries.json (mob_effect) | #118 | done | #609 | `game::effects::tests::regeneration_and_instant_health_give_health_back` |
| PLR-0044 | `resistance` effect | reports/registries.json (mob_effect) | #118 | done | #609 | `game::effects::tests::resistance_takes_a_fifth_a_level_and_fire_resistance_all_of_fire` |
| PLR-0045 | `saturation` effect | reports/registries.json (mob_effect) | #118 | done | #609 | `game::effects::tests::hunger_tires_and_saturation_feeds` |
| PLR-0046 | `slow_falling` effect | reports/registries.json (mob_effect) | #118 | done | #624 | `game::effects::tests::slow_falling_and_levitation_take_the_fall_away`, `game::effects::tests::a_player_at_rest_is_lifted_and_slow_falling_lets_down_gently` |
| PLR-0047 | `slowness` effect | reports/registries.json (mob_effect) | #118 | done | #621 | `player::attributes::tests::effects_change_attributes_as_vanilla_does` |
| PLR-0048 | `speed` effect | reports/registries.json (mob_effect) | #118 | done | #621 | `player::attributes::tests::effects_change_attributes_as_vanilla_does` |
| PLR-0049 | `strength` effect | reports/registries.json (mob_effect) | #118 | done | #621 | `player::attributes::tests::effects_change_attributes_as_vanilla_does` |
| PLR-0050 | `trial_omen` effect | reports/registries.json (mob_effect) | #118 | todo | | |
| PLR-0051 | `unluck` effect | reports/registries.json (mob_effect) | #118 | wip | #621 | `player::attributes::tests::effects_change_attributes_as_vanilla_does` (missing: no test of a loot table rolled with the luck of a player) |
| PLR-0052 | `water_breathing` effect | reports/registries.json (mob_effect) | #118 | todo | | |
| PLR-0053 | `weakness` effect | reports/registries.json (mob_effect) | #118 | done | #621 | `player::attributes::tests::effects_change_attributes_as_vanilla_does` |
| PLR-0054 | `weaving` effect | reports/registries.json (mob_effect) | #118 | todo | | |
| PLR-0055 | `wind_charged` effect | reports/registries.json (mob_effect) | #118 | todo | | |
| PLR-0056 | `wither` effect | reports/registries.json (mob_effect) | #118 | done | #609 | `game::effects::tests::poison_stops_at_one_and_wither_kills` |
| PLR-0057 | Idle kick according to player-idle-timeout, reset by actions and movement | server/network/ServerGamePacketListenerImpl.java tick | #105 | todo | | |
| PLR-0058 | "flying" kick after 80 ticks in the air, adjusted to gravity, if allow-flight is false | server/network/ServerGamePacketListenerImpl.java tickPlayer | #106 | todo | | |
| PLR-0059 | "flying" kick for a vehicle in the air too long | server/network/ServerGamePacketListenerImpl.java tickPlayer | #106 | todo | | |
| PLR-0060 | Coordinates clamped to ±3e7 horizontal and ±2e7 vertical, rotation normalized | server/network/ServerGamePacketListenerImpl.java handlePlayerPositionChange | #106 | done | #365 | `game::tests::a_move_is_taken_within_the_bounds` |
| PLR-0061 | "moved too quickly" anti-cheat: threshold 100 (300 with elytra) per packet, at most 5 packets per tick, sent back to the old position | server/network/ServerGamePacketListenerImpl.java handlePlayerPositionChange | #106 | wip | #1164 | `game::gliding::tests::a_glider_may_move_farther_in_a_packet` (missing: the rule `elytra_movement_check`) |
| PLR-0062 | "moved wrongly" anti-cheat: deviation > 0.0625 after collision simulation outside creative/spectator, correction | server/network/ServerGamePacketListenerImpl.java handlePlayerPositionChange | #106 | done | #365 | `game::movement::tests::a_move_the_blocks_refuse_is_undone` |
| PLR-0063 | Rejection of a movement that enters a new collision | server/network/ServerGamePacketListenerImpl.java isEntityCollidingWithAnythingNew | #106 | done | #365 | `game::movement::tests::who_is_inside_a_block_may_walk_out` |
| PLR-0064 | Jump deduced server-side when the client leaves the ground going up | server/network/ServerGamePacketListenerImpl.java handlePlayerPositionChange | #106 | done | #365 | `game::movement::tests::jumps_add_up_and_a_teleport_stops_them` |
| PLR-0065 | Sleeping player: movement beyond one block cancelled | server/network/ServerGamePacketListenerImpl.java handlePlayerPositionChange | #106 | done | #605 | `game::sleeping::tests::a_sleeper_does_not_move` |
| PLR-0066 | Forced resend of the blocks under a player "standing on air", at most every 200 ticks | server/network/ServerGamePacketListenerImpl.java forceSendPlayerSupportBlocks | #106 | todo | | |
| PLR-0067 | Teleport with ID: movements ignored until the acknowledgment, resent every 20 ticks | server/network/ServerGamePacketListenerImpl.java updateAwaitingTeleport | #106 | done | #365 | `game::movement::tests::a_teleport_is_sent_again_after_twenty_ticks` |
| PLR-0068 | Invalid teleport acknowledgment: kick, otherwise position applied | server/network/ServerGamePacketListenerImpl.java handleAcceptTeleportPacket | #106 | done | #365 | `game::tests::a_position_is_not_taken_before_the_client_is_there` |
| PLR-0069 | Controlled vehicle movement: speed limits, correction and collision | server/network/ServerGamePacketListenerImpl.java handleMoveVehicle | #106 | todo | | |
| PLR-0070 | Client believing it controls a vehicle without doing so: vehicle position sent back | server/network/ServerGamePacketListenerImpl.java handleMoveVehicle | #106 | todo | | |
| PLR-0071 | Keyboard inputs: sneak and last known input server-side | server/network/ServerGamePacketListenerImpl.java handlePlayerInput | #106 | todo | | |
| PLR-0072 | Client tick end: known velocity reset to zero without movement | server/network/ServerGamePacketListenerImpl.java handleClientTickEnd | #106 | todo | | |
| PLR-0073 | Pick block: selects the item in the hotbar, creates it in creative with block entity data optionally | server/network/ServerGamePacketListenerImpl.java handlePickItemFromBlock | #106 | todo | | |
| PLR-0074 | Pick entity: the entity's item; with data as operator, shows the profile of an avatar | server/network/ServerGamePacketListenerImpl.java handlePickItemFromEntity | #106 | todo | | |
| PLR-0075 | Main hand/off hand swap, dropping an item or the stack, releasing/cancelling use | server/network/ServerGamePacketListenerImpl.java handlePlayerAction | #106 | todo | | |
| PLR-0076 | STAB attack (piercing weapon) subject to the attack charge | server/network/ServerGamePacketListenerImpl.java handlePlayerAction | #106 | done | | `game::combat::tests::a_jab_needs_a_charged_spear_and_pvp` |
| PLR-0077 | Hotbar slot change: index validated, interrupts main hand use | server/network/ServerGamePacketListenerImpl.java handleSetCarriedItem | #106 | todo | | |
| PLR-0078 | UseItemOn: range, hit point in the block, height limits with message, resend of both blocks | server/network/ServerGamePacketListenerImpl.java handleUseItemOn | #106 | todo | | |
| PLR-0079 | UseItemOn: spawn protection with message, forbidden during a teleport | server/network/ServerGamePacketListenerImpl.java handleUseItemOn | #106 | todo | | |
| PLR-0080 | UseItem: applies the packet's rotation before using the item | server/network/ServerGamePacketListenerImpl.java handleUseItem | #106 | todo | | |
| PLR-0081 | Swing (punch) broadcasts the animation and resets the attack charge | server/network/ServerGamePacketListenerImpl.java handlePunch | #106 | done |  | `game::combat::tests::a_swing_a_drop_and_another_item_start_the_charge_over`, `game::visibility::tests::an_arm_swings_again_only_past_half_of_the_swing` |
| PLR-0082 | Player commands: sprint, leaving the bed, mount jump, mount inventory, elytra flight | server/network/ServerGamePacketListenerImpl.java handlePlayerCommand | #106 | todo | | |
| PLR-0083 | Spectator: teleport to an entity by UUID, all dimensions | server/network/ServerGamePacketListenerImpl.java handleTeleportToEntityPacket | #107 | todo | | |
| PLR-0084 | Spectator: take the camera of an entity in range | server/network/ServerGamePacketListenerImpl.java handleSpectatorAction | #107 | todo | | |
| PLR-0085 | Attack on an item, orb, non-attackable arrow or oneself: "invalid_entity_attacked" kick | server/network/ServerGamePacketListenerImpl.java handleAttack | #107 | wip | | `game::combat::tests::hitting_oneself_is_refused` (missing: no test with an item, an orb or an arrow) |
| PLR-0086 | Attack: target within the world border and within the weapon's reach (3-block tolerance) | server/network/ServerGamePacketListenerImpl.java handleAttack | #107 | done | | `game::combat::tests::the_reach_is_that_of_the_attribute_with_three_blocks_of_leeway`, `game::combat::tests::who_cannot_attack_or_be_hit_is_left_alone` |
| PLR-0087 | Entity interaction: range and border, hand and relative position transmitted | server/network/ServerGamePacketListenerImpl.java handleInteract | #107 | todo | | |
| PLR-0088 | Boat paddles | server/network/ServerGamePacketListenerImpl.java handlePaddleBoat | #107 | todo | | |
| PLR-0089 | Creative flight enabled only if mayfly | server/network/ServerGamePacketListenerImpl.java handlePlayerAbilities | #107 | todo | | |
| PLR-0090 | Change of client options (skin parts, hat broadcast in the list) | server/network/ServerGamePacketListenerImpl.java handleClientInformation | #107 | todo | | |
| PLR-0091 | Respawn refused if alive; in hardcore the player becomes a spectator | server/network/ServerGamePacketListenerImpl.java handleClientCommand | #107 | done | #482 | `game::death::tests::a_respawn_is_for_the_dead_and_happens_once`, `game::death::tests::a_hardcore_respawn_is_as_a_spectator` |
| PLR-0092 | Return from the End: respawn keeping the data and dimension criterion | server/network/ServerGamePacketListenerImpl.java handleClientCommand | #107 | todo | | |
| PLR-0093 | Arrival: ordered initial sequence (login, difficulty, abilities, slot, recipes, permissions, stats, book, scoreboard, position, player info, world, effects, inventory) | server/players/PlayerList.java placeNewPlayer | #107 | todo | | |
| PLR-0094 | "joined.renamed" connection message when the username has changed since the last visit | server/players/PlayerList.java placeNewPlayer | #107 | todo | | |
| PLR-0095 | Scoreboard on arrival: teams and displayed objectives only | server/players/PlayerList.java updateEntireScoreboard | #107 | todo | | |
| PLR-0096 | World info on entry: border, clocks, spawn, weather, start of chunk loading, tick rate state | server/players/PlayerList.java sendLevelInfo | #107 | todo | | |
| PLR-0097 | Departure: LEAVE_GAME stat, mount and vehicle with a single player unloaded, ender pearls removed, removal from the list | server/players/PlayerList.java remove | #107 | todo | | |
| PLR-0098 | Respawn: new entity with the same ID keeping connection, hand, tags, post-effects, with or without data | server/players/PlayerList.java respawn | #107 | todo | | |
| PLR-0099 | Respawn: missing bed/anchor reported, anchor sound, resend of XP/effects/difficulty/spawn | server/players/PlayerList.java respawn | #107 | todo | | |
| PLR-0100 | Night skipped according to the percentage of sleeping players, spectators excluded, count messages | server/players/SleepStatus.java sleepersNeeded | #107 | done | #615 | `game::night::tests::the_share_of_sleepers_needed_leaves_spectators_out`, `game::night::tests::the_night_is_skipped_after_a_hundred_ticks_by_enough_sleepers` |
| PLR-0101 | Demo mode: help messages and interactions blocked after 5 days | server/level/DemoMode.java tick | #104 | todo | | |
| PLR-0102 | Locator bar: tracking of transmitters per player, connections created/updated/broken | server/waypoints/ServerWaypointManager.java updateWaypoint | #107 | todo | | |
| PLR-0103 | Waypoint precise by position, by chunk or by azimuth (>332 blocks) according to visibility | world/waypoints/WaypointTransmitter.java doesSourceIgnoreReceiver | #110 | todo | | |
| PLR-0104 | Waypoint ignored if out of transmit/receive range, transmitter spectator or passenger; spectator sees everything | world/waypoints/WaypointTransmitter.java doesSourceIgnoreReceiver | #110 | todo | | |
| PLR-0105 | Mining: server progress per tick, crack stages broadcast (0-9) to others | server/level/ServerPlayerGameMode.java incrementDestroyProgress | #105 | todo | | |
| PLR-0106 | Mining: periodic level event (every 4 ticks) during mining | server/level/ServerPlayerGameMode.java tick | #105 | done | #447 | `a_stop_is_accepted_from_seventy_percent_and_the_cracks_are_shown` |
| PLR-0107 | Mining end accepted from 70% progress, otherwise destruction delayed by the server | server/level/ServerPlayerGameMode.java handleBlockBreakAction | #105 | todo | | |
| PLR-0108 | Instant destruction in creative or if progress ≥ 1 on the first hit | server/level/ServerPlayerGameMode.java handleBlockBreakAction | #105 | done | #447 | `a_creative_player_breaks_at_once_and_only_others_get_the_particles`, `an_instant_block_breaks_on_the_start` |
| PLR-0109 | Starting a new mining: previous block resynchronized; inconsistent abort cleaned up | server/level/ServerPlayerGameMode.java abortDestroyBlock | #105 | done | #447 | `starting_another_block_sends_the_first_back`, `an_abort_clears_the_cracks_and_nothing_breaks` |
| PLR-0110 | Mining refused out of range, too high, protected, outside the border or restricted, with block resend | server/level/ServerPlayerGameMode.java handleBlockBreakAction | #105 | done | #447 | `what_may_not_be_broken_is_sent_back`, `nothing_breaks_past_the_world_border`, `spawn_protection_keeps_the_block_and_says_so`, `a_block_out_of_reach_is_left_alone` |
| PLR-0111 | First hit: "hit block" enchantments and block attack (note block, TNT…) | server/level/ServerPlayerGameMode.java handleBlockBreakAction | #105 | wip | #971 | game::sound_blocks::tests::a_hit_in_survival_plays_it (missing: only the note block, no hit block enchantment) |
| PLR-0112 | Game mode change: abilities, flight cut near the ground, player list, sleep recounted | server/level/ServerPlayerGameMode.java changeGameModeForPlayer | #105 | todo | | |
| PLR-0113 | Item use: cooldown, passive spectator, stack replacement, inventory resynchronization | server/level/ServerPlayerGameMode.java useItem | #105 | todo | | |
| PLR-0114 | UseItemOn: block first unless sneaking with item, then empty hand, then item; creative does not consume | server/level/ServerPlayerGameMode.java useItemOn | #105 | todo | | |
| PLR-0115 | Spectator: opens containers read-only and goes through portals | server/level/ServerPlayerGameMode.java useItemOn | #105 | todo | | |
| PLR-0116 | Creative interaction range +0.5 block and +2 entity | server/level/ServerPlayer.java updatePlayerAttributes | #104 | todo | | |
| PLR-0117 | Waypoint transmit range zero when sneaking | server/level/ServerPlayer.java updatePlayerAttributes | #104 | todo | | |
| PLR-0118 | Tick: automatic closing of a menu that became invalid | server/level/ServerPlayer.java doTick | #104 | todo | | |
| PLR-0119 | Spectator camera mode: position followed, exit by sneaking or target death | server/level/ServerPlayer.java tick | #104 | todo | | |
| PLR-0120 | Health/food/saturation sent only if changed, XP likewise | server/level/ServerPlayer.java doTick | #104 | todo | | |
| PLR-0121 | Peaceful: regeneration of health, saturation and hunger | server/level/ServerPlayer.java tickRegeneration | #104 | todo | | |
| PLR-0122 | Parrots on the shoulder: placing, sounds and dismount (fall, water, flight, sleep) after 20 ticks | server/level/ServerPlayer.java setEntityOnShoulder | #104 | todo | | |
| PLR-0123 | Death: death message (truncated if too long), visibility according to team, showDeathMessages game rule | server/level/ServerPlayer.java die | #104 | todo | | |
| PLR-0124 | Death: loot, death score, stats, fire/freeze extinguished, last death position, client "unloaded" | server/level/ServerPlayer.java die | #104 | todo | | |
| PLR-0125 | Death: nearby neutral mobs (32×10) forget their anger | server/level/ServerPlayer.java tellNeutralMobsThatIDied | #104 | todo | | |
| PLR-0126 | Kill score: stats, playerKillCount/totalKillCount criteria, teamkill and killedByTeam per color | server/level/ServerPlayer.java awardKillScore | #104 | todo | | |
| PLR-0127 | PvP can be disabled and team friendly fire | server/level/ServerPlayer.java canHarmPlayer | #104 | wip | | `game::combat::tests::who_cannot_attack_or_be_hit_is_left_alone` (missing: no team setting stops friendly fire) |
| PLR-0128 | Invulnerability during dimension change and client loading | server/level/ServerPlayer.java isInvulnerableTo | #104 | todo | | |
| PLR-0129 | Respawn at anchor (consumes a charge), bed, or forced position; otherwise world spawn with warning | server/level/ServerPlayer.java findRespawnAndUseSpawnBlock | #104 | todo | | |
| PLR-0130 | Respawn point: "spawn set" message at the new position | server/level/ServerPlayer.java setRespawnPosition | #105 | todo | | |
| PLR-0131 | Dimension change: respawn keeping the data, full resend of the state | server/level/ServerPlayer.java teleport | #105 | todo | | |
| PLR-0132 | End of the game: credits and deferred return on respawn | server/level/ServerPlayer.java showEndCredits | #105 | todo | | |
| PLR-0133 | Kept on respawn: base attributes, ender chest, XP/inventory if keepInventory or spectator | server/level/ServerPlayer.java restoreFrom | #105 | todo | | |
| PLR-0134 | Bed: 3×2×3 range, obstruction, spawn set, monsters within 8×5 blocks except creative, time/weather | server/level/ServerPlayer.java startSleepInBed | #105 | todo | | |
| PLR-0135 | Sleeping/waking: resynchronization teleport and wake animation | server/level/ServerPlayer.java stopSleepInBed | #105 | done | #605 | `game::sleeping::tests::a_sleeper_gets_up_when_asked_when_day_comes_when_hurt_or_without_a_bed` |
| PLR-0136 | Exhaustion: jump 0.05 (0.2 when sprinting), sprinting and swimming by distance | server/level/ServerPlayer.java checkMovementStatistics | #105 | todo | | |
| PLR-0137 | Sign editing: block update then opening of the editor | server/level/ServerPlayer.java openTextEdit | #105 | done | #866 | game::signs::tests::placing_a_sign_opens_the_editor_of_its_front |
| PLR-0138 | Fall particle smoke (command/mace) | server/level/ServerPlayer.java checkFallDamage | #105 | todo | | |
| PLR-0139 | Tracking criteria: fall, lava on mount, levitation, explosion, Nether travel | server/level/ServerPlayer.java trackStartFallingPosition | #105 | todo | | |
| PLR-0140 | Vehicle: teleport with mount effects sent and removed | server/level/ServerPlayer.java startRiding | #105 | todo | | |
| PLR-0141 | Game mode forced on connection (except the save if not forced) | server/level/ServerPlayer.java calculateGameModeForNewPlayer | #105 | todo | | |
| PLR-0142 | Blocks passed through between two packets resetting the fall (water, portals, cobwebs) | server/level/ServerPlayer.java fallDamageResettingHack | #105 | todo | | |
| PLR-0143 | Adventure restriction: break or place only according to can_break / can_place_on | world/entity/player/Player.java blockActionRestricted | #109 | todo | | |
| PLR-0144 | Sleep counter: asleep after 100 ticks, wake-up if the bed becomes unusable | world/entity/player/Player.java tick | #109 | done | #615 | `game::night::tests::the_night_is_skipped_after_a_hundred_ticks_by_enough_sleepers`, `game::sleeping::tests::a_sleeper_gets_up_when_asked_when_day_comes_when_hurt_or_without_a_bed` |
| PLR-0145 | Horizontal position clamped to ±29,999,999 | world/entity/player/Player.java tick | #109 | todo | | |
| PLR-0146 | Pose derived from state, fallback to sneaking or swimming if space is lacking | world/entity/player/Player.java updatePlayerPose | #109 | todo | | |
| PLR-0147 | Pickup: enlarged area (with vehicle), only one XP orb touched per tick | world/entity/player/Player.java aiStep | #109 | todo | | |
| PLR-0148 | Death: items cursed with vanishing destroyed, inventory dropped unless keepInventory | world/entity/player/Player.java dropEquipment | #109 | done | #482 | `game::death::tests::the_inventory_is_scattered_and_the_cursed_is_destroyed`, `game::death::tests::keep_inventory_and_spectators_drop_nothing` |
| PLR-0149 | XP dropped on death: level × 7, max 100 | world/entity/player/Player.java getBaseExperienceReward | #109 | todo | | |
| PLR-0150 | Mining speed: tool, efficiency, haste, fatigue, underwater, in the air ÷5 | world/entity/player/Player.java getDestroySpeed | #109 | done | #624 | `game::breaking::tests::the_speed_follows_the_enchantments_the_water_and_the_ground`, `game::breaking::tests::haste_conduit_power_and_mining_fatigue_change_the_speed` |
| PLR-0151 | Game rules cancelling drowning, fall, fire and freeze | world/entity/player/Player.java isInvulnerableTo | #109 | todo | | |
| PLR-0152 | Damage to players adjusted by difficulty (peaceful 0, easy, hard ×1.5) | world/entity/player/Player.java hurtServer | #109 | done | #880 | game::damage::tests::the_difficulty_scales_the_types_that_always_do, game::commands::damage::tests::only_a_living_cause_which_is_no_player_makes_the_difficulty_count |
| PLR-0153 | Absorption consumed before health, damage and exhaustion stats per damage type | world/entity/player/Player.java actuallyHurt | #109 | wip | #621 | `game::effects::tests::absorption_hearts_go_before_health_and_the_effect_with_them` (missing: no statistics) |
| PLR-0154 | Armor damaged when damage is received, helmet only for falling objects | world/entity/player/Player.java hurtArmor | #109 | done | | `game::damage::tests::a_hit_wears_the_armor_and_a_piece_which_breaks_protects_no_more`, `game::damage::tests::what_falls_wears_the_helmet_first_and_what_passes_armor_wears_none` |
| PLR-0155 | Shield disabled by attacks that disarm it (axe) | world/entity/player/Player.java blockUsingItem | #109 | done | | `game::combat::tests::shield::an_axe_brings_the_shield_down_for_five_seconds` |
| PLR-0156 | Attack: charge according to attack_speed, damage 0.2 + charge² × 0.8, enchantment proportional | world/entity/player/Player.java attack | #109 | wip | | `game::combat::tests::the_charge_weighs_the_damage_and_the_sound` (missing: no test of the enchantment bonus scaled by the charge) |
| PLR-0157 | Sprint knockback at full charge, slowdown and end of the attacker's sprint | world/entity/player/Player.java causeExtraKnockback | #109 | done | | `game::combat::tests::a_hit_of_a_sprinting_player_throws_further_and_ends_the_sprint` |
| PLR-0158 | Critical hit ×1.5 (while falling, excluding on the ground, without sprinting or blindness) | world/entity/player/Player.java canCriticalAttack | #109 | done | | `game::combat::tests::a_hit_while_falling_is_critical`, `game::combat::tests::what_keeps_a_fall_from_a_critical_hit` |
| PLR-0159 | Sword sweep: damage according to sweeping_damage_ratio, range 3, allies excluded | world/entity/player/Player.java doSweepAttack | #109 | done | | `game::combat::tests::a_sword_sweeps_those_next_to_the_target`, `game::combat::tests::the_sweep_grows_with_its_attribute` |
| PLR-0160 | Sweep conditions: full charge, on the ground, low speed, sword | world/entity/player/Player.java isSweepAttack | #109 | done | | `game::combat::tests::what_keeps_a_sword_from_sweeping`, `game::combat::tests::the_known_movement_is_that_of_the_latest_tick` |
| PLR-0161 | Attack hits sending back redirectable projectiles | world/entity/player/Player.java deflectProjectile | #109 | todo | | |
| PLR-0162 | After attack: weapon durability, breaking, post-attack effects | world/entity/player/Player.java itemAttackInteraction | #109 | todo | | |
| PLR-0163 | Attack sounds and particles, damage indicator and damage_dealt stat | world/entity/player/Player.java damageStatsAndHearts | #109 | wip | | `game::combat::tests::a_sword_sweeps_those_next_to_the_target` (missing: no statistics) |
| PLR-0164 | Piercing attack (spear): multiple targets, knockback, dismounting | world/entity/player/Player.java stabAttack | #109 | wip | | `game::combat::tests::a_spear_jabs_through_everyone_in_line` (missing: nothing rides, so no dismounting) |
| PLR-0165 | Attack charge reset on item change; minimum_attack_charge required | world/entity/player/Player.java cannotAttackWithItem | #109 | done | | `game::combat::tests::a_swing_a_drop_and_another_item_start_the_charge_over`, `game::combat::tests::a_weapon_which_waits_for_its_charge_or_stabs_does_nothing` |
| PLR-0166 | Entity interaction: spectator opens the menu, item cooldown, interaction on creature, creative | world/entity/player/Player.java interactOn | #109 | todo | | |
| PLR-0167 | Sneaking: do not fall off edges (0.05 step) | world/entity/player/Player.java maybeBackOffFromEdge | #110 | todo | | |
| PLR-0168 | Flying: not affected by fluids, cobwebs or bubbles, speed ×2 when sprinting | world/entity/player/Player.java getFlyingSpeed | #110 | todo | | |
| PLR-0169 | No fall damage if flight allowed, stat beyond 2 blocks | world/entity/player/Player.java causeFallDamage | #110 | todo | | |
| PLR-0170 | Start of elytra flight (not in a liquid) | world/entity/player/Player.java tryToStartFallFlying | #110 | done | #1164 | `game::gliding::tests` |
| PLR-0171 | XP: points, levels, cost curve per step (7+2n, 37+5n, 112+9n) | world/entity/player/Player.java getXpNeededForNextLevel | #110 | todo | | |
| PLR-0172 | Adding XP with positive and negative level crossing, score | world/entity/player/Player.java giveExperiencePoints | #110 | todo | | |
| PLR-0173 | Level up sound every 5 levels | world/entity/player/Player.java giveExperienceLevels | #110 | todo | | |
| PLR-0174 | Enchantment cost deducted and new seed | world/entity/player/Player.java onEnchantmentPerformed | #110 | todo | | |
| PLR-0175 | Projectile chosen: hands then inventory, fake arrow in creative | world/entity/player/Player.java getProjectile | #110 | done | | `game::arrows::tests::without_arrows_only_creative_draws_and_nothing_is_to_be_had_back` |
| PLR-0176 | Slot access by command: cursor, crafting grid, inventory, ender chest | world/entity/player/Player.java getSlot | #110 | todo | | |
| PLR-0177 | Block 4.5 and entity 3 interaction ranges checked with margin | world/entity/player/Player.java isWithinBlockInteractionRange | #110 | todo | | |
| PLR-0178 | Fire extinguished almost immediately for invulnerable players | world/entity/player/Player.java setRemainingFireTicks | #110 | todo | | |
| PLR-0179 | Displayed name with team, hover and /tell suggestion | world/entity/player/Player.java getDisplayName | #110 | todo | | |
| PLR-0180 | Abilities derived from each game mode | world/level/GameType.java updatePlayerAbilities | #110 | done | #329 | `player::abilities_follow_the_game_mode` |
| PLR-0181 | Exhaustion (threshold 4) consumes saturation then hunger, except in peaceful | world/food/FoodData.java tick | #110 | done | #508 | `game::hunger::tests::the_food_and_the_healing_are_vanillas_tick_for_tick` |
| PLR-0182 | Fast regeneration at 20 hunger with saturation (every 10 ticks) | world/food/FoodData.java tick | #110 | done | #508 | `game::hunger::tests::the_food_and_the_healing_are_vanillas_tick_for_tick`, `game::hunger::tests::a_hurt_player_heals_and_the_others_see_it` |
| PLR-0183 | Slow regeneration from 18 hunger (every 80 ticks) | world/food/FoodData.java tick | #110 | done | #508 | `game::hunger::tests::the_food_and_the_healing_are_vanillas_tick_for_tick` |
| PLR-0184 | Starvation: damage every 80 ticks according to difficulty | world/food/FoodData.java tick | #110 | done | #508 | `game::hunger::tests::the_food_and_the_healing_are_vanillas_tick_for_tick`, `game::hunger::tests::starving_stops_where_the_difficulty_says` |
| PLR-0185 | Sprinting forbidden with 6 hunger or less (except flying) | world/food/FoodData.java hasEnoughFood | #110 | todo | | |
| PLR-0186 | 20-tick invulnerability window: only greater damage goes through (differential) | world/entity/LivingEntity.java hurtServer | #107 | done | #477 | `game::damage::tests::a_stronger_hit_only_adds_its_excess_during_the_cooldown` |
| PLR-0187 | Fire resistance, invulnerability, forced wake-up when damage arrives | world/entity/LivingEntity.java hurtServer | #108 | todo | | |
| PLR-0188 | Freezing damage ×5 on some types; helmet reduces falling objects by 25% | world/entity/LivingEntity.java hurtServer | #108 | wip | | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` (missing: freezing is not multiplied for any creature) |
| PLR-0189 | Damage event, knockback and sounds only for a full hit | world/entity/LivingEntity.java hurtServer | #108 | done | | `game::combat::tests::a_hit_within_the_cooldown_only_adds_what_is_stronger` |
| PLR-0190 | Knockback 0.4 from the source, reduced by knockback_resistance, direction indication | world/entity/LivingEntity.java knockback | #108 | done | | `game::combat::tests::a_hit_hurts_knocks_back_and_is_heard`, `game::combat::tests::knockback_resistance_and_the_air_change_the_throw` |
| PLR-0191 | Blocking: angle, delay, piercing arrows, bypassing types | world/entity/LivingEntity.java applyItemBlocking | #108 | done | #1058 | `a_shield_stops_nothing_from_behind_or_before_its_delay`, `a_shield_does_not_stop_a_piercing_arrow` |
| PLR-0192 | Reduction by armor and toughness (bypassable) | world/entity/LivingEntity.java getDamageAfterArmorAbsorb | #108 | done | | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` |
| PLR-0193 | Resistance effect then enchantment protection, with stats | world/entity/LivingEntity.java getDamageAfterMagicAbsorb | #120 | wip | | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` (missing: no statistics) |
| PLR-0194 | Totem (death_protection): cancels death, health 1, effects, stat and criterion | world/entity/LivingEntity.java checkTotemDeathProtection | #108 | todo | | |
| PLR-0195 | Killer attribution: last player 100 ticks (tamed wolves included), kill credit | world/entity/LivingEntity.java resolvePlayerResponsibleForDamage | #108 | todo | | |
| PLR-0196 | Animated death 20 ticks, table and equipment loot, XP | world/entity/LivingEntity.java die | #108 | todo | | |
| PLR-0197 | Suffocation and out-of-world-border damage | world/entity/LivingEntity.java baseTick | #108 | done |  | `game::breathing::tests::a_block_over_the_eyes_suffocates_but_not_glass_or_a_spectator`, `game::breathing::tests::past_the_safe_zone_of_the_border_the_damage_grows` |
| PLR-0198 | Drowning: air supply, respiration, 2 damage below -20, recovery +4 | world/entity/LivingEntity.java baseTick | #108 | todo | | |
| PLR-0199 | Fall: safe distance and multiplier by attributes, sounds | world/entity/LivingEntity.java calculateFallDamage | #108 | todo | | |
| PLR-0200 | No fall damage under the impulse of a wind charge or mace (40-tick grace) | world/entity/LivingEntity.java causeFallDamage | #108 | wip | | `game::combat::tests::mace::a_fall_after_a_smash_counts_from_where_it_started` (missing: no wind charge) |
| PLR-0201 | Freezing in powder snow: slowdown and damage every 40 ticks | world/entity/LivingEntity.java aiStep | #108 | todo | | |
| PLR-0202 | Crowding: damage beyond maxEntityCramming | world/entity/LivingEntity.java pushEntities | #108 | todo | | |
| PLR-0203 | Elytra: flight conditions, wear every 20 ticks | world/entity/LivingEntity.java updateFallFlying | #108 | wip | #1164 | `game::gliding::tests` (missing: no `elytra_glide` game event) |
| PLR-0204 | Elytra: collision damage against a wall | world/entity/LivingEntity.java handleFallFlyingCollisions | #108 | done | #1164 | `game::gliding::tests::a_wall_hurts_by_the_speed_lost_on_it` |
| PLR-0205 | Spin attack (riptide): collision with entities and stop against a wall | world/entity/LivingEntity.java checkAutoSpinAttack | #108 | wip | | `game::arrows::tests::a_spin_attack_strikes_the_first_it_meets` (missing: a wall does not end the spin) |
| PLR-0206 | Effects: addition, merging, removal, attribute modifiers, resync every 600 ticks | world/entity/LivingEntity.java tickEffects | #108 | done |  | game::effects::tests::a_hidden_effect_is_told_when_it_comes_back_and_a_long_one_every_600_ticks, game::effects::tests |
| PLR-0207 | Effect immunities per entity type | world/entity/LivingEntity.java canBeAffected | #108 | done | #891 | mob::effects::tests |
| PLR-0208 | Effect particles, synced invisibility and glowing | world/entity/LivingEntity.java updateDirtyEffects | #108 | todo | | |
| PLR-0209 | Player passengers receive the mount's effects | world/entity/LivingEntity.java sendEffectToPassengers | #108 | todo | | |
| PLR-0210 | Health and absorption clamped when attributes change | world/entity/LivingEntity.java onAttributeUpdated | #108 | wip |  | `game::damage::tests::the_health_follows_the_maximum_which_the_equipment_gives`, `game::effects::tests::absorption_goes_with_its_effect` (missing: creatures have no absorption) |
| PLR-0211 | Stuck arrows and stingers progressively removed | world/entity/LivingEntity.java tick | #108 | wip | | `game::arrows::tests::an_arrow_hurts_the_player_it_meets_and_stays_in_them_a_while` (missing: no stingers) |
| PLR-0212 | Bed: occupancy, lying position, getting-up position | world/entity/LivingEntity.java startSleeping | #108 | done | #605 | `game::sleeping::tests::a_player_lies_down_at_night_and_the_others_see_it`, `game::sleeping::tests::a_sleeper_who_leaves_is_saved_up_and_one_saved_asleep_comes_back_up` |
| PLR-0213 | Movement: ladders (clamped speed, sneak still), levitation, slow falling | world/entity/LivingEntity.java handleOnClimbable | #109 | wip | #624 | `game::effects::tests::slow_falling_and_levitation_take_the_fall_away` (missing: no test of the clamped speed on a ladder) |
| PLR-0214 | Weaker but longer effect remembered and restored (hidden_effect) | world/effect/MobEffectInstance.java update | #119 | todo | | |
| PLR-0215 | Infinite duration, amplifier 0-255, ambient and icon | world/effect/MobEffectInstance.java tickServer | #119 | todo | | |
| PLR-0216 | Attribute modifiers proportional to level | world/effect/MobEffect.java addAttributeModifiers | #119 | todo | | |
| PLR-0217 | Regeneration: 1 HP every 50>>level ticks | world/effect/RegenerationMobEffect.java shouldApplyEffectTickThisTick | #120 | todo | | |
| PLR-0218 | Poison: 1 damage every 25>>level ticks without going below 1 HP | world/effect/PoisonMobEffect.java applyEffectTick | #120 | todo | | |
| PLR-0219 | Wither: 1 damage every 40>>level ticks, can kill | world/effect/WitherMobEffect.java applyEffectTick | #120 | todo | | |
| PLR-0220 | Instant health/damage inverted on undead and scaled (potions) | world/effect/HealOrHarmMobEffect.java applyInstantaneousEffect | #119 | done | #1106 | `mob::effects::tests::instant_effects_are_the_reverse_for_the_undead`, `the_undead_are_harmed_by_healing_and_healed_by_harm`, `a_tipped_arrow_of_healing_harms_the_undead` |
| PLR-0221 | Hunger: continuous exhaustion | world/effect/HungerMobEffect.java applyEffectTick | #119 | todo | | |
| PLR-0222 | Saturation: feeds instantly | world/effect/SaturationMobEffect.java applyEffectTick | #120 | todo | | |
| PLR-0223 | Absorption: hearts added and effect ended when depleted | world/effect/AbsorptionMobEffect.java onEffectStarted | #118 | todo | | |
| PLR-0224 | Bad Omen turned into raid omen in a village | world/effect/BadOmenMobEffect.java applyEffectTick | #119 | todo | | |
| PLR-0225 | Raid omen triggering the raid on expiry | world/effect/RaidOmenMobEffect.java applyEffectTick | #120 | todo | | |
| PLR-0226 | Oozing: slimes on death | world/effect/OozingMobEffect.java onMobRemoved | #120 | todo | | |
| PLR-0227 | Weaving: cobwebs on death | world/effect/WeavingMobEffect.java onMobRemoved | #120 | todo | | |
| PLR-0228 | Infestation: silverfish when hurt | world/effect/InfestedMobEffect.java onMobHurt | #119 | todo | | |
| PLR-0229 | Wind charged: wind explosion on death | world/effect/WindChargedMobEffect.java onMobRemoved | #120 | todo | | |
| PLR-0230 | Area effects: nearby non-allied survival players (guardian, warden) | world/effect/MobEffectUtil.java addEffectToPlayersAround | #119 | todo | | |
| PLR-0231 | Armor formula with toughness, effectiveness modified by enchantment | world/damagesource/CombatRules.java getDamageAfterAbsorb | #107 | wip | | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` (missing: no enchantment changes what the armor takes) |
| PLR-0232 | Combat tracker: entry and exit (100/300 ticks) | world/damagesource/CombatTracker.java recheckStatus | #107 | wip | | `game::combat::tests::a_fall_after_a_hit_names_who_pushed` (missing: the client is not told when combat starts or ends) |
| PLR-0233 | Death messages: assisted fall, named item, variants and "intentional design" | world/damagesource/CombatTracker.java getDeathMessage | #107 | wip | | `game::combat::tests::a_death_names_the_killer_and_the_named_weapon`, `game::combat::tests::a_fall_after_a_hit_names_who_pushed` (missing: no intentional game design message) |
| PLR-0234 | Death message per type, with ".player" and ".item" | world/damagesource/DamageSource.java getLocalizedDeathMessage | #107 | todo | | |
| PLR-0235 | Difficulty scaling according to damage type | world/damagesource/DamageSource.java scalesWithDifficulty | #107 | done | #880 | game::damage::tests::the_difficulty_scales_the_types_that_always_do, game::commands::damage::tests::only_a_living_cause_which_is_no_player_makes_the_difficulty_count |
| PLR-0236 | Item use: reduced speed (0.2 by default) and sprint forbidden unless a component says otherwise | world/item/component/UseEffects.java UseEffects | #110 | todo | | |
| PLR-0237 | Random spawn within the respawn_radius radius, reduced near the border, 1024 attempts max without duplicate | server/level/PlayerSpawnFinder.java findSpawn | #104 | todo | | |
| PLR-0238 | Spawn in spectator or adventure mode: suggested position without scattering | server/level/PlayerSpawnFinder.java findSpawn | #104 | done | #330 | `spawn::vanilla_vectors` |
| PLR-0239 | Valid spawn: solid surface outside fluid (case of worlds with a ceiling), without collision or liquid | server/level/PlayerSpawnFinder.java getLevelRespawnPos | #104 | todo | | |
| PLR-0240 | Spawn fallback: move up then down until a free spot | server/level/PlayerSpawnFinder.java fixupSpawnHeight | #104 | done | #330 | `spawn::extreme_spawn_points` |
| PLR-0241 | Night skipped: enough sleepers in deep sleep, clock advanced on waking, everyone woken, weather reset | server/level/ServerLevel.java tick | #104 | done | #652 | `game::weather::tests::a_night_slept_through_ends_the_rain`, `game::night::tests::the_night_is_skipped_after_a_hundred_ticks_by_enough_sleepers` |
| PLR-0242 | Sleep status message in overlay; disabled if the required percentage exceeds 100 | server/level/ServerLevel.java announceSleepStatus | #104 | done | #615 | `game::night::tests::the_share_of_sleepers_needed_leaves_spectators_out`, `game::night::tests::above_a_hundred_percent_nights_are_not_skipped_and_the_sleeper_is_told` |
| PLR-0243 | Private message: echo to the sender, filtering per recipient and warning if everything is filtered | server/commands/MsgCommand.java sendMessage | #104 | todo | | |
| PLR-0244 | Spectate: reserved for spectators, oneself and untracked entities refused | server/commands/SpectateCommand.java spectate | #104 | todo | | |
| PLR-0245 | Team message: team members and sender, error without a team | server/commands/TeamMsgCommand.java sendMessage | #104 | todo | | |
| PLR-0246 | Trigger: usable only once enabled, locked again after use | server/commands/TriggerCommand.java getScore | #104 | todo | | |
| PLR-0247 | Food gain clamped to 20 and saturation capped at the hunger level | world/food/FoodData.java add | #110 | done | #515 | `game::hunger::tests::eating_is_bounded_by_the_food`, `game::eating::tests::each_consumable_is_eaten_as_vanilla_does` |
| PLR-0248 | Exhaustion capped at 40 | world/food/FoodData.java addExhaustion | #110 | done | #508 | `game::hunger::tests::the_food_and_the_healing_are_vanillas_tick_for_tick`, `game::hunger::tests::eating_is_bounded_by_the_food` |
| PLR-0249 | Saturated regeneration proportional to the saturation spent (at most 6 per health point) | world/food/FoodData.java tick | #110 | done | #508 | `game::hunger::tests::the_food_and_the_healing_are_vanillas_tick_for_tick` |
