# Parity: Administration

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| ADM-0001 | Game rule `advance_time` | reports/registries.json (game_rule) | #217 | done |  | `game::night::tests::without_advance_time_the_sleepers_wake_in_the_same_night`, `game::commands::gamerule::tests::stopping_the_time_tells_the_clocks` |
| ADM-0002 | Game rule `advance_weather` | reports/registries.json (game_rule) | #217 | done | #666 | `game::weather::tests::without_advance_weather_the_timers_stay_and_the_levels_still_move` |
| ADM-0003 | Game rule `allow_entering_nether_using_portals` | reports/registries.json (game_rule) | #217 | done | #1303 | `game::portals::tests::a_portal_does_nothing_where_the_rule_or_the_server_keeps_the_nether_shut` |
| ADM-0004 | Game rule `block_drops` | reports/registries.json (game_rule) | #217 | done |  | `game::drops::tests::without_block_drops_nothing_appears_but_the_tool_wears`, `game::explosion::tests::without_block_drops_nothing_falls` |
| ADM-0005 | Game rule `block_explosion_drop_decay` | reports/registries.json (game_rule) | #217 | done | | each_kind_of_explosion_decays_by_its_own_rule |
| ADM-0006 | Game rule `command_block_output` | reports/registries.json (game_rule) | #217 | todo | | |
| ADM-0007 | Game rule `command_blocks_work` | reports/registries.json (game_rule) | #217 | todo | | |
| ADM-0008 | Game rule `drowning_damage` | reports/registries.json (game_rule) | #217 | done | | `game::breathing::tests::effects_creative_and_the_game_rule_spare_from_drowning`, `game::rules::tests::each_rule_is_read_under_its_name` |
| ADM-0009 | Game rule `elytra_movement_check` | reports/registries.json (game_rule) | #217 | todo | | |
| ADM-0010 | Game rule `ender_pearls_vanish_on_death` | reports/registries.json (game_rule) | #217 | done | | `game::thrown::tests::the_pearls_of_the_dead_vanish_unless_the_rule_says_no` |
| ADM-0011 | Game rule `entity_drops` | reports/registries.json (game_rule) | #217 | done |  | `game::boats::tests::a_boat_is_summoned_and_broken_without_a_drop_where_the_rule_says_so`, `game::frames::tests::the_rule_entity_drops_keeps_everything_back`, `game::falling::tests::the_rule_entity_drops_keeps_the_item_back` |
| ADM-0012 | Game rule `fall_damage` | reports/registries.json (game_rule) | #217 | done | | `game::breathing::tests::the_game_rule_of_falls_spares_from_a_fall_and_nothing_else`, `game::rules::tests::each_rule_is_read_under_its_name` |
| ADM-0013 | Game rule `fire_damage` | reports/registries.json (game_rule) | #217 | done | | `game::hazards::tests::lava_sets_on_fire_and_the_game_rule_of_fire_spares`, `game::rules::tests::each_rule_is_read_under_its_name` |
| ADM-0014 | Game rule `fire_spread_radius_around_player` | reports/registries.json (game_rule) | #217 | done |  | `game::fire::tests::the_game_rule_and_the_distance_of_players_stop_fire` |
| ADM-0015 | Game rule `forgive_dead_players` | reports/registries.json (game_rule) | #217 | todo | | |
| ADM-0016 | Game rule `freeze_damage` | reports/registries.json (game_rule) | #217 | done | | `game::freezing::tests::leather_spectators_and_the_game_rule_spare`, `game::rules::tests::each_rule_is_read_under_its_name` |
| ADM-0017 | Game rule `global_sound_events` | reports/registries.json (game_rule) | #217 | done | #1237 | `game::end_frame::tests::without_the_game_rule_only_those_near_hear_the_portal` |
| ADM-0018 | Game rule `immediate_respawn` | reports/registries.json (game_rule) | #217 | todo | | |
| ADM-0019 | Game rule `keep_inventory` | reports/registries.json (game_rule) | #217 | wip |  | `game::death::tests::keep_inventory_and_spectators_drop_nothing` (lacks: not read from the saved rules nor set by /gamerule) |
| ADM-0020 | Game rule `lava_source_conversion` | reports/registries.json (game_rule) | #218 | done |  | `game::level::tests::a_game_rule_reaches_the_other_dimensions`, `fluid::tests::whole_flows_are_vanillas_step_by_step`, `game::rules::tests::each_rule_is_read_under_its_name` |
| ADM-0021 | Game rule `limited_crafting` | reports/registries.json (game_rule) | #218 | todo | | |
| ADM-0022 | Game rule `locator_bar` | reports/registries.json (game_rule) | #218 | todo | | |
| ADM-0023 | Game rule `log_admin_commands` | reports/registries.json (game_rule) | #218 | todo | | |
| ADM-0024 | Game rule `max_block_modifications` | reports/registries.json (game_rule) | #218 | done | | `game::commands::fill::tests::the_volume_is_bounded_by_the_game_rule` |
| ADM-0025 | Game rule `max_command_forks` | reports/registries.json (game_rule) | #218 | wip |  | `game::commands::execute::tests::a_line_which_would_make_too_many_sources_stops_in_silence` (lacks: fixed at the default: not read nor set; execute only) |
| ADM-0026 | Game rule `max_command_sequence_length` | reports/registries.json (game_rule) | #218 | wip |  | (lacks: fixed at the default: not read nor set, no test) |
| ADM-0027 | Game rule `max_entity_cramming` | reports/registries.json (game_rule) | #218 | wip | | `game::mobs::pushing_tests::the_rule_of_cramming_is_read_and_hurts` (lacks: players and vehicles are neither counted nor hurt) |
| ADM-0028 | Game rule `max_minecart_speed` | reports/registries.json (game_rule) | #218 | todo | | |
| ADM-0029 | Game rule `max_snow_accumulation_height` | reports/registries.json (game_rule) | #218 | done |  | `game::precipitation::tests::snow_falls_and_piles_up_to_the_height_of_the_game_rule` |
| ADM-0030 | Game rule `mob_drops` | reports/registries.json (game_rule) | #218 | done | #1288 | `game::mobs::equipment_tests` |
| ADM-0031 | Game rule `mob_explosion_drop_decay` | reports/registries.json (game_rule) | #218 | done | | each_kind_of_explosion_decays_by_its_own_rule |
| ADM-0032 | Game rule `mob_griefing` | reports/registries.json (game_rule) | #218 | wip | | the_game_rules_say_what_each_kind_takes |
| ADM-0033 | Game rule `natural_health_regeneration` | reports/registries.json (game_rule) | #218 | done |  | `game::hunger::tests::a_hurt_player_heals_and_the_others_see_it`, `game::rules::tests::each_rule_is_read_under_its_name` |
| ADM-0034 | Game rule `player_movement_check` | reports/registries.json (game_rule) | #218 | done |  | `game::movement::tests::without_player_movement_check_no_move_is_too_quick` |
| ADM-0035 | Game rule `players_nether_portal_creative_delay` | reports/registries.json (game_rule) | #218 | done | #1303 | `game::portals::tests::a_player_goes_through_after_eighty_ticks_and_at_once_in_creative_mode` |
| ADM-0036 | Game rule `players_nether_portal_default_delay` | reports/registries.json (game_rule) | #218 | done | #1303 | `game::portals::tests::the_delay_is_that_of_the_game_rule` |
| ADM-0037 | Game rule `players_sleeping_percentage` | reports/registries.json (game_rule) | #218 | done | #615 | `game::night::tests::the_share_of_sleepers_needed_leaves_spectators_out`, `players::tests::the_game_starts_with_the_game_rules_of_its_world` |
| ADM-0038 | Game rule `projectiles_can_break_blocks` | reports/registries.json (game_rule) | #218 | done | #1185 | `game::pots::tests::a_projectile_breaks_it_unless_the_rule_or_its_shooter_says_no` |
| ADM-0039 | Game rule `pvp` | reports/registries.json (game_rule) | #218 | done |  | `game::arrows::tests::arrows_fly_through_spectators_and_with_pvp_off_through_players`, `game::combat::tests::a_jab_needs_a_charged_spear_and_pvp` |
| ADM-0040 | Game rule `raids` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0041 | Game rule `random_tick_speed` | reports/registries.json (game_rule) | #219 | done |  | `game::random_ticks::tests::warts_grow_at_the_speed_of_the_game_rule` |
| ADM-0042 | Game rule `reduced_debug_info` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0043 | Game rule `respawn_radius` | reports/registries.json (game_rule) | #219 | wip |  | (lacks: the stored value is not read, fixed at 10; no /gamerule) |
| ADM-0044 | Game rule `send_command_feedback` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0045 | Game rule `show_advancement_messages` | reports/registries.json (game_rule) | #219 | done | #1343 | `game::advancement_screen::command_tests::the_gamerule_keeps_the_chat_quiet` |
| ADM-0046 | Game rule `show_death_messages` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0047 | Game rule `spawn_mobs` | reports/registries.json (game_rule) | #219 | done |  | `game::spawning::place::tests::nothing_appears_on_stone_and_nothing_with_the_rule_off`, `game::spawning::first::tests::a_full_chunk_and_a_game_without_spawning_get_none` |
| ADM-0048 | Game rule `spawn_monsters` | reports/registries.json (game_rule) | #219 | done |  | `game::spawning::tests::creatures_are_tried_every_400_ticks_and_under_both_rules_monsters` |
| ADM-0049 | Game rule `spawn_patrols` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0050 | Game rule `spawn_phantoms` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0051 | Game rule `spawn_wandering_traders` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0052 | Game rule `spawn_wardens` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0053 | Game rule `spawner_blocks_work` | reports/registries.json (game_rule) | #219 | done | | `it_counts_down_only_with_a_living_player_within_its_range` |
| ADM-0054 | Game rule `spectators_generate_chunks` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0055 | Game rule `spread_vines` | reports/registries.json (game_rule) | #219 | done | #737 | `game::random_ticks::tests::vines_spread_only_with_their_rule`, `game::rules::tests::each_rule_is_read_under_its_name` |
| ADM-0056 | Game rule `tnt_explodes` | reports/registries.json (game_rule) | #219 | done | | with_the_rule_off_nothing_lights_it |
| ADM-0057 | Game rule `tnt_explosion_drop_decay` | reports/registries.json (game_rule) | #219 | done | | with_its_decay_on_part_of_the_drops_is_lost |
| ADM-0058 | Game rule `universal_anger` | reports/registries.json (game_rule) | #219 | todo | | |
| ADM-0059 | Game rule `water_source_conversion` | reports/registries.json (game_rule) | #219 | done |  | `game::level::tests::a_game_rule_reaches_the_other_dimensions`, `fluid::tests::whole_flows_are_vanillas_step_by_step`, `game::rules::tests::each_rule_is_read_under_its_name` |
| ADM-0060 | `angle` command argument | reports/registries.json (command_argument_type) | #229 | todo | | |
| ADM-0061 | `block_pos` command argument | reports/registries.json (command_argument_type) | #230 | done |  | `game::commands::setblock::tests::a_block_is_written_where_it_was_asked_for`, `game::commands::clone::tests::a_box_out_of_reach_is_refused_and_one_over_the_top_is_cut` |
| ADM-0062 | `block_predicate` command argument | reports/registries.json (command_argument_type) | #230 | wip |  | `command::block::tests::filters_are_read_and_completed_as_vanilla_does` (lacks: NBT of a block in a filter is refused) |
| ADM-0063 | `block_state` command argument | reports/registries.json (command_argument_type) | #230 | done |  | `command::block::tests::blocks_are_read_and_completed_as_vanilla_does` |
| ADM-0064 | `bool` command argument | reports/registries.json (command_argument_type) | #230 | done |  | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0065 | `column_pos` command argument | reports/registries.json (command_argument_type) | #230 | done | #1329 | `game::commands::forceload_tests::a_command_forces_256_chunks_of_the_world_at_most` |
| ADM-0066 | `component` command argument | reports/registries.json (command_argument_type) | #230 | wip |  | (lacks: selector and nbt contents are refused, nesting limit 64 instead of 512) |
| ADM-0067 | `context_float_provider` command argument | reports/registries.json (command_argument_type) | #230 | todo | | |
| ADM-0068 | `context_int_provider` command argument | reports/registries.json (command_argument_type) | #230 | todo | | |
| ADM-0069 | `dialog` command argument | reports/registries.json (command_argument_type) | #230 | todo | | |
| ADM-0070 | `dimension` command argument | reports/registries.json (command_argument_type) | #230 | wip |  | `game::commands::execute::steps_tests::in_takes_no_dimension_which_is_not_open`, `game::commands::elsewhere_tests::after_execute_in_a_command_acts_in_that_dimension` (lacks: the End) |
| ADM-0071 | `double` command argument | reports/registries.json (command_argument_type) | #230 | done |  | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0072 | `entity` command argument | reports/registries.json (command_argument_type) | #230 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them`, `command::entity_arguments_are_completed_as_vanilla_completes_them` |
| ADM-0073 | `entity_anchor` command argument | reports/registries.json (command_argument_type) | #230 | wip |  | `game::commands::execute::steps_tests::anchored_counts_from_the_eyes_of_who_it_runs_as`, `game::commands::execute::steps_tests::facing_counts_from_the_anchor`, `game::commands::tests::rotate_refuses_what_it_cannot_read_or_find` (lacks: no test of the completion of an anchor) |
| ADM-0074 | `feature` command argument | reports/registries.json (command_argument_type) | #230 | todo | | |
| ADM-0075 | `float` command argument | reports/registries.json (command_argument_type) | #230 | done |  | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0076 | `float_range` command argument | reports/registries.json (command_argument_type) | #230 | todo | | |
| ADM-0077 | `function` command argument | reports/registries.json (command_argument_type) | #230 | todo | | |
| ADM-0078 | `game_profile` command argument | reports/registries.json (command_argument_type) | #230 | done | #626 | `game::commands::tests::the_list_commands_complete_their_names` |
| ADM-0079 | `gamemode` command argument | reports/registries.json (command_argument_type) | #230 | done | #496 | `game::commands::tests::gamemode_needs_a_player_a_known_mode_and_level_2` |
| ADM-0080 | `greedy_string` command argument | reports/registries.json (command_argument_type) | #230 | done |  | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0081 | `heightmap` command argument | reports/registries.json (command_argument_type) | #230 | todo | | |
| ADM-0082 | `hex_color` command argument | reports/registries.json (command_argument_type) | #230 | todo | | |
| ADM-0083 | `int_range` command argument | reports/registries.json (command_argument_type) | #231 | done | #755 | `game::commands::tests::a_random_range_is_checked`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0084 | `integer` command argument | reports/registries.json (command_argument_type) | #231 | done |  | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0085 | `item_predicate` command argument | reports/registries.json (command_argument_type) | #231 | wip |  | `command::item::tests::filters_of_items_are_read_and_completed_as_vanilla_does` (lacks: components between brackets are refused) |
| ADM-0086 | `item_slot` command argument | reports/registries.json (command_argument_type) | #231 | todo | | |
| ADM-0087 | `item_slots` command argument | reports/registries.json (command_argument_type) | #231 | todo | | |
| ADM-0088 | `item_stack` command argument | reports/registries.json (command_argument_type) | #231 | wip |  | (lacks: some components are not read) |
| ADM-0089 | `long` command argument | reports/registries.json (command_argument_type) | #231 | done |  | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0090 | `loot_modifier` command argument | reports/registries.json (command_argument_type) | #231 | todo | | |
| ADM-0091 | `loot_predicate` command argument | reports/registries.json (command_argument_type) | #231 | todo | | |
| ADM-0092 | `loot_table` command argument | reports/registries.json (command_argument_type) | #231 | todo | | |
| ADM-0093 | `message` command argument | reports/registries.json (command_argument_type) | #231 | wip |  | (lacks: selectors are not replaced by names) |
| ADM-0094 | `nbt_compound_tag` command argument | reports/registries.json (command_argument_type) | #231 | done |  | `game::commands::summon::tests::the_data_of_a_summoned_entity_nests_no_deeper_than_the_files_take`, `snbt::snbt_is_read_as_vanilla_does` |
| ADM-0095 | `nbt_path` command argument | reports/registries.json (command_argument_type) | #231 | done |  | `game::commands::data::tests::data_get_answers_with_a_block_entity_and_what_a_path_leads_to`, `command::nbt_path::tests::a_path_which_is_not_one_is_refused` |
| ADM-0096 | `nbt_tag` command argument | reports/registries.json (command_argument_type) | #231 | todo | | |
| ADM-0097 | `objective` command argument | reports/registries.json (command_argument_type) | #231 | done |  | `game::commands::trigger::tests::a_trigger_works_once_each_time_it_is_enabled`, `game::scoreboard::tests::objectives_are_added_listed_and_removed` |
| ADM-0098 | `objective_criteria` command argument | reports/registries.json (command_argument_type) | #231 | wip | | |
| ADM-0099 | `operation` command argument | reports/registries.json (command_argument_type) | #231 | done | #1096 | `game::commands::scoreboard::players::tests::an_operation_combines_two_scores_as_java_does` |
| ADM-0100 | `particle` command argument | reports/registries.json (command_argument_type) | #231 | done | #872 | `game::commands::particle::tests::the_data_of_each_kind_is_written_and_read_back`, `game::commands::particle::tests::what_the_codec_refuses_is_refused` |
| ADM-0101 | `pattern` command argument | reports/registries.json (command_argument_type) | #231 | todo | | |
| ADM-0102 | `quoted_string` command argument | reports/registries.json (command_argument_type) | #231 | done |  | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0103 | `resource` command argument | reports/registries.json (command_argument_type) | #231 | done |  | `game::commands::recipe::tests::a_recipe_which_does_not_exist_is_refused`, `game::commands::effect::tests::the_effects_and_the_words_after_them_are_suggested` |
| ADM-0104 | `resource_location` command argument | reports/registries.json (command_argument_type) | #231 | wip |  | `game::commands::sound::tests::a_sound_by_its_name_reaches_who_is_named_with_each_number` (lacks: no test of a refused identifier) |
| ADM-0105 | `resource_or_tag` command argument | reports/registries.json (command_argument_type) | #232 | done | #645 | game::commands::effect::tests::a_wrong_effect_or_number_is_refused_as_vanilla_says, game::commands::tests |
| ADM-0106 | `resource_selector` command argument | reports/registries.json (command_argument_type) | #232 | todo | | |
| ADM-0107 | `rotation` command argument | reports/registries.json (command_argument_type) | #232 | done |  | `game::commands::tests::rotate_turns_a_player_to_the_angles_given`, `game::commands::tests::rotate_refuses_what_it_cannot_read_or_find` |
| ADM-0108 | `score_holder` command argument | reports/registries.json (command_argument_type) | #232 | done | #1056 | `game::commands::scoreboard::players::tests::holders_are_named_as_in_vanilla` |
| ADM-0109 | `scoreboard_slot` command argument | reports/registries.json (command_argument_type) | #232 | done | | |
| ADM-0110 | `slot_source` command argument | reports/registries.json (command_argument_type) | #232 | todo | | |
| ADM-0111 | `style` command argument | reports/registries.json (command_argument_type) | #232 | done | #1121 | `game::commands::scoreboard::tests::a_number_format_is_sent_and_kept` |
| ADM-0112 | `swing_animation` command argument | reports/registries.json (command_argument_type) | #232 | todo | | |
| ADM-0113 | `swizzle` command argument | reports/registries.json (command_argument_type) | #232 | done |  | `game::commands::execute::steps_tests::align_floors_the_axes_named` |
| ADM-0114 | `team` command argument | reports/registries.json (command_argument_type) | #232 | todo | | |
| ADM-0115 | `team_color` command argument | reports/registries.json (command_argument_type) | #232 | todo | | |
| ADM-0116 | `template_mirror` command argument | reports/registries.json (command_argument_type) | #232 | todo | | |
| ADM-0117 | `template_rotation` command argument | reports/registries.json (command_argument_type) | #232 | todo | | |
| ADM-0118 | `time` command argument | reports/registries.json (command_argument_type) | #232 | done | #662 | `game::commands::time::tests::a_time_is_read_as_ticks` |
| ADM-0119 | `uuid` command argument | reports/registries.json (command_argument_type) | #232 | todo | | |
| ADM-0120 | `vec2` command argument | reports/registries.json (command_argument_type) | #232 | done |  | `command::argument::tests::coordinates_are_read_and_placed_as_by_vanilla` |
| ADM-0121 | `vec3` command argument | reports/registries.json (command_argument_type) | #232 | done |  | `game::commands::tests::local_coordinates_are_those_of_vanilla`, `game::commands::tests::rotate_refuses_what_it_cannot_read_or_find` |
| ADM-0122 | `word` command argument | reports/registries.json (command_argument_type) | #232 | done |  | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0123 | Incoming RPC method `allowlist` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0124 | Incoming RPC method `allowlist/add` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0125 | Incoming RPC method `allowlist/clear` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0126 | Incoming RPC method `allowlist/remove` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0127 | Incoming RPC method `allowlist/set` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0128 | Incoming RPC method `bans` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0129 | Incoming RPC method `bans/add` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0130 | Incoming RPC method `bans/clear` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0131 | Incoming RPC method `bans/remove` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0132 | Incoming RPC method `bans/set` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0133 | Incoming RPC method `gamerules` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0134 | Incoming RPC method `gamerules/update` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0135 | Incoming RPC method `ip_bans` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0136 | Incoming RPC method `ip_bans/add` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0137 | Incoming RPC method `ip_bans/clear` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0138 | Incoming RPC method `ip_bans/remove` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0139 | Incoming RPC method `ip_bans/set` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0140 | Incoming RPC method `operators` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0141 | Incoming RPC method `operators/add` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0142 | Incoming RPC method `operators/clear` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0143 | Incoming RPC method `operators/remove` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0144 | Incoming RPC method `operators/set` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0145 | Incoming RPC method `players` | reports/registries.json (incoming_rpc_methods) | #261 | todo | | |
| ADM-0146 | Incoming RPC method `players/kick` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0147 | Incoming RPC method `rpc.discover` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0148 | Incoming RPC method `server/save` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0149 | Incoming RPC method `server/status` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0150 | Incoming RPC method `server/stop` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0151 | Incoming RPC method `server/system_message` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0152 | Incoming RPC method `serversettings/accept_transfers` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0153 | Incoming RPC method `serversettings/accept_transfers/set` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0154 | Incoming RPC method `serversettings/allow_flight` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0155 | Incoming RPC method `serversettings/allow_flight/set` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0156 | Incoming RPC method `serversettings/autosave` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0157 | Incoming RPC method `serversettings/autosave/set` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0158 | Incoming RPC method `serversettings/difficulty` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0159 | Incoming RPC method `serversettings/difficulty/set` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0160 | Incoming RPC method `serversettings/enforce_allowlist` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0161 | Incoming RPC method `serversettings/enforce_allowlist/set` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0162 | Incoming RPC method `serversettings/entity_broadcast_range` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0163 | Incoming RPC method `serversettings/entity_broadcast_range/set` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0164 | Incoming RPC method `serversettings/force_game_mode` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0165 | Incoming RPC method `serversettings/force_game_mode/set` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0166 | Incoming RPC method `serversettings/game_mode` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0167 | Incoming RPC method `serversettings/game_mode/set` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0168 | Incoming RPC method `serversettings/hide_online_players` | reports/registries.json (incoming_rpc_methods) | #262 | todo | | |
| ADM-0169 | Incoming RPC method `serversettings/hide_online_players/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0170 | Incoming RPC method `serversettings/max_players` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0171 | Incoming RPC method `serversettings/max_players/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0172 | Incoming RPC method `serversettings/motd` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0173 | Incoming RPC method `serversettings/motd/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0174 | Incoming RPC method `serversettings/operator_user_permission_level` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0175 | Incoming RPC method `serversettings/operator_user_permission_level/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0176 | Incoming RPC method `serversettings/pause_when_empty_seconds` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0177 | Incoming RPC method `serversettings/pause_when_empty_seconds/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0178 | Incoming RPC method `serversettings/player_idle_timeout` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0179 | Incoming RPC method `serversettings/player_idle_timeout/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0180 | Incoming RPC method `serversettings/simulation_distance` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0181 | Incoming RPC method `serversettings/simulation_distance/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0182 | Incoming RPC method `serversettings/spawn_protection_radius` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0183 | Incoming RPC method `serversettings/spawn_protection_radius/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0184 | Incoming RPC method `serversettings/status_heartbeat_interval` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0185 | Incoming RPC method `serversettings/status_heartbeat_interval/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0186 | Incoming RPC method `serversettings/status_replies` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0187 | Incoming RPC method `serversettings/status_replies/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0188 | Incoming RPC method `serversettings/use_allowlist` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0189 | Incoming RPC method `serversettings/use_allowlist/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0190 | Incoming RPC method `serversettings/view_distance` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0191 | Incoming RPC method `serversettings/view_distance/set` | reports/registries.json (incoming_rpc_methods) | #263 | todo | | |
| ADM-0192 | RPC notification `notification/allowlist/added` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0193 | RPC notification `notification/allowlist/removed` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0194 | RPC notification `notification/bans/added` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0195 | RPC notification `notification/bans/removed` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0196 | RPC notification `notification/gamerules/updated` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0197 | RPC notification `notification/ip_bans/added` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0198 | RPC notification `notification/ip_bans/removed` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0199 | RPC notification `notification/operators/added` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0200 | RPC notification `notification/operators/removed` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0201 | RPC notification `notification/players/joined` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0202 | RPC notification `notification/players/left` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0203 | RPC notification `notification/server/activity` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0204 | RPC notification `notification/server/saved` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0205 | RPC notification `notification/server/saving` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0206 | RPC notification `notification/server/started` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0207 | RPC notification `notification/server/status` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0208 | RPC notification `notification/server/stopping` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0209 | RPC notification `notification/world/upgrade_failed` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0210 | RPC notification `notification/world/upgrade_finished` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0211 | RPC notification `notification/world/upgrade_progress` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0212 | RPC notification `notification/world/upgrade_started` | reports/registries.json (outgoing_rpc_methods) | #264 | todo | | |
| ADM-0213 | Permission check `always_pass` | reports/registries.json (permission_check_type) | #248 | todo | | |
| ADM-0214 | Permission check `require` | reports/registries.json (permission_check_type) | #248 | todo | | |
| ADM-0215 | Permission type `atom` | reports/registries.json (permission_type) | #248 | todo | | |
| ADM-0216 | Permission type `command_level` | reports/registries.json (permission_type) | #248 | todo | | |
| ADM-0217 | Command suggestion `ask_server` | reports/registries.json (command_suggestion_type) | #232 | done |  | `command::parsing_suggestions_and_packets_match_vanilla`, `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla` |
| ADM-0218 | Command suggestion `available_sounds` | reports/registries.json (command_suggestion_type) | #232 | done |  | `command::parsing_suggestions_and_packets_match_vanilla`, `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla` |
| ADM-0219 | Command suggestion `literal` | reports/registries.json (command_suggestion_type) | #232 | todo | | |
| ADM-0220 | Command suggestion `post_effects` | reports/registries.json (command_suggestion_type) | #232 | todo | | |
| ADM-0221 | Command suggestion `summonable_entities` | reports/registries.json (command_suggestion_type) | #232 | done | | `the_packets_are_those_of_vanilla` |
| ADM-0222 | `/advancement` command | reports/commands.json | #253 | wip | #1343 | `game::advancement_screen::command_tests::a_grant_shows_the_tree_tells_the_chat_and_goes_to_the_file`, `game::advancement_screen::command_tests::a_revoke_takes_it_out_of_view_and_out_of_the_file`, `game::advancement_screen::command_tests::a_player_in_the_nether_is_given_it_too` (lacks: recipe advancements and those of data packs by name) |
| ADM-0223 | `/attribute` command | reports/commands.json | #253 | wip | #893 | `game::commands::attribute::tests::the_base_of_a_player_is_read_written_and_reset`, `game::commands::attribute::tests::modifiers_are_added_once_read_and_removed`, `game::commands::attribute::tests::a_creature_is_changed_and_those_who_see_it_are_told` (lacks: identifiers of modifiers are not suggested; the reach of buckets does not follow block_interaction_range; of a creature only max_health and movement_speed act) |
| ADM-0224 | `/ban` command | reports/commands.json | #253 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0225 | `/ban-ip` command | reports/commands.json | #253 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0226 | `/banlist` command | reports/commands.json | #253 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0227 | `/bossbar` command | reports/commands.json | #253 | todo | | |
| ADM-0228 | `/clear` command | reports/commands.json | #253 | wip | | `game::commands::clear::tests::everything_goes_without_a_filter`, `command::item::tests::filters_of_items_are_read_and_completed_as_vanilla_does` (lacks: the components of a filter, between brackets, are refused) |
| ADM-0229 | `/clone` command | reports/commands.json | #253 | wip | | `game::commands::clone::tests::a_box_is_cloned_from_a_dimension_to_another`, `game::commands::clone::tests::a_box_is_copied_whatever_the_order_of_its_corners` (lacks: the data of a block in a filter; a copied block entity is only sent to clients with its chunk) |
| ADM-0230 | `/compute` command | reports/commands.json | #253 | todo | | |
| ADM-0231 | `/damage` command | reports/commands.json | #253 | wip | #880 | `game::commands::damage::tests::a_player_is_hurt_by_the_amount_of_the_type`, `game::commands::damage::tests::what_cannot_be_hurt_is_said_to_be_invulnerable`, `game::commands::damage::tests::the_entities_of_the_source_are_the_cause_and_the_direct_one` (lacks: items on the ground are not hurt; creatures have no armor) |
| ADM-0232 | `/data` command | reports/commands.json | #253 | wip | | `game::commands::data::tests` (lacks: `modify compute`) |
| ADM-0233 | `/datapack` command | reports/commands.json | #253 | todo | | |
| ADM-0234 | `/debug` command | reports/commands.json | #253 | todo | | |
| ADM-0235 | `/defaultgamemode` command | reports/commands.json | #253 | done | #638 | `players::tests::admin::server_settings_apply_at_once_and_save_all_writes_them`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0236 | `/deop` command | reports/commands.json | #253 | done | #626 | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once`, `game::commands::tests::the_list_commands_complete_their_names` |
| ADM-0237 | `/dialog` command | reports/commands.json | #253 | todo | | |
| ADM-0238 | `/difficulty` command | reports/commands.json | #253 | done | #638 | `players::tests::admin::server_settings_apply_at_once_and_save_all_writes_them`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0239 | `/effect` command | reports/commands.json | #253 | done | #645 | `game::commands::effect::tests::give_computes_the_duration_and_the_particles_of_each_form`, `game::commands::effect::tests::give_and_clear_count_the_targets_they_change`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0240 | `/enchant` command | reports/commands.json | #253 | done | #850 | `game::commands::enchant::tests::an_enchantment_is_put_on_the_held_item` |
| ADM-0241 | `/execute` command | reports/commands.json | #253 | wip | | `game::commands::elsewhere_tests::after_execute_in_a_command_acts_in_that_dimension`, `game::commands::execute::tests::as_changes_who_runs_and_not_from_where`, `game::commands::execute::condition::tests::each_condition_passes_or_fails_and_keeps_or_drops_the_source` (lacks: `on`, `store` into a bossbar, `summon`, `positioned over`; the conditions `predicate`, `function`, `stopwatch`, `items`, `slots`) |
| ADM-0242 | `/experience` command | reports/commands.json | #253 | done | | `game::commands::experience::tests::points_are_given_and_taken_across_levels`, `game::commands::experience::tests::levels_are_added_and_below_zero_everything_goes`, `game::commands::experience::tests::several_players_are_counted_and_those_who_cannot_are_not` |
| ADM-0243 | `/fetchprofile` command | reports/commands.json | #253 | todo | | |
| ADM-0244 | `/fill` command | reports/commands.json | #253 | wip | | `game::commands::fill::tests::a_box_is_filled_whatever_the_order_of_its_corners`, `command::block::tests::filters_are_read_and_completed_as_vanilla_does` (lacks: the data of some block entities is refused; a chunk which is not loaded between the two corners is left as it is) |
| ADM-0245 | `/fillbiome` command | reports/commands.json | #254 | todo | | |
| ADM-0246 | `/forceload` command | reports/commands.json | #254 | done | | `game::commands::forceload_tests::chunks_are_forced_listed_and_released_in_their_dimension`, `players::tests::forced_chunks_are_saved_and_forced_again` |
| ADM-0247 | `/function` command | reports/commands.json | #254 | todo | | |
| ADM-0248 | `/gamemode` command | reports/commands.json | #254 | wip | #638 | `game::commands::tests::gamemode_changes_the_mode_and_says_so`, `game::commands::tests::the_packets_are_those_of_vanilla` (lacks: the target is told whatever `send_command_feedback` says, ADM-0438) |
| ADM-0249 | `/gamerule` command | reports/commands.json | #254 | done | #698 | game::commands::gamerule::tests::a_rule_is_queried_and_set_under_both_names |
| ADM-0250 | `/give` command | reports/commands.json | #254 | wip | #638 | `game::commands::tests::give_fills_the_inventory_and_shows_a_copy_for_one_tick`, `game::commands::tests::the_packets_are_those_of_vanilla` (some components of an item are not read, #300) |
| ADM-0251 | `/help` command | reports/commands.json | #254 | done | #638 | `game::commands::tests::help_lists_the_commands_and_their_usage`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0252 | `/item` command | reports/commands.json | #254 | todo | | |
| ADM-0253 | `/jfr` command | reports/commands.json | #254 | todo | | |
| ADM-0254 | `/kick` command | reports/commands.json | #254 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0255 | `/kill` command | reports/commands.json | #254 | done | #638, #959 | game::commands::tests::kill_takes_players_and_items, game::commands::selector::every_entity_tests::every_kind_is_teleported_turned_and_killed |
| ADM-0256 | `/list` command | reports/commands.json | #254 | done | #638 | `game::commands::tests::list_names_the_players`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0257 | `/locate` command | reports/commands.json | #254 | wip | #785, #807, #1168 | `players::tests::a_search_of_the_nether_finds_a_fortress`, `game::commands::elsewhere_tests::a_search_is_made_in_the_dimension_of_its_source`, `game::commands::tests::locate_leaves_the_search_and_answers_once_it_is_over`, `game::commands::tests::locate_bounds_the_searches_which_wait_and_refuses_unknown_biomes`, `chunks::tests::a_located_biome_is_the_one_the_chunk_is_generated_with`, `game::commands::tests::locate_of_a_structure_answers_without_a_height`, `generation::structures::tests::a_located_structure_is_started_by_the_chunk_it_is_in`, `game::commands::tests::locate_of_a_point_of_interest_tells_its_column`, `loaded_chunks::poi::tests::a_search_of_locate_takes_the_closest_of_the_loaded_and_the_stored`, `generation::structures::tests::a_stronghold_is_located_by_its_rings` (lacks: the distance for `execute store`) |
| ADM-0258 | `/loot` command | reports/commands.json | #254 | todo | | |
| ADM-0259 | `/me` command | reports/commands.json | #254 | wip | #638 | `game::commands::tests::me_and_msg_send_what_vanilla_sends`, `game::commands::tests::the_packets_are_those_of_vanilla` (lacks: selectors in the message are not replaced by names, ADM-0525) |
| ADM-0260 | `/msg` command | reports/commands.json | #254 | wip | #638 | `game::commands::tests::me_and_msg_send_what_vanilla_sends`, `game::commands::tests::the_packets_are_those_of_vanilla` (lacks: selectors in the message are not replaced by names, ADM-0525) |
| ADM-0261 | `/op` command | reports/commands.json | #254 | done | #626 | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once`, `rcon::a_password_opens_the_console_and_never_reaches_the_log`, `game::commands::tests::the_list_commands_complete_their_names` |
| ADM-0262 | `/pardon` command | reports/commands.json | #254 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0263 | `/pardon-ip` command | reports/commands.json | #254 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0264 | `/particle` command | reports/commands.json | #254 | done | #872 | `game::commands::particle::tests::every_number_of_the_line_is_in_the_packet`, `game::commands::particle::tests::only_those_near_enough_are_shown_and_counted`, `game::commands::particle::tests::the_data_of_each_kind_is_written_and_read_back` |
| ADM-0265 | `/perf` command | reports/commands.json | #254 | todo | | |
| ADM-0266 | `/place` command | reports/commands.json | #254 | todo | | |
| ADM-0267 | `/playsound` command | reports/commands.json | #254 | done | #864 | `game::commands::sound::tests::a_sound_by_its_name_reaches_who_is_named_with_each_number`, `game::commands::sound::tests::who_is_too_far_hears_nothing_or_the_least_volume_from_their_side` |
| ADM-0268 | `/posteffect` command | reports/commands.json | #254 | todo | | |
| ADM-0269 | `/publish` command | reports/commands.json | #255 | todo | | |
| ADM-0270 | `/random` command | reports/commands.json | #255 | done | #755 | `game::commands::tests::a_random_sequence_gives_its_draws_and_starts_again_when_reset`, `game::commands::tests::a_draw_has_the_random_sequences_saved`, `game::commands::tests::a_random_range_is_checked`, `game::commands::tests::a_roll_is_told_to_everyone_and_sequences_are_for_operators` |
| ADM-0271 | `/recipe` command | reports/commands.json | #255 | done | #1000 | `game::commands::recipe::tests::every_recipe_goes_to_every_player` |
| ADM-0272 | `/reload` command | reports/commands.json | #255 | todo | | |
| ADM-0273 | `/return` command | reports/commands.json | #255 | todo | | |
| ADM-0274 | `/ride` command | reports/commands.json | #255 | todo | | |
| ADM-0275 | `/rotate` command | reports/commands.json | #255 | done | #767 | `game::commands::tests::rotate_turns_a_player_to_the_angles_given`, `game::commands::tests::rotate_faces_a_point_or_an_entity`, `game::commands::tests::rotate_turns_an_item`, `game::commands::tests::rotate_refuses_what_it_cannot_read_or_find`, `game::commands::tests::teleport_and_rotate_move_creatures` |
| ADM-0276 | `/save-all` command | reports/commands.json | #255 | done | #638 | `players::tests::admin::server_settings_apply_at_once_and_save_all_writes_them`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0277 | `/save-off` command | reports/commands.json | #255 | done | #750 | `game::commands::tests::save_off_and_save_on_are_refused_when_already_so`, `players::tests::save::save_off::chunks_changed_while_saving_is_off_stay_in_memory`, `players::tests::save::save_off::save_all_writes_while_saving_is_off`, `players::tests::save::save_off::the_autosave_still_writes_the_players_and_the_server_data`, `players::tests::save::save_off::a_stop_with_saving_off_writes_everything` |
| ADM-0278 | `/save-on` command | reports/commands.json | #255 | done | #750 | `game::commands::tests::save_off_and_save_on_are_refused_when_already_so`, `players::tests::save::save_off::chunks_changed_while_saving_is_off_stay_in_memory`, `players::tests::save::save_off::save_all_writes_while_saving_is_off`, `players::tests::save::save_off::the_autosave_still_writes_the_players_and_the_server_data`, `players::tests::save::save_off::a_stop_with_saving_off_writes_everything` |
| ADM-0279 | `/say` command | reports/commands.json | #255 | wip | #638 | `game::commands::tests::say_and_stop_reach_who_vanilla_sends_them_to`, `game::commands::tests::the_packets_are_those_of_vanilla` (lacks: selectors in the message are not replaced by names, ADM-0525) |
| ADM-0280 | `/schedule` command | reports/commands.json | #255 | todo | | |
| ADM-0281 | `/scoreboard` command | reports/commands.json | #255 | wip |  | `game::scoreboard::tests::objectives_are_added_listed_and_removed`, `game::commands::scoreboard::players::tests::scores_are_set_added_taken_and_read` (lacks: stat and team criteria) |
| ADM-0282 | `/seed` command | reports/commands.json | #255 | done | #638 | `game::commands::tests::the_seed_can_be_copied_and_hardcore_stays_hard`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0283 | `/setblock` command | reports/commands.json | #255 | wip | | `game::commands::setblock::tests::a_block_is_written_where_it_was_asked_for`, `game::commands::setblock::tests::a_block_takes_its_shape_from_those_around_and_keeps_what_was_given`, `command::block::tests::blocks_are_read_and_completed_as_vanilla_does`, `game::commands::setblock::data_tests::a_chest_takes_its_items_name_and_lock` (lacks: the data of some block entities is refused: command and structure blocks, jigsaws, beehives, decorated pots, lecterns, skulls, suspicious blocks, beacons, conduits) |
| ADM-0284 | `/setidletimeout` command | reports/commands.json | #255 | done | #638 | `players::tests::admin::server_settings_apply_at_once_and_save_all_writes_them`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0285 | `/setworldspawn` command | reports/commands.json | #255 | wip | | `game::commands::spawn::tests::every_player_is_told_of_a_new_world_spawn_once`, `players::tests::admin::a_new_world_spawn_is_where_the_next_player_begins_and_is_saved` (lacks: a world spawn outside the world border is not moved to the border's center) |
| ADM-0286 | `/spawnpoint` command | reports/commands.json | #255 | done | | `game::commands::spawn::tests::a_point_is_set_where_asked_and_holds_without_a_bed` |
| ADM-0287 | `/spectate` command | reports/commands.json | #255 | todo | | |
| ADM-0288 | `/spreadplayers` command | reports/commands.json | #255 | todo | | |
| ADM-0289 | `/stop` command | reports/commands.json | #255 | done | #638 | `game::commands::tests::say_and_stop_reach_who_vanilla_sends_them_to`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0290 | `/stopsound` command | reports/commands.json | #255 | done | #864 | `game::commands::sound::tests::stopsound_says_what_to_stop` |
| ADM-0291 | `/stopwatch` command | reports/commands.json | #255 | todo | | |
| ADM-0292 | `/summon` command | reports/commands.json | #256 | wip |  | `game::mobs::tests::summon_takes_data_and_refuses_what_it_cannot_make` (lacks: passengers and some kinds of entity are refused) |
| ADM-0293 | `/swing` command | reports/commands.json | #256 | todo | | |
| ADM-0294 | `/tag` command | reports/commands.json | #256 | wip | #909 | `game::commands::tag::tests::tags_are_added_listed_and_removed_on_players_and_creatures`, `game::commands::tag::tests::a_selector_asks_for_a_tag_for_its_absence_or_for_none` (lacks: `remove` does not suggest the tags of its targets) |
| ADM-0295 | `/team` command | reports/commands.json | #256 | todo | | |
| ADM-0296 | `/teammsg` command | reports/commands.json | #256 | todo | | |
| ADM-0297 | `/teleport` command | reports/commands.json | #256 | done | #772 | `game::commands::tests::teleport_moves_a_player_and_tells_them_what_is_relative`, `game::commands::tests::teleport_takes_players_and_items_to_one_another`, `game::commands::tests::teleport_refuses_where_nothing_can_be_and_who_is_not_there`, `game::commands::tests::teleport_and_rotate_move_creatures` |
| ADM-0298 | `/tell` command | reports/commands.json | #256 | wip |  | `game::commands::tests::me_and_msg_send_what_vanilla_sends` (lacks: selectors in the message are not replaced by names) |
| ADM-0299 | `/tellraw` command | reports/commands.json | #256 | done | #858 | `game::commands::title::tests::tellraw_says_nothing_to_who_runs_it`, `game::commands::title::tests::a_score_is_empty_wherever_it_stands` |
| ADM-0300 | `/test` command | reports/commands.json | #256 | todo | | |
| ADM-0301 | `/tick` command | reports/commands.json | #256 | wip | | `game::commands::tick_tests::a_sprint_runs_its_ticks_without_waiting_and_reports`, `game::commands::tick_tests::query_says_how_the_ticks_go` (lacks: freeze, unfreeze and step) |
| ADM-0302 | `/time` command | reports/commands.json | #256 | done | #662 | `game::commands::time::tests::each_form_changes_the_clock_and_answers_as_vanilla`, `game::commands::time::tests::queries_read_the_clock_and_its_timelines` |
| ADM-0303 | `/title` command | reports/commands.json | #256 | done | #858 | `game::commands::title::tests::each_part_of_a_title_reaches_its_targets_only`, `game::commands::title::tests::level_2_is_needed_and_the_other_operators_are_told` |
| ADM-0304 | `/tm` command | reports/commands.json | #256 | todo | | |
| ADM-0305 | `/tp` command | reports/commands.json | #256 | done | #772 | `game::commands::tests::the_packets_are_those_of_vanilla`, `game::commands::tests::teleport_moves_a_player_and_tells_them_what_is_relative`, `game::commands::tests::teleport_takes_players_and_items_to_one_another` |
| ADM-0306 | `/transfer` command | reports/commands.json | #256 | todo | | |
| ADM-0307 | `/trigger` command | reports/commands.json | #256 | done | #1061 | `game::commands::trigger::tests::a_trigger_works_once_each_time_it_is_enabled` |
| ADM-0308 | `/unpublish` command | reports/commands.json | #256 | todo | | |
| ADM-0309 | `/version` command | reports/commands.json | #256 | todo | | |
| ADM-0310 | `/w` command | reports/commands.json | #256 | wip |  | `game::commands::tests::me_and_msg_send_what_vanilla_sends` (lacks: selectors in the message are not replaced by names) |
| ADM-0311 | `/waypoint` command | reports/commands.json | #256 | todo | | |
| ADM-0312 | `/weather` command | reports/commands.json | #256 | done | #666 | `game::commands::weather::tests::each_form_sets_the_timers_and_answers_as_vanilla` |
| ADM-0313 | `/whitelist` command | reports/commands.json | #256 | done | #626 | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once`, `rcon::a_password_opens_the_console_and_never_reaches_the_log`, `lists::tests::the_files_are_those_vanilla_writes` |
| ADM-0314 | `/worldborder` command | reports/commands.json | #256 | done | | `game::commands::tests::the_packets_are_those_of_vanilla`, `game::commands::world_border::tests::each_change_is_answered_told_to_all_and_saved` |
| ADM-0315 | `/xp` command | reports/commands.json | #256 | done | | `game::commands::tests::the_packets_are_those_of_vanilla`, `game::commands::experience::tests::points_are_given_and_taken_across_levels` |
| ADM-0316 | Difficulty and difficulty lock by packet: gamemaster permission | server/network/ServerGamePacketListenerImpl.java handleChangeDifficulty | #252 | todo | | |
| ADM-0317 | Game mode change by packet (F3 selector): permission required | server/network/ServerGamePacketListenerImpl.java handleChangeGameMode | #252 | todo | | |
| ADM-0318 | Reading/writing game rules by packet, reserved to gamemasters, announced to ops | server/network/ServerGamePacketListenerImpl.java handleSetGameRule | #252 | todo | | |
| ADM-0319 | Entity and block entity NBT query (debug) reserved to gamemasters | server/network/ServerGamePacketListenerImpl.java handleEntityTagQuery | #252 | todo | | |
| ADM-0320 | Command block editing by packet: permission, mode/conditional/auto, message if disabled | server/network/ServerGamePacketListenerImpl.java handleSetCommandBlock | #252 | todo | | |
| ADM-0321 | Minecart command block editing | server/network/ServerGamePacketListenerImpl.java handleSetCommandMinecart | #252 | todo | | |
| ADM-0322 | Structure block editing: save, load, detect size | server/network/ServerGamePacketListenerImpl.java handleSetStructureBlock | #252 | todo | | |
| ADM-0323 | Test block and test instance block editing (query, set, reset, save, export, run) | server/network/ServerGamePacketListenerImpl.java handleTestInstanceBlockAction | #252 | todo | | |
| ADM-0324 | Jigsaw block editing and generation | server/network/ServerGamePacketListenerImpl.java handleSetJigsawBlock | #252 | todo | | |
| ADM-0325 | Disconnection: yellow message broadcast and removal of the player | server/network/ServerGamePacketListenerImpl.java removePlayerFromWorld | #252 | done |  | `game::tests::the_others_learn_who_comes_and_goes` |
| ADM-0326 | Connection refusal: ban (reason and expiration), whitelist, IP ban, full server with op bypass | server/players/PlayerList.java canPlayerLogin | #252 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out`, `lists::tests::the_checks_come_in_the_order_of_vanilla` |
| ADM-0327 | System messages that can be broadcast to the team or to everyone except the team | server/players/PlayerList.java broadcastSystemToTeam | #252 | todo | | |
| ADM-0328 | Op/deop updates the client permission level (events 24 to 28) and resends the command tree | server/players/PlayerList.java sendPlayerPermissionLevel | #252 | done | #626 | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once` |
| ADM-0329 | Lists (ops, whitelist, bans) in JSON, expired entries purged, saved on every change | server/players/StoredUserList.java save | #252 | done | #626, #633 | `lists::tests::the_files_are_those_vanilla_writes`, `lists::tests::the_ban_files_are_those_vanilla_writes`, `lists::tests::an_expired_ban_is_no_ban_and_what_cannot_be_read_is_kept` |
| ADM-0330 | Ban entry: date, source, expiration and reason | server/players/BanListEntry.java hasExpired | #252 | done | #633 | `lists::tests::an_expired_ban_is_no_ban_and_what_cannot_be_read_is_kept`, `lists::tests::the_checks_come_in_the_order_of_vanilla` |
| ADM-0331 | IP ban compared with the address without the port | server/players/IpBanList.java getIpFromAddress | #252 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out` |
| ADM-0332 | Op entry: permission level and bypassesPlayerLimit | server/players/ServerOpList.java canBypassPlayerLimit | #252 | done | #626 | `lists::tests::the_files_are_those_vanilla_writes`, `lists::tests::the_checks_come_in_the_order_of_vanilla` |
| ADM-0333 | Whitelist applied to connected players (enforce-whitelist) | server/MinecraftServer.java kickUnlistedPlayers | #248 | done | #626 | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once` |
| ADM-0334 | Permissions of a profile: level of the op entry, otherwise default level | server/MinecraftServer.java getProfilePermissions | #248 | done |  | `lists::tests::an_operator_has_the_level_written_clamped_or_none` |
| ADM-0335 | Server command source with OWNER permission, positioned at spawn | server/MinecraftServer.java createCommandSourceStack | #248 | done |  | `game::commands::sound::tests::without_a_position_the_console_plays_at_the_spawn`, `game::commands::tests::say_and_stop_reach_who_vanilla_sends_them_to` |
| ADM-0336 | Spawn protection: square around spawn, inactive without any op, ops exempt | server/dedicated/DedicatedServer.java isUnderSpawnProtection | #251 | done |  | `game::breaking::tests::spawn_protection_keeps_the_block_and_says_so`, `game::place::tests::operators_alone_build_around_the_spawn` |
| ADM-0337 | Low disk space warning packet to admins | server/dedicated/DedicatedServer.java sendLowDiskSpaceWarning | #251 | done |  | `players::tests::an_autosave_on_a_low_disk_warns_the_administrators` |
| ADM-0338 | RCON disabled without a password or with an invalid port; one thread per client (deviation: once it has given the password) | server/rcon/thread/RconThread.java create | #259 | done | #441 | `a_client_runs_commands_until_the_server_stops` |
| ADM-0339 | RCON: password authentication (ID -1 on failure) | server/rcon/thread/RconClient.java run | #259 | done | #441 | `the_packets_are_answered_as_vanilla_does` |
| ADM-0340 | RCON: command executed on the server thread, response split into 4096-character fragments | server/rcon/thread/RconClient.java sendCmdResponse | #259 | done | #441 | `a_long_output_is_cut_every_4096_characters` |
| ADM-0341 | RCON: a packet with an inconsistent length or < 10 bytes closes the connection | server/rcon/thread/RconClient.java run | #259 | done | #441 | `a_packet_of_the_wrong_size_closes_as_in_vanilla` |
| ADM-0342 | RCON source at OWNER level, output captured, broadcast to ops according to broadcast-rcon-to-ops | server/rcon/RconConsoleSource.java createCommandSourceStack | #259 | done | #441 | `rcon_gets_the_output_and_operators_hear_of_it_when_asked` |
| ADM-0343 | JSON-RPC management API over WebSocket, mandatory 40-alphanumeric secret | server/jsonrpc/JsonRpc.java create | #265 | todo | | |
| ADM-0344 | Management: API key in Authorization Bearer or minecraft-v1 subprotocol with an allowed Origin, otherwise 401 | server/jsonrpc/security/AuthenticationHandler.java performSecurityChecks | #266 | todo | | |
| ADM-0345 | Management: TLS via PKCS12 keystore, password from environment variable, system property or config | server/jsonrpc/security/JsonRpcSslContextProvider.java createFrom | #266 | todo | | |
| ADM-0346 | Management: connection closed if the WebSocket handshake is not finished within 10 s | server/jsonrpc/HandshakeTimeoutHandler.java schedule | #265 | todo | | |
| ADM-0347 | JSON-RPC 2.0: requests, notifications, batches and standard error codes | server/jsonrpc/Connection.java handleJsonObject | #264 | todo | | |
| ADM-0348 | Management: methods executed on the server thread, refused before initialization with some exceptions | server/jsonrpc/Connection.java dispatchIncomingRequest | #264 | todo | | |
| ADM-0349 | Management: outgoing requests with a 5 s timeout | server/jsonrpc/Connection.java sendRequest | #265 | todo | | |
| ADM-0350 | RPC allowlist: read, set, add, remove, clear | server/jsonrpc/IncomingRpcMethods.java registerAllowListService | #265 | todo | | |
| ADM-0351 | RPC player bans: read, set, add, remove, clear | server/jsonrpc/IncomingRpcMethods.java registerBanlistService | #265 | todo | | |
| ADM-0352 | RPC IP bans: read, set, add, remove, clear | server/jsonrpc/IncomingRpcMethods.java registerIpBanlistService | #265 | todo | | |
| ADM-0353 | RPC players: list and kick with a message | server/jsonrpc/IncomingRpcMethods.java registerPlayerService | #265 | todo | | |
| ADM-0354 | RPC operators: read, set, add, remove, clear | server/jsonrpc/IncomingRpcMethods.java registerOperatorService | #265 | todo | | |
| ADM-0355 | RPC server: status, save, stop, system message | server/jsonrpc/IncomingRpcMethods.java registerServerStateService | #265 | todo | | |
| ADM-0356 | RPC settings: autosave, difficulty, allowlist, max players, pause, idle timeout | server/jsonrpc/IncomingRpcMethods.java registerServerSettingsService | #265 | todo | | |
| ADM-0357 | RPC settings: flight, motd, spawn protection, gamemode, distances, transfers, heartbeat | server/jsonrpc/IncomingRpcMethods.java registerServerSettingsService | #265 | todo | | |
| ADM-0358 | RPC settings: op level, hiding of players, status replies, entity range | server/jsonrpc/IncomingRpcMethods.java registerServerSettingsService | #265 | todo | | |
| ADM-0359 | RPC game rules: list and modify | server/jsonrpc/IncomingRpcMethods.java registerGameRuleService | #265 | todo | | |
| ADM-0360 | RPC rpc.discover: OpenRPC schema of the methods | server/jsonrpc/IncomingRpcMethods.java bootstrap | #265 | todo | | |
| ADM-0361 | RPC notifications: startup, shutdown, save, players, ops, allowlist, bans, game rules | server/jsonrpc/JsonRpcNotificationService.java playerJoined | #265 | todo | | |
| ADM-0362 | Management: reconfigurable periodic status heartbeat | server/jsonrpc/ManagementServer.java scheduleHeartbeat | #265 | todo | | |
| ADM-0363 | Activity notification (login) limited to one per 30 s | server/notifications/ServerActivityMonitor.java processWithRateLimit | #266 | todo | | |
| ADM-0364 | World upgrade progress notified, including before startup | server/notifications/NotificationManager.java worldUpgradeProgress | #266 | todo | | |
| ADM-0365 | Five hierarchical permission levels; entity selectors from gamemaster up | server/permissions/LevelBasedPermissionSet.java hasPermission | #252 | done |  | `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla`, `game::commands::tests::a_player_runs_what_their_level_allows`, `command::entity_arguments_are_read_as_vanilla_reads_them` |
| ADM-0366 | Serializable permission checks (always, requires a permission) | server/permissions/PermissionCheck.java check | #252 | todo | | |
| ADM-0367 | Union of permission sets | server/permissions/PermissionSetUnion.java hasPermission | #252 | todo | | |
| ADM-0368 | Boss bar: sending of the name, progress, style, properties, visibility deltas | server/level/ServerBossEvent.java broadcast | #251 | todo | | |
| ADM-0369 | Custom bossbar value/max and player list | server/bossevents/CustomBossEvent.java setPlayers | #248 | todo | | |
| ADM-0370 | Time freeze and stepping broadcast to clients, state sent to new players | server/ServerTickRateManager.java setFrozen | #248 | wip |  | (lacks: no freeze nor step; only the state of a new player) |
| ADM-0371 | Tick sprint: no waiting, restores the frozen state, TPS and ms/tick report | server/ServerTickRateManager.java requestGameToSprint | #248 | wip | | `game::commands::tick_tests::a_sprint_runs_its_ticks_without_waiting_and_reports` (lacks: nothing freezes, so no frozen state to restore) |
| ADM-0372 | Sampling of bytes received per tick for the debug graph | network/BandwidthDebugMonitor.java tick | #247 | todo | | |
| ADM-0373 | Identified atomic permission or command level, decodable from a simple identifier | server/permissions/Permission.java create | #252 | todo | | |
| ADM-0374 | Distinct chat permissions: send messages, send commands, receive player messages, receive system messages | server/permissions/Permissions.java CHAT_PERMISSIONS | #252 | todo | | |
| ADM-0375 | Flattened permission union, never a nested union | server/permissions/PermissionSetUnion.java ensureNoUnionsWithinUnions | #252 | todo | | |
| ADM-0376 | Out-of-range permission level clamped to the bounds 0 to 4 | server/permissions/PermissionLevel.java byId | #252 | done |  | `lists::tests::an_operator_has_the_level_written_clamped_or_none` |
| ADM-0377 | Permission predicate applied to sources (commands, selectors) | server/permissions/PermissionProviderCheck.java test | #252 | done |  | `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla`, `command::entity_arguments_are_read_as_vanilla_reads_them` |
| ADM-0378 | Management: key compared in constant time, subprotocol returned on upgrade | server/jsonrpc/security/AuthenticationHandler.java isValidApiKey | #266 | todo | | |
| ADM-0379 | Management: 401 JSON response then close; frames of an unauthenticated channel dropped | server/jsonrpc/security/AuthenticationHandler.java sendUnauthorizedResponse | #266 | todo | | |
| ADM-0380 | Management: generation of a random 40-character secret key | server/jsonrpc/security/SecurityConfig.java generateSecretKey | #266 | todo | | |
| ADM-0381 | Management: HTTP aggregation and WebSocket frames limited to 65536 bytes, path "/" | server/jsonrpc/ManagementServer.java initChannel | #265 | todo | | |
| ADM-0382 | Management: dedicated network loop, port 0 resolved to the actual port, heartbeat disabled if period ≤ 0 | server/jsonrpc/ManagementServer.java scheduleHeartbeat | #265 | todo | | |
| ADM-0383 | JSON-RPC: unreadable JSON = -32700, root neither object nor array = -32600 | server/jsonrpc/Connection.java exceptionCaught | #265 | todo | | |
| ADM-0384 | JSON-RPC: request without id = notification with no response; id string, number or null only | server/jsonrpc/Connection.java handleIncomingRequest | #265 | todo | | |
| ADM-0385 | JSON-RPC: client responses matched to server requests by id, remote errors propagated | server/jsonrpc/Connection.java handleError | #265 | todo | | |
| ADM-0386 | JSON-RPC: parameters by name or array of exactly one element; a method without parameters refuses any argument | server/jsonrpc/IncomingRpcMethod.java apply | #265 | todo | | |
| ADM-0387 | Management: world upgrade notifications (start, progress limited to 1/s, end, failure) emitted before initialization | server/jsonrpc/OutgoingRpcMethods.java OutgoingRpcMethods | #266 | todo | | |
| ADM-0388 | Management: notifications prefixed "minecraft:notification/" with positional parameters | server/jsonrpc/OutgoingRpcMethods.java OutgoingRpcMethods | #266 | todo | | |
| ADM-0389 | OpenRPC schema: types, local $ref, enums, reusable components | server/jsonrpc/api/Schema.java registerSchema | #266 | todo | | |
| ADM-0390 | rpc.discover: OpenRPC 1.3.2, API version 3.1.0, incoming and outgoing discoverable methods | server/jsonrpc/methods/DiscoveryService.java discover | #266 | todo | | |
| ADM-0391 | Every change through management logged with the connection number | server/jsonrpc/JsonRpcLogger.java log | #265 | todo | | |
| ADM-0392 | Management: player designated by UUID or name, profile resolution off the server thread | server/jsonrpc/internalapi/MinecraftPlayerListService.java getUser | #266 | todo | | |
| ADM-0393 | Management: change of the allowlist then kick of the absent players | server/jsonrpc/methods/AllowlistService.java set | #266 | todo | | |
| ADM-0394 | Management: enabling or enforcing the allowlist kicks immediately | server/jsonrpc/internalapi/MinecraftServerSettingsServiceImpl.java setUsingWhitelist | #266 | todo | | |
| ADM-0395 | Management: ban with source "Management server" by default, ISO 8601 expiration, immediate kick | server/jsonrpc/methods/BanlistService.java add | #266 | todo | | |
| ADM-0396 | Management: IP ban by address or by connected player, invalid IP ignored, all players of the address kicked | server/jsonrpc/methods/IpBanlistService.java banIp | #266 | todo | | |
| ADM-0397 | Management: setting the operators by difference, level and limit bypass per entry | server/jsonrpc/methods/OperatorService.java set | #266 | todo | | |
| ADM-0398 | Management: kick with a literal or translatable message, default message otherwise | server/jsonrpc/methods/PlayerService.java kick | #266 | todo | | |
| ADM-0399 | Management message: translatable key with parameters takes priority over the literal | server/jsonrpc/methods/Message.java asComponent | #266 | todo | | |
| ADM-0400 | Management: "not started" status before the server is ready | server/jsonrpc/methods/ServerStateService.java status | #266 | todo | | |
| ADM-0401 | Management: system message to everyone or to a list of players (empty list refused), as an overlay if chosen | server/jsonrpc/methods/ServerStateService.java systemMessage | #266 | todo | | |
| ADM-0402 | Management: silent forced save with optional flush | server/jsonrpc/methods/ServerStateService.java save | #266 | todo | | |
| ADM-0403 | Management: typed game rules (boolean or integer), announced type checked | server/jsonrpc/methods/GameRulesService.java getUntypedRule | #266 | todo | | |
| ADM-0404 | Result of a multi-target command: total of successes, singular or plural message, error if the total is zero | server/commands/CommandResponseTracker.java sendFeedback | #248 | done |  | `game::commands::result_tests::what_is_done_to_players_counts_them_or_what_they_gained`, `game::commands::title::tests::each_part_of_a_title_reaches_its_targets_only` |
| ADM-0405 | Advancement: only, from, until, through, everything modes on the tree; nonexistent criterion refused | server/commands/AdvancementCommands.java getAdvancements | #248 | done | #1343 | `game::advancement_screen::command_tests::the_modes_name_the_branch`, `game::advancement_screen::command_tests::a_criterion_is_granted_alone_and_an_unknown_one_refused`, `game::advancement_screen::command_tests::everything_granted_at_once_shows_no_toast` |
| ADM-0406 | Attribute: reading returns value × scale, duplicate or missing modifier refused | server/commands/AttributeCommand.java addModifier | #248 | done |  | `game::commands::attribute::tests::the_base_of_a_player_is_read_written_and_reset`, `game::commands::attribute::tests::modifiers_are_added_once_read_and_removed`, `game::commands::result_tests::what_is_done_to_entities_and_blocks_counts_them` |
| ADM-0407 | IP ban: address or connected player name, duplicate refused, kick of all players from the IP | server/commands/BanIpCommands.java banIpOrName | #248 | done | #633 | `players::tests::admin::kick_and_bans_put_players_out_and_keep_them_out` |
| ADM-0408 | Bossbar: any modification that changes nothing returns an error | server/commands/BossBarCommands.java setValue | #248 | todo | | |
| ADM-0409 | Clear with maximum 0: count without removal, crafting grid included | server/commands/ClearInventoryCommands.java clearInventory | #248 | done | | `game::commands::clear::tests::a_filter_chooses_and_a_count_bounds` |
| ADM-0410 | Clone: area limited by max_block_modifications, overlap forbidden except force or move | server/commands/CloneCommands.java clone | #248 | done |  | `game::commands::clone::tests::the_limit_of_blocks_bounds_the_box`, `game::commands::clone::tests::boxes_which_share_a_block_are_only_copied_by_force_or_move` |
| ADM-0411 | Clone: block entities with components, scheduled ticks copied, strict mode without neighbor updates | server/commands/CloneCommands.java clone | #248 | done |  | `game::commands::clone::tests::a_copied_container_holds_its_own_items`, `game::commands::clone::tests::the_ticks_waiting_in_the_source_are_copied`, `game::commands::clone::tests::the_neighbours_of_what_arrives_are_told_unless_strict` |
| ADM-0412 | Damage: error if the target is invulnerable to the damage | server/commands/DamageCommand.java damage | #248 | done |  | `game::commands::damage::tests::what_cannot_be_hurt_is_said_to_be_invulnerable` |
| ADM-0413 | Datapack: ordered enabling, disabling a feature pack forbidden, flags required | server/commands/DataPackCommand.java getPack | #248 | todo | | |
| ADM-0414 | Datapack create: validated and portable name, pack.mcmeta skeleton | server/commands/DataPackCommand.java createPack | #248 | todo | | |
| ADM-0415 | Deop: then kicks the players not on the allowlist | server/commands/DeOpCommands.java deopPlayers | #248 | done | #626 | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once` |
| ADM-0416 | Debug function: function trace written to a file, no recursion nor return run | server/commands/DebugCommand.java runGuarded | #249 | todo | | |
| ADM-0417 | Defaultgamemode: forced mode applied immediately to players if force-gamemode | server/commands/DefaultGameModeCommands.java setMode | #249 | done |  | `game::commands::result_tests::a_forced_game_mode_counts_those_it_changes` |
| ADM-0418 | Identical difficulty refused, change forced even if locked | server/commands/DifficultyCommand.java setDifficulty | #249 | wip |  | `game::commands::tests::a_new_difficulty_reaches_every_player_and_the_other_operators` (lacks: no test that the same difficulty is refused) |
| ADM-0419 | Effect give: default duration 30 s (instant 1 tick), -1 infinite, seconds converted to ticks | server/commands/EffectCommands.java computeDurationInTicks | #249 | done | #645 | `game::commands::effect::tests::give_computes_the_duration_and_the_particles_of_each_form` |
| ADM-0420 | Enchant: level ≤ maximum, held item compatible without conflict | server/commands/EnchantCommand.java enchant | #249 | done |  | `game::commands::enchant::tests::a_level_is_bounded_by_the_enchantment_and_zero_changes_nothing`, `game::commands::enchant::tests::neither_itself_again_nor_one_which_excludes_it`, `game::commands::enchant::tests::an_item_which_cannot_take_it_is_named` |
| ADM-0421 | Execute: derived context (as, at, positioned, rotated, facing, in, anchored, align) with a fork per target | server/commands/ExecuteCommand.java ExecuteCommand | #249 | wip | #1239, #1293 | `game::commands::execute::steps_tests::facing_entity_and_rotated_as_fork`, `game::commands::execute::tests::as_changes_who_runs_and_not_from_where`, `game::commands::elsewhere_tests::after_execute_in_a_command_acts_in_that_dimension` (lacks: in takes no End) |
| ADM-0422 | Execute on: owner, leasher, target, last attacker, origin, passengers, vehicle relations | server/commands/ExecuteCommand.java createRelationOperations | #249 | todo | | |
| ADM-0423 | Execute store: result or success to score, bossbar or NBT | server/commands/ExecuteCommand.java wrapStores | #249 | wip | #1257 | `game::commands::execute::score_tests::what_a_command_gives_back_or_whether_it_succeeded_is_stored`, `game::commands::execute::data_tests::store_writes_into_a_block_and_an_entity` (lacks: bossbar targets) |
| ADM-0424 | Execute if/unless: returns the matching count, failure without a success message | server/commands/ExecuteCommand.java createNumericConditionalHandler | #249 | done |  | `game::commands::execute::condition::tests::entities_are_counted` |
| ADM-0425 | Execute if blocks: at most 32768 blocks, comparison of state, type, components and NBT, air ignorable | server/commands/ExecuteCommand.java checkRegions | #249 | done |  | `game::commands::execute::condition::tests::two_boxes_are_compared_block_for_block`, `game::commands::execute::condition::tests::what_two_containers_hold_is_compared`, `game::commands::execute::condition::tests::no_more_than_32768_blocks_are_compared` |
| ADM-0426 | Execute if loaded: chunk in entity simulation with entities loaded | server/commands/ExecuteCommand.java isChunkLoaded | #249 | done |  | `game::commands::execute::condition::tests::each_condition_passes_or_fails_and_keeps_or_drops_the_source` |
| ADM-0427 | Execute if function: condition on the return value, evaluated in the execution queue | server/commands/ExecuteCommand.java scheduleFunctionConditionsAndTest | #249 | todo | | |
| ADM-0428 | Execute positioned over: heightmap height, unloaded chunk refused | server/commands/ExecuteCommand.java ExecuteCommand | #249 | todo | | |
| ADM-0429 | Execute summon: entity created then becomes the executor | server/commands/ExecuteCommand.java spawnEntityAndRedirect | #249 | todo | | |
| ADM-0430 | Experience set points: refused beyond the points of the current level | server/commands/ExperienceCommand.java setExperience | #249 | done | | `game::commands::experience::tests::points_are_set_within_the_level_only` |
| ADM-0431 | Fetchprofile: asynchronous resolution off the server thread, response with clickable actions | server/commands/FetchProfileCommand.java resolveName | #249 | todo | | |
| ADM-0432 | Fillbiome: limited volume, loaded chunks required, biomes resent to clients | server/commands/FillBiomeCommand.java fill | #249 | todo | | |
| ADM-0433 | Fill: volume limited by max_block_modifications, replace, keep, outline, hollow, destroy, strict modes | server/commands/FillCommand.java fillBlocks | #249 | done | | `game::commands::fill::tests::outline_and_hollow_leave_and_empty_the_inside`, `game::commands::fill::tests::keep_and_replace_choose_the_blocks`, `game::commands::fill::tests::destroy_drops_what_was_there_and_counts_what_it_broke`, `game::commands::fill::tests::the_neighbours_are_updated_once_all_is_written_unless_strict`, `game::commands::fill::tests::the_volume_is_bounded_by_the_game_rule` |
| ADM-0434 | Forceload: 256 chunks max per command, limits ±30 million | server/commands/ForceLoadCommand.java changeForceLoad | #249 | done | | `game::commands::forceload_tests::a_command_forces_256_chunks_of_the_world_at_most` |
| ADM-0435 | Function: executed at gamemaster level at most, output suppressed | server/commands/FunctionCommand.java modifySenderForExecution | #249 | todo | | |
| ADM-0436 | Function on a tag: sum of the returns; with return, the first return ends the caller | server/commands/FunctionCommand.java queueFunctions | #249 | todo | | |
| ADM-0437 | Function: macro arguments from a compound or from data, instantiation failure reported | server/commands/FunctionCommand.java instantiateAndQueueFunctions | #249 | todo | | |
| ADM-0438 | Gamemode on another player: message to the target according to send_command_feedback | server/commands/GameModeCommand.java logGamemodeChange | #249 | wip |  | `game::commands::tests::gamemode_changes_the_players_named_and_tells_them` (lacks: send_command_feedback is not read: the message is always sent) |
| ADM-0439 | Gamerule: unchanged value = error, numeric return depending on the rule | server/commands/GameRuleCommand.java setRule | #249 | done | #698, #981 | game::commands::gamerule::tests::an_unchanged_value_and_one_out_of_bounds_change_nothing, game::commands::result_tests |
| ADM-0440 | Give: at most 100 stacks, dropped surplus reserved for the recipient, fake item for the animation | server/commands/GiveCommand.java giveItem | #249 | done | #531 | `give_fills_the_inventory_and_shows_a_copy_for_one_tick`, `what_does_not_fit_falls_for_its_receiver_alone`, `give_refuses_what_it_cannot_give` |
| ADM-0441 | Help: only the commands accessible to the sender | server/commands/HelpCommand.java register | #250 | wip |  | `game::commands::tests::help_lists_the_commands_and_their_usage` (lacks: no test of help for a player who may not run every command) |
| ADM-0442 | Kick: refused if the server is not published or against the world owner | server/commands/KickCommand.java kickPlayers | #250 | todo | | |
| ADM-0443 | Locate: radii 100 (structure), 6400 (biome), 256 (POI), clickable coordinates and distance | server/commands/LocateCommand.java showLocateResult | #250 | done | #785, #807, #1168 | `game::commands::tests::locate_leaves_the_search_and_answers_once_it_is_over`, `game::commands::tests::locate_bounds_the_searches_which_wait_and_refuses_unknown_biomes`, `chunks::tests::a_located_biome_is_the_one_the_chunk_is_generated_with`, `game::commands::tests::locate_of_a_structure_answers_without_a_height`, `generation::structures::tests::a_located_structure_is_started_by_the_chunk_it_is_in`, `game::commands::tests::locate_of_a_point_of_interest_tells_its_column`, `loaded_chunks::poi::tests::a_search_of_locate_takes_the_closest_of_the_loaded_and_the_stored` |
| ADM-0444 | Loot: chest loot, fishing, death, mining sources; give, insert, replace, spawn targets | server/commands/LootCommand.java drop | #250 | todo | | |
| ADM-0445 | Place: loaded chunks required, template integrity and seed, strict mode | server/commands/PlaceCommand.java placeTemplate | #250 | todo | | |
| ADM-0446 | Playsound: out-of-range player ignored unless minimum volume, sound brought close to them | server/commands/PlaySoundCommand.java playSound | #250 | done |  | `game::commands::sound::tests::who_is_too_far_hears_nothing_or_the_least_volume_from_their_side` |
| ADM-0447 | Publish: opening to LAN refused if already published | server/commands/PublishCommand.java publish | #250 | todo | | |
| ADM-0448 | Random: range between 2 and 2^31-1 values, draw announced to everyone with roll | server/commands/RandomCommand.java randomSample | #250 | done | #755 | `game::commands::tests::a_random_range_is_checked`, `game::commands::tests::a_roll_is_told_to_everyone_and_sequences_are_for_operators` |
| ADM-0449 | Random reset: sequences reinitialized with salt, world seed and identifier | server/commands/RandomCommand.java resetSequence | #250 | done | #755 | `game::commands::tests::a_random_sequence_gives_its_draws_and_starts_again_when_reset` |
| ADM-0450 | Reload: new datapacks not disabled are enabled automatically | server/commands/ReloadCommand.java discoverNewPacks | #250 | todo | | |
| ADM-0451 | Return: value, fail, run with stop of the current function | server/commands/ReturnCommand.java createCommandNode | #250 | todo | | |
| ADM-0452 | Ride: players cannot be mounted, loops and different dimensions refused | server/commands/RideCommand.java mount | #250 | todo | | |
| ADM-0453 | Save-all: optional flush; save-off and save-on refused if already in that state | server/commands/SaveAllCommand.java saveAll | #250 | done | #750 | `players::tests::admin::server_settings_apply_at_once_and_save_all_writes_them`, `game::commands::tests::save_off_and_save_on_are_refused_when_already_so` |
| ADM-0454 | Schedule: zero time and macro function refused, replace or append, persisted | server/commands/ScheduleCommand.java schedule | #250 | todo | | |
| ADM-0455 | Scoreboard: commands that change nothing refused (display slot, trigger already enabled) | server/commands/ScoreboardCommand.java setDisplaySlot | #250 | done | #1061 | `game::commands::trigger::tests::a_trigger_works_once_each_time_it_is_enabled` |
| ADM-0456 | Serverpack: push and pop of resource packs to all connections, id derived from the URL | server/commands/ServerPackCommand.java pushPack | #250 | todo | | |
| ADM-0457 | Setblock: replace, keep, destroy, strict modes | server/commands/SetBlockCommand.java setBlock | #250 | done | | `game::commands::setblock::tests::keep_writes_only_into_air`, `game::commands::setblock::tests::replace_loses_what_a_container_held_and_destroy_lets_it_out`, `game::commands::setblock::tests::destroy_shows_the_block_breaking_and_leaves_its_fluid`, `game::commands::setblock::tests::a_strict_write_does_nothing_about_being_there`, `game::commands::setblock::tests::a_block_without_support_goes_with_its_drops_unless_the_write_is_strict`, `game::commands::setblock::tests::a_write_tells_the_neighbours_unless_it_is_strict` |
| ADM-0458 | Spawnpoint: normalized angle, forced respawn point | server/commands/SetSpawnCommand.java setSpawn | #250 | done | #834 | `game::commands::spawn::tests::angles_are_brought_within_their_range`, `game::commands::spawn::tests::a_point_is_set_where_asked_and_holds_without_a_bed` |
| ADM-0459 | Spreadplayers: iterative spreading (10000 max), max height, safe ground, teams grouped | server/commands/SpreadPlayersCommand.java spreadPositions | #250 | todo | | |
| ADM-0460 | Summon: invalid position, hostile in peaceful and duplicate UUID refused | server/commands/SummonCommand.java createEntity | #251 | done |  | `game::mobs::tests::summon_takes_data_and_refuses_what_it_cannot_make`, `game::mobs::habits::tests::no_zombie_is_summoned_in_a_peaceful_world` |
| ADM-0461 | Team: a modification that changes nothing returns an error | server/commands/TeamCommand.java setFriendlyFire | #251 | todo | | |
| ADM-0462 | Teleport: relative coordinates kept, vertical velocity cancelled, mob navigation stopped | server/commands/TeleportCommand.java performTeleport | #251 | wip | #772 | `game::commands::tests::teleport_moves_a_player_and_tells_them_what_is_relative`, `game::commands::tests::teleport_takes_players_and_items_to_one_another` (missing: nothing stops the path of a creature which is teleported) |
| ADM-0463 | Tick query: mean and P50, P95, P99 percentiles of tick durations | server/commands/TickCommand.java tickQuery | #251 | done | | `game::commands::tick_tests::query_says_how_the_ticks_go`, `tick::pace_tests::the_mean_is_of_the_ticks_which_ran` |
| ADM-0464 | Tick: freeze interrupts sprint and step; step only if frozen | server/commands/TickCommand.java setFreeze | #251 | todo | | |
| ADM-0465 | Time: named world clocks, markers, pause, speed up to 1000, dimension without a clock refused | server/commands/TimeCommand.java setTimeToTimeMarker | #251 | wip | #662 | `game::commands::time::tests::everyone_is_told_of_a_change_and_the_clocks_run_at_their_rate`, `game::commands::time::tests::what_changes_nothing_or_names_nothing_is_an_error` (missing: no test of a dimension without a clock) |
| ADM-0466 | Transfer: one or more players to a host and port, without cookies | server/commands/TransferCommand.java transfer | #251 | todo | | |
| ADM-0467 | Version: identifier, protocol, data and pack versions | server/commands/VersionCommand.java dumpVersion | #251 | todo | | |
| ADM-0468 | Waypoint: change of color or style with immediate re-tracking | server/commands/WaypointCommand.java mutateIcon | #251 | todo | | |
| ADM-0469 | Weather without duration: duration drawn from the natural distribution | server/commands/WeatherCommand.java getDuration | #251 | done | #666 | `game::commands::weather::tests::without_a_duration_one_of_the_natural_cycle_is_drawn` |
| ADM-0470 | Whitelist on, remove and reload kick those not allowed | server/commands/WhitelistCommand.java removePlayers | #251 | done | #626 | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once` |
| ADM-0471 | Worldborder: size 1 to 59999968, bounded center, transition over a duration, unchanged values refused | server/commands/WorldBorderCommand.java setSize | #251 | done | | `game::commands::world_border::tests::what_changes_nothing_or_goes_too_far_is_refused`, `game::commands::world_border::tests::a_size_reached_over_a_time_is_added_to_it` |
| ADM-0472 | Data: merge, modify (set, merge, append, insert), substring with negative indices, limited NBT depth | server/commands/data/DataCommands.java manipulateData | #251 | done | | `game::commands::data::tests::data_modify_sets_and_merges_and_makes_what_is_missing`, `game::commands::data::tests::data_modify_inserts_at_an_index`, `game::commands::data::tests::data_modify_takes_text_and_cuts_it`, `game::commands::data::tests::data_modify_keeps_what_the_file_can_read` |
| ADM-0473 | Data get: numeric return depending on the type, only one tag allowed | server/commands/data/DataCommands.java getData | #251 | done | | `game::commands::data::tests::data_get_answers_with_a_block_entity_and_what_a_path_leads_to`, `game::commands::data::tests::data_get_says_why_it_cannot_answer` |
| ADM-0474 | Data on an entity: players not modifiable, UUID preserved | server/commands/data/EntityDataAccessor.java setData | #251 | done | | `game::commands::data::tests::the_data_of_a_player_is_read_only`, `game::commands::data::tests::neither_the_kind_nor_the_uuid_of_an_entity_can_be_written` |
| ADM-0475 | Data on a block entity: full reload and update sent to clients | server/commands/data/BlockDataAccessor.java setData | #251 | wip | | `game::commands::data::tests::data_merge_puts_compounds_together`, `game::commands::data::tests::data_remove_takes_out_what_the_path_names` (lacks: block entities whose data this server does not read) |
| ADM-0476 | Persistent NBT command storage by identifier | server/commands/data/StorageDataAccessor.java setData | #251 | done | | `players::tests::the_command_storage_of_a_world_is_read_and_saved`, `game::commands::data::tests::the_storage_keeps_what_is_put_under_an_id` |
| ADM-0477 | Item: replace, cyclic fill and override on slot ranges of blocks or entities | server/commands/item/ItemCommands.java setItems | #251 | todo | | |
| ADM-0478 | Item modify: loot modifier applied then quantity clamped to the max stack | server/commands/item/ItemCommands.java applyModifier | #251 | todo | | |
| ADM-0479 | Command execution bounded by chain length and number of forks (game rules) | commands/Commands.java executeCommandInContext | #246 | wip |  | `game::commands::execute::tests::a_line_which_would_make_too_many_sources_stops_in_silence` (lacks: the two limits are fixed, the game rules are not read; execute only) |
| ADM-0480 | Syntax error displayed with 10 characters of clickable context and the position | commands/Commands.java finishParsing | #246 | done | #429 | `command::parsing_suggestions_and_packets_match_vanilla` |
| ADM-0481 | Unexpected exception: "command.failed" with detail on hover | commands/Commands.java performCommand | #246 | todo | | |
| ADM-0482 | Commands depending on the server type: dedicated, integrated, debug | commands/Commands.java createVanilla | #246 | todo | | |
| ADM-0483 | Command feedback broadcast in gray italics to operators (send_command_feedback) and to the console (log_admin_commands) | commands/CommandSourceStack.java broadcastToAdmins | #246 | wip |  | `game::commands::tests::rcon_gets_the_output_and_operators_hear_of_it_when_asked` (lacks: send_command_feedback and log_admin_commands are not read) |
| ADM-0484 | Silent source: neither feedback nor broadcast | commands/CommandSourceStack.java sendSuccess | #246 | todo | | |
| ADM-0485 | Dimension change of a source: horizontal coordinates scaled | commands/CommandSourceStack.java withLevel | #246 | done | #1239 | `game::travel::tests::the_position_follows_the_scale_of_the_dimensions` |
| ADM-0486 | Commands with no permission required: help, list, me, msg, teammsg, trigger | server/commands/HelpCommand.java register | #250 | wip |  | `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla` (lacks: /teammsg) |
| ADM-0487 | Random: draw open to everyone, named sequence and reset reserved to level 2 | server/commands/RandomCommand.java register | #250 | done | #755 | `game::commands::tests::a_roll_is_told_to_everyone_and_sequences_are_for_operators`, `game::commands::tests::the_packets_are_those_of_vanilla` |
| ADM-0488 | Level 2 (gamemaster) by default for world, entity and data commands | server/commands/TimeCommand.java register | #251 | wip |  | `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla` (lacks: the commands which are not there yet) |
| ADM-0489 | Level 3: ban, banlist, ban-ip, pardon, op, deop, kick, whitelist, setidletimeout, transfer, tick, debug | server/commands/KickCommand.java register | #250 | wip | #1353 | `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla` (lacks: /transfer is not there) |
| ADM-0490 | Level 4: stop, save-all, save-off, save-on, perf, publish, unpublish, jfr, datapack create | server/commands/StopCommand.java register | #250 | wip |  | `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla` (lacks: /publish, /unpublish, /perf, /jfr and datapack create are not there) |
| ADM-0491 | Seed and version: level 2 required on a dedicated server, free in singleplayer | server/commands/SeedCommand.java register | #250 | wip |  | `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla` (lacks: /version) |
| ADM-0492 | Return value of a command usable by execute store: target count, score or measurement | server/commands/TeleportCommand.java register | #251 | done | #981 | `game::commands::result_tests::what_is_set_gives_back_the_value` |
| ADM-0493 | Selectors @p @a @r @s @e @n: limit, order, implicit type and filtering of dead entities specific to each | commands/arguments/selector/EntitySelectorParser.java parseSelector | #228 | done |  | `game::commands::tests::selectors_find_the_players_vanilla_finds`, `game::commands::selector::every_entity_tests::the_arbitrary_order_is_that_in_which_they_came` |
| ADM-0494 | Target without @: UUID (any entity) or player name of 16 characters max | commands/arguments/selector/EntitySelectorParser.java parseNameOrUUID | #228 | done |  | `command::entity_arguments_are_read_as_vanilla_reads_them`, `game::commands::selector::every_entity_tests::a_uuid_names_an_entity_until_it_is_gone` |
| ADM-0495 | Selectors refused when the parsing source does not allow them | commands/arguments/selector/EntitySelectorParser.java parse | #228 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them` |
| ADM-0496 | Options in brackets: comma-separated key=value, spaces tolerated, end and missing-value errors | commands/arguments/selector/EntitySelectorParser.java parseOptions | #228 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them` |
| ADM-0497 | dx/dy/dz: box extended by one block on the positive side, negative components allowed | commands/arguments/selector/EntitySelectorParser.java createAabb | #228 | done | #500 | `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0498 | distance with a maximum without dx/dy/dz: enclosing search box derived | commands/arguments/selector/EntitySelectorParser.java getSelector | #228 | done | #500 | `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0499 | x/y/z individually replace the components of the origin position | commands/arguments/selector/EntitySelectorParser.java getSelector | #228 | done | #500 | `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0500 | x_rotation/y_rotation: normalized angles, range can cross ±180 | commands/arguments/selector/EntitySelectorParser.java createRotationPredicate | #228 | done | #500 | `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0501 | Selectors subject to the dedicated permission COMMANDS_ENTITY_SELECTORS | commands/arguments/selector/EntitySelector.java checkPermissions | #228 | done |  | `command::entity_arguments_are_read_as_vanilla_reads_them` |
| ADM-0502 | Search limited to the current world if position, distance or volume, otherwise all worlds | commands/arguments/selector/EntitySelector.java findEntities | #228 | done |  | `game::commands::elsewhere_tests::selectors_without_a_position_find_players_in_every_dimension`, `game::commands::elsewhere_tests::selectors_find_entities_in_every_dimension_and_act_where_they_are`  |
| ADM-0503 | Without sorting, the search stops as soon as the limit is reached; with sorting, collect everything then truncate | commands/arguments/selector/EntitySelector.java getResultLimit | #228 | done |  | `game::commands::selector::every_entity_tests::the_arbitrary_order_is_that_in_which_they_came`, `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0504 | distance compared squared and box/hitbox intersection for the volume | commands/arguments/selector/EntitySelector.java getPredicate | #228 | done |  | `game::commands::selector::every_entity_tests::every_kind_is_found_by_its_type_name_tag_and_distance`, `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0505 | Entity types disabled by feature flags excluded from results | commands/arguments/selector/EntitySelector.java getPredicate | #228 | todo | | |
| ADM-0506 | Direct lookup by name or UUID without running the predicates | commands/arguments/selector/EntitySelector.java findPlayers | #228 | done | #500 | `game::commands::tests::selectors_find_the_players_vanilla_finds`, `game::commands::tests::selectors_name_the_players_vanilla_names` |
| ADM-0507 | name option (invertible, equality or multiple inequalities) | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #228 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them`, `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0508 | distance option: non-negative range | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #228 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them`, `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0509 | level option: non-negative range, restricted to players | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #228 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them`, `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0510 | limit option: at least 1, forbidden on @s and only once | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #228 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them`, `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0511 | sort option: nearest, furthest, random, arbitrary, forbidden on @s | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #228 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them`, `game::commands::tests::selectors_find_the_players_vanilla_finds`, `game::commands::tests::a_random_order_is_drawn` |
| ADM-0512 | Invertible gamemode option, restricted to players | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #229 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them`, `game::commands::tests::selectors_find_the_players_vanilla_finds` |
| ADM-0513 | Invertible team option, empty string meaning no team | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #229 | todo | | |
| ADM-0514 | type option: identifier or #tag, invertible, with repetition rules | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #229 | wip |  | `command::entity_arguments_are_read_as_vanilla_reads_them`, `game::commands::selector::every_entity_tests::every_kind_is_found_by_its_type_name_tag_and_distance` (lacks: no test of type=#tag) |
| ADM-0515 | tag option: presence, absence, and empty value for no tag | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #229 | done |  | `game::commands::tag::tests::a_selector_asks_for_a_tag_for_its_absence_or_for_none` |
| ADM-0516 | Invertible nbt option: partial match, SelectedItem added for players | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #229 | todo | | |
| ADM-0517 | scores={obj=range} option: missing objective or score excludes the entity | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #229 | done | #1096 | `game::commands::execute::score_tests::a_selector_keeps_those_whose_scores_are_in_range` |
| ADM-0518 | advancements={id=bool or id={criterion=bool}} option, players only | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #229 | todo | | |
| ADM-0519 | Invertible predicate option: loot condition evaluated on the entity | commands/arguments/selector/options/EntitySelectorOptions.java bootStrap | #229 | todo | | |
| ADM-0520 | Unknown or inapplicable option: error with the cursor put back | commands/arguments/selector/options/EntitySelectorOptions.java get | #229 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them` |
| ADM-0521 | A single positive value, or several exclusions and distinct tags, per invertible option | commands/arguments/selector/options/InvertableSetOptionState.java markParsedElement | #229 | done | #500 | `command::entity_arguments_are_read_as_vanilla_reads_them` |
| ADM-0522 | Entity/player arguments: refused if several results are possible or entities where only players are allowed | commands/arguments/EntityArgument.java parse | #227 | done |  | `command::entity_arguments_are_read_as_vanilla_reads_them` |
| ADM-0523 | Score holder: selector, UUID, online player or fake name (including the # prefix) and * wildcard | commands/arguments/ScoreHolderArgument.java parse | #227 | done | #1056 | `game::commands::scoreboard::players::tests::holders_are_named_as_in_vanilla` |
| ADM-0524 | Profile argument: name resolved through the name→UUID cache, offline players included | commands/arguments/GameProfileArgument.java parse | #227 | done |  | `lists::tests::offline_a_listed_name_is_found_in_any_case`, `lists::tests::a_name_is_that_of_who_was_seen_else_its_offline_one` |
| ADM-0525 | Command messages: 256 characters max and selectors replaced by names if allowed | commands/arguments/MessageArgument.java parseText | #227 | wip |  | (lacks: selectors are not replaced by names, no test of the 256 limit) |
| ADM-0526 | Signed command messages verified then filtered and decorated, otherwise sent as disguised messages | commands/arguments/MessageArgument.java resolveChatMessage | #227 | wip |  | `game::chat::tests::say_is_a_player_message_only_from_a_signed_command` (lacks: no text filtering) |
| ADM-0527 | Absolute and relative ~ coordinates per component | commands/arguments/coordinates/WorldCoordinates.java parseXYZ | #228 | done |  | `command::argument::tests::coordinates_are_read_and_placed_as_by_vanilla`, `game::commands::tests::local_coordinates_are_those_of_vanilla` |
| ADM-0528 | Mixing local ^ and world coordinates refused | commands/arguments/coordinates/WorldCoordinates.java parseXYZ | #228 | done |  | `command::argument::tests::coordinates_are_read_and_placed_as_by_vanilla`, `game::commands::tests::local_coordinates_are_those_of_vanilla` |
| ADM-0529 | Local ^left ^up ^forward coordinates computed from the rotation and the anchor | commands/arguments/coordinates/LocalCoordinates.java apply | #227 | done |  | `command::argument::tests::coordinates_are_read_and_placed_as_by_vanilla`, `game::commands::tests::local_coordinates_are_those_of_vanilla` |
| ADM-0530 | Integer without decimals centered on the block (+0.5) in X and Z for precise positions | commands/arguments/coordinates/WorldCoordinate.java parseDouble | #227 | done |  | `command::argument::tests::coordinates_are_read_and_placed_as_by_vanilla`, `game::commands::tests::local_coordinates_are_those_of_vanilla` |
| ADM-0531 | Block position required to be loaded, within the world bounds or within the spawning bounds | commands/arguments/coordinates/BlockPosArgument.java getLoadedBlockPos | #227 | done |  | `game::commands::execute::condition::tests::a_position_which_cannot_be_read_is_told_unless_the_line_forked`, `game::commands::spawn::tests::a_position_beyond_what_can_be_spawned_in_is_refused` |
| ADM-0532 | x z column argument | commands/arguments/coordinates/ColumnPosArgument.java getColumnPos | #227 | done | #1329 | `game::commands::forceload_tests::a_command_forces_256_chunks_of_the_world_at_most` |
| ADM-0533 | Rotation argument: yaw then pitch, absolute or relative | commands/arguments/coordinates/RotationArgument.java parse | #227 | done | #767 | `game::commands::tests::rotate_turns_a_player_to_the_angles_given`, `game::commands::tests::rotate_refuses_what_it_cannot_read_or_find` |
| ADM-0534 | Axes argument (xyz without duplicates) for alignment | commands/arguments/coordinates/SwizzleArgument.java parse | #227 | done |  | `game::commands::execute::steps_tests::align_floors_the_axes_named` |
| ADM-0535 | Function argument: identifier or #tag with unknown function or tag errors | commands/arguments/item/FunctionArgument.java parse | #228 | todo | | |
| ADM-0536 | Resource argument: refusal of non-summonable entities | commands/arguments/ResourceArgument.java getSummonableEntityType | #227 | done | | `summon_takes_data_and_refuses_what_it_cannot_make` |
| ADM-0537 | Recipe argument: refusal of special recipes that cannot be learned | commands/arguments/ResourceArgument.java getLearnableRecipe | #227 | done | #1000 | `game::commands::recipe::tests::a_recipe_which_does_not_exist_is_refused` |
| ADM-0538 | Resource selector with * and ? wildcards, minecraft namespace by default, error if no result | commands/arguments/ResourceSelectorArgument.java selectFromRegistry | #227 | todo | | |
| ADM-0539 | Durations with units d, s, t, min/max bounds and rounding to ticks | commands/arguments/TimeArgument.java parse | #227 | done | #662 | `game::commands::time::tests::a_time_is_read_as_ticks` |
| ADM-0540 | Integer and decimal range arguments (a..b) | commands/arguments/RangeArgument.java fromReader | #227 | wip |  | `command::entity_arguments_are_read_as_vanilla_reads_them` (lacks: no float_range argument; only the ranges of selectors) |
| ADM-0541 | Score operations = += -= *= /= %= < > >< with floor division and positive modulo | commands/arguments/OperationArgument.java getSimpleOperation | #227 | done | #1096 | `game::commands::scoreboard::players::tests::an_operation_combines_two_scores_as_java_does` |
| ADM-0542 | Absolute or relative angle argument, NaN and infinity refused, normalized | commands/arguments/AngleArgument.java getAngle | #227 | todo | | |
| ADM-0543 | Text component in SNBT resolved with the source and a substitute entity | commands/arguments/ComponentArgument.java getResolvedComponent | #227 | wip |  | (lacks: selector and nbt contents are not resolved) |
| ADM-0544 | Writing refused on an objective with a read-only criterion | commands/arguments/ObjectiveArgument.java getWritableObjective | #227 | done |  | `game::commands::scoreboard::players::tests::an_operation_does_not_write_what_the_game_counts` |
| ADM-0545 | Hexadecimal color with 3 or 6 digits | commands/arguments/HexColorArgument.java parse | #227 | todo | | |
| ADM-0546 | feet/eyes anchor for the origin of local coordinates and orientations | commands/arguments/EntityAnchorArgument.java apply | #227 | done |  | `game::commands::execute::steps_tests::anchored_counts_from_the_eyes_of_who_it_runs_as` |
| ADM-0547 | Execution queue without recursion: created tasks go to the front (depth-first order) | commands/execution/ExecutionContext.java pushNewCommands | #229 | todo | | |
| ADM-0548 | Command queue capped at 10 million entries, execution abandoned on overflow | commands/execution/ExecutionContext.java queueNext | #229 | todo | | |
| ADM-0549 | Command quota: each call, modifier and execution costs 1, stop logged at zero | commands/execution/ExecutionContext.java runCommandQueue | #229 | todo | | |
| ADM-0550 | Reentrant execution with a distinct frame depth, abandonment limited to that frame | commands/execution/ExecutionContext.java createTopFrame | #229 | todo | | |
| ADM-0551 | Command launched during an execution added to the current context with the same quota | commands/Commands.java executeCommandInContext | #246 | todo | | |
| ADM-0552 | Modifiers applied stage by stage to all sources, fork limit ending the line | commands/execution/tasks/BuildContexts.java execute | #229 | done | #989 | `game::commands::execute::tests::a_line_which_would_make_too_many_sources_stops_in_silence` |
| ADM-0553 | In forked mode a source in error does not interrupt the others; otherwise stop | commands/execution/tasks/BuildContexts.java execute | #229 | done | #989 | `game::commands::execute::tests::nobody_stops_the_line_and_an_error_after_a_fork_is_told_to_nobody` |
| ADM-0554 | return run: first source only, and failure of the frame if there is no source | commands/execution/tasks/BuildContexts.java execute | #229 | todo | | |
| ADM-0555 | Function call: new frame, return abandoning the remaining commands of that frame | commands/execution/tasks/CallFunction.java execute | #229 | todo | | |
| ADM-0556 | Fallthrough: failed return and abandonment of the frame | commands/execution/tasks/FallthroughTask.java execute | #229 | todo | | |
| ADM-0557 | Isolated call collecting the result without propagating return to the caller | commands/execution/tasks/IsolatedCall.java execute | #229 | todo | | |
| ADM-0558 | Long lists of sources or commands queued lazily, one at a time | commands/execution/tasks/ContinuationTask.java schedule | #229 | todo | | |
| ADM-0559 | Error of a command with a custom executor: message, tracer and failure callback | commands/execution/CustomCommandExecutor.java onError | #229 | todo | | |
| ADM-0560 | mcfunction: # comments, empty lines, continuation by \ (error at end of file) | commands/functions/CommandFunction.java fromLines | #246 | todo | | |
| ADM-0561 | mcfunction: / prefix refused with a help message, errors giving the line number | commands/functions/CommandFunction.java fromLines | #246 | todo | | |
| ADM-0562 | Command line limited to 2 million characters, including after substitution | commands/functions/CommandFunction.java checkCommandLineLength | #246 | todo | | |
| ADM-0563 | Lines starting with $: macro; the other lines stay precompiled | commands/functions/FunctionBuilder.java addMacro | #246 | todo | | |
| ADM-0564 | $(name) variables: letters, digits, _; macro without a variable or unterminated refused | commands/functions/StringTemplate.java fromString | #246 | todo | | |
| ADM-0565 | Macro instantiation: absent or missing argument refused | commands/functions/MacroFunction.java instantiate | #246 | todo | | |
| ADM-0566 | NBT values converted to text without a suffix, decimals with 15 digits at most | commands/functions/MacroFunction.java stringify | #246 | todo | | |
| ADM-0567 | LRU cache of 8 instantiations per macro function | commands/functions/MacroFunction.java instantiate | #246 | todo | | |
| ADM-0568 | Parsing error after substitution: call failed with a message | commands/functions/MacroFunction.java substituteAndParse | #246 | todo | | |
| ADM-0569 | Functions compiled on loading with a fixed permission set and registries filtered by features | server/ServerFunctionLibrary.java ServerFunctionLibrary | #248 | todo | | |
| ADM-0570 | Inline loot references and predicates of functions validated at compile time | server/ServerFunctionLibrary.java validateAll | #248 | todo | | |
| ADM-0571 | Chaining of result callbacks (success and value) for execute store and return | commands/CommandResultCallback.java chain | #246 | wip | #1090 | `game::commands::execute::score_tests::several_holders_stores_and_sources_are_all_written` (`return` is not there) |
| ADM-0572 | Parsing on a mirror tree independent of the source, then execution with the real source | commands/ParseBox.java unpack | #246 | todo | | |
| ADM-0573 | test run and runmultiple: selection by wildcards, repetitions, until-failed, rotation, tests per row, copies | gametest/framework/TestCommand.java register | #247 | todo | | |
| ADM-0574 | test runthese, runclosest, runthat, runfailed (required-only option) by radius, look direction or remembered failures | gametest/framework/TestCommand.java register | #247 | todo | | |
| ADM-0575 | test verify: 100 executions per rotation, stop at the first failure | gametest/framework/TestCommand.java verify | #247 | todo | | |
| ADM-0576 | test locate: positions of the instance blocks with clickable teleport commands and distance | gametest/framework/TestCommand.java locate | #247 | todo | | |
| ADM-0577 | test reset, clear and clearall (radius 0 to 1024) | gametest/framework/TestCommand.java clear | #247 | todo | | |
| ADM-0578 | test stop empties the ticker | gametest/framework/TestCommand.java stopTests | #247 | todo | | |
| ADM-0579 | test create: empty structure of 48 blocks max per side on a bedrock floor | gametest/framework/TestCommand.java createNewStructure | #247 | todo | | |
| ADM-0580 | test pos: coordinates relative to the targeted structure, clipboard copy and highlighting | gametest/framework/TestCommand.java showPos | #247 | todo | | |
| ADM-0581 | test export and variants reserved for the development environment | gametest/framework/TestCommand.java export | #247 | todo | | |
| ADM-0582 | Test summary: required failed, optional failed, return coordinates | gametest/framework/TestCommand.java TestSummaryDisplayer | #247 | todo | | |
| ADM-0583 | Search for test blocks: closest within 15, nearby and look direction within 250 | gametest/framework/TestFinder.java nearest | #247 | todo | | |
| ADM-0584 | Test area cleanup: stone below the ground, air above, ticks, events and entities removed | gametest/framework/StructureUtils.java clearSpaceForStructure | #247 | todo | | |
| ADM-0585 | Search for test instance blocks via POI | gametest/framework/StructureUtils.java findTestBlocks | #247 | todo | | |
| ADM-0586 | Placement of tests in a grid per dimension with spacings 5 and 6 | gametest/framework/StructureGridSpawner.java spawnStructure | #247 | todo | | |
| ADM-0587 | Batched execution: environment set up then torn down, forced chunks released, barriers removed on success | gametest/framework/GameTestRunner.java runBatch | #247 | todo | | |
| ADM-0588 | Rerun of the scheduled tests after the last batch | gametest/framework/GameTestRunner.java runScheduledRerunTests | #247 | todo | | |
| ADM-0589 | Batches grouped by environment and dimension, 50 tests at most | gametest/framework/GameTestBatchFactory.java divideIntoBatches | #246 | todo | | |
| ADM-0590 | Test ticker with deferred stop if requested during a tick | gametest/framework/GameTestTicker.java clear | #247 | todo | | |
| ADM-0591 | Test cycle: waiting for active chunks, setup ticks, maximum delay, scheduled actions | gametest/framework/GameTestInfo.java tickInternal | #246 | todo | | |
| ADM-0592 | Test success: non-player entities of the area removed | gametest/framework/GameTestInfo.java succeed | #246 | todo | | |
| ADM-0593 | Structure placed then encased, scheduled ticks and block events purged | gametest/framework/GameTestInfo.java placeStructure | #247 | todo | | |
| ADM-0594 | Test sequences: waits with an exact or minimum delay and triggered conditions | gametest/framework/GameTestSequence.java tick | #247 | todo | | |
| ADM-0595 | Flaky tests: successes required among a maximum number of attempts | gametest/framework/ReportGameListener.java testFailed | #247 | todo | | |
| ADM-0596 | Test results broadcast to all players and marked on the instance block | gametest/framework/ReportGameListener.java say | #247 | todo | | |
| ADM-0597 | Unlimited repetitions (less than 1) with optional stop on failure | gametest/framework/RetryOptions.java hasTriesLeft | #247 | todo | | |
| ADM-0598 | Block test: a single start block, success on accept, failure on fail, log on log | gametest/framework/BlockBasedTestInstance.java run | #246 | todo | | |
| ADM-0599 | Test bound to a registered function | gametest/framework/FunctionGameTestInstance.java run | #246 | todo | | |
| ADM-0600 | Test server: creative flat world without services, selection, verify or repetitions, exit code = required failures | gametest/framework/GameTestServer.java onServerExit | #247 | todo | | |
