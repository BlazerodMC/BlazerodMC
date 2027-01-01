# Parity: Data

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| DAT-0001 | `blasting` recipe | reports/registries.json (recipe_serializer) | #82 | done | #546 | furnace::tests::each_furnace_has_its_recipes, furnace::tests::ticks_like_vanilla |
| DAT-0002 | `brewing` recipe | reports/registries.json (recipe_serializer) | #82 | done | #813 | `brewing::tests::recipes_are_those_of_vanilla` |
| DAT-0003 | `campfire_cooking` recipe | reports/registries.json (recipe_serializer) | #82 | done | #962 | furnace::tests::each_furnace_has_its_recipes, game::campfires::tests |
| DAT-0004 | `crafting_decorated_pot` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0005 | `crafting_dye` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0006 | `crafting_imbue` recipe | reports/registries.json (recipe_serializer) | #82 | done | #874 | `crafting::tests::arrows_around_a_lingering_potion_take_its_potion` |
| DAT-0007 | `crafting_shaped` recipe | reports/registries.json (recipe_serializer) | #82 | done |  | `crafting::tests::every_vanilla_recipe_is_found_from_its_ingredients`, `crafting::tests::a_shape_is_trimmed_mirrored_and_keeps_its_holes` |
| DAT-0008 | `crafting_shapeless` recipe | reports/registries.json (recipe_serializer) | #82 | done |  | `crafting::tests::every_vanilla_recipe_is_found_from_its_ingredients`, `crafting::tests::shapeless_gives_each_ingredient_its_own_stack` |
| DAT-0009 | `crafting_special_bannerduplicate` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0010 | `crafting_special_bookcloning` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0011 | `crafting_special_firework_rocket` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1122 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0012 | `crafting_special_firework_star` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1122 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0013 | `crafting_special_firework_star_fade` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1122 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0014 | `crafting_special_mapextending` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0015 | `crafting_special_repairitem` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0016 | `crafting_special_shielddecoration` recipe | reports/registries.json (recipe_serializer) | #82 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0017 | `crafting_transmute` recipe | reports/registries.json (recipe_serializer) | #82 | done |  | `crafting::tests::a_transmutation_keeps_the_components_of_its_input`, `crafting::tests::a_transmutation_needs_its_material` |
| DAT-0018 | `smelting` recipe | reports/registries.json (recipe_serializer) | #82 | done | #546 | furnace::tests::each_furnace_has_its_recipes, furnace::tests::ticks_like_vanilla |
| DAT-0019 | `smithing_transform` recipe | reports/registries.json (recipe_serializer) | #83 | done | #760 | `inventory::menu::smithing::tests::every_result_is_what_vanilla_assembles` |
| DAT-0020 | `smithing_trim` recipe | reports/registries.json (recipe_serializer) | #83 | done | #760 | `inventory::menu::smithing::tests::every_result_is_what_vanilla_assembles` |
| DAT-0021 | `smoking` recipe | reports/registries.json (recipe_serializer) | #83 | done | #546 | furnace::tests::each_furnace_has_its_recipes |
| DAT-0022 | `stonecutting` recipe | reports/registries.json (recipe_serializer) | #83 | done | #748 | `game::window::stonecutter_tests::the_recipes_sent_are_the_bytes_vanilla_sends` |
| DAT-0023 | `apply_bonus` loot function | reports/registries.json (loot_function_type) | #85 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0024 | `copy_components` loot function | reports/registries.json (loot_function_type) | #85 | wip |  | `game::drops::entity::tests::the_components_are_those_of_vanilla` (lacks: sources other than the block entity, and `exclude`) |
| DAT-0025 | `copy_custom_data` loot function | reports/registries.json (loot_function_type) | #85 | todo | | |
| DAT-0026 | `copy_name` loot function | reports/registries.json (loot_function_type) | #85 | todo | | |
| DAT-0027 | `copy_state` loot function | reports/registries.json (loot_function_type) | #85 | wip |  | `game::drops::entity::tests::the_components_are_those_of_vanilla` (lacks: the `properties` list of the table is not read (honey_level and copper_golem_pose only)) |
| DAT-0028 | `discard` loot function | reports/registries.json (loot_function_type) | #85 | todo | | |
| DAT-0029 | `enchant_randomly` loot function | reports/registries.json (loot_function_type) | #85 | wip | #738, #747, #901 | `loot::fill_tests::chests_are_filled_as_vanilla_fills_them`: only with `options`, once, on the entry of an item, `loot::fill_tests::a_book_enchanted_is_one_book`, `loot::fill_tests::a_stack_is_enchanted_with_levels_once_and_from_known_options` (lacks: only once, in the entry of an item; a table which adds to what the stack has is refused) |
| DAT-0030 | `enchant_with_levels` loot function | reports/registries.json (loot_function_type) | #85 | wip | #901 | `loot::fill_tests::chests_are_filled_as_vanilla_fills_them`: once, on the entry of an item; no additional trade cost, `loot::fill_tests::whatever_is_enchanted_with_levels_gets_what_vanilla_gives_it`, `loot::fill_tests::a_stack_is_enchanted_with_levels_once_and_from_known_options` (lacks: only once, in the entry of an item; a table which adds to what the stack has is refused) |
| DAT-0031 | `enchanted_count_increase` loot function | reports/registries.json (loot_function_type) | #85 | done | | `the_table_of_cows_cooks_what_burns_and_gives_more_to_looting` |
| DAT-0032 | `exploration_map` loot function | reports/registries.json (loot_function_type) | #85 | wip | #932 | `the_chest_opens_once_its_map_is_found`: the maps to buried treasure only, `loot::fill_tests::the_tables_of_maps_tell_what_their_map_leads_to`, `loot::tests::what_is_not_handled_of_an_exploration_map_refuses_its_table` (lacks: only the red_x mark and skip_existing_chunks=false) |
| DAT-0033 | `explosion_decay` loot function | reports/registries.json (loot_function_type) | #85 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0034 | `fill_player_head` loot function | reports/registries.json (loot_function_type) | #85 | todo | | |
| DAT-0035 | `filtered` loot function | reports/registries.json (loot_function_type) | #85 | wip | #932 | `what_is_not_handled_of_an_exploration_map_refuses_its_table`: the filter of those maps only (lacks: only the map_id filter with discard in loot tables (and an enchantment filter in trades)) |
| DAT-0036 | `furnace_smelt` loot function | reports/registries.json (loot_function_type) | #85 | done | | `the_table_of_cows_cooks_what_burns_and_gives_more_to_looting` |
| DAT-0037 | `limit_count` loot function | reports/registries.json (loot_function_type) | #85 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0038 | `modify_contents` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0039 | `sequence` loot function | reports/registries.json (loot_function_type) | #86 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0040 | `set_attributes` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0041 | `set_banner_pattern` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0042 | `set_book_cover` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0043 | `set_components` loot function | reports/registries.json (loot_function_type) | #86 | wip | #1099 | `loot::tests::the_trial_rewards_match_vanilla_to_their_components` (lacks: only the trim component) |
| DAT-0044 | `set_contents` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0045 | `set_count` loot function | reports/registries.json (loot_function_type) | #86 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0046 | `set_custom_data` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0047 | `set_custom_model_data` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0048 | `set_damage` loot function | reports/registries.json (loot_function_type) | #86 | done | | `loot::tests::the_trial_rewards_match_vanilla_to_their_components` |
| DAT-0049 | `set_enchantments` loot function | reports/registries.json (loot_function_type) | #86 | done | | `loot::tests::the_trial_rewards_match_vanilla_to_their_components` |
| DAT-0050 | `set_firework_explosion` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0051 | `set_fireworks` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0052 | `set_instrument` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0053 | `set_item` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0054 | `set_loot_table` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0055 | `set_lore` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0056 | `set_name` loot function | reports/registries.json (loot_function_type) | #86 | todo | | |
| DAT-0057 | `set_ominous_bottle_amplifier` loot function | reports/registries.json (loot_function_type) | #86 | done | | `loot::tests::the_trial_rewards_match_vanilla_to_their_components` |
| DAT-0058 | `set_potion` loot function | reports/registries.json (loot_function_type) | #86 | done | #738 | `loot::fill_tests::chests_are_filled_as_vanilla_fills_them` |
| DAT-0059 | `set_random_dyes` loot function | reports/registries.json (loot_function_type) | #87 | wip | #1174 | `loot::trade::tests::leather_comes_dyed_arrows_tipped_and_stew_with_an_effect` (lacks: villager trades only, loot tables refuse it) |
| DAT-0060 | `set_random_potion` loot function | reports/registries.json (loot_function_type) | #87 | wip | #1174 | `loot::trade::tests::leather_comes_dyed_arrows_tipped_and_stew_with_an_effect` (lacks: villager trades only, loot tables refuse it) |
| DAT-0061 | `set_stew_effect` loot function | reports/registries.json (loot_function_type) | #87 | wip | #855 | `loot::fill_tests::chests_are_filled_as_vanilla_fills_them`: once, on the entry of an item, `loot::fill_tests::a_stew_and_an_enchanted_armour_are_given_their_components` (lacks: only once, in the entry of an item) |
| DAT-0062 | `set_writable_book_pages` loot function | reports/registries.json (loot_function_type) | #87 | todo | | |
| DAT-0063 | `set_written_book_pages` loot function | reports/registries.json (loot_function_type) | #87 | todo | | |
| DAT-0064 | `toggle_tooltips` loot function | reports/registries.json (loot_function_type) | #87 | todo | | |
| DAT-0065 | `all_of` loot condition | reports/registries.json (loot_condition_type) | #87 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0066 | `any_of` loot condition | reports/registries.json (loot_condition_type) | #87 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0067 | `damage_source_properties` loot condition | reports/registries.json (loot_condition_type) | #87 | wip |  | (lacks: only the frog predicate, which never holds; other tables are refused) |
| DAT-0068 | `enchantment_active_check` loot condition | reports/registries.json (loot_condition_type) | #87 | todo | | |
| DAT-0069 | `entity_properties` loot condition | reports/registries.json (loot_condition_type) | #87 | wip | #923, #781 | `loot::tests::what_only_a_player_or_the_young_drop_asks_for_them`, `loot::tests::the_table_of_cows_cooks_what_burns_and_gives_more_to_looting` (lacks: a few fixed shapes only (empty, on fire, baby, cube size, sheep, chicken, fishing hook, skeleton attacker, weapon enchantments)) |
| DAT-0070 | `entity_scores` loot condition | reports/registries.json (loot_condition_type) | #87 | todo | | |
| DAT-0071 | `environment_attribute_check` loot condition | reports/registries.json (loot_condition_type) | #87 | todo | | |
| DAT-0072 | `float_value_check` loot condition | reports/registries.json (loot_condition_type) | #87 | todo | | |
| DAT-0073 | `int_value_check` loot condition | reports/registries.json (loot_condition_type) | #87 | todo | | |
| DAT-0074 | `inverted` loot condition | reports/registries.json (loot_condition_type) | #87 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0075 | `killed_by_player` loot condition | reports/registries.json (loot_condition_type) | #87 | done | #923 | `loot::tests::what_only_a_player_or_the_young_drop_asks_for_them` |
| DAT-0076 | `location_check` loot condition | reports/registries.json (loot_condition_type) | #87 | wip | #1142 | `game::fishing::tests::treasure_needs_open_water_and_bamboo_a_jungle`, `loot::block_tests::a_tall_plant_drops_only_while_its_other_half_is_there` (lacks: only a list of biomes, or a block one above or below) |
| DAT-0077 | `match_block` loot condition | reports/registries.json (loot_condition_type) | #87 | wip |  | `loot::block_tests::block_drops_match_vanilla_break_after_break` (lacks: ranged state values, block entity NBT and components) |
| DAT-0078 | `match_tool` loot condition | reports/registries.json (loot_condition_type) | #87 | wip |  | `loot::tests::an_enchantment_predicate_does_not_match_an_empty_hand`, `loot::tests::rolls_match_vanilla` (lacks: items and enchantments only (no count nor other components)) |
| DAT-0079 | `random_chance` loot condition | reports/registries.json (loot_condition_type) | #87 | wip |  | `loot::tests::rolls_match_vanilla` (lacks: constant chance only) |
| DAT-0080 | `random_chance_with_enchanted_bonus` loot condition | reports/registries.json (loot_condition_type) | #88 | wip | #923 | `loot::tests::an_enchanted_bonus_follows_the_level` (lacks: only a linear enchanted chance) |
| DAT-0081 | `survives_explosion` loot condition | reports/registries.json (loot_condition_type) | #88 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0082 | `table_bonus` loot condition | reports/registries.json (loot_condition_type) | #88 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0083 | `time_check` loot condition | reports/registries.json (loot_condition_type) | #88 | todo | | |
| DAT-0084 | `weather_check` loot condition | reports/registries.json (loot_condition_type) | #88 | todo | | |
| DAT-0085 | `alternatives` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0086 | `dynamic` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | wip |  | `game::drops::entity::tests::a_tool_cracks_a_pot_which_then_lets_its_sherds_go` (lacks: the entry gives nothing; sherds come from the code which cracks a pot; no other dynamic drop) |
| DAT-0087 | `empty` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0088 | `group` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0089 | `item` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0090 | `loot_table` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | done | #1099, #1176 | `a_named_table_gives_all_it_would`, `game::spawners::tests::the_tables_of_the_trial_chambers_give_something_to_wear` |
| DAT-0091 | `sequence` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0092 | `slots` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | todo | | |
| DAT-0093 | `tag` loot entry | reports/registries.json (loot_pool_entry_type) | #88 | wip |  | `loot::tests::rolls_match_vanilla`, `loot::tests::what_is_not_understood_is_refused_not_ignored` (lacks: only with expand=true) |
| DAT-0094 | `allay_drop_item_on_block` advancement trigger | reports/registries.json (trigger_type) | #222 | todo | | |
| DAT-0095 | `any_block_use` advancement trigger | reports/registries.json (trigger_type) | #222 | todo | | |
| DAT-0096 | `avoid_vibration` advancement trigger | reports/registries.json (trigger_type) | #222 | todo | | |
| DAT-0097 | `bee_nest_destroyed` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0098 | `bred_animals` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0099 | `brewed_potion` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0100 | `changed_dimension` advancement trigger | reports/registries.json (trigger_type) | #223 | done | #1367 | `game::triggers::tests::a_dimension_entered_is_earned_and_the_place_left_is_kept` |
| DAT-0101 | `channeled_lightning` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0102 | `construct_beacon` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0103 | `consume_item` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0104 | `crafter_recipe_crafted` advancement trigger | reports/registries.json (trigger_type) | #83 | todo | | |
| DAT-0105 | `cured_zombie_villager` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0106 | `default_block_use` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0107 | `effects_changed` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0108 | `enchanted_item` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0109 | `enter_block` advancement trigger | reports/registries.json (trigger_type) | #223 | wip | #1029 | `game::recipes::tests::entering_water_unlocks_the_boats` (lacks: only recipe advancements use it; its other conditions are not evaluated (boats on entering water)) |
| DAT-0110 | `entity_hurt_player` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0111 | `entity_killed_player` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0112 | `fall_after_explosion` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0113 | `fall_from_height` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0114 | `filled_bucket` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0115 | `fishing_rod_hooked` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0116 | `hero_of_the_village` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0117 | `impossible` advancement trigger | reports/registries.json (trigger_type) | #223 | done | #1367 | `advancements::trigger::tests::a_condition_which_is_not_looked_at_is_never_met` |
| DAT-0118 | `inventory_changed` advancement trigger | reports/registries.json (trigger_type) | #223 | wip | #1029 | `game::recipes::tests::an_item_in_any_slot_carried_unlocks_what_names_it`, `game::recipes::tests::ten_slots_occupied_unlock_the_chest` (lacks: only recipe advancements use it; its other conditions are not evaluated) |
| DAT-0119 | `item_durability_changed` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0120 | `item_used_on_block` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0121 | `kill_mob_near_sculk_catalyst` advancement trigger | reports/registries.json (trigger_type) | #223 | todo | | |
| DAT-0122 | `killed_by_arrow` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0123 | `levitation` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0124 | `lightning_strike` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0125 | `location` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0126 | `nether_travel` advancement trigger | reports/registries.json (trigger_type) | #224 | done | #1367 | `game::triggers::tests::the_way_through_the_nether_is_measured_on_the_ground`, `game::triggers::tests::a_respawn_is_no_way_through_the_nether` |
| DAT-0127 | `placed_block` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0128 | `player_generates_container_loot` advancement trigger | reports/registries.json (trigger_type) | #88 | todo | | |
| DAT-0129 | `player_hurt_entity` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0130 | `player_interacted_with_entity` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0131 | `player_killed_entity` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0132 | `player_sheared_equipment` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0133 | `recipe_crafted` advancement trigger | reports/registries.json (trigger_type) | #83 | todo | | |
| DAT-0134 | `recipe_unlocked` advancement trigger | reports/registries.json (trigger_type) | #224 | wip | #1167 | `game::recipes::tests::a_recipe_given_and_taken_back_does_not_come_with_its_item`, `game::recipes::tests::what_is_taken_back_is_not_learned_again` (lacks: only recipe advancements use it; its other conditions are not evaluated) |
| DAT-0135 | `ride_entity_in_lava` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0136 | `shot_crossbow` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0137 | `slept_in_bed` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0138 | `slide_down_block` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0139 | `spear_mobs` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0140 | `started_riding` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0141 | `summoned_entity` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0142 | `tame_animal` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0143 | `target_hit` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0144 | `thrown_item_picked_up_by_entity` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0145 | `thrown_item_picked_up_by_player` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0146 | `tick` advancement trigger | reports/registries.json (trigger_type) | #224 | wip | #1029 | `game::recipes::tests::the_crafting_table_is_learned_at_the_first_tick` (lacks: only the recipes unlocked at the first tick) |
| DAT-0147 | `used_ender_eye` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0148 | `used_totem` advancement trigger | reports/registries.json (trigger_type) | #224 | todo | | |
| DAT-0149 | `using_item` advancement trigger | reports/registries.json (trigger_type) | #225 | todo | | |
| DAT-0150 | `villager_trade` advancement trigger | reports/registries.json (trigger_type) | #225 | todo | | |
| DAT-0151 | `voluntary_exile` advancement trigger | reports/registries.json (trigger_type) | #225 | todo | | |
| DAT-0152 | `components` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | wip |  | (lacks: chicken variant and sheep colour only, in loot tables) |
| DAT-0153 | `distance` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0154 | `effects` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0155 | `entity_tags` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0156 | `entity_type` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | wip | #1031 | `game::combat::tests::smite_counts_in_a_blow_on_the_undead` (lacks: only the skeletons tag in loot and the type in enchantment damage requirements) |
| DAT-0157 | `equipment` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | wip |  | (lacks: only the enchantments of the main hand of the direct attacker) |
| DAT-0158 | `flags` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | wip | #923, #781 | `loot::tests::what_only_a_player_or_the_young_drop_asks_for_them`, `loot::tests::the_table_of_cows_cooks_what_burns_and_gives_more_to_looting` (lacks: is_on_fire and is_baby only) |
| DAT-0159 | `location` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0160 | `movement` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0161 | `movement_affected_by` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0162 | `nbt` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0163 | `passenger` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0164 | `periodic_tick` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0165 | `predicates` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0166 | `slots` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0167 | `stepping_on` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0168 | `targeted_entity` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0169 | `team` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0170 | `type_specific/cube_mob` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | wip |  | (lacks: an exact size only, no range) |
| DAT-0171 | `type_specific/fishing_hook` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | wip | #1142 | `game::fishing::tests::treasure_needs_open_water_and_bamboo_a_jungle` (lacks: in_open_water=false is refused) |
| DAT-0172 | `type_specific/lightning` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0173 | `type_specific/player` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #225 | todo | | |
| DAT-0174 | `type_specific/raider` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #226 | todo | | |
| DAT-0175 | `type_specific/sheep` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #226 | wip |  | (lacks: only sheared=false together with a colour) |
| DAT-0176 | `vehicle` entity sub-predicate | reports/registries.json (entity_sub_predicate_type) | #226 | todo | | |
| DAT-0177 | `attribute_modifiers` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0178 | `bundle_contents` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0179 | `container` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0180 | `custom_data` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0181 | `damage` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0182 | `enchantments` component predicate | reports/registries.json (data_component_predicate_type) | #226 | wip |  | `loot::tests::an_enchantment_predicate_does_not_match_an_empty_hand` (lacks: loot match_tool only; no command or other predicate takes it) |
| DAT-0183 | `firework_explosion` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0184 | `fireworks` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0185 | `jukebox_playable` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0186 | `potion_contents` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0187 | `stored_enchantments` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0188 | `trim` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0189 | `villager/variant` component predicate | reports/registries.json (data_component_predicate_type) | #226 | wip | #1174 | `loot::trade::tests::what_is_of_another_variant_is_not_offered` (lacks: villager trades only) |
| DAT-0190 | `writable_book_content` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0191 | `written_book_content` component predicate | reports/registries.json (data_component_predicate_type) | #226 | todo | | |
| DAT-0192 | `broken` statistic type | reports/registries.json (stat_type) | #233 | done | #1263 | `game::statistics::tests::a_tool_which_wears_out_is_broken` |
| DAT-0193 | `crafted` statistic type | reports/registries.json (stat_type) | #233 | done | #1263 | `game::statistics::tests::what_is_taken_from_a_grid_is_crafted`, `game::furnaces::menu_tests::what_is_taken_out_of_a_furnace_counts_as_crafted` |
| DAT-0194 | `custom` statistic type | reports/registries.json (stat_type) | #233 | done | #1225 | `stats::tests::a_file_of_vanilla_is_read_and_written`, `game::statistics::tests::the_client_which_asks_is_told_what_changed` |
| DAT-0195 | `dropped` statistic type | reports/registries.json (stat_type) | #233 | done | #1235 | `game::statistics::tests::what_is_dropped_by_hand_is_counted` |
| DAT-0196 | `killed` statistic type | reports/registries.json (stat_type) | #233 | done | #1235 | `game::statistics::tests::a_blow_and_a_kill_are_counted`, `game::statistics::tests::a_player_who_kills_another_is_counted_on_both_sides` |
| DAT-0197 | `killed_by` statistic type | reports/registries.json (stat_type) | #233 | done | #1235 | `game::statistics::tests::a_player_who_kills_another_is_counted_on_both_sides`, `game::statistics::tests::a_creature_which_kills_is_counted` |
| DAT-0198 | `mined` statistic type | reports/registries.json (stat_type) | #233 | done | #1263 | `game::statistics::tests::a_block_broken_is_mined_and_the_tool_used` |
| DAT-0199 | `picked_up` statistic type | reports/registries.json (stat_type) | #233 | done | #1263 | `game::statistics::tests::what_is_picked_up_is_counted_by_how_many` |
| DAT-0200 | `used` statistic type | reports/registries.json (stat_type) | #233 | wip | #1263 | `game::statistics::tests::a_block_broken_is_mined_and_the_tool_used`, `game::statistics::tests::a_blow_with_a_weapon_uses_it` (lacks: the use of the other items, by hand or on a block) |
| DAT-0201 | `abs` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0202 | `add` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0203 | `avg` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0204 | `ceil` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0205 | `conditional` float provider | reports/registries.json (context_float_provider_type) | #238 | wip |  | `furnace::tests::every_fuel_burns_like_vanilla` (lacks: evaluated only at build time, for the brewing and cooking speeds) |
| DAT-0206 | `constant` float provider | reports/registries.json (context_float_provider_type) | #238 | done | #1099 | `loot::tests::the_trial_rewards_match_vanilla_to_their_components`, `loot::tests::the_functions_of_the_rewards_at_their_ends` |
| DAT-0207 | `cos` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0208 | `div` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0209 | `enchantment_level` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0210 | `environment_attribute` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0211 | `floor` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0212 | `from_int` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0213 | `length` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0214 | `max` float provider | reports/registries.json (context_float_provider_type) | #238 | todo | | |
| DAT-0215 | `min` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0216 | `mod` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0217 | `mul` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0218 | `negate` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0219 | `number_dispatcher` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0220 | `pow` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0221 | `round` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0222 | `sin` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0223 | `sqrt` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0224 | `storage` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0225 | `sub` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0226 | `truncate` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0227 | `uniform` float provider | reports/registries.json (context_float_provider_type) | #239 | wip | #1099, #781 | `loot::tests::the_functions_of_the_rewards_at_their_ends`, `loot::tests::the_table_of_cows_cooks_what_burns_and_gives_more_to_looting` (lacks: only in set_damage and enchanted_count_increase) |
| DAT-0228 | `weighted_list` float provider | reports/registries.json (context_float_provider_type) | #239 | todo | | |
| DAT-0229 | `abs` int provider | reports/registries.json (context_int_provider_type) | #239 | todo | | |
| DAT-0230 | `add` int provider | reports/registries.json (context_int_provider_type) | #239 | wip |  | `loot::tests::rolls_match_vanilla` (lacks: a test of the add int provider (vanilla uses it only in trade_rebalance trades; the add:true in the loot vectors is the set_count field)) |
| DAT-0231 | `avg` int provider | reports/registries.json (context_int_provider_type) | #239 | todo | | |
| DAT-0232 | `binomial` int provider | reports/registries.json (context_int_provider_type) | #239 | wip |  | `loot::tests::rolls_match_vanilla` (lacks: a constant probability only) |
| DAT-0233 | `conditional` int provider | reports/registries.json (context_int_provider_type) | #239 | wip |  | `furnace::tests::every_fuel_burns_like_vanilla` (lacks: evaluated only at build time, for the fuels) |
| DAT-0234 | `constant` int provider | reports/registries.json (context_int_provider_type) | #239 | done | #1099 | `loot::tests::rolls_match_vanilla`, `loot::tests::the_functions_of_the_rewards_at_their_ends` |
| DAT-0235 | `div` int provider | reports/registries.json (context_int_provider_type) | #239 | wip |  | `furnace::tests::every_fuel_burns_like_vanilla` (lacks: evaluated only at build time, for the fuels) |
| DAT-0236 | `environment_attribute` int provider | reports/registries.json (context_int_provider_type) | #239 | todo | | |
| DAT-0237 | `floor_div` int provider | reports/registries.json (context_int_provider_type) | #239 | todo | | |
| DAT-0238 | `floor_mod` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0239 | `from_float` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0240 | `max` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0241 | `min` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0242 | `mod` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0243 | `mul` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0244 | `negate` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0245 | `number_dispatcher` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0246 | `pow` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0247 | `score` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0248 | `storage` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0249 | `sub` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0250 | `uniform` int provider | reports/registries.json (context_int_provider_type) | #240 | done |  | `loot::tests::rolls_match_vanilla` |
| DAT-0251 | `weighted_list` int provider | reports/registries.json (context_int_provider_type) | #240 | todo | | |
| DAT-0252 | `biased_to_bottom` int distribution | reports/registries.json (int_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0253 | `clamped` int distribution | reports/registries.json (int_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0254 | `clamped_normal` int distribution | reports/registries.json (int_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0255 | `constant` int distribution | reports/registries.json (int_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0256 | `trapezoid` int distribution | reports/registries.json (int_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0257 | `uniform` int distribution | reports/registries.json (int_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0258 | `very_biased_to_bottom` int distribution | reports/registries.json (int_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0259 | `weighted_list` int distribution | reports/registries.json (int_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0260 | `clamped_normal` float distribution | reports/registries.json (float_provider_type) | #240 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0261 | `constant` float distribution | reports/registries.json (float_provider_type) | #241 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0262 | `trapezoid` float distribution | reports/registries.json (float_provider_type) | #241 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0263 | `uniform` float distribution | reports/registries.json (float_provider_type) | #241 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0264 | `animals_bred` statistic | reports/registries.json (custom_stat) | #233 | todo | | |
| DAT-0265 | `aviate_one_cm` statistic | reports/registries.json (custom_stat) | #233 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0266 | `bell_ring` statistic | reports/registries.json (custom_stat) | #233 | todo | | |
| DAT-0267 | `boat_one_cm` statistic | reports/registries.json (custom_stat) | #233 | done | #1235 | `game::riding::tests::the_way_made_in_a_boat_is_counted` |
| DAT-0268 | `clean_armor` statistic | reports/registries.json (custom_stat) | #233 | todo | | |
| DAT-0269 | `clean_banner` statistic | reports/registries.json (custom_stat) | #233 | todo | | |
| DAT-0270 | `clean_shulker_box` statistic | reports/registries.json (custom_stat) | #233 | todo | | |
| DAT-0271 | `climb_one_cm` statistic | reports/registries.json (custom_stat) | #233 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0272 | `crouch_one_cm` statistic | reports/registries.json (custom_stat) | #233 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0273 | `damage_absorbed` statistic | reports/registries.json (custom_stat) | #233 | done | #1235 | `game::statistics::tests::damage_is_counted_in_tenths_by_what_became_of_it` |
| DAT-0274 | `damage_blocked_by_shield` statistic | reports/registries.json (custom_stat) | #233 | done | #1235 | `game::combat::tests::shield::a_raised_shield_stops_a_hit_from_the_front` |
| DAT-0275 | `damage_dealt` statistic | reports/registries.json (custom_stat) | #233 | done | #1235 | `game::statistics::tests::a_blow_and_a_kill_are_counted` |
| DAT-0276 | `damage_dealt_absorbed` statistic | reports/registries.json (custom_stat) | #233 | todo | | |
| DAT-0277 | `damage_dealt_resisted` statistic | reports/registries.json (custom_stat) | #233 | todo | | |
| DAT-0278 | `damage_resisted` statistic | reports/registries.json (custom_stat) | #234 | done | #1235 | `game::statistics::tests::damage_is_counted_in_tenths_by_what_became_of_it` |
| DAT-0279 | `damage_taken` statistic | reports/registries.json (custom_stat) | #234 | done | #1235 | `game::statistics::tests::damage_is_counted_in_tenths_by_what_became_of_it` |
| DAT-0280 | `deaths` statistic | reports/registries.json (custom_stat) | #234 | done | #1225 | `game::statistics::tests::a_death_is_counted_and_starts_the_times_over` |
| DAT-0281 | `drop` statistic | reports/registries.json (custom_stat) | #234 | done | #1235 | `game::statistics::tests::what_is_dropped_by_hand_is_counted` |
| DAT-0282 | `eat_cake_slice` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0283 | `enchant_item` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0284 | `fall_one_cm` statistic | reports/registries.json (custom_stat) | #234 | done | #1235 | `game::statistics::tests::a_fall_of_two_blocks_or_more_is_counted` |
| DAT-0285 | `fill_cauldron` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0286 | `fish_caught` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0287 | `fly_one_cm` statistic | reports/registries.json (custom_stat) | #234 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0288 | `happy_ghast_one_cm` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0289 | `horse_one_cm` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0290 | `inspect_dispenser` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0291 | `inspect_dropper` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0292 | `inspect_hopper` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0293 | `interact_with_anvil` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0294 | `interact_with_beacon` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0295 | `interact_with_blast_furnace` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0296 | `interact_with_brewingstand` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0297 | `interact_with_campfire` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0298 | `interact_with_cartography_table` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0299 | `interact_with_crafting_table` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0300 | `interact_with_furnace` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0301 | `interact_with_grindstone` statistic | reports/registries.json (custom_stat) | #234 | todo | | |
| DAT-0302 | `interact_with_lectern` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0303 | `interact_with_loom` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0304 | `interact_with_smithing_table` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0305 | `interact_with_smoker` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0306 | `interact_with_stonecutter` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0307 | `jump` statistic | reports/registries.json (custom_stat) | #235 | done | #1225 | `game::statistics::tests::a_jump_is_counted` |
| DAT-0308 | `leave_game` statistic | reports/registries.json (custom_stat) | #235 | done | #1225 | `game::statistics::tests::who_leaves_is_counted_once` |
| DAT-0309 | `minecart_one_cm` statistic | reports/registries.json (custom_stat) | #235 | wip | #1225 | (lacks: counted, but no test of a minecart's way) |
| DAT-0310 | `mob_kills` statistic | reports/registries.json (custom_stat) | #235 | done | #1235 | `game::statistics::tests::a_blow_and_a_kill_are_counted` |
| DAT-0311 | `nautilus_one_cm` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0312 | `open_barrel` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0313 | `open_chest` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0314 | `open_enderchest` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0315 | `open_shulker_box` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0316 | `pig_one_cm` statistic | reports/registries.json (custom_stat) | #235 | done | #1356 | `game::mobs::saddle_tests::a_pig_is_saddled_sat_on_and_sheared_and_its_way_counted_as_a_pigs` |
| DAT-0317 | `play_noteblock` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0318 | `play_record` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0319 | `play_time` statistic | reports/registries.json (custom_stat) | #235 | done | #1225 | `game::statistics::tests::the_times_pass_at_each_tick` |
| DAT-0320 | `player_kills` statistic | reports/registries.json (custom_stat) | #235 | done | #1235 | `game::statistics::tests::a_player_who_kills_another_is_counted_on_both_sides` |
| DAT-0321 | `pot_flower` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0322 | `raid_trigger` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0323 | `raid_win` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0324 | `sleep_in_bed` statistic | reports/registries.json (custom_stat) | #235 | todo | | |
| DAT-0325 | `sleep_in_straw_bed` statistic | reports/registries.json (custom_stat) | #236 | todo | | |
| DAT-0326 | `sneak_time` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::the_times_pass_at_each_tick` |
| DAT-0327 | `sprint_one_cm` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0328 | `strider_one_cm` statistic | reports/registries.json (custom_stat) | #236 | wip | #1350 | (lacks: counted, but no test of a strider's way) |
| DAT-0329 | `swim_one_cm` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0330 | `talked_to_villager` statistic | reports/registries.json (custom_stat) | #236 | todo | | |
| DAT-0331 | `target_hit` statistic | reports/registries.json (custom_stat) | #236 | todo | | |
| DAT-0332 | `time_since_death` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::the_times_pass_at_each_tick`, `game::statistics::tests::a_death_is_counted_and_starts_the_times_over` |
| DAT-0333 | `time_since_rest` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::the_times_pass_at_each_tick`, `game::statistics::tests::who_lies_down_has_not_been_long_without_rest` |
| DAT-0334 | `total_world_time` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::the_times_pass_at_each_tick` |
| DAT-0335 | `traded_with_villager` statistic | reports/registries.json (custom_stat) | #236 | todo | | |
| DAT-0336 | `trigger_trapped_chest` statistic | reports/registries.json (custom_stat) | #236 | todo | | |
| DAT-0337 | `tune_noteblock` statistic | reports/registries.json (custom_stat) | #236 | todo | | |
| DAT-0338 | `use_cauldron` statistic | reports/registries.json (custom_stat) | #236 | todo | | |
| DAT-0339 | `walk_on_water_one_cm` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0340 | `walk_one_cm` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0341 | `walk_under_water_one_cm` statistic | reports/registries.json (custom_stat) | #236 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0342 | `contents` slot source | reports/registries.json (slot_source_type) | #241 | todo | | |
| DAT-0343 | `empty` slot source | reports/registries.json (slot_source_type) | #241 | todo | | |
| DAT-0344 | `filtered` slot source | reports/registries.json (slot_source_type) | #241 | todo | | |
| DAT-0345 | `group` slot source | reports/registries.json (slot_source_type) | #241 | todo | | |
| DAT-0346 | `limit_slots` slot source | reports/registries.json (slot_source_type) | #241 | todo | | |
| DAT-0347 | `slot_range` slot source | reports/registries.json (slot_source_type) | #241 | todo | | |
| DAT-0348 | `context` loot NBT source | reports/registries.json (loot_nbt_provider_type) | #88 | todo | | |
| DAT-0349 | `storage` loot NBT source | reports/registries.json (loot_nbt_provider_type) | #88 | todo | | |
| DAT-0350 | `context` loot score source | reports/registries.json (loot_score_provider_type) | #88 | todo | | |
| DAT-0351 | `fixed` loot score source | reports/registries.json (loot_score_provider_type) | #88 | todo | | |
| DAT-0352 | `all_of` gametest environment | reports/registries.json (test_environment_definition_type) | #270 | todo | | |
| DAT-0353 | `clock_time` gametest environment | reports/registries.json (test_environment_definition_type) | #270 | todo | | |
| DAT-0354 | `difficulty` gametest environment | reports/registries.json (test_environment_definition_type) | #270 | todo | | |
| DAT-0355 | `function` gametest environment | reports/registries.json (test_environment_definition_type) | #270 | todo | | |
| DAT-0356 | `game_rules` gametest environment | reports/registries.json (test_environment_definition_type) | #270 | todo | | |
| DAT-0357 | `timeline_attributes` gametest environment | reports/registries.json (test_environment_definition_type) | #270 | todo | | |
| DAT-0358 | `weather` gametest environment | reports/registries.json (test_environment_definition_type) | #270 | todo | | |
| DAT-0359 | `block_based` gametest | reports/registries.json (test_instance_type) | #270 | todo | | |
| DAT-0360 | `function` gametest | reports/registries.json (test_instance_type) | #270 | todo | | |
| DAT-0361 | `blasting` recipe type | reports/registries.json (recipe_type) | #83 | done | #546 | furnace::tests::each_furnace_has_its_recipes, furnace::tests::ticks_like_vanilla |
| DAT-0362 | `brewing` recipe type | reports/registries.json (recipe_type) | #83 | done | #813 | `brewing::tests::recipes_are_those_of_vanilla` |
| DAT-0363 | `campfire_cooking` recipe type | reports/registries.json (recipe_type) | #83 | done | #962 | furnace::tests::each_furnace_has_its_recipes, game::campfires::tests |
| DAT-0364 | `crafting` recipe type | reports/registries.json (recipe_type) | #83 | done |  | `crafting::tests::every_vanilla_recipe_is_found_from_its_ingredients` |
| DAT-0365 | `smelting` recipe type | reports/registries.json (recipe_type) | #83 | done | #546 | furnace::tests::each_furnace_has_its_recipes, furnace::tests::ticks_like_vanilla |
| DAT-0366 | `smithing` recipe type | reports/registries.json (recipe_type) | #83 | done | #760 | `inventory::menu::smithing::tests::every_result_is_what_vanilla_assembles` |
| DAT-0367 | `smoking` recipe type | reports/registries.json (recipe_type) | #83 | done | #546 | furnace::tests::each_furnace_has_its_recipes |
| DAT-0368 | `stonecutting` recipe type | reports/registries.json (recipe_type) | #83 | done | #748 | `game::window::stonecutter_tests::the_recipes_sent_are_the_bytes_vanilla_sends` |
| DAT-0369 | `minecart_improvements` built-in datapack | data/minecraft/datapacks/minecart_improvements | #238 | todo | | |
| DAT-0370 | `redstone_experiments` built-in datapack | data/minecraft/datapacks/redstone_experiments | #238 | todo | | |
| DAT-0371 | `trade_rebalance` built-in datapack | data/minecraft/datapacks/trade_rebalance | #238 | todo | | |
| DAT-0372 | Known packs: content omitted from registries if the client sends back exactly the list, otherwise everything is sent | server/network/config/SynchronizeRegistriesTask.java handleResponse | #10 | done | #323 | `configuration::only_the_exact_packs_omit_data` |
| DAT-0373 | Sending of synced registries then of all tags | server/network/config/SynchronizeRegistriesTask.java sendRegistries | #10 | done | #323 | `configuration::only_the_exact_packs_omit_data` |
| DAT-0374 | Recipe book: open/filtered settings and seen highlighting | server/network/ServerGamePacketListenerImpl.java handleRecipeBookChangeSettingsPacket | #83 | done | #1000 | `the_login_says_which_are_still_new_and_without_a_toast`, `the_file_of_vanilla_is_read_and_written` |
| DAT-0375 | Selected advancements tab remembered | server/network/ServerGamePacketListenerImpl.java handleSeenAdvancements | #226 | todo | | |
| DAT-0376 | Player save with stats and advancements | server/players/PlayerList.java save | #226 | done | #1225, #1343 | `game::advancement_screen::command_tests::a_grant_shows_the_tree_tells_the_chat_and_goes_to_the_file`, `game::advancement_screen::command_tests::a_revoked_advancement_of_the_file_leaves_it`, `advancements::tests::a_file_of_vanilla_is_kept_whole`, `storage::tests::the_statistics_of_a_player_are_read_and_written_with_them` |
| DAT-0377 | Stats file per UUID with migration of the file named after the username | server/players/PlayerList.java locateStatsFile | #244 | wip | #1225 | `storage::tests::the_statistics_of_a_player_are_read_and_written_with_them` (lacks: no migration of a file named after the username) |
| DAT-0378 | After /reload: tags, recipes, recipe book and advancements sent again | server/players/PlayerList.java reloadResources | #83 | todo | | |
| DAT-0379 | usercache.json: username/UUID cache with expiry and a limit of 1000 written entries | server/players/CachedUserNameToIdResolver.java save | #244 | wip |  | `lists::tests::the_files_are_those_vanilla_writes` (lacks: a test of the limit of 1000 entries) |
| DAT-0380 | /reload: atomic reload of datapacks, old content kept on failure | server/MinecraftServer.java reloadResources | #241 | todo | | |
| DAT-0381 | Datapack selection: new ones added, packs requiring missing features disabled, safeMode = vanilla only | server/MinecraftServer.java configurePackRepository | #241 | todo | | |
| DAT-0382 | Initial spawn search in an 11×11 chunk spiral, optional bonus chest | server/MinecraftServer.java setInitialSpawn | #241 | wip |  | `spawn::tests::the_chunks_around_the_origin_are_visited_in_order` (lacks: the bonus chest) |
| DAT-0383 | Options --forceUpgrade, --eraseCache, --recreateRegionFiles | server/Main.java forceUpgrade | #241 | todo | | |
| DAT-0384 | Existing world: data fixing and refusal of incompatible versions | server/Main.java main | #241 | wip |  | `save::tests::other_versions_are_refused_and_untouched` (lacks: data fixing (another version is only refused)) |
| DAT-0385 | Dialogs in a datapack registry with pause/after_action validation | server/dialog/CommonDialogData.java CommonDialogData | #268 | todo | | |
| DAT-0386 | Built-in dialogs server_links, custom_options, quick_actions fed by tags | server/dialog/Dialogs.java bootstrap | #268 | todo | | |
| DAT-0387 | Dialog action: command built from a template with the entered values | server/dialog/action/CommandTemplate.java createAction | #268 | todo | | |
| DAT-0388 | Dialog action: custom NBT click with the field values | server/dialog/action/CustomAll.java createAction | #268 | todo | | |
| DAT-0389 | Dialog fields (boolean, number, choice, text) decoded and sent to the client | server/dialog/input/TextInput.java TextInput | #268 | todo | | |
| DAT-0390 | Custom boss bars persisted with their players, reattached on reconnection | server/bossevents/CustomBossEvents.java onPlayerConnect | #243 | todo | | |
| DAT-0391 | Chat types in a registry with decorations and narration (say, msg, teammsg, emote) | network/chat/ChatType.java bootstrap | #238 | wip |  | `game::commands::tests::me_and_msg_send_what_vanilla_sends`, `game::chat::tests::say_is_a_player_message_only_from_a_signed_command` (lacks: teammsg) |
| DAT-0392 | Chat decoration: translation key, sender/target/content parameters, style | network/chat/ChatTypeDecoration.java decorate | #238 | todo | | |
| DAT-0393 | Scoreboard criteria health, food, air, armor, XP, level updated | server/level/ServerPlayer.java doTick | #243 | done | #1132 | `game::scoreboard::criteria::tests::what_a_player_has_is_counted` |
| DAT-0394 | Stats for play time, since death, sneaking, since rest | server/level/ServerPlayer.java doTick | #243 | done | #1225 | `game::statistics::tests::the_times_pass_at_each_tick` |
| DAT-0395 | Player save: gamemodes, respawn, recipe book, shoulders, post effects, credits seen | server/level/ServerPlayer.java addAdditionalSaveData | #83 | wip | #1000 | `player::tests::managed_numbers_are_read_then_written_back` (lacks: shoulder entities, post effects and credits seen) |
| DAT-0396 | Saving and restoring the ridden vehicle on disconnect | server/level/ServerPlayer.java saveParentVehicle | #243 | todo | | |
| DAT-0397 | Ender pearls saved with the player and chunk ticket kept | server/level/ServerPlayer.java registerAndUpdateEnderPearlTicket | #243 | todo | | |
| DAT-0398 | Movement statistics per mode (walking, sprinting, swimming, climbing, flying, elytra) | server/level/ServerPlayer.java checkMovementStatistics | #236 | done | #1225 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made` |
| DAT-0399 | Distance statistics per vehicle | server/level/ServerPlayer.java checkRidingStatistics | #236 | wip | #1225, #1356 | `game::statistics::tests::a_movement_counts_by_the_way_it_is_made`, `game::mobs::saddle_tests::a_pig_is_saddled_sat_on_and_sheared_and_its_way_counted_as_a_pigs` (lacks: no test of the minecart and the strider; the other mounts) |
| DAT-0400 | Inventory, selected slot, XP, enchantment seed, ender chest and abilities persisted | world/entity/player/Player.java addAdditionalSaveData | #245 | done | #968 | `inventory::tests::save::a_swap_moves_the_entries_and_nothing_else`, `player::tests::managed_numbers_are_read_then_written_back`, `game::window::ender_tests::what_is_put_in_follows_the_player_from_chest_to_chest` |
| DAT-0401 | Persisted abilities (invulnerable, flying, mayfly, instabuild, mayBuild, speeds) | world/entity/player/Abilities.java pack | #245 | done | #329 | `player::managed_numbers_are_read_then_written_back` |
| DAT-0402 | Hunger, saturation, exhaustion and timer persisted | world/food/FoodData.java addAdditionalSaveData | #245 | done | #508 | `game::hunger::tests::the_food_is_saved_and_read_back_whatever_its_values` |
| DAT-0403 | Health, absorption, effects, attributes, equipment and sleep persisted | world/entity/LivingEntity.java addAdditionalSaveData | #245 | wip |  | `player::tests::health_is_bounded_by_the_saved_maximum`, `player::tests::effects_are_read_written_back_and_die_with_the_player`, `game::sleeping::tests::every_sleep_timer_of_a_file_counts_as_in_vanilla` (lacks: a test that absorption, the sleep timer and the sleeping position come back from a written file) |
| DAT-0404 | Effects persisted with hidden effect | world/effect/MobEffectInstance.java asDetails | #245 | done | #597 | `effect::tests::what_a_file_holds_is_read_and_written_as_vanilla`, `player::tests::effects_are_read_written_back_and_die_with_the_player` |
| DAT-0405 | Recipe loading, exclusion of non-placeable recipes and those disabled by feature flags | world/item/crafting/RecipeManager.java finalizeRecipeLoading | #84 | todo | | |
| DAT-0406 | Scoreboard persisted and reloaded (objectives, scores, slots, teams) | server/ServerScoreboard.java load | #242 | wip | #1070 | `the_scoreboard_of_a_world_is_read_and_saved`, `game::scoreboard::saving::tests::what_commands_make_is_written_as_vanilla_writes_it_and_read_again`, `game::scoreboard::saving::tests::what_is_not_served_is_written_back` (lacks: teams are written back as read, not served) |
| DAT-0407 | Scoreboard saved only if modified | server/ServerScoreboard.java storeToSaveDataIfDirty | #242 | done | #1070 | `game::scoreboard::saving::tests::only_a_change_is_written` |
| DAT-0408 | Read-only scores for automatic criteria | world/scores/Scoreboard.java getOrCreatePlayerScore | #260 | done | #1070 | `game::scoreboard::saving::tests::what_is_not_served_is_written_back` |
| DAT-0409 | Objectives updated by criterion (death, health, stats, etc.) | world/scores/Scoreboard.java forAllObjectives | #260 | wip | #1132 | `game::scoreboard::criteria::tests::deaths_and_kills_are_counted`, `game::scoreboard::criteria::tests::what_a_player_has_is_counted` (lacks: statistic, team and other criteria of vanilla) |
| DAT-0410 | Auto-updated display of the name in the score (display_auto_update) | world/scores/Scoreboard.java getOrCreatePlayerScore | #260 | done | #1121 | `game::commands::scoreboard::tests::a_score_takes_the_name_of_its_holder` |
| DAT-0411 | A player can only be in one team | world/scores/Scoreboard.java addPlayerToTeam | #260 | todo | | |
| DAT-0412 | Scores and team removed when a non-player entity dies | world/scores/Scoreboard.java entityRemoved | #260 | wip | #1056 | `game::commands::scoreboard::players::tests::a_killed_entity_loses_its_scores_and_an_unloaded_one_keeps_them` (lacks: teams) |
| DAT-0413 | Removing an objective: slots and scores cleaned up | world/scores/Scoreboard.java removeObjective | #260 | done | #1042, #1056 | `game::scoreboard::tests::only_what_is_shown_is_sent`, `game::commands::scoreboard::players::tests::what_a_holder_has_is_listed` |
| DAT-0414 | Number format, render type and objective name modifiable | world/scores/Objective.java setNumberFormat | #260 | done | #1121 | `game::commands::scoreboard::tests::an_objective_is_given_another_look`, `game::commands::scoreboard::tests::a_number_format_is_sent_and_kept` |
| DAT-0415 | Team: color, prefix/suffix, friendly fire, invisible teammates visible | world/scores/PlayerTeam.java getFormattedName | #260 | todo | | |
| DAT-0416 | Visibility of name tags and death messages per team | world/scores/PlayerTeam.java setDeathMessageVisibility | #260 | todo | | |
| DAT-0417 | Collision rule per team | world/scores/PlayerTeam.java setCollisionRule | #260 | todo | | |
| DAT-0418 | Statistics persisted as JSON per player with DataFixer | stats/ServerStatsCounter.java parse | #236 | wip | #1225 | `stats::tests::a_file_of_vanilla_is_read_and_written`, `storage::tests::the_statistics_of_a_player_are_read_and_written_with_them` (lacks: the upgrade of an old file, the file named after the player) |
| DAT-0419 | Recipe book: unlocking with notification and highlight, special recipes excluded | stats/ServerRecipeBook.java addRecipes | #236 | done | #1029 | `game::recipes::tests::an_item_in_any_slot_carried_unlocks_what_names_it` |
| DAT-0420 | Unknown recipes ignored on load | stats/ServerRecipeBook.java loadUntrusted | #236 | done | #1000 | `recipe_book::tests::the_file_of_vanilla_is_read_and_written` |
| DAT-0421 | Advancement progress saved per player as JSON with timestamps | server/PlayerAdvancements.java save | #242 | done | #1167, #1343 | `advancements::tests::an_earned_advancement_is_written_as_vanilla_writes_it_and_read_back`, `game::advancement_screen::command_tests::a_grant_shows_the_tree_tells_the_chat_and_goes_to_the_file` |
| DAT-0422 | Advancements without criteria granted automatically | server/PlayerAdvancements.java checkForAutomaticTriggers | #226 | todo | | |
| DAT-0423 | Granting a criterion: rewards and chat announcement on completion | server/PlayerAdvancements.java award | #242 | wip | #1343 | `game::advancement_screen::command_tests::a_done_advancement_gives_its_experience`, `game::advancement_screen::command_tests::a_grant_shows_the_tree_tells_the_chat_and_goes_to_the_file`, `game::recipes::tests::an_item_in_any_slot_carried_unlocks_what_names_it` (lacks: loot and function rewards) |
| DAT-0424 | Criterion revocation and trigger re-subscription | server/PlayerAdvancements.java revoke | #242 | wip | #1343 | `game::advancement_screen::command_tests::a_revoke_takes_it_out_of_view_and_out_of_the_file` (lacks: no test that a revoked criterion is met again by its trigger) |
| DAT-0425 | Triggers active only for unmet criteria | server/PlayerAdvancements.java registerListeners | #242 | done | #1367 | `game::triggers::tests::a_criterion_waits_for_its_dimensions_and_a_done_one_for_nothing` |
| DAT-0426 | Advancement tree built and positioned on load, validation | server/ServerAdvancementManager.java ServerAdvancementManager | #226 | wip | #1246 | `advancements::tests::a_file_of_vanilla_is_kept_whole` (lacks: no validation; only the built-in tree) |
| DAT-0427 | Completion according to AND requirements of OR groups, date of the first criterion | advancements/AdvancementProgress.java isDone | #220 | wip | #1246 | `game::advancement_screen::tests::requirements_need_one_of_each_group` (lacks: the date of the first criterion) |
| DAT-0428 | Rewards: XP, loot (inventory or on the ground, reserved), recipes, function | advancements/AdvancementRewards.java grant | #85 | wip | #1343 | `game::advancement_screen::command_tests::a_done_advancement_gives_its_experience`, `game::advancement_screen::command_tests::a_grant_shows_the_tree_tells_the_chat_and_goes_to_the_file`, `game::recipes::tests::an_item_in_any_slot_carried_unlocks_what_names_it` (lacks: loot and function rewards) |
| DAT-0429 | Computation of the tree positions sent to the client | advancements/TreeNodePosition.java run | #220 | done | #1246 | `game::advancement_screen::tests::every_advancement_stands_where_vanilla_places_it` |
| DAT-0430 | Custom and per-registry statistics (mined, used, killed) with time/distance/tenths formatters | stats/Stats.java makeCustomStat | #236 | wip | #1225, #1263 | `game::statistics::tests::a_block_broken_is_mined_and_the_tool_used`, `game::statistics::tests::a_blow_and_a_kill_are_counted` (lacks: the use of the other items) |
| DAT-0431 | Built-in criteria (death, kills, health, food, air, armor, XP, level, teams) and statistic criteria | world/scores/criteria/ObjectiveCriteria.java byName | #260 | wip | #1132 | `game::scoreboard::criteria::tests::deaths_and_kills_are_counted`, `game::scoreboard::criteria::tests::what_a_player_has_is_counted`, `game::scoreboard::criteria::tests::health_is_hearts_and_is_counted_again_after_a_respawn` (lacks: team criteria (teamkill, killedByTeam) and statistic criteria) |
| DAT-0432 | Discovery, ordered selection and required packs reinserted | server/packs/repository/PackRepository.java rebuildSelected | #244 | todo | | |
| DAT-0433 | Enabled feature flags = union of the selected packs | server/packs/repository/PackRepository.java getRequestedFeatureFlags | #244 | todo | | |
| DAT-0434 | Top/bottom position of fixed-position packs | server/packs/repository/Pack.java insert | #243 | todo | | |
| DAT-0435 | Reading of pack.mcmeta with format, overlays, flags; fallback if metadata invalid | server/packs/repository/Pack.java readPackMetadata | #243 | todo | | |
| DAT-0436 | World data packs: folders with pack.mcmeta and zips | server/packs/repository/FolderRepositorySource.java discoverPacks | #243 | todo | | |
| DAT-0437 | Validation of symbolic links of packs and of the world | server/packs/repository/PackDetector.java detectPackResources | #244 | todo | | |
| DAT-0438 | Compatibility according to the declared format range | server/packs/repository/PackCompatibility.java forVersion | #244 | todo | | |
| DAT-0439 | Pack overlays applied according to the version | server/packs/OverlayMetadataSection.java overlaysForVersion | #243 | todo | | |
| DAT-0440 | Pack filter hiding resources of lower packs | server/packs/resources/ResourceFilterSection.java isPathFiltered | #244 | todo | | |
| DAT-0441 | Resource stack per namespace with priority and filters | server/packs/resources/MultiPackResourceManager.java MultiPackResourceManager | #244 | todo | | |
| DAT-0442 | Reading a zip datapack with invalid paths and namespaces ignored | server/packs/FilePackResources.java listResources | #243 | todo | | |
| DAT-0443 | Reading a folder datapack with path validation | server/packs/PathPackResources.java getResource | #243 | todo | | |
| DAT-0444 | Built-in vanilla pack and optional feature packs | server/packs/repository/ServerPacksSource.java createPackRepository | #244 | todo | | |
| DAT-0445 | Ordered loading: static tags, world registries, dimensions, then reloadable resources | server/WorldLoader.java load | #243 | todo | | |
| DAT-0446 | Resource reload then application of tags and components | server/ReloadableServerResources.java loadResources | #242 | todo | | |
| DAT-0447 | Two-phase reload: parallel preparation then application on the main thread | server/packs/resources/SimpleReloadInstance.java prepareTasks | #244 | todo | | |
| DAT-0448 | Dialog: closing with Escape, pause, external title, body and input fields | server/dialog/CommonDialogData.java CommonDialogData | #268 | todo | | |
| DAT-0449 | Functions of the load tags (after reload) then tick, run as gamemaster with no output, suspended when frozen | server/ServerFunctionManager.java tick | #242 | todo | | |
| DAT-0450 | Parallel loading of .mcfunction files and tags; an invalid function is logged and ignored | server/ServerFunctionLibrary.java reload | #242 | todo | | |
| DAT-0451 | World datapack discovery: folder with pack.mcmeta or .zip, identifier file/<name> | server/packs/repository/FolderRepositorySource.java loadPacks | #243 | todo | | |
| DAT-0452 | Pack symbolic links validated by the allowed_symlinks list | server/packs/repository/FolderRepositorySource.java discoverPacks | #243 | todo | | |
| DAT-0453 | Required built-in vanilla pack placed at the bottom; built-in feature packs under data/minecraft/datapacks | server/packs/repository/ServerPacksSource.java createPackRepository | #83 | todo | | |
| DAT-0454 | Reading pack.mcmeta: description, format, features section, overlays; fallback if metadata is of another pack type | server/packs/repository/Pack.java readMetaAndCreate | #243 | todo | | |
| DAT-0455 | major.minor pack format with min_format/max_format and legacy pack_format/supported_formats rules | server/packs/metadata/pack/PackFormat.java packCodec | #243 | todo | | |
| DAT-0456 | Pack compatibility: too old, too new, unknown, compatible | server/packs/repository/PackCompatibility.java forVersion | #244 | todo | | |
| DAT-0457 | Overlays: subfolders (validated name) applied according to the format range, taking priority over the base | server/packs/OverlayMetadataSection.java overlaysForVersion | #243 | todo | | |
| DAT-0458 | Reading resources from a folder or zip, invalid paths and namespaces ignored | server/packs/PathPackResources.java listPath | #243 | todo | | |
| DAT-0459 | Selection order: top/bottom positions, fixed position, required packs always inserted | server/packs/repository/Pack.java insert | #243 | todo | | |
| DAT-0460 | Resolution of a resource: the highest pack wins; full stack ordered from bottom to top | server/packs/resources/FallbackResourceManager.java getResourceStack | #244 | todo | | |
| DAT-0461 | .mcmeta metadata of a resource taken only from the same pack or above | server/packs/resources/FallbackResourceManager.java getResource | #244 | todo | | |
| DAT-0462 | pack.mcmeta filter section: hides lower resources by namespace/path patterns | server/packs/resources/MultiPackResourceManager.java MultiPackResourceManager | #244 | todo | | |
| DAT-0463 | Two-phase resource reload: preparation (parallel) then application (main thread) with a barrier | server/packs/resources/SimpleReloadInstance.java create | #244 | todo | | |
| DAT-0464 | Generic JSON loading: parsing errors logged per file, duplicates refused | server/packs/resources/SimpleJsonResourceReloadListener.java prepare | #244 | todo | | |
| DAT-0465 | Initial enabling: initial-enabled-packs/initial-disabled-packs on first launch, otherwise the list from level.dat | server/Main.java loadOrCreateConfig | #241 | todo | | |
| DAT-0466 | Packs: new packs auto-enabled unless disabled or features not allowed; missing ones reported; vanilla forced if the list is empty | server/MinecraftServer.java configurePackRepository | #242 | todo | | |
| DAT-0467 | World feature flags: packs requiring a feature that is not enabled removed, feature packs forced | server/MinecraftServer.java enableForcedFeaturePacks | #242 | todo | | |
| DAT-0468 | Registry layers STATIC, WORLD, DIMENSIONS, RELOADABLE; a layer only sees the previous ones | server/RegistryLayer.java createRegistryAccess | #242 | todo | | |
| DAT-0469 | Loading order: packs, resources, static tags, world registries, dimensions, world data, reloadable resources | server/WorldLoader.java load | #243 | todo | | |
| DAT-0470 | Dynamic world registries (~60: biomes, dimension types, worldgen, variants, enchantments…) loaded from data/<ns>/<registry> | resources/RegistryDataLoader.java load | #241 | todo | | |
| DAT-0471 | Validation: variant registries not empty, biomes and timelines consistent | resources/RegistryDataLoader.java WORLD_REGISTRIES | #241 | todo | | |
| DAT-0472 | Cross-references between registries resolved during parallel loading; missing reference = error | resources/RegistryLoadTask.java freezeRegistry | #241 | todo | | |
| DAT-0473 | Stable numeric registry IDs: elements registered sorted by identifier | resources/ResourceManagerRegistryLoadTask.java load | #241 | todo | | |
| DAT-0474 | All registry errors collected and reported per registry/element before startup fails | resources/RegistryDataLoader.java load | #241 | todo | | |
| DAT-0475 | Entry lifecycle according to the known pack: non-vanilla content marked experimental | resources/ResourceManagerRegistryLoadTask.java load | #241 | todo | | |
| DAT-0476 | Element content decoded with access to registries (references by ID or inline definition) | resources/RegistryOps.java create | #241 | todo | | |
| DAT-0477 | Registries synced to the client: dedicated list and exclusion of known packs | resources/RegistryDataLoader.java SYNCHRONIZED_REGISTRIES | #241 | done | #317 | `synced::packets_match_vanilla` |
| DAT-0478 | Reloadable registries: loot tables, predicates, int/float providers, item modifiers, slot sources, advancements, recipes | server/ReloadableServerRegistries.java reload | #88 | todo | | |
| DAT-0479 | Reloadable resources: default components, recipes, rebuilt commands, advancements, functions | server/ReloadableServerResources.java loadResources | #83 | todo | | |
| DAT-0480 | Asynchronous /reload then switch on the main thread; on failure the old data set is kept | server/MinecraftServer.java reloadResources | #242 | todo | | |
| DAT-0481 | /reload: finalizes recipes, saves players, resends tags/recipes, replaces the function library, clears structure templates | server/MinecraftServer.java reloadResources | #83 | todo | | |
| DAT-0482 | Application of tags and default components to static registries after loading | server/ReloadableServerResources.java updateComponentsAndStaticRegistryTags | #242 | todo | | |
| DAT-0483 | Loot data validation on reload: blocking errors, warnings logged | data/registries/VanillaRegistries.java validateLootData | #85 | todo | | |
| DAT-0484 | Reference validation: unavailable context parameter or loop between tables/predicates/modifiers reported | world/level/storage/loot/ValidationContext.java enterElement | #89 | todo | | |
| DAT-0485 | Tags: files from all packs stacked, "replace": true clears the lower entries | tags/TagLoader.java load | #244 | todo | | |
| DAT-0486 | Tags: id, #tag and optional {required:false} entries | tags/TagEntry.java build | #244 | todo | | |
| DAT-0487 | Tags: resolution by dependencies; a missing reference or cycle rejects the tag with an error | tags/TagLoader.java build | #244 | todo | | |
| DAT-0488 | Tags of static and dynamic registries loaded from data/<ns>/tags/<registry> then bound in bulk | tags/TagLoader.java loadTagsForExistingRegistries | #244 | todo | | |
| DAT-0489 | Tags: serialization by numeric IDs for synchronization | tags/TagNetworkSerialization.java serializeTagsToNetwork | #244 | done | #317 | `synced::packets_match_vanilla` |
| DAT-0490 | Loading of .mcfunction files from data/<ns>/function, compiled in parallel; a function with errors is ignored and logged | server/ServerFunctionLibrary.java reload | #242 | todo | | |
| DAT-0491 | Functions compiled with the function-permission-level permission level | server/ServerFunctionLibrary.java reload | #242 | todo | | |
| DAT-0492 | Function tags loaded after functions | server/ServerFunctionLibrary.java reload | #242 | todo | | |
| DAT-0493 | mcfunction: whitespace trimmed, # comments, leading '/' refused, error with line number | commands/functions/CommandFunction.java fromLines | #237 | todo | | |
| DAT-0494 | mcfunction: line continuation with '\' (error at end of file) and a 2,000,000 character limit | commands/functions/CommandFunction.java fromLines | #237 | todo | | |
| DAT-0495 | Macro function as soon as a line starts with '$'; parameters ordered by first appearance | commands/functions/FunctionBuilder.java addMacro | #237 | todo | | |
| DAT-0496 | $(name) syntax: letters, digits, '_'; "no variables" and unclosed parenthesis errors | commands/functions/StringTemplate.java fromString | #238 | todo | | |
| DAT-0497 | Macro instantiation: a missing argument or invalid command makes the whole call fail | commands/functions/MacroFunction.java instantiate | #238 | todo | | |
| DAT-0498 | Conversion of NBT macro arguments to text (floats 15 decimals max, no type suffix) | commands/functions/MacroFunction.java stringify | #238 | todo | | |
| DAT-0499 | LRU cache of 8 instantiations per macro function | commands/functions/MacroFunction.java instantiate | #238 | todo | | |
| DAT-0500 | load tag run once on the first tick after (re)loading, before the tick tag of the same tick | server/ServerFunctionManager.java tick | #242 | todo | | |
| DAT-0501 | tick tag run at the start of each server tick; suspended when time is frozen | server/ServerFunctionManager.java tick | #242 | todo | | |
| DAT-0502 | Each function of a tag runs in its own context, gamemaster permission, output suppressed | server/ServerFunctionManager.java execute | #242 | todo | | |
| DAT-0503 | Depth-first execution queue: generated commands jump ahead | commands/execution/ExecutionContext.java runCommandQueue | #237 | todo | | |
| DAT-0504 | Execution limits: gamerules max_command_sequence_length and max_command_forks, queue capped at 10,000,000 | commands/execution/ExecutionContext.java queueNext | #237 | wip |  | (lacks: the two game rules are fixed at their defaults and there is no command queue) |
| DAT-0505 | Execution frames: return abandons the rest of the function and propagates the result | commands/execution/ExecutionContext.java discardAtDepthOrHigher | #237 | todo | | |
| DAT-0506 | Nested calls from a command reuse the current context | commands/Commands.java executeCommandInContext | #237 | todo | | |
| DAT-0507 | Scheduled functions: order (tick, sequence number), same id on the same tick ignored, removal by id | world/level/timers/TimerQueue.java schedule | #245 | todo | | |
| DAT-0508 | Scheduled events (function or tag) persisted and replayed after a restart | world/level/timers/TimerQueue.java tick | #245 | todo | | |
| DAT-0509 | Function reference resolved once then cached (rewards, effects) | commands/CacheableFunction.java get | #237 | todo | | |
| DAT-0510 | Loot table: type (parameter set), pools, table functions, optional random sequence | world/level/storage/loot/LootTable.java getRandomItemsRaw | #89 | wip |  | `loot::tests::rolls_match_vanilla` (lacks: the `type` (parameter set) is not read) |
| DAT-0511 | Protection against recursion between tables (warning and stop) | world/level/storage/loot/LootTable.java getRandomItemsRaw | #89 | wip | #1099 | `loot::tests::a_named_table_gives_all_it_would` (lacks: a table which names itself is refused at load, not cut off with a warning at run time) |
| DAT-0512 | Loot stacks split to the maximum size; items from disabled features discarded | world/level/storage/loot/LootTable.java createStackSplitter | #89 | wip |  | `loot::tests::rolls_match_vanilla` (lacks: items of disabled features are not discarded) |
| DAT-0513 | Container filling: free slots shuffled, stacks split to spread out, warning if overfull | world/level/storage/loot/LootTable.java fill | #89 | wip | #738, #747 | `loot::fill_tests::chests_are_filled_as_vanilla_fills_them`: an overfull container is not warned of, `loot::fill_tests::a_book_enchanted_is_one_book` (lacks: the warning when the container is too small) |
| DAT-0514 | Pool: conditions then draws = rolls + floor(bonus_rolls x luck) | world/level/storage/loot/LootPool.java addRandomItems | #89 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0515 | Weighted choice of an entry (no random draw if there is only one) | world/level/storage/loot/LootPool.java addRandomItem | #89 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0516 | Effective weight of an entry = max(floor(weight + quality x luck), 0) | world/level/storage/loot/entries/UniformContainerBase.java getWeight | #89 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0517 | Composite entries: alternatives (first successful), group, sequence (stops at the first failure) | world/level/storage/loot/entries/CompositeEntryBase.java expand | #89 | done | #427 | `loot::tests::rolls_match_vanilla` |
| DAT-0518 | Nested table, tag (expanded or not), dynamic loot and slot contents entries | world/level/storage/loot/entries/NestedLootTable.java createItemStack | #89 | wip | #1099 | `a_named_table_gives_all_it_would`: the dynamic and slot entries but sherds, and a list or a table written in place, are not there, `loot::tests::rolls_match_vanilla` (lacks: slot entries, tags without expand; dynamic gives nothing) |
| DAT-0519 | Random source: explicit or non-zero seed, otherwise the table's sequence, otherwise the level's random | world/level/storage/loot/LootContext.java create | #89 | wip | #738 | `loot::fill_tests::chests_are_filled_as_vanilla_fills_them`: seed and sequence; no vector of a table without a sequence, `loot::block_tests::block_drops_match_vanilla_break_after_break` (lacks: a test of the fall back on the level random) |
| DAT-0520 | RandomSequences: one Xoroshiro128 per identifier, derived from the world seed, the salt and the id | world/RandomSequences.java createSequence | #245 | done | #437 | `loot::block_tests::block_drops_match_vanilla_break_after_break` |
| DAT-0521 | RandomSequences persisted and marked modified on each draw; reset globally or by id | world/RandomSequences.java get | #245 | done | #755 | `game::commands::tests::a_draw_has_the_random_sequences_saved`, `game::commands::tests::a_random_sequence_gives_its_draws_and_starts_again_when_reset` |
| DAT-0522 | Required/optional context parameters checked per parameter set (36 sets) | world/level/storage/loot/parameters/LootContextParamSets.java register | #89 | todo | | |
| DAT-0523 | A container's LootTable and LootTableSeed: generation deferred to the first opening, then cleared | world/RandomizableContainer.java unpackLootTable | #738 | done | #738 | game::window::loot_tests::a_chest_is_filled_when_it_is_first_opened, game::droppers::tests::a_dropper_draws_the_loot_of_both_halves_of_a_double_chest |
| DAT-0524 | int/float providers: inline definitions or references into the context_int_provider/context_float_provider registries | world/level/storage/loot/providers/number/ints/ResolvableInt.java get | #89 | wip |  | `loot::tests::rolls_match_vanilla`, `furnace::tests::every_fuel_burns_like_vanilla` (lacks: references to the registries (only the built-in fuel providers, at build time)) |
| DAT-0525 | Arithmetic int providers: sum, product, exact quotient (arithmetic errors), modulo, power, min/max, average | world/level/storage/loot/providers/number/ints/ContextIntProviders.java bootstrap | #89 | wip |  | `loot::tests::rolls_match_vanilla`, `furnace::tests::every_fuel_burns_like_vanilla` (lacks: only the sum, and the quotient at build time) |
| DAT-0526 | Arithmetic float providers: operations, trigonometry, square root, rounding, length and NaN/infinity safety | world/level/storage/loot/providers/number/floats/ContextFloatProviders.java bootstrap | #89 | todo | | |
| DAT-0527 | Random providers: uniform, binomial (n draws), weighted list, identical consumption order | world/level/storage/loot/providers/number/ints/BinomialDistributionGenerator.java getIntUnsafe | #89 | wip |  | `loot::tests::rolls_match_vanilla` (lacks: weighted list) |
| DAT-0528 | World-dependent providers: score (with fallback), NBT storage, environment attribute, enchantment level | world/level/storage/loot/providers/number/ints/ScoreboardValue.java getIntUnsafe | #89 | todo | | |
| DAT-0529 | NBT providers (context, storage) and score name providers | world/level/storage/loot/providers/nbt/NbtProviders.java bootstrap | #89 | todo | | |
| DAT-0530 | Slot sources: range, contents, group, filter, limit, composition, reusable from the registry | world/item/slot/SlotSources.java bootstrap | #245 | todo | | |
| DAT-0531 | Named predicates, item modifiers and slot sources loaded from data/<ns> and referenced by id | world/level/storage/loot/LootDataType.java values | #89 | wip |  | `loot::tests::what_is_not_understood_is_refused_not_ignored` (lacks: named predicates only, from the built-in data; no item modifiers nor slot sources) |
| DAT-0532 | Context key sets: missing required key or disallowed key = error | util/context/ContextMap.java buildAndValidate | #244 | todo | | |
| DAT-0533 | IntProviders: constant, uniform, biased to bottom, very biased, weighted list (exact draw order) | util/valueproviders/IntProviders.java bootstrap | #245 | done |  | `provider::providers_draw_what_vanilla_draws`, `provider::extreme_providers_can_be_drawn` |
| DAT-0534 | IntProviders: clamped, clamped_normal | util/valueproviders/ClampedNormalInt.java sample | #244 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0535 | Trapezoid IntProvider: draw formula and symmetric zero-plateau case | util/valueproviders/TrapezoidInt.java sample | #245 | done |  | `provider::providers_draw_what_vanilla_draws`, `provider::extreme_providers_can_be_drawn` |
| DAT-0536 | FloatProviders: constant, uniform, clamped_normal, trapezoid | util/valueproviders/FloatProviders.java bootstrap | #245 | done |  | `provider::providers_draw_what_vanilla_draws` |
| DAT-0537 | Validation of provider bounds on decoding (min <= max, field limits) | util/valueproviders/IntProviders.java codec | #245 | wip |  | `provider::extreme_providers_can_be_drawn` (lacks: the field limits of each use, and a test of min > max) |
| DAT-0538 | Recipes loaded from data/<ns>/recipe, indexed by type and by id | world/item/crafting/RecipeManager.java RecipeManager | #84 | wip |  | `crafting::tests::every_vanilla_recipe_is_found_from_its_ingredients` (lacks: recipes are built in from vanilla data, no data pack can add any) |
| DAT-0539 | Recipe lookup: first match, with the previous recipe tested first | world/item/crafting/RecipeManager.java getRecipeFor | #84 | wip |  | `crafting::tests::every_vanilla_recipe_is_found_from_its_ingredients` (lacks: the previous recipe is not tried first) |
| DAT-0540 | Finalization: recipes with impossible placement discarded (warning), filtering by feature flags | world/item/crafting/RecipeManager.java finalizeRecipeLoading | #84 | todo | | |
| DAT-0541 | Sets of accepted ingredients (furnace, blast furnace, smoker, campfire, smithing, brewing) derived from recipes | world/item/crafting/RecipeManager.java finalizeRecipeLoading | #84 | done | #760 | `inventory::menu::property_sets::tests::the_sets_of_accepted_items_are_vanillas` |
| DAT-0542 | Ingredient: non-empty set of items or tag, air forbidden | world/item/crafting/Ingredient.java test | #84 | wip |  | `crafting::tests::every_vanilla_recipe_is_found_from_its_ingredients` (lacks: an empty set or air is not refused (only vanilla data is read)) |
| DAT-0543 | Crafting grid reduced to its bounding box before comparison | world/item/crafting/CraftingInput.java ofPositioned | #84 | done | #406 | `crafting::tests::a_shape_is_trimmed_mirrored_and_keeps_its_holes` |
| DAT-0544 | Shaped recipe: 3x3 pattern max, empty rows/columns trimmed, mirror accepted, unused key refused | world/item/crafting/ShapedRecipePattern.java matches | #84 | wip |  | `crafting::tests::a_shape_is_trimmed_mirrored_and_keeps_its_holes` (lacks: an unused key is not refused (only vanilla data is read)) |
| DAT-0545 | Shapeless recipe: matching by multiset of ingredients | world/item/crafting/ShapelessRecipe.java matches | #84 | done | #813 | crafting::tests::shapeless_gives_each_ingredient_its_own_stack, brewing::tests::recipes_are_those_of_vanilla |
| DAT-0546 | Transmutation recipe: keeps the input's components, 1 to 8 materials, count optionally added | world/item/crafting/TransmuteRecipe.java matches | #84 | done |  | `crafting::tests::a_transmutation_keeps_the_components_of_its_input`, `crafting::tests::map_cloning_counts_the_blank_maps_within_the_stack_size` |
| DAT-0547 | 3x3 imbuing recipe: central potion copied onto the result | world/item/crafting/ImbueRecipe.java assemble | #84 | done | | `crafting::tests::arrows_around_a_lingering_potion_take_its_potion` |
| DAT-0548 | Grid repair: combined durabilities + 5%, curses kept | world/item/crafting/RepairItemRecipe.java assemble | #84 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| DAT-0549 | Crafting remainders returned to the grid or the inventory | world/inventory/ResultSlot.java onTake | #75 | done | #476 | `inventory::menu::tests::crafting_clicks_match_vanilla`, `inventory::menu::tests::crafting_table_clicks_match_vanilla` |
| DAT-0550 | Crafting table: empty result if the recipe or item is disabled by a feature flag | world/inventory/CraftingMenu.java slotChangedCraftingGrid | #83 | todo | | |
| DAT-0551 | limited_crafting gamerule: only unlocked recipes work | world/inventory/RecipeCraftingHolder.java setRecipeUsed | #84 | todo | | |
| DAT-0552 | Recipe book: unlocking persisted per player; special recipes excluded | stats/ServerRecipeBook.java addRecipes | #236 | done | #1000 | `recipe_book::tests::the_file_of_vanilla_is_read_and_written` |
| DAT-0553 | Smithing table: transformation (components kept) | world/item/crafting/SmithingTransformRecipe.java assemble | #84 | done | #760 | `inventory::menu::smithing::tests::every_result_is_what_vanilla_assembles` |
| DAT-0554 | Smithing: armor trim from the material; same trim = no result | world/item/crafting/SmithingTrimRecipe.java applyTrim | #84 | done | #760 | `inventory::menu::smithing::tests::every_result_is_what_vanilla_assembles`, `inventory::menu::smithing::tests::the_addition_says_its_own_material` |
| DAT-0555 | Smithing menu: result computation and consumption of the three inputs | world/inventory/SmithingMenu.java createResult | #75 | done | #760 | `game::window::smithing_tests::shift_click_fills_the_inputs_and_takes_the_upgrade`, `game::window::smithing_tests::the_other_gestures_on_the_result_pay_for_it` |
| DAT-0556 | Stonecutter: list of recipes according to the input, and selection | world/inventory/StonecutterMenu.java setupRecipeList | #84 | done | #748 | `game::window::stonecutter_tests::only_another_item_loses_the_choice`, `game::window::stonecutter_tests::the_recipes_sent_are_the_bytes_vanilla_sends` |
| DAT-0557 | Furnace: smelting, fuel consumption and remainder (bucket) | world/level/block/entity/AbstractFurnaceBlockEntity.java serverTick | #245 | done | #551 | ticks_like_vanilla, a_furnace_smelts_where_it_stands, the_bucket_of_one_lava_bucket_of_two_drops |
| DAT-0558 | Furnace: fuel defined by the cooking_fuel component (duration and speed multiplier resolved by context) | world/level/block/entity/AbstractFurnaceBlockEntity.java serverTick | #245 | done | #551 | furnace::tests::ticks_like_vanilla, furnace::tests::every_fuel_burns_like_vanilla |
| DAT-0559 | Furnace: duration = ceil(time/speed), ratio kept on speed change, progress -2/tick when unlit | world/level/block/entity/AbstractFurnaceBlockEntity.java serverTick | #245 | done | #551 | ticks_like_vanilla |
| DAT-0560 | Furnace: XP accumulated per recipe, fraction drawn at random, persisted and given on extraction | world/level/block/entity/AbstractFurnaceBlockEntity.java createExperience | #84 | done | #557 | furnace::tests::a_fraction_of_experience_is_a_chance_of_a_point, game::furnaces::menu_tests |
| DAT-0561 | Campfire: 4 slots, progress that goes back down by 2 when unlit | world/level/block/entity/CampfireBlockEntity.java cookTick | #245 | done | #962 | `campfire::tests::food_takes_the_first_free_of_four_places`, `campfire::tests::an_unlit_one_loses_two_ticks_at_a_time` |
| DAT-0562 | Brewing defined by data recipes (input + potion reagent) and slot validity | world/item/crafting/BrewingRecipe.java matches | #84 | done | #813, #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::furnaces::brewing_menu_tests::the_slots_take_only_what_is_theirs` |
| DAT-0563 | Brewing stand: fuel by brewing_fuel component, duration ceil(400/speed), cancellation if the reagent changes, remainders | world/level/block/entity/BrewingStandBlockEntity.java serverTick | #245 | done | #813 | `brewing::tests::a_brew_takes_400_ticks_and_one_use_of_blaze_powder`, `brewing::tests::a_brew_stops_when_its_ingredient_changes_or_nothing_is_left_to_brew`, `brewing::tests::what_an_ingredient_and_a_fuel_leave_takes_their_place_or_drops` |
| DAT-0564 | Potion ingredient: brewing_inputs set or brewing_potion_inputs tag | world/item/crafting/PotionIngredient.java isPotionInput | #84 | done | #813 | `brewing::tests::recipes_are_those_of_vanilla` |
| DAT-0565 | Crafter: crafting on signal, recipe in an LRU cache invalidated on reload | world/level/block/CrafterBlock.java dispenseFrom | #84 | wip | #1062 | game::crafters::tests::a_signal_crafts_four_ticks_later_once_and_shows_it_for_six, `game::crafters::tests::a_signal_crafts_four_ticks_later_once_and_shows_it_for_six` (lacks: no cache of the last recipes) |
| DAT-0566 | Recipe display (display/slot display) computed server-side for the book | world/item/crafting/display/SlotDisplay.java resolve | #84 | done | #813 | `brewing::tests::recipes_are_those_of_vanilla` |
| DAT-0567 | Data-driven enchantment definition: supported/primary items, weight, max level, costs, anvil cost, slots, exclusive set | world/item/enchantment/Enchantment.java definition | #147 | done | #901, #829 | `loot::fill_tests::whatever_is_enchanted_with_levels_gets_what_vanilla_gives_it`, `inventory::menu::anvil::tests::every_result_is_what_vanillas_class_computes`, `game::damage::tests::enchantments_protect_from_what_their_definition_says` |
| DAT-0568 | Symmetric compatibility between enchantments (never with itself) | world/item/enchantment/Enchantment.java areCompatible | #147 | done | #850 | `game::commands::enchant::tests::neither_itself_again_nor_one_which_excludes_it` |
| DAT-0569 | Levels stored 0-255; books via stored_enchantments | world/item/enchantment/ItemEnchantments.java ItemEnchantments | #148 | done | #850, #747 | `game::commands::enchant::tests::a_level_above_255_is_not_written`, `tool::tests::a_tool_component_of_the_stack_replaces_that_of_the_item`, `loot::fill_tests::a_drawn_component_is_given_to_the_stack` |
| DAT-0570 | Level-based values: constant, linear, squared, power, fraction (division by 0 = 0), clamped, lookup table with fallback | world/item/enchantment/LevelBasedValue.java calculate | #148 | wip |  | `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: exponent, clamped, lookup) |
| DAT-0571 | Conditional effect: requirements predicate evaluated in a context specific to the component and validated on load | world/item/enchantment/ConditionalEffect.java matches | #147 | wip | #1031 | `game::damage::tests::enchantments_protect_from_what_their_definition_says`, `game::combat::tests::smite_counts_in_a_blow_on_the_undead` (lacks: only a few shapes of requirements (damage source, entity type, item)) |
| DAT-0572 | Value effects: add, multiply, set, exponential, binomial removal, combination | world/item/enchantment/effects/EnchantmentValueEffect.java process | #149 | wip | #1031 | `game::combat::tests::sharpness_adds_to_a_blow_and_shows_its_stars`, `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: only add and remove_binomial (no multiply, set, exponential, all_of)) |
| DAT-0573 | Combat effects: damage, protection, immunity, knockback, armor effectiveness, smash attack fall damage | world/item/enchantment/EnchantmentHelper.java modifyDamage | #147 | done | #1031 | `game::combat::tests::sharpness_adds_to_a_blow_and_shows_its_stars`, `game::damage::tests::enchantments_protect_from_what_their_definition_says`, `game::combat::tests::mace::density_adds_to_a_smash_for_each_block_fallen` |
| DAT-0574 | post_attack and post_piercing_attack effects with enchanted/affected targets (attacker, direct source, victim) | world/item/enchantment/EnchantmentHelper.java doPostAttackEffectsWithItemSource | #147 | wip | #1031, #1101 | `game::combat::tests::knockback_and_fire_aspect_act_on_who_is_struck`, `game::combat::tests::bane_of_arthropods_slows_what_it_strikes` (lacks: only fire and mob effects on the victim (no Thorns, no post_piercing_attack)) |
| DAT-0575 | Effects on wear, repair with XP, block and mob XP, equipment drops | world/item/enchantment/EnchantmentHelper.java processDurabilityChange | #89 | wip | #1288 | `game::experience::tests::mending_takes_the_points_before_the_player`, `game::mobs::equipment_tests` (lacks: mending and silk touch are written by hand) |
| DAT-0576 | Projectile effects: count, spread, piercing, ammunition, effects on spawn, trident return | world/item/enchantment/EnchantmentHelper.java processProjectileCount | #147 | wip | #1058, #961 | `multishot_loads_three_for_one_arrow_and_spreads_them`, `a_piercing_arrow_goes_through_and_stops_in_one_more`, `game::arrows::tests::loyalty_brings_a_trident_back_to_the_hand` (lacks: ammunition use, trident return and spawn effects are read from the enchantment name (infinity, loyalty, flame), not from its effect components) |
| DAT-0577 | Fishing effects, crossbow charge time, trident riptide strength and sounds | world/item/enchantment/EnchantmentHelper.java modifyCrossbowChargingTime | #147 | wip | #1142, #824, #976 | `game::fishing::tests::lure_and_luck_of_the_sea_are_read_from_the_rod`, `game::crossbow::tests::quick_charge_shortens_the_draw_and_has_its_own_sound`, `game::arrows::tests::riptide_throws_the_wet_player_and_keeps_the_trident` (lacks: a test that Lure shortens the wait and Luck of the Sea changes the catch (only the values read from the rod are asserted); crossbow charge and riptide are read by enchantment name) |
| DAT-0578 | hit_block and tick effects | world/item/enchantment/EnchantmentHelper.java onHitBlock | #147 | wip | #999 | `game::bolts::tests::channeling_calls_a_bolt_on_a_lightning_rod_alone` (lacks: only Channeling on a lightning rod; no tick effects) |
| DAT-0579 | location_changed effects: activation, upkeep and deactivation on block or slot change | world/item/enchantment/Enchantment.java runLocationChangedEffects | #147 | todo | | |
| DAT-0580 | Attribute effects: transient modifiers identified by slot, removed on unequip | world/item/enchantment/effects/EnchantmentAttributeEffect.java onChangedBlock | #149 | wip |  | `game::breathing::tests::respiration_spares_breaths` (lacks: a test that the modifier of an enchantment goes when the piece is taken off) |
| DAT-0581 | Entity effect: impulse, mob effect, wear, damage, ignition, exhaustion | world/item/enchantment/effects/EnchantmentEntityEffect.java bootstrap | #149 | wip | #1031, #1101 | `game::combat::tests::knockback_and_fire_aspect_act_on_who_is_struck`, `game::combat::tests::bane_of_arthropods_slows_what_it_strikes` (lacks: only ignition and mob effects) |
| DAT-0582 | Entity effect: block/disk replacement and state properties (according to mob_griefing) | world/item/enchantment/effects/ReplaceDisk.java apply | #149 | todo | | |
| DAT-0583 | Entity effect: explosion, entity summoning (team, lightning), particles, sound per level | world/item/enchantment/effects/SummonEntityEffect.java apply | #149 | wip | #999 | `game::bolts::tests::channeling_calls_a_bolt_on_a_lightning_rod_alone` (lacks: only the lightning of Channeling (no explosion, particles or other summons)) |
| DAT-0584 | Entity effect: function execution | world/item/enchantment/effects/RunFunction.java apply | #149 | todo | | |
| DAT-0585 | prevent_equipment_drop and prevent_armor_change | world/item/enchantment/EnchantmentEffectComponents.java register | #147 | wip |  | `game::death::tests::the_inventory_is_scattered_and_the_cursed_is_destroyed`, `game::equipping::tests::the_curse_of_binding_and_the_same_item_refuse_the_swap` (lacks: the two effect components are not read, the curses of binding and vanishing are matched by name) |
| DAT-0586 | Iteration over equipment slots: fixed order and filtering by the enchantment's slots | world/item/enchantment/EnchantmentHelper.java runIterationOnEquipment | #147 | wip |  | `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: a test of the order of the slots) |
| DAT-0587 | Enchanting table: costs according to bookshelves (cap 15) and seed persisted per player | world/item/enchantment/EnchantmentHelper.java getEnchantmentCost | #147 | done | #851 | `inventory::menu::enchanting::tests::every_offer_is_what_vanillas_classes_compute`, `game::window::enchanting_tests::the_seed_is_kept_in_the_file_and_drawn_for_a_file_without_one`, `game::window::enchanting_tests::bookshelves_two_blocks_away_count_unless_something_is_between` |
| DAT-0588 | Enchantment selection: enchantability, ±15% variation, weighted draw, successive bonuses, books | world/item/enchantment/EnchantmentHelper.java selectEnchantment | #147 | done | #851 | `inventory::menu::enchanting::tests::every_offer_is_what_vanillas_classes_compute` |
| DAT-0589 | Enchanting menu: displayed clue, seed + slot, payment in lapis and levels | world/inventory/EnchantmentMenu.java getEnchantmentList | #74 | done | #851 | `game::window::enchanting_tests::the_offers_come_with_an_enchantable_item_and_go_with_it`, `game::window::enchanting_tests::an_offer_costs_its_place_and_needs_the_levels_shown`, `game::window::enchanting_tests::a_right_click_opens_the_table_and_tells_its_ten_values` |
| DAT-0590 | Data-driven enchantment providers (by_cost, by_cost_with_difficulty, single) for mob equipment and loot | world/item/enchantment/EnchantmentHelper.java enchantItemFromProvider | #89 | wip | #1288 | `game::mobs::habits::tests::a_new_zombie_takes_its_draws_in_vanillas_order` (lacks: the by_cost and single providers) |
| DAT-0591 | Anvil: repair with material or combining, prior cost, renaming, limit 40 | world/inventory/AnvilMenu.java createResult | #73 | done | #829 | `game::window::anvil_tests::every_work_has_the_result_and_price_of_vanilla` |
| DAT-0592 | Grindstone: removes enchantments except curses, merges two items, gives back random XP | world/inventory/GrindstoneMenu.java computeResult | #74 | done | #794 | `game::window::grindstone_tests::every_result_is_what_vanilla_computes`, `game::window::grindstone_tests::taking_uses_both_inputs_and_gives_their_experience` |
| DAT-0593 | Advancements loaded from data/<ns>/advancement, parent/child tree, errors logged | server/ServerAdvancementManager.java ServerAdvancementManager | #226 | todo | | |
| DAT-0594 | Requirements in AND-of-OR form, matching exactly the declared criteria | advancements/AdvancementRequirements.java validate | #220 | wip | #1343 | `game::advancement_screen::command_tests::a_done_advancement_is_neither_filled_nor_told_again` (lacks: the requirements are not checked against the criteria) |
| DAT-0595 | Rewards: XP, loot, recipes, function (gamemaster, silent) | advancements/AdvancementRewards.java grant | #85 | wip | #1343 | `game::advancement_screen::command_tests::a_done_advancement_gives_its_experience`, `game::advancement_screen::command_tests::a_grant_shows_the_tree_tells_the_chat_and_goes_to_the_file`, `game::recipes::tests::an_item_in_any_slot_carried_unlocks_what_names_it` (lacks: loot and function rewards) |
| DAT-0596 | Criterion listeners active only for unmet criteria | server/PlayerAdvancements.java registerListeners | #242 | done | #1367 | `game::triggers::tests::a_criterion_waits_for_its_dimensions_and_a_done_one_for_nothing` |
| DAT-0597 | Criterion granting/revocation; rewards only once, announcement according to the show_advancement_messages gamerule | server/PlayerAdvancements.java award | #226 | done | #1343 | `game::advancement_screen::command_tests::a_done_advancement_gives_its_experience`, `game::advancement_screen::command_tests::a_done_advancement_is_neither_filled_nor_told_again`, `game::advancement_screen::command_tests::the_gamerule_keeps_the_chat_quiet` |
| DAT-0598 | Progress persisted as JSON per player with dates; unknown ids ignored | server/PlayerAdvancements.java load | #242 | done | #1167, #1343 | `advancements::tests::a_file_of_vanilla_is_kept_whole`, `game::advancement_screen::command_tests::a_grant_shows_the_tree_tells_the_chat_and_goes_to_the_file` |
| DAT-0599 | /reload: resets listeners and reloads progress | server/PlayerAdvancements.java reload | #242 | todo | | |
| DAT-0600 | Tree visibility: depth 2, hidden advancements, ancestors of obtained advancements | server/advancements/AdvancementVisibilityEvaluator.java evaluateVisibility | #226 | done | #1246 | `game::advancement_screen::tests::what_shows_depends_on_what_is_done` |
| DAT-0601 | Generic trigger: match then player predicate in the advancement_entity context | advancements/triggers/SimpleCriterionTrigger.java trigger | #222 | todo | | |
| DAT-0602 | Inventory and item criteria: inventory_changed, consume_item, item_durability_changed, enchanted_item, filled_bucket, used_totem, using_item, shot_crossbow | advancements/triggers/CriteriaTriggers.java register | #221 | wip | #1029 | `game::recipes::tests::an_item_in_any_slot_carried_unlocks_what_names_it`, `game::recipes::tests::ten_slots_occupied_unlock_the_chest` (lacks: inventory_changed for recipe advancements only) |
| DAT-0603 | Combat criteria: kills, damage, killed_by_arrow, spear_mobs, channeled_lightning, lightning_strike, target_hit | advancements/triggers/CriteriaTriggers.java register | #221 | todo | | |
| DAT-0604 | Block criteria: enter_block, placed_block, item_used_on_block, default/any_block_use, slide_down_block, bee_nest_destroyed, allay_drop_item_on_block | advancements/triggers/CriteriaTriggers.java register | #221 | wip | #1029 | `game::recipes::tests::entering_water_unlocks_the_boats` (lacks: enter_block for boats only) |
| DAT-0605 | Movement criteria: location, slept_in_bed, nether_travel, fall_from_height, ride_entity_in_lava, levitation, changed_dimension, started_riding, fall_after_explosion | advancements/triggers/CriteriaTriggers.java register | #221 | wip | #1367 | `game::triggers::tests::a_dimension_entered_is_earned_and_the_place_left_is_kept`, `game::triggers::tests::the_way_through_the_nether_is_measured_on_the_ground` (lacks: all but nether_travel and changed_dimension) |
| DAT-0606 | Mob criteria: bred_animals, tame_animal, cured_zombie_villager, villager_trade, summoned_entity, interaction/shearing, pickup of a thrown item, fishing_rod_hooked | advancements/triggers/CriteriaTriggers.java register | #221 | todo | | |
| DAT-0607 | Misc criteria: tick, impossible, recipes unlocked/crafted, brewing, beacon, eye of ender, generated loot, effects, hero/exile, avoid_vibration, kill near a catalyst | advancements/triggers/CriteriaTriggers.java register | #85 | wip | #1029, #1167 | `game::recipes::tests::the_crafting_table_is_learned_at_the_first_tick`, `game::recipes::tests::a_recipe_given_and_taken_back_does_not_come_with_its_item` (lacks: tick and recipe_unlocked for recipe advancements only) |
| DAT-0608 | Numeric bounds: exact value or {min,max}, min > max refused | advancements/predicates/MinMaxBounds.java matches | #220 | wip |  | `loot::tests::rolls_match_vanilla` (lacks: integers only; no test of refused reversed bounds) |
| DAT-0609 | Item predicate: types, count, exact and partial components | advancements/predicates/ItemPredicate.java test | #220 | wip | #825 | `command::item::tests::a_filter_lets_through_what_it_names`, `loot::tests::an_enchantment_predicate_does_not_match_an_empty_hand` (lacks: no count, no exact components; command filters take types and tags only) |
| DAT-0610 | Partial component predicates: container, bundle, enchantments, potion, damage, attributes, custom_data | core/component/predicates/DataComponentPredicates.java register | #222 | wip |  | `loot::tests::an_enchantment_predicate_does_not_match_an_empty_hand` (lacks: enchantments only) |
| DAT-0611 | Partial component predicates: fireworks, books, trim, jukebox, villager type | core/component/predicates/DataComponentPredicates.java register | #222 | wip | #1174 | `loot::trade::tests::what_is_of_another_variant_is_not_offered` (lacks: villager type only, in trades) |
| DAT-0612 | Location predicate: position, biomes, structures, dimension, smoke, light, block, fluid, sky; unloaded chunk = false | advancements/predicates/LocationPredicate.java matches | #220 | wip | #1142 | `game::fishing::tests::treasure_needs_open_water_and_bamboo_a_jungle`, `loot::block_tests::a_tall_plant_drops_only_while_its_other_half_is_there` (lacks: only biomes, or a block one above or below) |
| DAT-0613 | Block, block state and fluid predicates | advancements/predicates/BlockPredicate.java matches | #220 | wip | #816 | `command::block::tests::filters_are_read_and_completed_as_vanilla_does`, `game::commands::fill::tests::keep_and_replace_choose_the_blocks` (lacks: block entity NBT and components, fluid predicates) |
| DAT-0614 | NBT predicate by partial inclusion (including the player's SelectedItem) | advancements/predicates/NbtPredicate.java matches | #220 | todo | | |
| DAT-0615 | Damage source and damage predicates (tags, direct/source entities) | advancements/predicates/DamageSourcePredicate.java matches | #220 | wip |  | `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: damage type tags and is_direct only, no entity predicates) |
| DAT-0616 | Entity predicate made of sub-predicates, evaluated from the cheapest to the most expensive | advancements/predicates/entity/EntityPredicate.java matches | #220 | todo | | |
| DAT-0617 | Entity sub-predicates: type, tags, distance, location, block below the feet, block affecting movement, movement, periodic tick | advancements/predicates/entity/EntitySubPredicates.java bootstrap | #221 | wip | #1031 | `game::combat::tests::smite_counts_in_a_blow_on_the_undead` (lacks: type only, among these) |
| DAT-0618 | Entity sub-predicates: effects, NBT, flags, equipment, slots, components, team, vehicle, passenger, target | advancements/predicates/entity/EntitySubPredicates.java bootstrap | #221 | wip | #923 | `loot::tests::what_only_a_player_or_the_young_drop_asks_for_them` (lacks: a part of flags, equipment and components only) |
| DAT-0619 | Player sub-predicate: game mode, level, stats, recipes, advancements, keyboard inputs, looking at | advancements/predicates/entity/PlayerPredicate.java matches | #82 | todo | | |
| DAT-0620 | Specific sub-predicates: lightning, fishing hook, cube, raider, sheep | advancements/predicates/entity/EntitySubPredicates.java bootstrap | #221 | wip | #1142 | `game::fishing::tests::treasure_needs_open_water_and_bamboo_a_jungle` (lacks: cube size, open water and sheep only, in a few shapes; no lightning or raider) |
| DAT-0621 | Collection and slot predicates (contains, counts, size) | advancements/predicates/CollectionPredicate.java test | #220 | todo | | |
| DAT-0622 | Data-driven test definitions: function and block types; structure, dimension, max/setup ticks, rotation, attempts, required successes, padding | gametest/framework/TestData.java CODEC | #270 | todo | | |
| DAT-0623 | Test environments (composite, clock, rules, weather…) set up and torn down | gametest/framework/TestEnvironmentDefinition.java setup | #270 | todo | | |
| DAT-0624 | Block-based test: start, accept, failure and log through test blocks | gametest/framework/BlockBasedTestInstance.java run | #270 | todo | | |
| DAT-0625 | Test run: structure placement, setup, ticks, timeout, success/failure | gametest/framework/GameTestInfo.java tick | #270 | todo | | |
| DAT-0626 | Batches per environment, grid placement and reruns | gametest/framework/GameTestRunner.java runBatch | #270 | todo | | |
| DAT-0627 | Global test ticker advanced on each server tick | gametest/framework/GameTestTicker.java tick | #270 | todo | | |
| DAT-0628 | Test server (flat world, seed 0) and CLI options with JUnit report | gametest/framework/GameTestServer.java create | #270 | todo | | |
| DAT-0629 | Assertion and world manipulation API for function tests | gametest/framework/GameTestHelper.java assertBlockPresent | #270 | todo | | |
| DAT-0630 | add value effect: adds a level-dependent value | world/item/enchantment/effects/AddValue.java process | #148 | done | #1031 | `game::combat::tests::sharpness_adds_to_a_blow_and_shows_its_stars`, `game::damage::tests::enchantments_protect_from_what_their_definition_says` |
| DAT-0631 | multiply value effect: multiplies by a level-dependent factor | world/item/enchantment/effects/MultiplyValue.java process | #149 | todo | | |
| DAT-0632 | set value effect: replaces the incoming value | world/item/enchantment/effects/SetValue.java process | #149 | todo | | |
| DAT-0633 | exponential value effect: value × base^exponent | world/item/enchantment/effects/ScaleExponentially.java process | #149 | todo | | |
| DAT-0634 | all_of composite effects applied in order (chained values, entities, location) | world/item/enchantment/effects/AllOf.java codec | #148 | todo | | |
| DAT-0635 | Enchantment provider by drawn cost | world/item/enchantment/providers/EnchantmentsByCost.java enchant | #149 | todo | | |
| DAT-0636 | Enchantment provider whose cost grows with local difficulty | world/item/enchantment/providers/EnchantmentsByCostWithDifficulty.java enchant | #149 | todo | | |
| DAT-0637 | Provider of a single enchantment, level clamped to the limits | world/item/enchantment/providers/SingleEnchantment.java enchant | #149 | todo | | |
| DAT-0638 | Built-in providers: mob equipment, raid pillagers and vindicators, enderman | world/item/enchantment/providers/VanillaEnchantmentProviders.java bootstrap | #149 | wip | #1288 | `game::mobs::habits::tests` (lacks: raid and enderman providers) |
| DAT-0639 | Slot sources in a registry: group, filtered, limit_slots, slot_range, contents, empty; inline list = group | world/item/slot/SlotSources.java bootstrap | #245 | todo | | |
| DAT-0640 | Slot source: named range of an entity, block entity or container | world/item/slot/RangeSlotSource.java provide | #245 | todo | | |
| DAT-0641 | Slot source: contents of the container components of the selected items | world/item/slot/ContentsSlotSource.java transform | #245 | todo | | |
| DAT-0642 | Slot collections: filter, concatenation, limit; item replacement counting successes | world/item/slot/SlotCollection.java replaceSlotItems | #245 | todo | | |
| DAT-0643 | Enchantment definition: weight 1-1024, max level 1-255, linear costs, anvil cost, slots, exclusive set | world/item/enchantment/Enchantment.java areCompatible | #147 | wip | #850, #901 | `game::commands::enchant::tests::neither_itself_again_nor_one_which_excludes_it`, `loot::fill_tests::whatever_is_enchanted_with_levels_gets_what_vanilla_gives_it` (lacks: the ranges of the fields are not validated) |
| DAT-0644 | Level-based values: constant, linear, clamped, fraction (0 if denominator is zero), squared, exponent, lookup | world/item/enchantment/LevelBasedValue.java bootstrap | #148 | wip |  | `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: exponent, clamped, lookup) |
| DAT-0645 | Tool transformations in registry: shovel (path), axe (stripping, scraping, wax removal), hoe, wax | world/item/component/BlockTransformers.java bootstrap | #245 | done | #1019 | `game::transform::tests`, `game::transform::tests::every_transformer_of_the_datapack_is_read_whole`, `game::transform::tests::a_shovel_digs_a_path_under_air_from_any_face_but_below`, `game::transform::tests::an_axe_strips_logs_along_each_axis_and_from_either_hand` |
| DAT-0646 | Trigger evaluation: only the player's listening criteria, then the "player" condition | advancements/triggers/SimpleCriterionTrigger.java trigger | #222 | wip | #1367 | `game::triggers::tests::a_criterion_waits_for_its_dimensions_and_a_done_one_for_nothing` (lacks: the player condition: a criterion with one waits for nothing) |
| DAT-0647 | Impossible criterion: granted only by command | advancements/triggers/ImpossibleTrigger.java codec | #221 | done | #1343, #1367 | `advancements::trigger::tests::a_condition_which_is_not_looked_at_is_never_met`, `game::advancement_screen::command_tests::a_criterion_is_granted_alone_and_an_unknown_one_refused` |
| DAT-0648 | Inventory changed: counts of occupied, full and empty slots; one predicate = modified item, several = whole inventory | advancements/triggers/InventoryChangeTrigger.java matches | #221 | wip | #1029 | `game::recipes::tests::ten_slots_occupied_unlock_the_chest` (lacks: only the count of occupied slots, for recipe advancements) |
| DAT-0649 | Durability: remaining value and signed delta (old damage minus new) | advancements/triggers/ItemDurabilityTrigger.java matches | #221 | todo | | |
| DAT-0650 | Breeding: parents accepted in both orders, child optional | advancements/triggers/BredAnimalsTrigger.java matches | #221 | todo | | |
| DAT-0651 | Channeled lightning: each victim predicate must match one victim | advancements/triggers/ChanneledLightningTrigger.java matches | #221 | todo | | |
| DAT-0652 | Killed by arrow: distinct victims per predicate, number of unique types, weapon that fired | advancements/triggers/KilledByArrowTrigger.java matches | #221 | todo | | |
| DAT-0653 | Recipe crafted: ingredients matched one to one without reuse | advancements/triggers/RecipeCraftedTrigger.java matches | #82 | todo | | |
| DAT-0654 | Fishing: hooked entity or bobber, item among the loot or the item entity | advancements/triggers/FishingRodHookedTrigger.java matches | #85 | todo | | |
| DAT-0655 | Lightning: condition on the bolt and at least one bystander | advancements/triggers/LightningStrikeTrigger.java matches | #222 | todo | | |
| DAT-0656 | Damage taken: amounts before and after reduction, blocking | advancements/triggers/EntityHurtPlayerTrigger.java matches | #221 | todo | | |
| DAT-0657 | Nether travel, fall, lava: starting position and distance | advancements/triggers/DistanceTrigger.java matches | #221 | wip | #1367 | `game::triggers::tests::the_way_through_the_nether_is_measured_on_the_ground` (lacks: fall and lava) |
| DAT-0658 | Levitation: distance from the start and duration | advancements/triggers/LevitationTrigger.java matches | #221 | todo | | |
| DAT-0659 | Eye of ender: horizontal distance to the stronghold | advancements/triggers/UsedEnderEyeTrigger.java trigger | #222 | todo | | |
| DAT-0660 | Effects changed: set of active effects and source | advancements/triggers/EffectsChangedTrigger.java matches | #221 | todo | | |
| DAT-0661 | Ranges: exact value or min/max, reversed bounds refused, squared comparison for distances | advancements/predicates/MinMaxBounds.java createCodec | #220 | wip |  | `loot::tests::rolls_match_vanilla` (lacks: float bounds, squared distances, a test of refused reversed bounds) |
| DAT-0662 | Distance per axis, horizontal and absolute | advancements/predicates/DistancePredicate.java matches | #220 | todo | | |
| DAT-0663 | Location: position, biome, structure, dimension, smoke, light, block, fluid, sky; unloaded chunk = false | advancements/predicates/LocationPredicate.java matches | #220 | wip | #1142 | `game::fishing::tests::treasure_needs_open_water_and_bamboo_a_jungle`, `loot::block_tests::a_tall_plant_drops_only_while_its_other_half_is_there` (lacks: only biomes, or a block one above or below) |
| DAT-0664 | Block: types, state properties, NBT and components of the block entity | advancements/predicates/BlockPredicate.java matches | #220 | wip | #816 | `command::block::tests::filters_are_read_and_completed_as_vanilla_does`, `loot::block_tests::block_drops_match_vanilla_break_after_break` (lacks: NBT and components of the block entity) |
| DAT-0665 | State properties: exact value or range, unknown property = false | advancements/predicates/StatePropertiesPredicate.java match | #220 | wip | #816 | `loot::block_tests::block_drops_match_vanilla_break_after_break`, `command::block::tests::filters_are_read_and_completed_as_vanilla_does` (lacks: ranges) |
| DAT-0666 | Local composite brightness | advancements/predicates/LightPredicate.java matches | #220 | todo | | |
| DAT-0667 | Item: set of items, count, exact components and partial predicates | advancements/predicates/ItemPredicate.java test | #220 | wip |  | `loot::tests::an_enchantment_predicate_does_not_match_an_empty_hand` (lacks: count, exact components, other partial predicates) |
| DAT-0668 | Collection predicate: contents, counts per sub-predicate, size | advancements/predicates/CollectionPredicate.java test | #220 | todo | | |
| DAT-0669 | Enchantments: set and levels, or any | advancements/predicates/EnchantmentPredicate.java containedIn | #220 | wip |  | `loot::tests::an_enchantment_predicate_does_not_match_an_empty_hand` (lacks: a test of the "any enchantment" and level range forms) |
| DAT-0670 | Entity NBT compared partially, SelectedItem added for players | advancements/predicates/NbtPredicate.java getEntityTagToCompare | #220 | todo | | |
| DAT-0671 | Damage source: expected or excluded tags, direct entity, source entity, directness | advancements/predicates/DamageSourcePredicate.java matches | #220 | wip |  | `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: direct and source entity) |
| DAT-0672 | Slot ranges: at least one slot of the range must match | advancements/predicates/SlotsPredicate.java matches | #220 | todo | | |
| DAT-0673 | Composite entity predicate, type evaluated first and NBT last | advancements/predicates/entity/EntityPredicate.java combine | #221 | todo | | |
| DAT-0674 | Entity sub-predicates in a registry (location, movement, effects, equipment, vehicle, passenger, target, team, tags, specific types) | advancements/predicates/entity/EntitySubPredicates.java bootstrap | #221 | todo | | |
| DAT-0675 | Player: level, food, mode, statistics, recipes, advancements, entity targeted up to 100 blocks with line of sight, keys | advancements/predicates/entity/PlayerPredicate.java matches | #82 | todo | | |
| DAT-0676 | Movement in blocks per second (axes, speed) and fall height | advancements/predicates/entity/MovementPredicate.java matches | #221 | todo | | |
| DAT-0677 | Entity flags: ground, fire, sneaking, sprinting, swimming, flying, baby, water, fall flying | advancements/predicates/entity/EntityFlagsPredicate.java matches | #220 | wip | #923, #781 | `loot::tests::what_only_a_player_or_the_young_drop_asks_for_them`, `loot::tests::the_table_of_cows_cooks_what_burns_and_gives_more_to_looting` (lacks: only fire and baby) |
| DAT-0678 | Entity tags: any_of, all_of, none_of | advancements/predicates/entity/EntityTagPredicate.java matches | #221 | todo | | |
| DAT-0679 | Block below the feet, only on the ground | advancements/predicates/entity/SteppingOnPredicate.java matches | #221 | todo | | |
| DAT-0680 | Periodic condition every N entity ticks | advancements/predicates/entity/PeriodicEntityTickPredicate.java matches | #221 | todo | | |
| DAT-0681 | Current target of a mob | advancements/predicates/entity/TargetedEntityPredicate.java matches | #221 | todo | | |
| DAT-0682 | Generation of the JSON-RPC schema file among the data reports | server/jsonrpc/dataprovider/JsonRpcApiSchema.java run | #243 | todo | | |
| DAT-0683 | Dialog: after_action close, none or wait_for_response; pause forbidden with none | server/dialog/CommonDialogData.java CommonDialogData | #268 | todo | | |
| DAT-0684 | Dialog types: notice, confirmation, multi action, dialog list, server links; widths 1 to 1024 | server/dialog/Dialog.java STREAM_CODEC | #268 | todo | | |
| DAT-0685 | Dialog sent by registry reference or inline content, variant without registry context | server/dialog/Dialog.java STREAM_CODEC | #268 | todo | | |
| DAT-0686 | Cancelling a dialog: "no" action, single action or exit button depending on the type | server/dialog/ConfirmationDialog.java onCancel | #268 | todo | | |
| DAT-0687 | Dialog body: message or item with sizes 1 to 256 | server/dialog/body/ItemBody.java ItemBody | #268 | todo | | |
| DAT-0688 | Dialog slider: initial value within the range, step applied around the initial value | server/dialog/input/NumberRangeInput.java computeScaledValue | #268 | todo | | |
| DAT-0689 | Dialog choice: non-empty options, at most one initial | server/dialog/input/SingleOptionInput.java SingleOptionInput | #268 | todo | | |
| DAT-0690 | Dialog text: max length 32 by default, initial text validated, multiline | server/dialog/input/TextInput.java TextInput | #268 | todo | | |
| DAT-0691 | Command template: variable names validated, missing variable replaced with empty | server/dialog/action/ParsedTemplate.java instantiate | #268 | todo | | |
| DAT-0692 | Static dialog actions limited to the clicks allowed from the server | server/dialog/action/StaticAction.java WRAPPED_CODECS | #268 | todo | | |
| DAT-0693 | Dialog boolean substituted with configurable on_true and on_false strings | server/dialog/input/BooleanInput.java BooleanInput | #268 | todo | | |
| DAT-0694 | NBT path: keys, quoted keys, negative [index], [], [{filter}], key{filter} and root filter | commands/arguments/NbtPathArgument.java parseNode | #237 | done | #1207 | `command::nbt_path::tests::a_path_which_is_not_one_is_refused`, `game::commands::data::tests::data_get_answers_with_a_block_entity_and_what_a_path_leads_to` |
| DAT-0695 | NBT path get: error indicating the prefix with no result | commands/arguments/NbtPathArgument.java createNotFoundException | #237 | done | #1207 | `game::commands::data::tests::data_get_says_why_it_cannot_answer` |
| DAT-0696 | NBT path set: creation of missing parents according to the next node | commands/arguments/NbtPathArgument.java getOrCreateParents | #237 | done | #1224 | `game::commands::data::tests::data_modify_sets_and_merges_and_makes_what_is_missing` |
| DAT-0697 | NBT path set: number of elements actually modified | commands/arguments/NbtPathArgument.java setTag | #237 | done | #1224 | `game::commands::data::tests::data_modify_sets_and_merges_and_makes_what_is_missing`, `game::commands::data::tests::a_change_which_changes_nothing_or_goes_too_deep_is_refused` |
| DAT-0698 | Insertion into an NBT list at a positive or negative index, with type and index errors | commands/arguments/NbtPathArgument.java insert | #237 | done | #1224 | `game::commands::data::tests::data_modify_inserts_at_an_index` |
| DAT-0699 | Removal by NBT path and counting of removed elements | commands/arguments/NbtPathArgument.java remove | #237 | done | #1213 | `game::commands::data::tests::data_remove_takes_out_what_the_path_names` |
| DAT-0700 | NBT depth limited to 512 on path writes | commands/arguments/NbtPathArgument.java isTooDeep | #237 | done | #1213, #1224 | `game::commands::data::tests::a_change_which_changes_nothing_or_goes_too_deep_is_refused` |
| DAT-0701 | Textual block state: id[properties]{nbt}, errors for unknown, duplicate or invalid property | commands/arguments/blocks/BlockStateParser.java readProperties | #237 | done | #812, #1158 | `command::block::tests::blocks_are_read_and_completed_as_vanilla_does`, `command::block::tests::the_data_of_a_block_is_read_and_a_filter_takes_none` |
| DAT-0702 | Block predicate by #tag with vague properties resolved at evaluation | commands/arguments/blocks/BlockStateParser.java readVagueProperties | #222 | done | #816 | `game::commands::fill::tests::keep_and_replace_choose_the_blocks`, `command::block::tests::filters_are_read_and_completed_as_vanilla_does` |
| DAT-0703 | Testing a block predicate: block or tag, quoted properties and partial NBT of the block entity | commands/arguments/blocks/BlockPredicateArgument.java test | #237 | wip | #816 | `command::block::tests::filters_are_read_and_completed_as_vanilla_does`, `game::commands::fill::tests::keep_and_replace_choose_the_blocks` (lacks: partial NBT of the block entity) |
| DAT-0704 | Block placement by command: shape update according to neighbors then reapplication of explicit properties | commands/arguments/blocks/BlockInput.java place | #237 | done | #812 | `game::commands::setblock::tests::a_block_takes_its_shape_from_those_around_and_keeps_what_was_given` |
| DAT-0705 | Block placement by command: NBT loaded into the block entity and change detected | commands/arguments/blocks/BlockInput.java place | #237 | wip | #1158 | `game::commands::setblock::data_tests::a_chest_takes_its_items_name_and_lock`, `game::commands::setblock::data_tests::data_which_changes_nothing_is_a_failed_command` (lacks: data of a block entity which the server does not read is refused) |
| DAT-0706 | Particle argument: identifier followed by SNBT options validated by the type's codec | commands/arguments/ParticleArgument.java readParticle | #237 | done | #872 | `game::commands::particle::tests::each_particle_is_written_as_vanilla_writes_it`, `game::commands::particle::tests::what_the_codec_refuses_is_refused` |
| DAT-0707 | Resource argument or inline SNBT definition (direct holder) | commands/arguments/ResourceOrIdArgument.java createGrammar | #237 | wip |  | (lacks: inline SNBT definitions) |
| DAT-0708 | Resource or #tag argument evaluated as a predicate on holders | commands/arguments/ResourceOrTagArgument.java parse | #237 | done | #785 | `game::commands::tests::locate_leaves_the_search_and_answers_once_it_is_over` |
| DAT-0709 | Inline arguments (loot, providers) validated against the expected context set before execution | commands/arguments/ValidationWrapper.java validateAndGet | #85 | todo | | |
| DAT-0710 | Function reference (reward, etc.) resolved once and cached | commands/CacheableFunction.java get | #237 | todo | | |
| DAT-0711 | Component predicate by dedicated type or simple presence of any component | core/component/predicates/DataComponentPredicate.java copyOrCreateType | #222 | wip | #932 | `loot::tests::what_is_not_handled_of_an_exploration_map_refuses_its_table` (lacks: presence of map_id only, and enchantments in match_tool) |
| DAT-0712 | damage predicate: remaining durability and damage by ranges, fails without the component | core/component/predicates/DamagePredicate.java matches | #222 | todo | | |
| DAT-0713 | enchantments and stored_enchantments predicates: all conditions must be met | core/component/predicates/EnchantmentsPredicate.java matches | #222 | wip |  | `loot::tests::an_enchantment_predicate_does_not_match_an_empty_hand` (lacks: stored_enchantments) |
| DAT-0714 | custom_data predicate: partial NBT match | core/component/predicates/CustomDataPredicate.java matches | #222 | todo | | |
| DAT-0715 | container predicate evaluated on non-empty stacks only | core/component/predicates/ContainerPredicate.java matches | #222 | todo | | |
| DAT-0716 | bundle_contents predicate: collection conditions on the contained items | core/component/predicates/BundlePredicate.java matches | #222 | todo | | |
| DAT-0717 | potion_contents predicate: potion in the list and aggregated effects | core/component/predicates/PotionsPredicate.java matches | #222 | todo | | |
| DAT-0718 | firework_explosion predicate: shape, twinkle, trail | core/component/predicates/FireworkExplosionPredicate.java test | #222 | todo | | |
| DAT-0719 | fireworks predicate: explosions and flight duration | core/component/predicates/FireworksPredicate.java matches | #222 | todo | | |
| DAT-0720 | Writable book predicate: pages compared to the raw text | core/component/predicates/WritableBookPredicate.java test | #222 | todo | | |
| DAT-0721 | Written book predicate: pages, author, title, generation, resolved | core/component/predicates/WrittenBookPredicate.java matches | #222 | todo | | |
| DAT-0722 | attribute_modifiers predicate: attribute, id, amount, operation, slot | core/component/predicates/AttributeModifiersPredicate.java test | #222 | todo | | |
| DAT-0723 | trim predicate: material and pattern | core/component/predicates/TrimPredicate.java matches | #222 | todo | | |
| DAT-0724 | jukebox_playable predicate: song in a set | core/component/predicates/JukeboxPlayablePredicate.java matches | #222 | todo | | |
| DAT-0725 | villager/variant predicate | core/component/predicates/VillagerTypePredicate.java matches | #222 | wip | #1174 | `loot::trade::tests::what_is_of_another_variant_is_not_offered` (lacks: villager trades only) |
| DAT-0726 | New score locked and synced only on the first write or on change | world/scores/Scoreboard.java getOrCreatePlayerScore | #260 | done | #1056 | `scores_are_sent_while_their_objective_is_shown` |
| DAT-0727 | Last score of a holder removed: the holder is deleted and announced | world/scores/Scoreboard.java resetSinglePlayerScore | #260 | done | #1056 | `scores_are_sent_while_their_objective_is_shown` |
| DAT-0728 | Already existing team returned as is with a warning | world/scores/Scoreboard.java addPlayerTeam | #260 | todo | | |
| DAT-0729 | Persistent score: its own value, lock, display name and format | world/scores/Score.java pack | #260 | wip | #1070, #1121 | `game::scoreboard::saving::tests::what_commands_make_is_written_as_vanilla_writes_it_and_read_again`, `game::scoreboard::saving::tests::a_trigger_which_keeps_the_value_is_written`, `game::commands::scoreboard::tests::a_score_is_given_a_name_and_a_format` (lacks: a test that a score number format comes back from the saved file) |
| DAT-0730 | Holders prefixed with # hidden from display | world/scores/PlayerScoreEntry.java isHidden | #260 | wip | #1056 | `game::commands::scoreboard::players::tests::holders_are_named_as_in_vanilla` (lacks: a test (the hiding is the client's; the server only gives such a name to nobody)) |
| DAT-0731 | 19 display slots, including one sidebar per team color | world/scores/DisplaySlot.java DisplaySlot | #260 | done | #1042 | `scoreboard::tests::every_display_slot_is_taken` |
| DAT-0732 | Scoreboard save: objectives, scores, slots and teams | world/scores/ScoreboardSaveData.java CODEC | #260 | wip | #1070 | `what_is_not_served_is_written_back`, `game::scoreboard::saving::tests::what_commands_make_is_written_as_vanilla_writes_it_and_read_again` (lacks: teams are written back as read, not served) |
| DAT-0733 | Feedback name of a holder: display name with the score name on hover | world/scores/ScoreHolder.java getFeedbackDisplayName | #260 | wip | #1056 | `game::commands::scoreboard::players::tests::holders_are_named_as_in_vanilla` (lacks: a test of the hover with the score name) |
| DAT-0734 | teamkill.<color> and killedByTeam.<color> criteria | world/scores/criteria/ObjectiveCriteria.java registerForEveryTeamColor | #260 | todo | | |
| DAT-0735 | Read-only health criterion rendered as hearts, player state criteria not modifiable | world/scores/criteria/ObjectiveCriteria.java registerCustom | #260 | done | #1132, #1096 | `game::scoreboard::criteria::tests::health_is_hearts_and_is_counted_again_after_a_respawn`, `game::commands::scoreboard::players::tests::an_operation_does_not_write_what_the_game_counts` |
| DAT-0736 | test_instance registry: environment, structure, durations, rotation, manual_only, attempts, sky access, margin 0-128 | gametest/framework/TestData.java CODEC | #270 | todo | | |
| DAT-0737 | Test environments: composite, time, difficulty, functions, game rules, timelines, weather with restoration | gametest/framework/TestEnvironmentDefinition.java bootstrap | #270 | todo | | |
