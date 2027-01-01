# Parity: Configuration

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| CFG-0001 | `server.properties`: `online-mode` | server/dedicated/DedicatedServerProperties.java | #9 | done | #335 | `online::a_verified_player_logs_in_encrypted`, `login::offline_login_and_compression` |
| CFG-0002 | `server.properties`: `prevent-proxy-connections` | server/dedicated/DedicatedServerProperties.java | #9 | done | #335 | `online::a_verified_player_logs_in_encrypted` |
| CFG-0003 | `server.properties`: `server-ip` | server/dedicated/DedicatedServerProperties.java | #7 | done | #296 | `settings::the_server_listens_on_the_configured_address_only` |
| CFG-0004 | `server.properties`: `allow-flight` | server/dedicated/DedicatedServerProperties.java | #282 | done | #386 | `game::expel::tests::hovering_is_put_out_after_eighty_ticks`, `admin::a_bot_that_hovers_is_put_out_unless_allow_flight` |
| CFG-0005 | `server.properties`: `motd` | server/dedicated/DedicatedServerProperties.java | #7 | done | #296 | `status::settings_and_icon_shape_the_status` |
| CFG-0006 | `server.properties`: `status-contact-details` | server/dedicated/DedicatedServerProperties.java | #282 | done | #518 | `status::settings_and_icon_shape_the_status` |
| CFG-0007 | `server.properties`: `enable-code-of-conduct` | server/dedicated/DedicatedServerProperties.java | #282 | done | #324 | `configuration::links_and_codes_of_conduct` |
| CFG-0008 | `server.properties`: `bug-report-link` | server/dedicated/DedicatedServerProperties.java | #282 | done | #324 | `configuration::links_are_checked_as_java_does` |
| CFG-0009 | `server.properties`: `force-gamemode` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `admin::gamemode_applies_to_newcomers_and_force_gamemode_to_everyone` |
| CFG-0010 | `server.properties`: `enforce-whitelist` | server/dedicated/DedicatedServerProperties.java | #251 | done |  | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once` |
| CFG-0011 | `server.properties`: `difficulty` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `admin::difficulty_is_that_of_the_settings_and_hardcore_that_of_the_world` |
| CFG-0012 | `server.properties`: `gamemode` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `admin::gamemode_applies_to_newcomers_and_force_gamemode_to_everyone` |
| CFG-0013 | `server.properties`: `level-name` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `admin::level_name_and_max_players_reach_the_world_and_the_client` |
| CFG-0014 | `server.properties`: `server-port` | server/dedicated/DedicatedServerProperties.java | #7 | done | #296 | `status::an_occupied_port_fails_cleanly_and_the_option_overrides_it` |
| CFG-0015 | `server.properties`: `management-server-enabled` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0016 | `server.properties`: `management-server-host` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0017 | `server.properties`: `management-server-port` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0018 | `server.properties`: `management-server-secret` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0019 | `server.properties`: `management-server-tls-enabled` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0020 | `server.properties`: `management-server-tls-keystore` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0021 | `server.properties`: `management-server-tls-keystore-password` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0022 | `server.properties`: `management-server-allowed-origins` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0023 | `server.properties`: `announce-player-achievements` | server/dedicated/DedicatedServerProperties.java | #220 | todo | | |
| CFG-0024 | `server.properties`: `enable-query` | server/dedicated/DedicatedServerProperties.java | #282 | done | #418 | `query::a_monitoring_tool_sees_the_player_until_the_server_stops`, `query::the_query_is_off_by_default` |
| CFG-0025 | `server.properties`: `query.port` | server/dedicated/DedicatedServerProperties.java | #282 | done | #418 | `network::query::tests::an_unusable_port_disables_the_query`, `network::query::tests::listens_on_a_socket_and_frees_it_when_dropped`, `config::tests::defaults_fill_an_empty_file` |
| CFG-0026 | `server.properties`: `enable-rcon` | server/dedicated/DedicatedServerProperties.java | #282 | done | #441 | `rcon_is_off_by_default_and_without_a_password` |
| CFG-0027 | `server.properties`: `rcon.port` | server/dedicated/DedicatedServerProperties.java | #282 | done | #441 | `it_does_not_listen_without_a_password_or_a_port` |
| CFG-0028 | `server.properties`: `rcon.password` | server/dedicated/DedicatedServerProperties.java | #282 | done | #441 | `a_password_opens_the_console_and_never_reaches_the_log` |
| CFG-0029 | `server.properties`: `hardcore` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `admin::difficulty_is_that_of_the_settings_and_hardcore_that_of_the_world` |
| CFG-0030 | `server.properties`: `use-native-transport` | server/dedicated/DedicatedServerProperties.java | #530 | todo | | |
| CFG-0031 | `server.properties`: `spawn-protection` | server/dedicated/DedicatedServerProperties.java | #282 | done | #518 | `breaking::spawn_protection_is_that_of_the_setting`, `game::place::tests::operators_alone_build_around_the_spawn` |
| CFG-0032 | `server.properties`: `op-permission-level` | server/dedicated/DedicatedServerProperties.java | #248 | done |  | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once` |
| CFG-0033 | `server.properties`: `function-permission-level` | server/dedicated/DedicatedServerProperties.java | #237 | todo | | |
| CFG-0034 | `server.properties`: `max-tick-time` | server/dedicated/DedicatedServerProperties.java | #13 | done | #283 | `tick::the_watchdog_fires_past_max_tick_time`, `server::tests::the_watchdog_forces_the_exit_of_a_hung_tick_after_10_seconds` |
| CFG-0035 | `server.properties`: `max-chained-neighbor-updates` | server/dedicated/DedicatedServerProperties.java | #282 | done | #494 | `breaking::the_neighbour_updates_stop_at_the_configured_number` |
| CFG-0036 | `server.properties`: `rate-limit` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `play::a_player_over_the_rate_limit_is_put_out` |
| CFG-0037 | `server.properties`: `command-spam-threshold-seconds` | server/dedicated/DedicatedServerProperties.java | #282 | done | #472 | `play::the_configured_spam_threshold_is_the_one_applied` |
| CFG-0038 | `server.properties`: `chat-spam-threshold-seconds` | server/dedicated/DedicatedServerProperties.java | #282 | done | #494 | `play::the_configured_chat_spam_threshold_is_the_one_applied` |
| CFG-0039 | `server.properties`: `view-distance` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `play::a_player_enters_sees_the_world_moves_and_leaves` |
| CFG-0040 | `server.properties`: `simulation-distance` | server/dedicated/DedicatedServerProperties.java | #282 | done | #472 | `admin::level_name_and_max_players_reach_the_world_and_the_client`, `game::items::tests::the_simulation_distance_says_how_far_items_tick` |
| CFG-0041 | `server.properties`: `max-players` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `play::the_lists_keep_players_out` |
| CFG-0042 | `server.properties`: `network-compression-threshold` | server/dedicated/DedicatedServerProperties.java | #8 | done | #312 | `login::offline_login_and_compression` |
| CFG-0043 | `server.properties`: `broadcast-rcon-to-ops` | server/dedicated/DedicatedServerProperties.java | #282 | done | #441 | `operators_do_not_hear_of_rcon_when_it_is_not_broadcast` |
| CFG-0044 | `server.properties`: `broadcast-console-to-ops` | server/dedicated/DedicatedServerProperties.java | #282 | done | #472 | `admin::a_console_command_reaches_the_operators_unless_they_are_not_to_be_told` |
| CFG-0045 | `server.properties`: `max-world-size` | server/dedicated/DedicatedServerProperties.java | #37 | done | | `game::tests::the_border_announces_max_world_size`, `game::breathing::tests::past_the_safe_zone_of_the_border_the_damage_grows` |
| CFG-0046 | `server.properties`: `sync-chunk-writes` | server/dedicated/DedicatedServerProperties.java | #282 | done | #512 | `players::tests::chunk_writes_wait_for_the_disk_unless_the_setting_says_otherwise`, `region::storage::tests::only_a_synced_storage_waits_for_the_disk_after_its_writes` |
| CFG-0047 | `server.properties`: `region-file-compression` | server/dedicated/DedicatedServerProperties.java | #282 | done | #472 | `players::tests::changed_chunks_are_written_when_unloaded_and_at_the_stop` |
| CFG-0048 | `server.properties`: `enable-jmx-monitoring` | server/dedicated/DedicatedServerProperties.java | #530 | todo | | |
| CFG-0049 | `server.properties`: `enable-status` | server/dedicated/DedicatedServerProperties.java | #7 | done | #296 | `status::closes_without_a_word` |
| CFG-0050 | `server.properties`: `enable-legacy-status` | server/dedicated/DedicatedServerProperties.java | #7 | done | #296 | `status::legacy_ping` |
| CFG-0051 | `server.properties`: `hide-online-players` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `admin::hide_online_players_keeps_the_count_and_drops_the_names` |
| CFG-0052 | `server.properties`: `entity-broadcast-range-percentage` | server/dedicated/DedicatedServerProperties.java | #282 | done | #518 | `items::the_broadcast_range_percentage_hides_the_players_farther_off`, `game::items::tests::the_broadcast_range_percentage_hides_the_items_farther_off`, `game::visibility::tests::the_broadcast_range_percentage_shortens_the_sight`, `config::tests::invalid_values_become_defaults_and_bounds_apply`, `config::tests::values_vanilla_throws_on` |
| CFG-0053 | `server.properties`: `text-filtering-config` | server/dedicated/DedicatedServerProperties.java | #100 | todo | | |
| CFG-0054 | `server.properties`: `text-filtering-version` | server/dedicated/DedicatedServerProperties.java | #100 | todo | | |
| CFG-0055 | `server.properties`: `player-idle-timeout` | server/dedicated/DedicatedServerProperties.java | #282 | done | #386 | `game::expel::tests::what_counts_as_an_action_is_that_of_vanilla` |
| CFG-0056 | `server.properties`: `status-heartbeat-interval` | server/dedicated/DedicatedServerProperties.java | #261 | todo | | |
| CFG-0057 | `server.properties`: `white-list` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `play::the_lists_keep_players_out` |
| CFG-0058 | `server.properties`: `enforce-secure-profile` | server/dedicated/DedicatedServerProperties.java | #282 | done | #518 | `online::what_is_not_signed_is_refused_unless_the_setting_says_otherwise`, `online::secure_chat_is_not_announced_as_enforced_unless_it_is`, `online::players_who_sign_talk_with_the_default_settings` |
| CFG-0059 | `server.properties`: `log-ips` | server/dedicated/DedicatedServerProperties.java | #282 | done | #312 | `login::allowed_connection_ids_and_hidden_addresses` |
| CFG-0060 | `server.properties`: `pause-when-empty-seconds` | server/dedicated/DedicatedServerProperties.java | #13 | done | #283 | `tick::an_empty_server_pauses_until_a_player_joins`, `world::the_world_is_saved_when_the_empty_server_pauses`, `play::a_connected_player_keeps_the_server_awake` |
| CFG-0061 | `server.properties`: `allowed-connection-ids` | server/dedicated/DedicatedServerProperties.java | #282 | done | #312 | `login::allowed_connection_ids_and_hidden_addresses` |
| CFG-0062 | `server.properties`: `key-rotation-period-seconds` | server/dedicated/DedicatedServerProperties.java | #282 | done | #518 | `status::a_period_of_zero_or_less_renews_the_keys_every_time`, `network::status::tests::the_rotation_period_of_the_settings_is_that_of_the_keys` |
| CFG-0063 | `server.properties`: `accepts-transfers` | server/dedicated/DedicatedServerProperties.java | #282 | done | #374 | `login::handshake_refusals` |
| CFG-0064 | `server.properties`: `level-seed` | server/dedicated/DedicatedServerProperties.java | #303 | done | #316 | `world::creates_then_reopens_a_world_under_its_lock` |
| CFG-0065 | `server.properties`: `generate-structures` | server/dedicated/DedicatedServerProperties.java | #303 | done | #316 | `world::creates_then_reopens_a_world_under_its_lock` |
| CFG-0066 | `server.properties`: `generator-settings` | server/dedicated/DedicatedServerProperties.java | #303 | done | #316 | `world::generator_settings_shape_the_flat_world` |
| CFG-0067 | `server.properties`: `level-type` | server/dedicated/DedicatedServerProperties.java | #303 | done | #316 | `world::other_presets_are_stored_but_never_flattened` |
| CFG-0068 | `server.properties`: `resource-pack-id` | server/dedicated/DedicatedServerProperties.java | #277 | done | #350 | `resource_pack::tests::the_options_make_the_pack` |
| CFG-0069 | `server.properties`: `resource-pack` | server/dedicated/DedicatedServerProperties.java | #277 | done | #350 | `resource_pack::tests::the_options_make_the_pack` |
| CFG-0070 | `server.properties`: `resource-pack-sha1` | server/dedicated/DedicatedServerProperties.java | #277 | done | #350 | `resource_pack::tests::the_options_make_the_pack` |
| CFG-0071 | `server.properties`: `resource-pack-hash` | server/dedicated/DedicatedServerProperties.java | #277 | done | #350 | `resource_pack::tests::the_options_make_the_pack` |
| CFG-0072 | `server.properties`: `require-resource-pack` | server/dedicated/DedicatedServerProperties.java | #277 | done | #350 | `resource_pack::a_required_pack_cannot_be_declined` |
| CFG-0073 | `server.properties`: `resource-pack-prompt` | server/dedicated/DedicatedServerProperties.java | #300 | done |  | `resource_pack::tests::the_prompt_is_what_can_be_read_of_it`, `resource_pack::a_required_pack_cannot_be_declined` |
| CFG-0074 | `server.properties`: `initial-enabled-packs` | server/dedicated/DedicatedServerProperties.java | #241 | todo | | |
| CFG-0075 | `server.properties`: `initial-disabled-packs` | server/dedicated/DedicatedServerProperties.java | #241 | todo | | |
| CFG-0076 | Launch argument `--nogui` | server/Main.java | #282 | done | #374 | `admin::nogui_and_server_id_are_taken_without_a_warning` |
| CFG-0077 | Launch argument `--initSettings` | server/Main.java | #6 | done | #271 | `main::creates_files_keeps_unknown_keys_and_requires_the_eula` |
| CFG-0078 | Launch argument `--demo` | server/Main.java | #528 | todo | | |
| CFG-0079 | Launch argument `--bonusChest` | server/Main.java | #528 | todo | | |
| CFG-0080 | Launch argument `--forceUpgrade` | server/Main.java | #39 | todo | | |
| CFG-0081 | Launch argument `--eraseCache` | server/Main.java | #39 | todo | | |
| CFG-0082 | Launch argument `--recreateRegionFiles` | server/Main.java | #39 | todo | | |
| CFG-0083 | Launch argument `--safeMode` | server/Main.java | #39 | todo | | |
| CFG-0084 | Launch argument `--help` | server/Main.java | #282 | done | #374 | `admin::help_prints_the_options_and_does_nothing_else` |
| CFG-0085 | Launch argument `--universe` | server/Main.java | #282 | done | #316 | `world::universe_and_world_choose_the_folder_locked_while_the_server_runs` |
| CFG-0086 | Launch argument `--world` | server/Main.java | #282 | done | #316 | `world::universe_and_world_choose_the_folder_locked_while_the_server_runs` |
| CFG-0087 | Launch argument `--port` | server/Main.java | #7 | done | #296 | `status::an_occupied_port_fails_cleanly_and_the_option_overrides_it` |
| CFG-0088 | Launch argument `--serverId` | server/Main.java | #282 | done | #374 | `tests::server_id_names_the_server_in_its_crash_reports` |
| CFG-0089 | Launch argument `--jfrProfile` | server/Main.java | #530 | todo | | |
| CFG-0090 | Launch argument `--pidFile` | server/Main.java | #282 | done | #374 | `admin::pid_file_holds_the_process_id_even_without_the_eula` |
| CFG-0091 | Game rules disabling the movement check (player, elytra) | server/network/ServerGamePacketListenerImpl.java shouldCheckPlayerMovement | #134 | wip |  | `game::movement::tests::without_player_movement_check_no_move_is_too_quick`, `players::tests::the_game_starts_with_the_game_rules_of_its_world` (lacks: elytra_movement_check) |
| CFG-0092 | Conversion of old text lists and player files to UUID at startup | server/players/OldUsersConverter.java convertPlayers | #529 | todo | | |
| CFG-0093 | 20 TPS tick loop with catch-up and a rate-limited "Can't keep up" warning | server/MinecraftServer.java runServer | #13 | done | #283 | `tick::overload_skips_ticks_and_warns_at_most_every_15_seconds` |
| CFG-0094 | Tick sprinting (no waiting) | server/MinecraftServer.java runServer | #288 | done | | `tick::pace_tests::a_tick_lasts_what_the_rate_asks_and_a_sprint_waits_for_nothing` |
| CFG-0095 | Crash report written to crash-reports/ then clean shutdown | server/MinecraftServer.java runServer | #13 | done | #283 | `server::a_panic_writes_a_report_and_stops_the_server` |
| CFG-0096 | Incoming packets processed at the start of each tick | server/MinecraftServer.java processPacketsAndTick | #282 | done | #518 | `players::tests::a_turn_of_the_server_answers_what_had_arrived`, `tick::tests::what_arrived_is_taken_before_each_tick_is_played`, `play::a_player_enters_sees_the_world_moves_and_leaves` |
| CFG-0097 | pause-when-empty-seconds: save, then only the network is ticked | server/MinecraftServer.java tickServer | #23 | done | #401 | `tick::tests::the_world_is_saved_every_6000_ticks_and_when_pausing` |
| CFG-0098 | Autosave every 300 s (ticks computed from the tick rate, minimum 100) | server/MinecraftServer.java computeNextAutosaveInterval | #282 | done | #472 | `tick::tests::the_world_is_saved_every_6000_ticks_and_when_pausing` |
| CFG-0099 | Time synchronization to clients every second | server/MinecraftServer.java tickChildren | #282 | done | #374 | `game::tests::the_time_is_sent_every_second_and_the_latency_every_30` |
| CFG-0100 | Shutdown: connections closed, players saved and kicked, chunks drained, worlds saved, lock released | server/MinecraftServer.java stopServer | #282 | done | #472 | `play::a_player_comes_back_where_it_was_even_after_a_restart`, `players::tests::save::a_full_save_writes_the_players_and_the_time_and_so_does_the_stop` |
| CFG-0101 | World spawn point: change broadcast, adjusted to the border | server/MinecraftServer.java setRespawnData | #255 | wip |  | `game::commands::spawn::tests::a_moved_world_spawn_is_handed_over_once`, `game::commands::spawn::tests::every_player_is_told_of_a_new_world_spawn_once` (lacks: the point is not brought within the world border) |
| CFG-0102 | Debug world: frozen ticks, spectator, noon, fixed rules | server/MinecraftServer.java setupDebugLevel | #214 | todo | | |
| CFG-0103 | Hardcore forces hard difficulty; difficulty lock respected | server/MinecraftServer.java setDifficulty | #252 | wip |  | `game::commands::tests::the_seed_can_be_copied_and_hardcore_stays_hard` (lacks: no test that a locked difficulty is kept) |
| CFG-0104 | Live effects of game rules on clients (reduced debug, limited crafting, immediate respawn, locator bar, time) | server/MinecraftServer.java onGameRuleChanged | #217 | wip |  | `game::commands::gamerule::tests::stopping_the_time_tells_the_clocks` (lacks: reduced debug info, limited crafting, immediate respawn, locator bar; only time) |
| CFG-0105 | Low disk space warning and chunk I/O error reports | server/MinecraftServer.java reportChunkSaveFailure | #282 | done | #520 | `disk::tests::a_chunk_failure_is_reported_unless_the_disk_is_full`, `chunks::a_player_is_told_when_the_chunks_where_it_appears_cannot_be_loaded`, `players::tests::an_autosave_on_a_low_disk_warns_the_administrators`, `chunks::tests::a_misplaced_chunk_is_reported`, `entities::tests::a_misplaced_entity_chunk_is_reported`, `chunks::a_misplaced_chunk_is_reported_in_the_debug_folder`, `disk::tests::a_world_name_is_sanitized_as_vanilla_does` |
| CFG-0106 | Recordable debug/performance report (metrics) | server/MinecraftServer.java saveDebugReport | #269 | todo | | |
| CFG-0107 | Console: stdin lines run as commands on the server thread | server/dedicated/DedicatedServer.java handleConsoleInput | #282 | done | #472 | `stop::a_console_command_runs_in_a_flat_world` |
| CFG-0108 | Startup: clean failure if the port is in use | server/dedicated/DedicatedServer.java initServer | #7 | done | #296 | `status::an_occupied_port_fails_cleanly_and_the_option_overrides_it` |
| CFG-0109 | Offline mode warning | server/dedicated/DedicatedServer.java initServer | #9 | done | #334 | `online::offline_mode_is_announced` |
| CFG-0110 | code-of-conduct: codeofconduct/<language>.txt files without outgoing links, color codes removed | server/dedicated/DedicatedServer.java readCodeOfConducts | #282 | done | #324 | `configuration::codes_of_conduct_lose_their_colors_and_line_ends`, `configuration::links_and_codes_of_conduct`, `network::configuration::settings::tests::links_out_of_the_folder_and_repeated_languages_are_refused` |
| CFG-0111 | Force-gamemode applied to players on connection and on change | server/dedicated/DedicatedServer.java setForceGameMode | #249 | done |  | `admin::gamemode_applies_to_newcomers_and_force_gamemode_to_everyone`, `game::commands::result_tests::a_forced_game_mode_counts_those_it_changes` |
| CFG-0112 | Secure profile effective only if online-mode and services keys available | server/dedicated/DedicatedServer.java enforceSecureProfile | #257 | done | #448 | `without_the_keys_of_the_services_nothing_is_enforced`, `a_verified_player_enters_the_world_with_its_textures`, `players_talk_over_the_network`, `players::tests::the_rules_of_chat_are_those_of_the_settings` |
| CFG-0113 | Entity broadcast range scaled by percentage | server/dedicated/DedicatedServer.java getScaledTrackingDistance | #282 | done | #494 | `items::the_broadcast_range_percentage_hides_the_players_farther_off` |
| CFG-0114 | Properties changed live then written back to server.properties | server/dedicated/DedicatedServer.java setMotd | #255 | wip |  | `players::tests::admin::op_and_whitelist_change_who_may_do_what_at_once` (lacks: only white-list and player-idle-timeout are written back) |
| CFG-0115 | Optional JMX monitoring | server/dedicated/DedicatedServer.java initServer | #530 | todo | | |
| CFG-0116 | Watchdog: tick longer than max-tick-time = thread dump, report and forced shutdown | server/dedicated/ServerWatchdog.java run | #282 | done | #374 | `server::tests::the_watchdog_forces_the_exit_of_a_hung_tick_after_10_seconds` |
| CFG-0117 | server.properties read as UTF-8 with ISO-8859-1 fallback, invalid values replaced, file rewritten in full | server/dedicated/Settings.java loadFromFile | #6 | done | #271 | `properties::encodings` |
| CFG-0118 | Legacy keys migrated then removed | server/dedicated/Settings.java getLegacy | #6 | done | #271 | `config::legacy_keys_are_removed` |
| CFG-0119 | Validation and accepted values (number or name for difficulty/gamemode, world presets, initial datapacks) | server/dedicated/DedicatedServerProperties.java DedicatedServerProperties | #282 | done | #518 | `config::tests::difficulty_and_gamemode`, `generator::tests::level_types_are_presets_or_legacy_names`, `config::tests::initial_packs_are_lists` |
| CFG-0120 | eula.txt created with eula=false and refusal to start without agreement | server/Main.java main | #6 | done | #271 | `main::creates_files_keeps_unknown_keys_and_requires_the_eula` |
| CFG-0121 | Options --nogui, --universe, --world, --port, --serverId, --pidFile, --help | server/Main.java main | #282 | done | #374 | `world::universe_and_world_choose_the_folder_locked_while_the_server_runs`, `status::an_occupied_port_fails_cleanly_and_the_option_overrides_it`, `admin::pid_file_holds_the_process_id_even_without_the_eula`, `admin::help_prints_the_options_and_does_nothing_else`, `admin::nogui_and_server_id_are_taken_without_a_warning`, `tests::server_id_names_the_server_in_its_crash_reports` |
| CFG-0122 | Options --demo, --bonusChest, --safeMode, --initSettings | server/Main.java main | #528 | wip |  | `settings::init_settings_writes_the_files_and_stops_even_with_the_eula_agreed` (lacks: --demo, --bonusChest and --safeMode do nothing) |
| CFG-0123 | Option --jfrProfile | server/Main.java main | #530 | todo | | |
| CFG-0124 | System shutdown hook triggering a clean shutdown | server/Main.java main | #13 | done | #283 | `stop::signals_stop_the_server_cleanly` |
| CFG-0125 | Swing graphical interface (only to be noted, disabled by --nogui) | server/gui/MinecraftServerGui.java showFrameFor | #282 | done | #518 | `admin::nogui_and_server_id_are_taken_without_a_warning` |
| CFG-0126 | Server pack: sha1 takes priority over the deprecated resource-pack-hash, warning if missing or invalid | server/dedicated/DedicatedServerProperties.java getServerPackInfo | #277 | done | #350 | `resource_pack::what_is_wrong_with_the_options_is_warned_about` |
| CFG-0127 | Server pack: UUID derived from the URL if resource-pack-id is absent, pack ignored if UUID invalid | server/dedicated/DedicatedServerProperties.java getServerPackInfo | #277 | done | #350 | `resource_pack::tests::the_options_make_the_pack`, `resource_pack::tests::identifiers_are_those_of_java` |
| CFG-0128 | Pack prompt: JSON component, ignored with a warning if invalid | server/dedicated/DedicatedServerProperties.java parseResourcePackPrompt | #300 | done |  | `resource_pack::tests::the_prompt_is_what_can_be_read_of_it` |
| CFG-0129 | Test server arguments: universe (recreated), JUnit report, tests, verify, repeatCount, packs | gametest/framework/GameTestMainUtil.java runGameTestServer | #270 | todo | | |
