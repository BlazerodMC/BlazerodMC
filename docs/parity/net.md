# Parity: Network

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| NET-0001 | Clientbound configuration packet `clear_dialog` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0002 | Clientbound configuration packet `code_of_conduct` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0003 | Clientbound configuration packet `commands` | reports/packets.json | #307 | done | #336 | `commands::every_argument_type_matches_vanilla` |
| NET-0004 | Clientbound configuration packet `cookie_request` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0005 | Clientbound configuration packet `custom_payload` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0006 | Clientbound configuration packet `custom_report_details` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0007 | Clientbound configuration packet `disconnect` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0008 | Clientbound configuration packet `finish_configuration` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0009 | Clientbound configuration packet `keep_alive` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0010 | Clientbound configuration packet `ping` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0011 | Clientbound configuration packet `post_effects` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0012 | Clientbound configuration packet `registry_data` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0013 | Clientbound configuration packet `reset_chat` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0014 | Clientbound configuration packet `resource_pack_pop` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0015 | Clientbound configuration packet `resource_pack_push` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0016 | Clientbound configuration packet `select_known_packs` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0017 | Clientbound configuration packet `server_links` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0018 | Clientbound configuration packet `show_dialog` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0019 | Clientbound configuration packet `store_cookie` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0020 | Clientbound configuration packet `transfer` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0021 | Clientbound configuration packet `update_enabled_features` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0022 | Clientbound configuration packet `update_tags` | reports/packets.json | #10 | done | #310 | `configuration::clientbound_matches_vanilla` |
| NET-0023 | Serverbound configuration packet `accept_code_of_conduct` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0024 | Serverbound configuration packet `client_information` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0025 | Serverbound configuration packet `cookie_response` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0026 | Serverbound configuration packet `custom_click_action` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0027 | Serverbound configuration packet `custom_payload` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0028 | Serverbound configuration packet `finish_configuration` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0029 | Serverbound configuration packet `keep_alive` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0030 | Serverbound configuration packet `pong` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0031 | Serverbound configuration packet `resource_pack` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0032 | Serverbound configuration packet `select_known_packs` | reports/packets.json | #10 | done | #310 | `configuration::serverbound_matches_vanilla` |
| NET-0033 | Serverbound handshake packet `intention` | reports/packets.json | #7 | done | #287 | `packets::handshake_matches_vanilla` |
| NET-0034 | Clientbound login packet `apply_options` | reports/packets.json | #8 | done | #299 | `login::clientbound_matches_vanilla` |
| NET-0035 | Clientbound login packet `cookie_request` | reports/packets.json | #8 | done | #299 | `login::clientbound_matches_vanilla` |
| NET-0036 | Clientbound login packet `custom_query` | reports/packets.json | #8 | done | #299 | `login::clientbound_matches_vanilla` |
| NET-0037 | Clientbound login packet `key` | reports/packets.json | #8 | done | #299 | `login::clientbound_matches_vanilla` |
| NET-0038 | Clientbound login packet `login_disconnect` | reports/packets.json | #8 | done | #299 | `login::clientbound_matches_vanilla` |
| NET-0039 | Clientbound login packet `login_finished` | reports/packets.json | #8 | done | #299 | `login::clientbound_matches_vanilla` |
| NET-0040 | Clientbound login packet `setup_compression` | reports/packets.json | #8 | done | #299 | `login::clientbound_matches_vanilla` |
| NET-0041 | Serverbound login packet `cookie_response` | reports/packets.json | #8 | done | #299 | `login::serverbound_matches_vanilla` |
| NET-0042 | Serverbound login packet `custom_query_answer` | reports/packets.json | #8 | done | #299 | `login::serverbound_matches_vanilla` |
| NET-0043 | Serverbound login packet `hello` | reports/packets.json | #8 | done | #299 | `login::serverbound_matches_vanilla` |
| NET-0044 | Serverbound login packet `key` | reports/packets.json | #8 | done | #299 | `login::serverbound_matches_vanilla` |
| NET-0045 | Serverbound login packet `login_acknowledged` | reports/packets.json | #8 | done | #299 | `login::serverbound_matches_vanilla` |
| NET-0046 | Serverbound login packet `options_applied` | reports/packets.json | #8 | done | #299 | `login::serverbound_matches_vanilla` |
| NET-0047 | Clientbound play packet `add_entity` | reports/packets.json | #46 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0048 | Clientbound play packet `add_entity_motion` | reports/packets.json | #46 | done |  | `game::explosion::entity_tests::a_player_in_the_open_is_hurt_and_thrown`, `game::wind::tests::a_burst_throws_a_creature_and_tells_a_player_how_far` |
| NET-0049 | Clientbound play packet `add_transient_block` | reports/packets.json | #46 | todo | | |
| NET-0050 | Clientbound play packet `animate` | reports/packets.json | #46 | done |  | `game::combat::tests::sharpness_adds_to_a_blow_and_shows_its_stars` |
| NET-0051 | Clientbound play packet `award_stats` | reports/packets.json | #46 | done | #1225 | `game::statistics::tests::the_client_which_asks_is_told_what_changed` |
| NET-0052 | Clientbound play packet `block_changed_ack` | reports/packets.json | #46 | done | #397 | `prediction::block_changed_ack_matches_vanilla` |
| NET-0053 | Clientbound play packet `block_destruction` | reports/packets.json | #46 | done |  | `prediction::block_destruction_matches_vanilla`, `game::breaking::tests::a_stop_is_accepted_from_seventy_percent_and_the_cracks_are_shown` |
| NET-0054 | Clientbound play packet `block_entity_data` | reports/packets.json | #46 | done |  | `block_entity_data::the_id_names_the_type_and_the_rest_is_the_data`, `game::shelves::tests::others_see_what_lies_on_it_and_it_is_saved` |
| NET-0055 | Clientbound play packet `block_event` | reports/packets.json | #46 | done |  | `prediction::block_event_matches_vanilla`, `game::window::opener_tests::block_events_are_told_after_the_block_changes` |
| NET-0056 | Clientbound play packet `block_update` | reports/packets.json | #46 | done | #397 | `prediction::block_update_matches_vanilla` |
| NET-0057 | Clientbound play packet `boss_event` | reports/packets.json | #46 | done | #1337 | `game::wither::tests::what_takes_it_away_takes_its_bar` |
| NET-0058 | Clientbound play packet `bundle_delimiter` | reports/packets.json | #46 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0059 | Clientbound play packet `change_difficulty` | reports/packets.json | #46 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0060 | Clientbound play packet `chunk_batch_finished` | reports/packets.json | #46 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0061 | Clientbound play packet `chunk_batch_start` | reports/packets.json | #46 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0062 | Clientbound play packet `chunks_biomes` | reports/packets.json | #46 | todo | | |
| NET-0063 | Clientbound play packet `clear_dialog` | reports/packets.json | #46 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0064 | Clientbound play packet `clear_titles` | reports/packets.json | #46 | done |  | `game::commands::title::tests::each_part_of_a_title_reaches_its_targets_only` |
| NET-0065 | Clientbound play packet `command_suggestions` | reports/packets.json | #46 | done | #429 | `play::suggestion_and_disguised_chat_packets_match_vanilla` |
| NET-0066 | Clientbound play packet `commands` | reports/packets.json | #46 | done | #336 | `commands::flags_redirects_and_suggestions_match_vanilla` |
| NET-0067 | Clientbound play packet `container_close` | reports/packets.json | #46 | done | #487 | `game::window::tests::a_table_broken_or_left_behind_closes_the_window` |
| NET-0068 | Clientbound play packet `container_set_content` | reports/packets.json | #46 | done | #384 | `inventory::tests::the_container_packet_matches_vanilla` |
| NET-0069 | Clientbound play packet `container_set_data` | reports/packets.json | #46 | done |  | `game::furnaces::menu_tests::each_furnace_opens_its_menu_with_its_values` |
| NET-0070 | Clientbound play packet `container_set_slot` | reports/packets.json | #47 | done | #391 | `equipment::container_set_slot_matches_vanilla` |
| NET-0071 | Clientbound play packet `cookie_request` | reports/packets.json | #47 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0072 | Clientbound play packet `cooldown` | reports/packets.json | #47 | done |  | `game::eating::tests::a_cooldown_refuses_until_it_ends_and_says_so` |
| NET-0073 | Clientbound play packet `custom_chat_completions` | reports/packets.json | #47 | todo | | |
| NET-0074 | Clientbound play packet `custom_payload` | reports/packets.json | #47 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0075 | Clientbound play packet `custom_report_details` | reports/packets.json | #47 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0076 | Clientbound play packet `damage_event` | reports/packets.json | #47 | done |  | `play::the_damage_event_matches_vanilla`, `game::combat::tests::a_hit_hurts_knocks_back_and_is_heard` |
| NET-0077 | Clientbound play packet `debug/block_value` | reports/packets.json | #47 | todo | | |
| NET-0078 | Clientbound play packet `debug/chunk_value` | reports/packets.json | #47 | todo | | |
| NET-0079 | Clientbound play packet `debug/entity_value` | reports/packets.json | #47 | todo | | |
| NET-0080 | Clientbound play packet `debug/event` | reports/packets.json | #47 | todo | | |
| NET-0081 | Clientbound play packet `debug_sample` | reports/packets.json | #47 | todo | | |
| NET-0082 | Clientbound play packet `delete_chat` | reports/packets.json | #47 | todo | | |
| NET-0083 | Clientbound play packet `disconnect` | reports/packets.json | #47 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0084 | Clientbound play packet `disguised_chat` | reports/packets.json | #47 | done | #429 | `play::suggestion_and_disguised_chat_packets_match_vanilla` |
| NET-0085 | Clientbound play packet `entity_event` | reports/packets.json | #47 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0086 | Clientbound play packet `entity_position_sync` | reports/packets.json | #47 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0087 | Clientbound play packet `explode` | reports/packets.json | #47 | done | #1025 | `a_player_in_the_open_is_hurt_and_thrown` |
| NET-0088 | Clientbound play packet `forget_level_chunk` | reports/packets.json | #47 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0089 | Clientbound play packet `game_event` | reports/packets.json | #47 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0090 | Clientbound play packet `game_rule_values` | reports/packets.json | #47 | todo | | |
| NET-0091 | Clientbound play packet `game_test_highlight_pos` | reports/packets.json | #47 | todo | | |
| NET-0092 | Clientbound play packet `hurt_animation` | reports/packets.json | #47 | done |  | `game::combat::tests::a_hit_hurts_knocks_back_and_is_heard` |
| NET-0093 | Clientbound play packet `initialize_border` | reports/packets.json | #47 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0094 | Clientbound play packet `keep_alive` | reports/packets.json | #48 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0095 | Clientbound play packet `level_chunk_with_light` | reports/packets.json | #12 | done | #311 | `chunk_packet::default_flat_chunk` |
| NET-0096 | Clientbound play packet `level_event` | reports/packets.json | #48 | done |  | `prediction::block_changes_and_level_events_match_vanilla`, `game::breaking::tests::a_creative_player_breaks_at_once_and_only_others_get_the_particles` |
| NET-0097 | Clientbound play packet `level_particles` | reports/packets.json | #48 | done |  | `game::commands::particle::tests::each_particle_is_written_as_vanilla_writes_it` |
| NET-0098 | Clientbound play packet `light_update` | reports/packets.json | #12 | done | #311 | `chunk_packet::light_update_keeps_only_the_masked_sections` |
| NET-0099 | Clientbound play packet `login` | reports/packets.json | #48 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0100 | Clientbound play packet `low_disk_space_warning` | reports/packets.json | #48 | done |  | `players::tests::an_autosave_on_a_low_disk_warns_the_administrators` |
| NET-0101 | Clientbound play packet `map_item_data` | reports/packets.json | #48 | done |  | `game::maps::tests::the_packet_is_written_as_vanilla_writes_it`, `game::maps::tests::a_map_in_hand_is_drawn_and_sent` |
| NET-0102 | Clientbound play packet `merchant_offers` | reports/packets.json | #48 | done |  | `game::window::trading_tests::a_click_opens_the_window_and_sends_the_offers` |
| NET-0103 | Clientbound play packet `mount_screen_open` | reports/packets.json | #48 | todo | | |
| NET-0104 | Clientbound play packet `move_entity_pos` | reports/packets.json | #48 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0105 | Clientbound play packet `move_entity_pos_rot` | reports/packets.json | #48 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0106 | Clientbound play packet `move_entity_rot` | reports/packets.json | #48 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0107 | Clientbound play packet `move_minecart_along_track` | reports/packets.json | #48 | todo | | |
| NET-0108 | Clientbound play packet `move_vehicle` | reports/packets.json | #48 | done |  | `game::riding::steering::tests::a_boat_is_not_taken_into_a_wall` |
| NET-0109 | Clientbound play packet `open_book` | reports/packets.json | #48 | done | #1292 | `game::names_tests::a_written_book_is_opened` |
| NET-0110 | Clientbound play packet `open_screen` | reports/packets.json | #48 | done | #487 | `crafting::a_pickaxe_is_made_from_logs` |
| NET-0111 | Clientbound play packet `open_sign_editor` | reports/packets.json | #48 | done | #866 | game::signs::tests::placing_a_sign_opens_the_editor_of_its_front, the_editor_and_the_data_are_written_as_vanilla_writes_them |
| NET-0112 | Clientbound play packet `ping` | reports/packets.json | #48 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0113 | Clientbound play packet `place_ghost_recipe` | reports/packets.json | #48 | done | #1045 | `recipe_book_packets_match_vanilla` |
| NET-0114 | Clientbound play packet `player_abilities` | reports/packets.json | #48 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0115 | Clientbound play packet `player_chat` | reports/packets.json | #48 | done |  | `game::chat::tests::a_message_is_that_of_vanilla` |
| NET-0116 | Clientbound play packet `player_combat_end` | reports/packets.json | #48 | todo | | |
| NET-0117 | Clientbound play packet `player_combat_enter` | reports/packets.json | #48 | todo | | |
| NET-0118 | Clientbound play packet `player_combat_kill` | reports/packets.json | #49 | done |  | `game::arrows::tests::a_death_by_the_arrow_of_nobody_names_the_arrow` |
| NET-0119 | Clientbound play packet `player_info_remove` | reports/packets.json | #49 | done | #322 | `play_entity::player_list_matches_vanilla` |
| NET-0120 | Clientbound play packet `player_info_update` | reports/packets.json | #49 | done |  | `play_entity::player_list_matches_vanilla`, `game::tests::the_others_learn_who_comes_and_goes` |
| NET-0121 | Clientbound play packet `player_look_at` | reports/packets.json | #49 | done |  | `game::commands::tests::rotate_faces_a_point_or_an_entity` |
| NET-0122 | Clientbound play packet `player_position` | reports/packets.json | #49 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0123 | Clientbound play packet `player_rotation` | reports/packets.json | #49 | done |  | `game::commands::tests::rotate_turns_a_player_to_the_angles_given` |
| NET-0124 | Clientbound play packet `pong_response` | reports/packets.json | #49 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0125 | Clientbound play packet `post_effects` | reports/packets.json | #49 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0126 | Clientbound play packet `projectile_power` | reports/packets.json | #49 | todo | | |
| NET-0127 | Clientbound play packet `recipe_book_add` | reports/packets.json | #49 | done | #1000 | `game::commands::recipe::tests::a_recipe_is_given_and_taken_once` |
| NET-0128 | Clientbound play packet `recipe_book_remove` | reports/packets.json | #49 | done | #1000 | `game::commands::recipe::tests::a_recipe_is_given_and_taken_once` |
| NET-0129 | Clientbound play packet `recipe_book_settings` | reports/packets.json | #49 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0130 | Clientbound play packet `remove_entities` | reports/packets.json | #49 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0131 | Clientbound play packet `remove_mob_effect` | reports/packets.json | #49 | done |  | `game::effects::tests::what_is_removed_is_told` |
| NET-0132 | Clientbound play packet `reset_score` | reports/packets.json | #49 | done | #1056 | `play::the_score_packets_have_vanillas_bytes` |
| NET-0133 | Clientbound play packet `resource_pack_pop` | reports/packets.json | #49 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0134 | Clientbound play packet `resource_pack_push` | reports/packets.json | #49 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0135 | Clientbound play packet `respawn` | reports/packets.json | #49 | done |  | `game::death::tests::a_respawn_is_for_the_dead_and_happens_once` |
| NET-0136 | Clientbound play packet `rotate_head` | reports/packets.json | #49 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0137 | Clientbound play packet `section_blocks_update` | reports/packets.json | #49 | done |  | `prediction::block_changes_and_level_events_match_vanilla`, `game::blocks::tests::a_tick_tells_the_watchers_what_changed_and_what_broke` |
| NET-0138 | Clientbound play packet `select_advancements_tab` | reports/packets.json | #49 | todo | | |
| NET-0139 | Clientbound play packet `server_data` | reports/packets.json | #49 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0140 | Clientbound play packet `server_links` | reports/packets.json | #49 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0141 | Clientbound play packet `set_action_bar_text` | reports/packets.json | #49 | done |  | `game::commands::title::tests::each_part_of_a_title_reaches_its_targets_only` |
| NET-0142 | Clientbound play packet `set_border_center` | reports/packets.json | #50 | done | | `game::commands::world_border::tests::each_change_is_answered_told_to_all_and_saved` |
| NET-0143 | Clientbound play packet `set_border_lerp_size` | reports/packets.json | #50 | done | | `game::commands::world_border::tests::each_change_is_answered_told_to_all_and_saved` |
| NET-0144 | Clientbound play packet `set_border_size` | reports/packets.json | #50 | done | | `game::commands::world_border::tests::each_change_is_answered_told_to_all_and_saved` |
| NET-0145 | Clientbound play packet `set_border_warning_delay` | reports/packets.json | #50 | done | | `game::commands::world_border::tests::each_change_is_answered_told_to_all_and_saved` |
| NET-0146 | Clientbound play packet `set_border_warning_distance` | reports/packets.json | #50 | done | | `game::commands::world_border::tests::each_change_is_answered_told_to_all_and_saved` |
| NET-0147 | Clientbound play packet `set_camera` | reports/packets.json | #50 | todo | | |
| NET-0148 | Clientbound play packet `set_chunk_cache_center` | reports/packets.json | #50 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0149 | Clientbound play packet `set_chunk_cache_radius` | reports/packets.json | #50 | todo | | |
| NET-0150 | Clientbound play packet `set_cursor_item` | reports/packets.json | #50 | done | #1066 | `game::window::sync_tests::only_what_was_guessed_wrong_is_sent` |
| NET-0151 | Clientbound play packet `set_default_spawn_position` | reports/packets.json | #50 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0152 | Clientbound play packet `set_display_objective` | reports/packets.json | #50 | done | #1042 | `play::the_scoreboard_packets_have_vanillas_bytes` |
| NET-0153 | Clientbound play packet `set_entity_data` | reports/packets.json | #50 | done |  | `play_entity::entity_packets_match_vanilla`, `game::arrows::tests::an_arrow_hurts_the_player_it_meets_and_stays_in_them_a_while` |
| NET-0154 | Clientbound play packet `set_entity_link` | reports/packets.json | #50 | todo | | |
| NET-0155 | Clientbound play packet `set_entity_motion` | reports/packets.json | #50 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0156 | Clientbound play packet `set_equipment` | reports/packets.json | #50 | done | #387 | `equipment::set_equipment_matches_vanilla` |
| NET-0157 | Clientbound play packet `set_experience` | reports/packets.json | #50 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0158 | Clientbound play packet `set_health` | reports/packets.json | #50 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0159 | Clientbound play packet `set_held_slot` | reports/packets.json | #50 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0160 | Clientbound play packet `set_objective` | reports/packets.json | #50 | done | #1042 | `play::the_scoreboard_packets_have_vanillas_bytes` |
| NET-0161 | Clientbound play packet `set_passengers` | reports/packets.json | #50 | done |  | `game::riding::tests::who_uses_a_boat_sits_in_it_and_all_are_told` |
| NET-0162 | Clientbound play packet `set_player_inventory` | reports/packets.json | #50 | todo | | |
| NET-0163 | Clientbound play packet `set_player_team` | reports/packets.json | #50 | todo | | |
| NET-0164 | Clientbound play packet `set_score` | reports/packets.json | #50 | done | #1056 | `play::the_score_packets_have_vanillas_bytes` |
| NET-0165 | Clientbound play packet `set_simulation_distance` | reports/packets.json | #51 | todo | | |
| NET-0166 | Clientbound play packet `set_subtitle_text` | reports/packets.json | #51 | done |  | `game::commands::title::tests::each_part_of_a_title_reaches_its_targets_only` |
| NET-0167 | Clientbound play packet `set_time` | reports/packets.json | #51 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0168 | Clientbound play packet `set_title_text` | reports/packets.json | #51 | done |  | `game::commands::title::tests::each_part_of_a_title_reaches_its_targets_only` |
| NET-0169 | Clientbound play packet `set_titles_animation` | reports/packets.json | #51 | done |  | `game::commands::title::tests::each_part_of_a_title_reaches_its_targets_only` |
| NET-0170 | Clientbound play packet `show_dialog` | reports/packets.json | #51 | todo | | |
| NET-0171 | Clientbound play packet `sound` | reports/packets.json | #51 | done |  | `prediction::a_sound_matches_vanilla`, `game::commands::sound::tests::a_sound_by_its_name_reaches_who_is_named_with_each_number` |
| NET-0172 | Clientbound play packet `sound_entity` | reports/packets.json | #51 | done | #1060 | `riptide_throws_the_wet_player_and_keeps_the_trident` |
| NET-0173 | Clientbound play packet `start_configuration` | reports/packets.json | #51 | todo | | |
| NET-0174 | Clientbound play packet `stop_sound` | reports/packets.json | #51 | done |  | `game::commands::sound::tests::stopsound_says_what_to_stop` |
| NET-0175 | Clientbound play packet `store_cookie` | reports/packets.json | #51 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0176 | Clientbound play packet `swing_animation` | reports/packets.json | #51 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0177 | Clientbound play packet `system_chat` | reports/packets.json | #51 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0178 | Clientbound play packet `tab_list` | reports/packets.json | #51 | todo | | |
| NET-0179 | Clientbound play packet `tag_query` | reports/packets.json | #51 | todo | | |
| NET-0180 | Clientbound play packet `take_item_entity` | reports/packets.json | #51 | done |  | `game::drop::tests::the_take_packet_is_vanillas`, `game::drop::tests::the_first_player_to_have_joined_takes_it` |
| NET-0181 | Clientbound play packet `teleport_entity` | reports/packets.json | #51 | todo | | |
| NET-0182 | Clientbound play packet `test_instance_block_status` | reports/packets.json | #51 | todo | | |
| NET-0183 | Clientbound play packet `ticking_state` | reports/packets.json | #51 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0184 | Clientbound play packet `ticking_step` | reports/packets.json | #51 | done | #320 | `play::entry_packets_match_vanilla` |
| NET-0185 | Clientbound play packet `transfer` | reports/packets.json | #51 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0186 | Clientbound play packet `update_advancements` | reports/packets.json | #51 | done | #1246 | `play_advancements::an_advancement_and_its_progress`, `game::advancement_screen::tests::every_join_empties_the_screen_and_tells_all_it_shows` |
| NET-0187 | Clientbound play packet `update_attributes` | reports/packets.json | #51 | done | #322 | `play_entity::entity_packets_match_vanilla` |
| NET-0188 | Clientbound play packet `update_mob_effect` | reports/packets.json | #51 | done |  | `game::effects::tests::an_effect_is_told_when_given_and_when_it_ends` |
| NET-0189 | Clientbound play packet `update_recipes` | reports/packets.json | #52 | done | #953 | `property_sets::the_sets_of_accepted_items_are_vanillas` |
| NET-0190 | Clientbound play packet `update_tags` | reports/packets.json | #52 | done | #320 | `play::common_packets_use_play_ids` |
| NET-0191 | Clientbound play packet `waypoint` | reports/packets.json | #52 | done | #322 | `play_entity::waypoints_match_vanilla` |
| NET-0192 | Serverbound play packet `accept_teleportation` | reports/packets.json | #52 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0193 | Serverbound play packet `attack` | reports/packets.json | #52 | done |  | `game::combat::tests::a_hit_hurts_knocks_back_and_is_heard` |
| NET-0194 | Serverbound play packet `block_entity_tag_query` | reports/packets.json | #52 | todo | | |
| NET-0195 | Serverbound play packet `bundle_item_selected` | reports/packets.json | #52 | todo | | |
| NET-0196 | Serverbound play packet `change_difficulty` | reports/packets.json | #52 | todo | | |
| NET-0197 | Serverbound play packet `change_game_mode` | reports/packets.json | #52 | todo | | |
| NET-0198 | Serverbound play packet `chat` | reports/packets.json | #52 | done |  | `game::chat::tests::a_message_is_that_of_vanilla`, `play::players_talk_over_the_network` |
| NET-0199 | Serverbound play packet `chat_ack` | reports/packets.json | #52 | done |  | `play::hostile_chat_packets_put_their_sender_out`, `play_serverbound::chat_packets_match_vanilla` |
| NET-0200 | Serverbound play packet `chat_command` | reports/packets.json | #52 | done | #429 | `play_serverbound::command_packets_match_vanilla` |
| NET-0201 | Serverbound play packet `chat_command_signed` | reports/packets.json | #52 | done | #429 | `play_serverbound::command_packets_match_vanilla` |
| NET-0202 | Serverbound play packet `chat_session_update` | reports/packets.json | #52 | done |  | `play::a_verified_chat_session_is_listed_to_everyone` |
| NET-0203 | Serverbound play packet `chunk_batch_received` | reports/packets.json | #52 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0204 | Serverbound play packet `client_command` | reports/packets.json | #52 | done |  | `game::death::tests::a_respawn_is_for_the_dead_and_happens_once` |
| NET-0205 | Serverbound play packet `client_information` | reports/packets.json | #52 | done | #321 | `play_serverbound::common_packets_use_play_ids` |
| NET-0206 | Serverbound play packet `client_tick_end` | reports/packets.json | #52 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0207 | Serverbound play packet `command_suggestion` | reports/packets.json | #52 | done | #429 | `play_serverbound::command_packets_match_vanilla` |
| NET-0208 | Serverbound play packet `configuration_acknowledged` | reports/packets.json | #52 | todo | | |
| NET-0209 | Serverbound play packet `container_button_click` | reports/packets.json | #52 | done |  | `game::window::stonecutter_tests::a_button_without_a_recipe_or_a_window_changes_nothing` |
| NET-0210 | Serverbound play packet `container_click` | reports/packets.json | #52 | done |  | `prediction::container_click_matches_vanilla`, `game::drop::tests::nothing_is_lost_nor_duplicated` |
| NET-0211 | Serverbound play packet `container_close` | reports/packets.json | #52 | done |  | `game::crafting_tests::closing_the_window_gives_the_cursor_and_the_grid_back` |
| NET-0212 | Serverbound play packet `container_slot_state_changed` | reports/packets.json | #52 | done | #1035 | `a_slot_of_a_crafter_turned_off_or_on` |
| NET-0213 | Serverbound play packet `cookie_response` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0214 | Serverbound play packet `custom_click_action` | reports/packets.json | #53 | done | #321 | `play_serverbound::common_packets_use_play_ids` |
| NET-0215 | Serverbound play packet `custom_payload` | reports/packets.json | #53 | done | #321 | `play_serverbound::common_packets_use_play_ids` |
| NET-0216 | Serverbound play packet `debug_subscription_request` | reports/packets.json | #53 | todo | | |
| NET-0217 | Serverbound play packet `edit_book` | reports/packets.json | #53 | todo | | |
| NET-0218 | Serverbound play packet `entity_tag_query` | reports/packets.json | #53 | todo | | |
| NET-0219 | Serverbound play packet `interact` | reports/packets.json | #53 | done |  | `game::riding::tests::who_uses_a_boat_sits_in_it_and_all_are_told`, `game::frames::painting_tests::a_blow_takes_it_down_and_a_click_does_nothing` |
| NET-0220 | Serverbound play packet `jigsaw_generate` | reports/packets.json | #53 | todo | | |
| NET-0221 | Serverbound play packet `keep_alive` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0222 | Serverbound play packet `lock_difficulty` | reports/packets.json | #53 | todo | | |
| NET-0223 | Serverbound play packet `move_player_pos` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0224 | Serverbound play packet `move_player_pos_rot` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0225 | Serverbound play packet `move_player_rot` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0226 | Serverbound play packet `move_player_status_only` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0227 | Serverbound play packet `move_vehicle` | reports/packets.json | #53 | done |  | `game::riding::steering::tests::only_the_first_rider_steers_and_only_a_finite_move`, `game::riding::steering::tests::a_boat_is_not_taken_into_a_wall` |
| NET-0228 | Serverbound play packet `paddle_boat` | reports/packets.json | #53 | done |  | `game::riding::steering::tests::the_oars_show_while_somebody_steers` |
| NET-0229 | Serverbound play packet `pick_item_from_block` | reports/packets.json | #53 | todo | | |
| NET-0230 | Serverbound play packet `pick_item_from_entity` | reports/packets.json | #53 | todo | | |
| NET-0231 | Serverbound play packet `ping_request` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0232 | Serverbound play packet `place_recipe` | reports/packets.json | #53 | done | #1045 | `recipe_book_packets_match_vanilla` |
| NET-0233 | Serverbound play packet `player_abilities` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0234 | Serverbound play packet `player_action` | reports/packets.json | #53 | done |  | `equipment::player_action_matches_vanilla`, `game::sound_blocks::tests::a_hit_in_survival_plays_it` |
| NET-0235 | Serverbound play packet `player_command` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0236 | Serverbound play packet `player_input` | reports/packets.json | #53 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0237 | Serverbound play packet `player_loaded` | reports/packets.json | #54 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0238 | Serverbound play packet `pong` | reports/packets.json | #54 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0239 | Serverbound play packet `punch` | reports/packets.json | #54 | done | #321 | `play_serverbound::serverbound_packets_match_vanilla` |
| NET-0240 | Serverbound play packet `recipe_book_change_settings` | reports/packets.json | #54 | done | #1000 | `game::commands::recipe::tests::what_the_client_changes_is_saved` |
| NET-0241 | Serverbound play packet `recipe_book_seen_recipe` | reports/packets.json | #54 | done | #1000 | `game::commands::recipe::tests::what_the_client_changes_is_saved` |
| NET-0242 | Serverbound play packet `rename_item` | reports/packets.json | #54 | done |  | `game::window::anvil_tests::a_rename_counts_the_weight_of_the_one_stack_it_writes_and_waits_like_a_click` |
| NET-0243 | Serverbound play packet `resource_pack` | reports/packets.json | #54 | done | #321 | `play_serverbound::common_packets_use_play_ids` |
| NET-0244 | Serverbound play packet `seen_advancements` | reports/packets.json | #54 | todo | | |
| NET-0245 | Serverbound play packet `select_trade` | reports/packets.json | #54 | done |  | `game::window::trading_tests::random_clicks_make_and_lose_nothing` |
| NET-0246 | Serverbound play packet `set_beacon` | reports/packets.json | #54 | done | #1203 | play_serverbound |
| NET-0247 | Serverbound play packet `set_carried_item` | reports/packets.json | #54 | done | #387 | `equipment::set_carried_item_matches_vanilla` |
| NET-0248 | Serverbound play packet `set_command_block` | reports/packets.json | #54 | todo | | |
| NET-0249 | Serverbound play packet `set_command_minecart` | reports/packets.json | #54 | todo | | |
| NET-0250 | Serverbound play packet `set_creative_mode_slot` | reports/packets.json | #54 | done |  | `prediction::set_creative_mode_slot_matches_vanilla`, `game::drop::tests::a_creative_drop_is_thrown_and_limited` |
| NET-0251 | Serverbound play packet `set_game_rule` | reports/packets.json | #54 | todo | | |
| NET-0252 | Serverbound play packet `set_jigsaw_block` | reports/packets.json | #54 | todo | | |
| NET-0253 | Serverbound play packet `set_structure_block` | reports/packets.json | #54 | todo | | |
| NET-0254 | Serverbound play packet `set_test_block` | reports/packets.json | #54 | todo | | |
| NET-0255 | Serverbound play packet `sign_update` | reports/packets.json | #54 | done | #866 | game::signs::tests::what_is_typed_is_kept_and_shown_to_all, the_text_typed_is_read_as_vanilla_writes_it |
| NET-0256 | Serverbound play packet `spectator_action` | reports/packets.json | #54 | todo | | |
| NET-0257 | Serverbound play packet `teleport_to_entity` | reports/packets.json | #54 | todo | | |
| NET-0258 | Serverbound play packet `test_instance_block_action` | reports/packets.json | #54 | todo | | |
| NET-0259 | Serverbound play packet `use_item` | reports/packets.json | #54 | done |  | `game::cloud::tests::a_thrown_lingering_potion_leaves_a_cloud_and_is_heard` |
| NET-0260 | Serverbound play packet `use_item_on` | reports/packets.json | #54 | done |  | `game::cauldrons::tests::a_click_on_a_cauldron_goes_on_when_the_cauldron_does_not_take_it` |
| NET-0261 | Clientbound status packet `pong_response` | reports/packets.json | #7 | done | #287 | `packets::status_and_ping_match_vanilla` |
| NET-0262 | Clientbound status packet `status_response` | reports/packets.json | #7 | done | #287 | `packets::status_response_matches_vanilla` |
| NET-0263 | Serverbound status packet `ping_request` | reports/packets.json | #7 | done | #287 | `packets::status_and_ping_match_vanilla` |
| NET-0264 | Serverbound status packet `status_request` | reports/packets.json | #7 | done | #287 | `packets::status_and_ping_match_vanilla` |
| NET-0265 | `confirmation` dialog | reports/registries.json (dialog_type) | #267 | todo | | |
| NET-0266 | `dialog_list` dialog | reports/registries.json (dialog_type) | #267 | todo | | |
| NET-0267 | `multi_action` dialog | reports/registries.json (dialog_type) | #267 | todo | | |
| NET-0268 | `notice` dialog | reports/registries.json (dialog_type) | #267 | todo | | |
| NET-0269 | `server_links` dialog | reports/registries.json (dialog_type) | #267 | todo | | |
| NET-0270 | `change_page` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0271 | `copy_to_clipboard` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0272 | `custom` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0273 | `dynamic/custom` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0274 | `dynamic/run_command` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0275 | `open_url` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0276 | `run_command` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0277 | `show_dialog` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0278 | `suggest_command` dialog action | reports/registries.json (dialog_action_type) | #267 | todo | | |
| NET-0279 | `bee_hives` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0280 | `bees` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0281 | `brains` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0282 | `breezes` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0283 | `dedicated_server_tick_time` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0284 | `entity_block_intersections` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0285 | `entity_paths` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0286 | `game_event_listeners` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0287 | `game_events` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0288 | `goal_selectors` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0289 | `neighbor_updates` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0290 | `pois` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0291 | `raids` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0292 | `redstone_wire_orientations` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0293 | `structures` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0294 | `village_sections` debug subscription | reports/registries.json (debug_subscription) | #269 | todo | | |
| NET-0295 | `blank` number format | reports/registries.json (number_format_type) | #100 | done |  | `game::commands::scoreboard::tests::a_number_format_is_sent_and_kept`, `play::the_score_packets_have_vanillas_bytes` |
| NET-0296 | `fixed` number format | reports/registries.json (number_format_type) | #100 | done |  | `game::commands::scoreboard::tests::a_number_format_is_sent_and_kept`, `play::the_score_packets_have_vanillas_bytes` |
| NET-0297 | `styled` number format | reports/registries.json (number_format_type) | #100 | done |  | `game::commands::scoreboard::tests::a_number_format_is_sent_and_kept`, `play::the_score_packets_have_vanillas_bytes` |
| NET-0298 | `crafting_shaped` recipe display | reports/registries.json (recipe_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0299 | `crafting_shapeless` recipe display | reports/registries.json (recipe_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0300 | `furnace` recipe display | reports/registries.json (recipe_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0301 | `smithing` recipe display | reports/registries.json (recipe_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0302 | `stonecutter` recipe display | reports/registries.json (recipe_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0303 | `any_fuel` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0304 | `composite` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0305 | `dyed` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0306 | `empty` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0307 | `item` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0308 | `item_stack` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0309 | `only_with_component` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0310 | `smithing_trim` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0311 | `tag` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0312 | `with_any_potion` slot display | reports/registries.json (slot_display) | #103 | done | #1000 | `recipe_book::tests::every_entry_reads_to_its_end_and_has_its_own_number` |
| NET-0313 | `with_remainder` slot display | reports/registries.json (slot_display) | #103 | todo | | |
| NET-0314 | `item` dialog body | reports/registries.json (dialog_body_type) | #267 | todo | | |
| NET-0315 | `plain_message` dialog body | reports/registries.json (dialog_body_type) | #267 | todo | | |
| NET-0316 | `boolean` dialog control | reports/registries.json (input_control_type) | #267 | todo | | |
| NET-0317 | `number_range` dialog control | reports/registries.json (input_control_type) | #267 | todo | | |
| NET-0318 | `single_option` dialog control | reports/registries.json (input_control_type) | #268 | todo | | |
| NET-0319 | `text` dialog control | reports/registries.json (input_control_type) | #268 | todo | | |
| NET-0320 | Handshake: STATUS/LOGIN/TRANSFER intention switches the protocol, any other value is an error | server/network/ServerHandshakePacketListenerImpl.java handleIntention | #8 | done | #312 | `login::handshake_refusals` |
| NET-0321 | Connection refused if the server does not accept the intention details (host/port) | server/network/ServerHandshakePacketListenerImpl.java handleIntention | #8 | done | #312 | `login::allowed_connection_ids_and_hidden_addresses` |
| NET-0322 | Different protocol version: "outdated_client" kick below 754, "incompatible" otherwise | server/network/ServerHandshakePacketListenerImpl.java beginLogin | #8 | done | #312 | `login::handshake_refusals` |
| NET-0323 | TRANSFER intention refused with a message if accepts-transfers is false | server/network/ServerHandshakePacketListenerImpl.java handleIntention | #8 | done | #312 | `login::handshake_refusals` |
| NET-0324 | Status ignored (disconnection) if enable-status is false or status not yet built | server/network/ServerHandshakePacketListenerImpl.java handleIntention | #8 | done | #312 | `status::closes_without_a_word` |
| NET-0325 | Status: a single status request per connection, the second one disconnects | server/network/ServerStatusPacketListenerImpl.java handleStatusRequest | #7 | done | #296 | `status::status_and_ping` |
| NET-0326 | Status: ping returns pong with the same timestamp then closes the connection | server/network/ServerStatusPacketListenerImpl.java handlePingRequest | #7 | done | #296 | `status::status_and_ping` |
| NET-0327 | Legacy pre-1.3 ping (lone 0xFE byte): motd§players§max response | server/network/LegacyQueryHandler.java channelRead | #7 | done | #296 | `status::legacy_ping` |
| NET-0328 | Legacy 1.4-1.5 (FE 01) and 1.6 (MC\|PingHost) ping: §1 response with version 127 | server/network/LegacyQueryHandler.java channelRead | #7 | done | #296 | `status::legacy_ping` |
| NET-0329 | Legacy ping: any unrecognized frame goes back into the normal pipeline without consuming bytes | server/network/LegacyQueryHandler.java channelRead | #7 | done | #296 | `status::legacy_ping` |
| NET-0330 | TCP listening with TCP_NODELAY and 30 s read timeout | server/network/ServerConnectionListener.java startTcpServerListener | #101 | wip |  | `network::play::tests::a_mute_client_leaves_after_30_seconds` (lacks: no test of TCP_NODELAY) |
| NET-0331 | Legacy query installed only if enable-status and legacy status enabled | server/network/ServerConnectionListener.java startTcpServerListener | #101 | done | #296 | `status::legacy_ping` |
| NET-0332 | Native transport (epoll/kqueue) can be enabled by configuration | server/network/ServerConnectionListener.java startTcpServerListener | #101 | todo | | |
| NET-0333 | Exception during a connection's tick: "Internal server error" kick without stopping the server | server/network/ServerConnectionListener.java tick | #101 | wip |  | `players::tests::a_panic_while_handling_a_packet_only_puts_its_player_out` (lacks: the reason sent is not vanilla's) |
| NET-0334 | Random server session ID, renewed when no connection exists anymore | server/network/ServerConnectionListener.java getSessionId | #101 | done |  | `login::the_session_id_lasts_as_long_as_the_connections` |
| NET-0335 | TCP listening stopped before the end of the server shutdown | server/network/ServerConnectionListener.java stopTcpServerListener | #101 | todo | | |
| NET-0336 | Pipeline: 21-bit varint framing, decoder and encoder replaced on each protocol change | network/Connection.java configureSerialization | #274 | done | #373 | `configuration::the_whole_sequence_reaches_the_play_state` |
| NET-0337 | Packet sent before the channel is ready: queued and flushed in order | network/Connection.java send | #274 | done | #373 | `bridge::tests::batches_queued_before_they_are_read_leave_in_order` |
| NET-0338 | Bundle packets: bundler and unbundler installed according to the protocol | network/Connection.java setupInboundProtocol | #274 | done | #364 | `game::visibility::tests::a_newcomer_appears_at_once_and_sees_the_others_once_its_chunks_are_sent` |
| NET-0339 | Network exception: disconnect packet adapted to the phase (none/login/play-config) then close, double fault without sending | network/Connection.java exceptionCaught | #274 | done | #373 | `configuration::the_whole_sequence_reaches_the_play_state` |
| NET-0340 | Read timeout: "disconnect.timeout" disconnection | network/Connection.java exceptionCaught | #14 | done | #337 | `network::play::a_mute_client_leaves_after_30_seconds` |
| NET-0341 | "Skippable" packet with an encoding error ignored without disconnecting | network/Connection.java exceptionCaught | #257 | todo | | |
| NET-0342 | After a requested disconnection, socket reading is cut (auto-read off) | network/Connection.java setReadOnly | #274 | done | #364 | `network::play::tests::nothing_after_a_kick_reaches_the_tick` |
| NET-0343 | Moving averages of received/sent packets updated every second | network/Connection.java tickSecond | #274 | done | #373 | `network::rate::tests::the_average_is_smoothed_and_must_pass_the_limit` |
| NET-0344 | IP address hidden in logs if log-ips is false | network/Connection.java getLoggableAddress | #274 | done | #312 | `login::allowed_connection_ids_and_hidden_addresses` |
| NET-0345 | rate-limit: "exceeded_packet_rate" kick when the smoothed average of packets/s exceeds the threshold | network/RateKickingConnection.java tickSecond | #274 | done | #364 | `play::a_player_over_the_rate_limit_is_put_out` |
| NET-0346 | Frame: varint length of 3 bytes maximum, zero length forbidden | network/Varint21FrameDecoder.java decode | #4 | done | #153 | `frame::frame_length_limits` |
| NET-0347 | Decompression: declared size below the threshold refused, maximum 8 MiB, actual size equal to the declared size | network/CompressionDecoder.java decode | #4 | done | #153 | `frame::compression_matches_vanilla_checks` |
| NET-0348 | zlib compression from the threshold, varint 0 below, packet of more than 8 MiB refused | network/CompressionEncoder.java encode | #4 | done | #153 | `frame::threshold_below_equal_above` |
| NET-0349 | Bytes remaining after decoding a packet: error and disconnection | network/PacketDecoder.java decode | #52 | done |  | `network::connection::tests::a_packet_too_long_is_named_after_its_java_class`, `configuration::refused_packets_and_frames` |
| NET-0350 | Packet queue processed on the game thread, packets ignored if the connection is closed | network/PacketProcessor.java processQueuedPackets | #274 | done | #373 | `players::tests::what_a_closed_connection_left_queued_is_ignored` |
| NET-0351 | Error in a handler: "packetError" kick without bringing down the server (except out of memory) | network/PacketProcessor.java ListenerAndPacket.handle | #274 | done | #373 | `players::tests::a_panic_while_handling_a_packet_only_puts_its_player_out` |
| NET-0352 | Login: "slow_login" kick after 600 ticks | server/network/ServerLoginPacketListenerImpl.java tick | #8 | done | #312 | `login::a_slow_login_is_given_up_after_601_ticks_however_long_they_take` |
| NET-0353 | Login: username validated, out-of-sequence packet rejected | server/network/ServerLoginPacketListenerImpl.java handleHello | #8 | done | #312 | `login::packets_out_of_sequence_and_invalid_names` |
| NET-0354 | Offline mode: UUID derived from the username | server/network/ServerLoginPacketListenerImpl.java handleHello | #8 | done | #312 | `login::offline_uuids_are_java_name_uuids` |
| NET-0355 | Online login: sending of ClientboundKeyPacket (64-bit salt, serverId, X25519 key, authentication flag) | server/network/ServerLoginPacketListenerImpl.java handleHello | #9 | done | #334 | `online::a_verified_player_logs_in_encrypted` |
| NET-0356 | Login: client integrity HMAC checked in constant time, disconnection if different | server/network/ServerLoginPacketListenerImpl.java handleKey | #9 | done | #334 | `online::a_faulty_exchange_is_refused_without_asking` |
| NET-0357 | hasJoinedServer session verification on a dedicated thread with the key digest | server/network/ServerLoginPacketListenerImpl.java handleKey | #9 | done | #335 | `session::the_request_is_authlib_s` |
| NET-0358 | "unverified_username" kick if the session is invalid, "authservers_down" if the service is unreachable | server/network/ServerLoginPacketListenerImpl.java handleKey | #9 | done | #335 | `online::an_unverified_player_is_refused` |
| NET-0359 | prevent-proxy-connections: the client's IP is passed to hasJoinedServer | server/network/ServerLoginPacketListenerImpl.java handleKey | #9 | done | #335 | `online::a_verified_player_logs_in_encrypted` |
| NET-0360 | Option negotiation: ApplyOptions(encryption) then encryption enabled on receipt of OptionsApplied | server/network/ServerLoginPacketListenerImpl.java handleOptionsEnabled | #9 | done | #334 | `online::packets_out_of_turn_around_the_answer_are_refused` |
| NET-0361 | Compression announced by SetupCompression and applied according to the LoginFinished flags at LoginAcknowledged | server/network/ServerLoginPacketListenerImpl.java handleLoginAcknowledgement | #8 | done | #312 | `login::offline_login_and_compression` |
| NET-0362 | LoginFinished carries profile, server session ID and option flags | server/network/ServerLoginPacketListenerImpl.java finishLoginAndWaitForClient | #8 | done | #312 | `login::the_session_id_lasts_as_long_as_the_connections` |
| NET-0363 | Ban/whitelist/server full checked before completing login | server/network/ServerLoginPacketListenerImpl.java verifyLoginAndFinishConnectionSetup | #14 | done | #345 | `lists::tests::the_checks_come_in_the_order_of_vanilla` |
| NET-0364 | Duplicate connection: old player kicked, new login waiting until their removal | server/network/ServerLoginPacketListenerImpl.java verifyLoginAndFinishConnectionSetup | #14 | done | #345 | `play::a_second_connection_of_the_same_player_puts_the_first_one_out` |
| NET-0365 | Unexpected plugin response or cookie during login: disconnection | server/network/ServerLoginPacketListenerImpl.java handleCustomQueryPacket | #8 | done | #312 | `login::packets_out_of_sequence_and_invalid_names` |
| NET-0366 | X25519 + HKDF-SHA256 exchange: AES keys per direction, authentication and integrity HMAC keys bound to the names and protocol | util/crypto/SessionKeyExchange.java createSessionKeys | #9 | done | #278 | `crypto::matches_vanilla` |
| NET-0367 | Server key pair rotation after a minimum delay, channel-dependent salt | util/crypto/SessionKeyExchange.java ServerSideFactory.createServerSide | #9 | done | #334 | `crypto::rotates_after_the_period_only` |
| NET-0368 | AES-128 CFB8 stream encryption, per-direction IVs derived from the HMAC via java.util.Random | util/crypto/StreamCryptoUtils.java IVGenerator | #9 | done | #278 | `crypto::matches_vanilla` |
| NET-0369 | Keepalive every 15 s, "timeout" kick if unanswered by the next deadline | server/network/ServerCommonPacketListenerImpl.java keepConnectionAlive | #14 | done | #337 | `configuration::keep_alives_go_every_15_seconds_and_must_be_answered` |
| NET-0370 | Keepalive with an unexpected ID: kick | server/network/ServerCommonPacketListenerImpl.java handleKeepAlive | #14 | done | #337 | `network::play::an_answered_keep_alive_gives_a_latency_and_a_wrong_one_kicks` |
| NET-0371 | Smoothed latency (3×old + new)/4, kept between configuration and play | server/network/ServerCommonPacketListenerImpl.java handleKeepAlive | #14 | done | #337 | `configuration::the_latency_is_smoothed` |
| NET-0372 | After a terminal packet, 15 s for the client to change phase otherwise timeout | server/network/ServerCommonPacketListenerImpl.java checkIfClosed | #51 | done |  | `network::configuration::tests::finish_must_be_acknowledged_within_15_seconds` |
| NET-0373 | Client brand and mod list remembered for debugging | server/network/ServerCommonPacketListenerImpl.java handleCustomPayload | #101 | todo | | |
| NET-0374 | Custom click (custom_click_action) passed to the server | server/network/ServerCommonPacketListenerImpl.java handleCustomClickAction | #101 | todo | | |
| NET-0375 | Refusal of a required resource pack: kick | server/network/ServerCommonPacketListenerImpl.java handleResourcePackResponse | #101 | done |  | `resource_pack::a_required_pack_cannot_be_declined`, `resource_pack::in_the_game_only_a_refusal_of_a_required_pack_counts` |
| NET-0376 | Unsolicited cookie response: "unexpected_query_response" kick | server/network/ServerCommonPacketListenerImpl.java handleCookieResponse | #14 | done | #345 | `configuration::packets_out_of_turn_are_refused` |
| NET-0377 | Disconnection sends the reason then closes after sending; dedicated message on server shutdown | server/network/ServerCommonPacketListenerImpl.java disconnect | #101 | done |  | `network::play::tests::the_last_message_follows_what_was_queued`, `players::tests::a_stop_tells_who_is_about_to_enter` |
| NET-0378 | Flush suspended during the tick then grouped sending | server/network/ServerCommonPacketListenerImpl.java suspendFlushing | #101 | done |  | `network::play::tests::what_was_queued_is_sent_once_the_tick_is_done_with_the_client` |
| NET-0379 | Configuration: sending of the server brand and server links on entry | server/network/ServerConfigurationPacketListenerImpl.java startConfiguration | #10 | done | #324 | `configuration::links_and_codes_of_conduct` |
| NET-0380 | Configuration: sending of the enabled feature flags | server/network/ServerConfigurationPacketListenerImpl.java startConfiguration | #10 | done | #323 | `configuration::the_whole_sequence_reaches_the_play_state` |
| NET-0381 | Sequential configuration tasks (registries, code of conduct, pack, spawn, finish), out-of-task response = error | server/network/ServerConfigurationPacketListenerImpl.java finishCurrentTask | #277 | done | #350 | `resource_pack::the_pack_follows_the_code_of_conduct` |
| NET-0382 | Code of conduct chosen according to the client's language, fallback en_us then first, waiting for acceptance | server/network/ServerConfigurationPacketListenerImpl.java addOptionalTasks | #10 | done | #324 | `configuration::links_and_codes_of_conduct` |
| NET-0383 | Client information remembered during configuration | server/network/ServerConfigurationPacketListenerImpl.java handleClientInformation | #10 | done | #323 | `configuration::the_whole_sequence_reaches_the_play_state` |
| NET-0384 | End of configuration: duplicate and ban rechecked before entering play | server/network/ServerConfigurationPacketListenerImpl.java handleConfigurationFinished | #14 | done | #345 | `players::tests::what_changed_during_the_configuration_is_checked_again` |
| NET-0385 | Unreadable player data: "invalid_player_data" kick | server/network/ServerConfigurationPacketListenerImpl.java handleConfigurationFinished | #14 | done | #337 | `play::invalid_player_data_is_refused_and_kept` |
| NET-0386 | Failure of a configuration task: "configuration_error" kick | server/network/ServerConfigurationPacketListenerImpl.java tick | #14 | done | #337 | `play::a_player_from_another_dimension_or_version_is_refused_and_kept` |
| NET-0387 | Spawn preparation: saved or searched position, radius-3 chunk ticket kept until entering play | server/network/config/PrepareSpawnTask.java Preparing.tick | #20 | done | #352 | `players::tests::a_slow_acknowledgement_still_enters` |
| NET-0388 | Entering play: loading of player data, then saved ender pearls and vehicle | server/network/config/PrepareSpawnTask.java Ready.spawn | #243 | wip |  | (lacks: saved ender pearls and vehicle are not loaded) |
| NET-0389 | Resource pack pushed during configuration, waiting for a terminal response | server/network/config/ServerResourcePackConfigurationTask.java start | #277 | done | #350 | `resource_pack::a_required_pack_cannot_be_declined` |
| NET-0390 | Sequence acknowledgment of block actions sent once per tick (maximum received), negative sequence refused | server/network/ServerGamePacketListenerImpl.java ackBlockChangesUpTo | #101 | done |  | `game::prediction::tests::a_placement_gets_both_blocks_then_one_ack`, `game::prediction::tests::a_negative_sequence_ends_the_connection`, `game::prediction::tests::a_flood_is_answered_by_a_bounded_amount` |
| NET-0391 | Return to configuration from play: waiting for the acknowledgment, other packets ignored | server/network/ServerGamePacketListenerImpl.java switchToConfig | #101 | todo | | |
| NET-0392 | In-game ping returns a pong | server/network/ServerGamePacketListenerImpl.java handlePingRequest | #101 | done |  | `network::play::tests::what_vanilla_answers_or_refuses_on_the_network_thread` |
| NET-0393 | Actions ignored until the client has signaled PlayerLoaded (or 60 ticks elapsed), and between death and respawn | server/network/ServerGamePacketListenerImpl.java hasClientLoaded | #101 | done |  | `game::expel::tests::any_player_action_counts_once_the_client_has_loaded`, `game::death::tests::a_dead_client_is_not_heard_and_a_reconnection_finds_them_dead`, `game::tests::a_position_is_not_taken_before_the_client_is_there` |
| NET-0394 | Movement packet with NaN/infinity: kick | server/network/ServerGamePacketListenerImpl.java handleMovePlayer | #101 | done | #365 | `game::tests::what_is_not_a_movement_is_refused` |
| NET-0395 | Two position packets in the same client tick: kick | server/network/ServerGamePacketListenerImpl.java handleMovePlayer | #102 | done | #365 | `game::tests::what_is_not_a_movement_is_refused` |
| NET-0396 | Command suggestions: one request per tick, only the last one processed, 1000 results max | server/network/ServerGamePacketListenerImpl.java handleCustomCommandSuggestions | #102 | wip |  | `game::commands::tests::the_latest_suggestion_request_is_answered_on_the_tick` (lacks: no test of the limit of 1000 results) |
| NET-0397 | Chat: forbidden characters = "illegal_characters" kick | server/network/ServerGamePacketListenerImpl.java tryHandleChat | #258 | done | #445 | `hostile_chat_packets_put_their_sender_out` |
| NET-0398 | Chat refused if the client has hidden chat | server/network/ServerGamePacketListenerImpl.java tryHandleChat | #258 | done | #445 | `chat_reaches_who_reads_it_each_counting_their_own` |
| NET-0399 | Signed chat: signature chain verified, failure reported to the player | server/network/ServerGamePacketListenerImpl.java getSignedMessage | #258 | done | #481 | `online::players_who_sign_talk_with_the_default_settings`, `network::chain::tests::a_broken_chain_reads_nothing_more` |
| NET-0400 | "Last seen" acknowledgment (window of 20) validated, "chat_validation_failed" kick | server/network/ServerGamePacketListenerImpl.java unpackAndApplyLastSeen | #258 | done |  | `play::hostile_chat_packets_put_their_sender_out`, `network::play::tests::a_client_which_acknowledges_nothing_is_kicked_past_4096_signed_messages` |
| NET-0401 | More than 4096 signed messages awaiting acknowledgment: kick | server/network/ServerGamePacketListenerImpl.java sendPlayerChatMessage | #258 | done | #481 | `network::play::tests::a_client_which_acknowledges_nothing_is_kicked_past_4096_signed_messages` |
| NET-0402 | Signature cache to compact sent messages, increasing chat index | server/network/ServerGamePacketListenerImpl.java sendPlayerChatMessage | #258 | done | #491 | `network::signature_cache::tests::ids_are_those_of_vanillas_cache`, `online::players_who_sign_talk_with_the_default_settings`, `game::chat::tests::chat_reaches_who_reads_it_each_counting_their_own` |
| NET-0403 | Chat session: profile key validated, earlier expiry refused, INITIALIZE_CHAT broadcast | server/network/ServerGamePacketListenerImpl.java handleChatSessionUpdate | #258 | done | #478 | `play::a_verified_chat_session_is_listed_to_everyone` |
| NET-0404 | Unsigned command rejected if enforce-secure-profile and signable arguments | server/network/ServerGamePacketListenerImpl.java performUnsignedChatCommand | #258 | done |  | `game::chat::tests::enforced_secure_profiles_refuse_what_is_not_signed` |
| NET-0405 | Signed command: signed arguments matching exactly the expected arguments, otherwise broken chain | server/network/ServerGamePacketListenerImpl.java collectSignedArguments | #258 | done | #481 | `network::play::tests::signed_commands_must_sign_exactly_what_a_client_signs` |
| NET-0406 | Chat and command anti-spam with configurable thresholds, ops exempt | server/network/ServerGamePacketListenerImpl.java detectRateSpam | #258 | done |  | `game::chat::tests::too_much_chat_expels_who_is_not_an_operator`, `game::commands::tests::too_many_commands_expel_who_is_not_an_operator`, `play::the_configured_spam_threshold_is_the_one_applied` |
| NET-0407 | Chat filtered and broadcast in receive order (chain of futures) | server/network/ServerGamePacketListenerImpl.java handleChat | #258 | todo | | |
| NET-0408 | Sending of chunks in batches at the rate dictated by the client (0.01 to 64/tick), unacknowledged batches limited to 10 | server/network/ServerGamePacketListenerImpl.java handleChunkBatchReceived | #14 | done | #337 | `chunk_view::client_rate_is_bounded` |
| NET-0409 | Debug subscription requests | server/network/ServerGamePacketListenerImpl.java handleDebugSubscriptionRequest | #102 | todo | | |
| NET-0410 | Pending chunks sent from the closest to the farthest; forget sent only if already transmitted | server/network/PlayerChunkSender.java sendNextChunks | #101 | done | #331 | `chunk_view::packets_match_vanilla` |
| NET-0411 | Optional HTTP text filtering, ordered per player; failure = message entirely masked | server/network/ServerTextFilter.java requestMessageProcessing | #102 | todo | | |
| NET-0412 | Partial filter mask and hashesToDrop policy | server/network/ServerTextFilter.java parseMask | #102 | todo | | |
| NET-0413 | v0 text filter (basic key, join/leave notified) | server/network/LegacyTextFilter.java createTextFilterFromConfig | #100 | todo | | |
| NET-0414 | v1 text filter (OAuth by certificate, full filtering events) | server/network/PlayerSafetyServiceTextFilter.java createTextFilterFromConfig | #101 | todo | | |
| NET-0415 | Status sent to the player on arrival unless they arrive by transfer | server/players/PlayerList.java placeNewPlayer | #102 | wip |  | (lacks: no test) |
| NET-0416 | World border: changes broadcast to the players of the dimension | server/players/PlayerList.java addWorldborderListener | #102 | done | | `game::commands::world_border::tests::each_change_is_answered_told_to_all_and_saved` |
| NET-0417 | Latency of all players broadcast every 600 ticks | server/players/PlayerList.java tick | #102 | done |  | `game::tests::the_time_is_sent_every_second_and_the_latency_every_30` |
| NET-0418 | Chat: unsigned or expired message logged "Not Secure"; sender warned if entirely filtered | server/players/PlayerList.java broadcastChatMessage | #258 | wip |  | (lacks: no warning of a wholly filtered message: there is no filter) |
| NET-0419 | Positional broadcast by radius and dimension, excluding one player | server/players/PlayerList.java broadcast | #102 | wip |  | `game::place::tests::the_place_sound_carries_16_blocks`, `game::place::tests::a_placed_block_is_counted_told_and_heard_by_the_others` (lacks: no test that another dimension hears nothing) |
| NET-0420 | Live change of view and simulation distances broadcast to clients | server/players/PlayerList.java setViewDistance | #102 | todo | | |
| NET-0421 | Resolution of an unknown username through the profile service, offline UUID fallback | server/players/CachedUserNameToIdResolver.java get | #102 | done |  | `lists::tests::a_name_is_that_of_who_was_seen_else_its_offline_one`, `network::session::tests::a_profile_is_asked_by_name` |
| NET-0422 | Profile resolution (by name or UUID) with cache for heads and commands | server/players/ProfileResolver.java fetchByName | #102 | wip |  | (lacks: by UUID, heads) |
| NET-0423 | Status rebuilt at most every 5 s or after invalidation | server/MinecraftServer.java tickServer | #100 | wip |  | (lacks: no test of the refresh every 5 seconds) |
| NET-0424 | Status: sample of 12 random players, anonymized if they refuse listing, empty if hide-online-players | server/MinecraftServer.java buildPlayerStatus | #100 | wip |  | `admin::hide_online_players_keeps_the_count_and_drops_the_names` (lacks: no test of the sample of 12 nor of anonymous players) |
| NET-0425 | Favicon server-icon.png exactly 64×64, otherwise ignored | server/MinecraftServer.java loadStatusIcon | #100 | done | #296 | `status::settings_and_icon_shape_the_status` |
| NET-0426 | Status: motd, version, secure chat enforced, contact | server/MinecraftServer.java buildServerStatus | #257 | done | #491 | `online::secure_chat_is_not_announced_as_enforced_unless_it_is`, `online::players_who_sign_talk_with_the_default_settings`, `status::status_and_ping`, `status::settings_and_icon_shape_the_status` |
| NET-0427 | Chat message logged with its decoration | server/MinecraftServer.java logChatMessage | #258 | done | #445 | `players_talk_over_the_network` |
| NET-0428 | allow-connections-to: only connections carrying an authorized _id are accepted | server/dedicated/DedicatedServer.java acceptsConnection | #100 | done |  | `network::connection::tests::connection_ids_are_read_from_the_host_name`, `login::allowed_connection_ids_and_hidden_addresses` |
| NET-0429 | Bug report server link built from bug-report-link after URI validation | server/dedicated/DedicatedServer.java createServerLinks | #100 | done |  | `configuration::links_and_codes_of_conduct`, `configuration::a_bad_link_is_left_out_and_a_long_code_is_not_sent` |
| NET-0430 | Tick time samples sent to debug subscribers | server/dedicated/DedicatedServer.java endMetricsRecordingTick | #100 | todo | | |
| NET-0431 | Typed or labeled server links, sent during configuration | server/ServerLinks.java untrust | #100 | done |  | `configuration::links_and_codes_of_conduct` |
| NET-0432 | GS4 query: one challenge per address, which in practice never expires | server/rcon/thread/QueryThreadGs4.java sendChallenge | #259 | done | #418 | `network::query::tests::only_the_address_of_a_challenge_may_use_it` |
| NET-0433 | GS4 query: basic response (motd, map, players, port, ip) | server/rcon/thread/QueryThreadGs4.java processPacket | #259 | done | #418 | `network::query::tests::the_basic_and_full_responses_are_vanilla_s` |
| NET-0434 | GS4 query: full response with the player list, cached 5 s | server/rcon/thread/QueryThreadGs4.java buildRuleResponse | #259 | done | #418 | `network::query::tests::the_basic_and_full_responses_are_vanilla_s`, `query::a_monitoring_tool_sees_the_player_until_the_server_stops` |
| NET-0435 | GS4 query: after a socket error the socket is opened again (deviation: vanilla tries and fails) | server/rcon/thread/QueryThreadGs4.java recoverSocketError | #259 | done | #418 | `network::query::tests::the_socket_is_opened_again_after_an_error` |
| NET-0436 | Signed chat: linked chain (session, index), monotonic timestamp, otherwise broken chain | network/chat/SignedMessageChain.java decoder | #257 | done | #481 | `network::chain::tests::the_chain_vanilla_signs_is_read_in_order`, `network::chain::tests::a_broken_chain_reads_nothing_more` |
| NET-0437 | Without a profile key: unsigned message accepted unless secure chat is enforced | network/chat/SignedMessageChain.java Decoder.unsigned | #257 | done | #445 | `enforced_secure_profiles_refuse_what_is_not_signed` |
| NET-0438 | Expired profile key or broken chain: messages refused with a reason | network/chat/SignedMessageChain.java decoder | #257 | done | #481 | `network::chain::tests::what_fails_before_the_signature_leaves_the_chain_whole`, `network::chain::tests::a_broken_chain_reads_nothing_more` |
| NET-0439 | Signature verified on header, link and body (content, timestamp, salt, last seen) | network/chat/PlayerChatMessage.java updateSignature | #257 | done | #478 | `signed_chat::tests::the_payload_is_the_one_vanilla_signs`, `network::chain::tests::the_chain_vanilla_signs_is_read_in_order` |
| NET-0440 | Message expired server-side after 5 minutes | network/chat/PlayerChatMessage.java hasExpiredServer | #257 | done | #481 | `network::chain::tests::a_late_message_is_read_and_marked_expired` |
| NET-0441 | Unsigned content (decoration) added only if it differs from the signed text | network/chat/PlayerChatMessage.java withUnsignedContent | #257 | todo | | |
| NET-0442 | Last seen window: offset, acknowledgments, checksum verified | network/chat/LastSeenMessagesValidator.java applyUpdate | #257 | done | #478 | `signed_chat::tests::the_window_accepts_and_refuses_what_vanillas_does` |
| NET-0443 | Cache of 128 signatures updated identically to the client | network/chat/MessageSignatureCache.java push | #257 | done |  | `network::signature_cache::tests::ids_are_those_of_vanillas_cache`, `network::signature_cache::tests::a_full_cache_drops_what_is_pushed_off_its_end` |
| NET-0444 | System message sent as "disguised", filtered player message omitted if it is entirely so | network/chat/OutgoingChatMessage.java create | #257 | wip |  | `game::chat::tests::say_is_a_player_message_only_from_a_signed_command` (lacks: a wholly filtered player message is not left out) |
| NET-0445 | Filter mask: pass, full or partial with characters replaced by # | network/chat/FilterMask.java apply | #257 | todo | | |
| NET-0446 | Profile key signed by Mojang services (SHA1withRSA) validated before use | world/entity/player/ProfilePublicKey.java createValidated | #258 | done | #448 | `only_the_key_the_services_signed_for_the_player_is_accepted`, `chat_sessions_are_checked_before_they_are_listed` |
| NET-0447 | System message too large to encode replaced by a truncated version | server/level/ServerPlayer.java sendSystemMessage | #100 | done |  | `game::commands::tests::a_line_too_long_for_a_component_is_said_not_delivered` |
| NET-0448 | Client chat visibility: full, system only, hidden | server/level/ServerPlayer.java acceptsSystemMessages | #258 | wip |  | `game::chat::tests::chat_reaches_who_reads_it_each_counting_their_own`, `game::commands::tests::a_hidden_chat_runs_the_command_and_reads_no_answer` (lacks: not shown for every system message) |
| NET-0449 | Post-processing visual effects persisted and synchronized | server/level/ServerPlayer.java sendPostEffects | #100 | todo | | |
| NET-0450 | Critical hit and magic critical animations | server/level/ServerPlayer.java crit | #100 | done |  | `game::combat::tests::a_hit_while_falling_is_critical`, `game::combat::tests::sharpness_adds_to_a_blow_and_shows_its_stars` |
| NET-0451 | Cooldown start and end sent to the client | world/item/ServerItemCooldowns.java onCooldownStarted | #102 | done |  | `game::eating::tests::a_cooldown_refuses_until_it_ends_and_says_so`, `game::combat::tests::shield::an_axe_brings_the_shield_down_for_five_seconds` |
| NET-0452 | Swing animation broadcast with duration modulated by haste/fatigue | world/entity/LivingEntity.java swing | #102 | done |  | `game::visibility::tests::haste_shortens_a_swing_and_mining_fatigue_lengthens_it` |
| NET-0453 | Pickup broadcast to tracking players | world/entity/LivingEntity.java take | #102 | done |  | `game::drop::tests::the_take_packet_is_vanillas`, `game::experience::tests::an_orb_touched_gives_its_points_and_flies_to_the_player`, `game::drop::tests::the_first_player_to_have_joined_takes_it` |
| NET-0454 | Limit of 1024 charged projectiles in the component (codec and network) | world/item/component/ChargedProjectiles.java ChargedProjectiles | #102 | wip |  | (lacks: no test of the limit) |
| NET-0455 | Container contents limited to 256 slots (codec and network) | world/item/component/ItemContainerContents.java ItemContainerContents | #102 | wip |  | (lacks: no test of the network limit) |
| NET-0456 | Book: max 100 pages of 1024 characters | world/item/component/WritableBookContent.java WritableBookContent | #102 | done | #1292 | `components::a_component_past_its_bounds_never_costs_the_packet` |
| NET-0457 | Synchronization of ingredient sets and stonecutter recipes | world/item/crafting/RecipeManager.java getSynchronizedItemProperties | #102 | done |  | `inventory::menu::property_sets::tests::the_sets_of_accepted_items_are_vanillas`, `game::window::stonecutter_tests::the_recipes_sent_are_the_bytes_vanilla_sends` |
| NET-0458 | Sending of displayed objectives only (tracked when placed in a slot, stopped when removed) | server/ServerScoreboard.java setDisplayObjective | #100 | done | #1042 | `only_what_is_shown_is_sent` |
| NET-0459 | Packets for starting and stopping the tracking of an objective | server/ServerScoreboard.java getStartTrackingPackets | #100 | done | #1056 | `only_what_is_shown_is_sent`, `scores_are_sent_while_their_objective_is_shown` |
| NET-0460 | Team changes broadcast and waypoint reconnection | server/ServerScoreboard.java onTeamChanged | #100 | todo | | |
| NET-0461 | Sending of modified statistics on request | stats/ServerStatsCounter.java sendStats | #102 | done | #1225 | `game::statistics::tests::the_client_which_asks_is_told_what_changed` |
| NET-0462 | Initial sending of the recipe book and its settings | stats/ServerRecipeBook.java sendInitialRecipeBook | #102 | done | #1000 | `recipe_book::tests::the_file_of_vanilla_is_read_and_written` |
| NET-0463 | Incremental update of visible advancements (first packet = reset) | server/PlayerAdvancements.java flushDirty | #100 | done | #1246, #1343 | `game::advancement_screen::command_tests::a_tick_gathers_its_changes`, `game::advancement_screen::tests::every_join_empties_the_screen_and_tells_all_it_shows` |
| NET-0464 | Advancement tab selection (root with display) | server/PlayerAdvancements.java setSelectedTab | #100 | todo | | |
| NET-0465 | Incoming custom payload: 32767 bytes max, known channels brand and mod list, others ignored | network/protocol/common/ServerboundCustomPayloadPacket.java ServerboundCustomPayloadPacket | #274 | done | #309 | `common::length_limits_match_vanilla` |
| NET-0466 | Outgoing custom payload limited to 1 MiB | network/protocol/common/ClientboundCustomPayloadPacket.java ClientboundCustomPayloadPacket | #274 | done | #309 | `common::encoding_limits_match_vanilla` |
| NET-0467 | Cookie limited to 5120 bytes | network/protocol/common/ClientboundStoreCookiePacket.java ClientboundStoreCookiePacket | #274 | done | #309 | `common::length_limits_match_vanilla` |
| NET-0468 | Transfer: host, port and property table transmitted to the client | network/protocol/common/ClientboundTransferPacket.java ClientboundTransferPacket | #274 | done | #309 | `common::clientbound_bodies_match_vanilla` |
| NET-0469 | Resource pack hash limited to 40 characters | network/protocol/common/ClientboundResourcePackPushPacket.java ClientboundResourcePackPushPacket | #274 | done | #309 | `common::length_limits_match_vanilla` |
| NET-0470 | UTF strings limited per field (32767 by default) on decoding and encoding | network/FriendlyByteBuf.java readUtf | #4 | done | #153 | `codec::string_limits_count_utf16_units` |
| NET-0471 | Untrusted network NBT decoded with a memory quota | network/FriendlyByteBuf.java readNbt | #274 | done | #309 | `common::click_payload_nbt_limits_match_vanilla` |
| NET-0472 | Collections and maps: bounded element count, capped preallocation | network/codec/ByteBufCodecs.java readCount | #274 | done | #310 | `configuration::hostile_counts_and_ids_are_refused` |
| NET-0473 | Length-prefixed values rejected beyond the maximum size | network/codec/ByteBufCodecs.java lengthPrefixed | #4 | done | #153 | `codec::arrays_and_lists_are_bounded` |
| NET-0474 | Entity metadata: sending of modified values only, then non-default values on appearance | network/syncher/SynchedEntityData.java packDirty | #274 | done | #364 | `entity_data::changes_are_sent_once_and_a_newcomer_gets_what_is_not_default` |
| NET-0475 | Command suggestions: one per tick, only the last request processed, 1000 results max | server/network/ServerCommandSuggestionsProvider.java tryProcessRequest | #101 | wip |  | `game::commands::tests::the_latest_suggestion_request_is_answered_on_the_tick` (lacks: no test of the limit of 1000 results) |
| NET-0476 | Compact vector encoding (15 bits per axis with scale), NaN reset to zero and clamping | network/LpVec3.java write | #274 | done | #364 | `play_entity::lp_vec3_limits_match_vanilla` |
| NET-0477 | Packet received on the network thread rescheduled on the server thread | network/protocol/PacketUtils.java ensureRunningOnSameThread | #274 | done | #373 | `players::tests::packets_wait_for_the_tick_and_are_taken_in_order` |
| NET-0478 | Packet batches framed by delimiters, 4096 packets max | network/protocol/BundlerInfo.java startPacketBundling | #274 | done | #364 | `game::visibility::tests::a_newcomer_appears_at_once_and_sees_the_others_once_its_chunks_are_sent` |
| NET-0479 | String validation: encoded and decoded length bounded, negative or truncated rejected | network/Utf8String.java read | #4 | done | #153 | `codec::string_limits_count_utf16_units` |
| NET-0480 | Network game profile: name 16, 16 properties max (name 64, value 32767, signature 1024) | network/codec/ByteBufCodecs.java GAME_PROFILE_PROPERTIES | #257 | done |  | `login::property_count_is_bounded_like_vanilla`, `login::length_limits_match_vanilla` |
| NET-0481 | Size-bounded X.509 network public keys (RSA and XDH) | network/codec/ByteBufCodecs.java x590PublicKeyCodec | #257 | done |  | `login::public_key_and_property_limits_match_vanilla` |
| NET-0482 | Untrusted received NBT subject to a memory quota, trusted NBT without limit | network/codec/ByteBufCodecs.java fromCodecWithRegistries | #274 | done | #309 | `common::text_components_are_trusted` |
| NET-0483 | Network holder: 0 = inline value, otherwise registry id + 1 | network/codec/ByteBufCodecs.java holder | #76 | done |  | `game::commands::sound::tests::the_bytes_of_a_name_and_of_what_to_stop`, `prediction::a_sound_matches_vanilla` |
| NET-0484 | Network HolderSet: 0 = named tag, otherwise size + 1 then ids | network/codec/ByteBufCodecs.java holderSet | #76 | done |  | `components::every_vector_reads_writes_and_rewrites_like_vanilla` |
| NET-0485 | Network OptionalInt: 0 = absent, otherwise value + 1 | network/codec/ByteBufCodecs.java OPTIONAL_VAR_INT | #274 | done | #364 | `play::entry_packets_match_vanilla` |
| NET-0486 | RGB color on 3 bytes, rotation on 1 byte, instant in milliseconds | network/codec/ByteBufCodecs.java RGB_COLOR | #257 | wip |  | `play_entity::entity_packets_match_vanilla` (lacks: no test named for the colour of a waypoint) |
| NET-0487 | Received enum out of range: defined fallback (zero, bound or default value) and not an error | network/codec/EnumStreamCodec.java continuous | #274 | done | #364 | `common::out_of_range_enums_behave_like_vanilla` |
| NET-0488 | Unknown packet identifier or duplicate registration rejected, error naming the packet | network/codec/IdDispatchCodec.java decode | #274 | done | #364 | `login::hostile_bytes` |
| NET-0489 | Sending a player back to the configuration phase and returning to play on request | server/commands/DebugConfigCommand.java config | #100 | todo | | |
| NET-0490 | Entity argument properties encoded as flags (single, players_only) in the command tree | commands/arguments/EntityArgument.java encode | #100 | done |  | `commands::every_argument_type_matches_vanilla` |
| NET-0491 | Command argument signatures: 8 max, names of 16 characters | commands/arguments/ArgumentSignatures.java signCommand | #257 | wip |  | (lacks: no test of the two limits) |
| NET-0492 | Command tree sent filtered by permissions, restricted and executable nodes marked | commands/SuggestionBox.java fillUsableCommands | #100 | done |  | `game::commands::tests::trees::each_level_is_sent_the_tree_of_vanilla` |
| NET-0493 | Clicked command: parsing errors, signature required or permissions required distinguished | commands/SuggestionBox.java verifyCommand | #257 | todo | | |
| NET-0494 | Network-encoded component predicates (64 maximum) | core/component/predicates/DataComponentPredicate.java STREAM_CODEC | #100 | todo | | |
| NET-0495 | Friendly fire and invisible team options encoded in two bits | world/scores/PlayerTeam.java packOptions | #102 | todo | | |
| NET-0496 | Remote slot: comparison by item hash received from the client, cached after a match | world/inventory/RemoteSlot.java matches | #102 | done |  | `game::window::sync_tests::only_what_was_guessed_wrong_is_sent` |
