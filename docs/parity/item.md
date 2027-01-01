# Parity: Items

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| ITM-0001 | Item `AirItem`: air | world/item/AirItem.java | #67 | todo | | |
| ITM-0002 | Item `ArmorStandItem`: armor_stand | world/item/ArmorStandItem.java | #67 | todo | | |
| ITM-0003 | Item `ArrowItem`: arrow | world/item/ArrowItem.java | #67 | done | #779, #945 | `game::arrows::tests::a_drawn_bow_spends_an_arrow_wears_and_shoots`, `game::dispensers::tests::what_is_shot_leaves_each_face_as_vanillas_does` |
| ITM-0004 | Item `BannerItem`: white_banner, orange_banner, magenta_banner, light_blue_banner, yellow_banner, lime_banner (+10) | world/item/BannerItem.java | #67 | wip | #946 | game::place::banner_tests (missing: a stack with block_state is not placed, can_place_on is not read) |
| ITM-0005 | Item `BlockItem`: stone, granite, polished_granite, diorite, polished_diorite, andesite (+1057) | world/item/BlockItem.java | #67 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: a stack with block_state is not placed, can_place_on is not read) |
| ITM-0006 | Item `BoatItem`: oak_boat, oak_chest_boat, spruce_boat, spruce_chest_boat, birch_boat, birch_chest_boat (+16) | world/item/BoatItem.java | #67 | wip | | `game::boats::tests::a_boat_is_not_set_into_another_nor_from_within_one` (missing: chest boats, flowing water is not aimed at) |
| ITM-0007 | Item `BoneMealItem`: bone_meal | world/item/BoneMealItem.java | #67 | wip | #894 | (missing: no fungi, mushrooms, moss, nylium or grass flowers) |
| ITM-0008 | Item `BottleItem`: glass_bottle | world/item/BottleItem.java | #67 | wip | #894 | (missing: no dragon's breath) |
| ITM-0009 | Item `BowItem`: bow | world/item/BowItem.java | #67 | done | #1040 | `a_drawn_bow_spends_an_arrow_wears_and_shoots`, `power_makes_an_arrow_hurt_more_and_punch_throw_further` |
| ITM-0010 | Item `BrushItem`: brush | world/item/BrushItem.java | #67 | done | #1136 | game::brushing::tests |
| ITM-0011 | Item `BucketItem`: bucket, water_bucket, lava_bucket | world/item/BucketItem.java | #67 | done | #562 | `game::buckets::tests::a_water_bucket_is_poured_against_the_face_and_filled_again` |
| ITM-0012 | Item `BundleItem`: bundle, white_bundle, orange_bundle, magenta_bundle, light_blue_bundle, yellow_bundle (+11) | world/item/BundleItem.java | #67 | todo | | |
| ITM-0013 | Item `CompassItem`: compass | world/item/CompassItem.java | #67 | todo | | |
| ITM-0014 | Item `CrossbowItem`: crossbow | world/item/CrossbowItem.java | #67 | done | #824, #1156, #1058 | `a_crossbow_loads_one_arrow_and_shoots_it_at_the_next_use`, `multishot_loads_three_for_one_arrow_and_spreads_them`, `a_piercing_arrow_goes_through_and_stops_in_one_more`, `game::crossbow::tests::a_rocket_of_a_hand_is_loaded_and_flies_at_1_6` |
| ITM-0015 | Item `CushionItem`: white_cushion, orange_cushion, magenta_cushion, light_blue_cushion, yellow_cushion, lime_cushion (+10) | world/item/CushionItem.java | #67 | todo | | |
| ITM-0016 | Item `DebugStickItem`: debug_stick | world/item/DebugStickItem.java | #67 | todo | | |
| ITM-0017 | Item `DiscFragmentItem`: disc_fragment_5 | world/item/DiscFragmentItem.java | #67 | todo | | |
| ITM-0018 | Item `DoubleHighBlockItem`: small_dripleaf, sunflower, lilac, rose_bush, peony, tall_grass (+23) | world/item/DoubleHighBlockItem.java | #67 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: a stack with block_state is not placed, can_place_on is not read) |
| ITM-0019 | Item `DyeItem`: white_dye, orange_dye, magenta_dye, light_blue_dye, yellow_dye, lime_dye (+10) | world/item/DyeItem.java | #67 | done | #1004, #903 | `game::mobs::wool::tests::a_dye_of_another_color_is_put_on_and_used`, `game::signs::tests::dyes_ink_and_wax_change_a_sign_and_are_used_up` |
| ITM-0020 | Item `EggItem`: egg, blue_egg, brown_egg | world/item/EggItem.java | #67 | done | #849 | game::thrown::tests::every_egg_is_thrown_and_looks_as_itself |
| ITM-0021 | Item `EmptyMapItem`: map | world/item/EmptyMapItem.java | #67 | done | #873 | `game::maps::tests::an_empty_map_becomes_a_filled_one` |
| ITM-0022 | Item `EndCrystalItem`: end_crystal | world/item/EndCrystalItem.java | #67 | wip | | `game::end_crystals::tests` (lacks: the respawn of the dragon) |
| ITM-0023 | Item `EnderEyeItem`: ender_eye | world/item/EnderEyeItem.java | #68 | todo | | |
| ITM-0024 | Item `EnderpearlItem`: ender_pearl | world/item/EnderpearlItem.java | #68 | done | | `game::thrown::tests::one_pearl_a_second` |
| ITM-0025 | Item `ExperienceBottleItem`: experience_bottle | world/item/ExperienceBottleItem.java | #68 | done | | `game::thrown::tests::a_bottle_of_experience_breaks_into_orbs` |
| ITM-0026 | Item `FireChargeItem`: fire_charge | world/item/FireChargeItem.java | #68 | done | #682 | game::ignite::tests::a_fire_is_lit_on_a_block_and_goes_on |
| ITM-0027 | Item `FireworkRocketItem`: firework_rocket | world/item/FireworkRocketItem.java | #68 | done | #1135, #1181 | `game::rockets::tests::a_rocket_used_on_a_block_leaves_from_the_face_and_one_is_spent`, `game::gliding::tests::a_rocket_used_in_a_glide_pushes_and_stays_with_the_glider`, `game::rockets::tests::a_dispenser_shoots_it_straight_out_of_its_face` |
| ITM-0028 | Item `FishingRodItem`: fishing_rod | world/item/FishingRodItem.java | #68 | wip | #1124, #1142 | `game::fishing::tests` (missing: statistics and advancements) |
| ITM-0029 | Item `FlintAndSteelItem`: flint_and_steel | world/item/FlintAndSteelItem.java | #68 | done | #682 | game::ignite::tests::a_fire_is_lit_on_a_block_and_goes_on |
| ITM-0030 | Item `FoodOnAStickItem`: carrot_on_a_stick, warped_fungus_on_a_stick | world/item/FoodOnAStickItem.java | #68 | todo | | |
| ITM-0031 | Item `GameMasterBlockItem`: command_block, repeating_command_block, chain_command_block, structure_block, jigsaw, test_block (+1) | world/item/GameMasterBlockItem.java | #68 | todo | | |
| ITM-0032 | Item `GlowInkSacItem`: glow_ink_sac | world/item/GlowInkSacItem.java | #68 | done | #903 | `game::signs::tests::dyes_ink_and_wax_change_a_sign_and_are_used_up` |
| ITM-0033 | Item `HangingEntityItem`: painting | world/item/HangingEntityItem.java | #68 | done | #1199 | `game::frames::painting_tests::one_of_the_largest_which_fit_is_hung_and_announced`, `game::frames::painting_tests::a_painting_hangs_on_walls_alone_and_wants_all_of_them_solid` |
| ITM-0034 | Item `HangingSignItem`: oak_hanging_sign, spruce_hanging_sign, birch_hanging_sign, jungle_hanging_sign, acacia_hanging_sign, cherry_hanging_sign (+7) | world/item/HangingSignItem.java | #68 | done | #866 | game::signs::tests::a_hanging_sign_goes_under_another_and_beside_its_plank |
| ITM-0035 | Item `HoneycombItem`: honeycomb | world/item/HoneycombItem.java | #68 | done | #866, #894 | game::transform::tests::honeycomb_waxes_both_halves_from_either, game::signs::tests::dyes_ink_and_wax_change_a_sign_and_are_used_up |
| ITM-0036 | Item `IceBallItem`: ice_ball | world/item/IceBallItem.java | #68 | todo | | |
| ITM-0037 | Item `InkSacItem`: ink_sac | world/item/InkSacItem.java | #68 | done | #903 | `game::signs::tests::dyes_ink_and_wax_change_a_sign_and_are_used_up` |
| ITM-0038 | Item `InstrumentItem`: goat_horn | world/item/InstrumentItem.java | #68 | todo | | |
| ITM-0039 | Item `Item`: saddle, white_harness, orange_harness, magenta_harness, light_blue_harness, yellow_harness (+252) | world/item/Item.java | #68 | todo | | |
| ITM-0040 | Item `ItemFrameItem`: item_frame, glow_item_frame | world/item/ItemFrameItem.java | #68 | done | #1184 | `game::frames::tests::a_frame_hangs_on_each_face_and_is_announced_by_its_cell`, `game::frames::tests::an_item_goes_in_and_each_click_turns_it_an_eighth` |
| ITM-0041 | Item `KnowledgeBookItem`: knowledge_book | world/item/KnowledgeBookItem.java | #68 | todo | | |
| ITM-0042 | Item `LeadItem`: lead | world/item/LeadItem.java | #68 | todo | | |
| ITM-0043 | Item `LingeringPotionItem`: lingering_potion | world/item/LingeringPotionItem.java | #68 | done | | `game::cloud::tests::a_thrown_lingering_potion_leaves_a_cloud_and_is_heard` |
| ITM-0044 | Item `MaceItem`: mace | world/item/MaceItem.java | #68 | done | | `game::combat::tests::mace::a_smash_holds_the_attacker_up_and_starts_the_fall_over` |
| ITM-0045 | Item `MapItem`: filled_map, ocean_monument_map, woodland_mansion_map, buried_trial_chambers_map, jungle_pyramid_map, swamp_hut_map (+11) | world/item/MapItem.java | #69 | wip | #873 | `game::maps::tests::a_map_in_hand_is_drawn_and_sent` (missing: no banner marker, no item frames) |
| ITM-0046 | Item `MinecartItem`: minecart, chest_minecart, furnace_minecart, tnt_minecart, hopper_minecart, command_block_minecart | world/item/MinecartItem.java | #69 | todo | | |
| ITM-0047 | Item `MobBucketItem`: pufferfish_bucket, salmon_bucket, cod_bucket, tropical_fish_bucket, axolotl_bucket, sulfur_cube_bucket (+1) | world/item/MobBucketItem.java | #69 | todo | | |
| ITM-0048 | Item `NameTagItem`: name_tag | world/item/NameTagItem.java | #69 | todo | | |
| ITM-0049 | Item `PlaceOnFluidBlockItem`: lily_pad, frogspawn | world/item/PlaceOnFluidBlockItem.java | #69 | done | #988 | `game::place::water_plant_tests`, `game::place::water_plant_tests::a_use_aimed_at_a_source_lays_it_on_the_water`, `game::place::water_plant_tests::a_click_on_a_block_passes_them_by` |
| ITM-0050 | Item `PlayerHeadItem`: player_head | world/item/PlayerHeadItem.java | #69 | todo | | |
| ITM-0051 | Item `PotionItem`: potion | world/item/PotionItem.java | #69 | done | #641, #1036 | `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle`, `game::transform::tests::water_from_any_potion_bottle_makes_mud_and_leaves_what_it_leaves` |
| ITM-0052 | Item `ScaffoldingBlockItem`: scaffolding | world/item/ScaffoldingBlockItem.java | #69 | wip | #1102 | `game::place::scaffolding_tests` (missing: a click from inside the block while sneaking, the message at the build limit) |
| ITM-0053 | Item `ShearsItem`: shears | world/item/ShearsItem.java | #69 | wip | #1004 | `game::drops::tests::shears_wear_on_every_block_but_fire`, `game::mobs::wool::tests::shears_take_the_wool_of_a_grown_sheep_once` (lacks: shears do not stop the growth of a plant head) |
| ITM-0054 | Item `ShieldItem`: shield | world/item/ShieldItem.java | #69 | done | #894 | game::combat::tests::shield |
| ITM-0055 | Item `SmithingTemplateItem`: netherite_upgrade_smithing_template, sentry_armor_trim_smithing_template, dune_armor_trim_smithing_template, coast_armor_trim_smithing_template, wild_armor_trim_smithing_template, ward_armor_trim_smithing_template (+13) | world/item/SmithingTemplateItem.java | #69 | todo | | |
| ITM-0056 | Item `SnowballItem`: snowball | world/item/SnowballItem.java | #69 | done | | `game::thrown::tests::a_snowball_is_thrown_from_below_the_eyes_with_its_sound_and_one_is_spent` |
| ITM-0057 | Item `SolidBucketItem`: powder_snow_bucket | world/item/SolidBucketItem.java | #69 | done | #1153 | `game::snacks::tests::powder_snow_is_placed_from_its_bucket_which_stays_in_the_hand` |
| ITM-0058 | Item `SpawnEggItem`: chicken_spawn_egg, cow_spawn_egg, pig_spawn_egg, sheep_spawn_egg, camel_spawn_egg, donkey_spawn_egg (+83) | world/item/SpawnEggItem.java | #69 | wip | #973 | `every_species_has_an_egg_which_spawns_it` (lacks: an egg of a creature the server does not have does nothing but on a spawner) |
| ITM-0059 | Item `SpectralArrowItem`: spectral_arrow | world/item/SpectralArrowItem.java | #69 | done | | `game::arrows::tests::a_spectral_arrow_makes_its_target_glow` |
| ITM-0060 | Item `SplashPotionItem`: splash_potion | world/item/SplashPotionItem.java | #69 | done | | `game::thrown::splash::tests::a_thrown_potion_is_raised_slow_and_heavy` |
| ITM-0061 | Item `SpyglassItem`: spyglass | world/item/SpyglassItem.java | #69 | todo | | |
| ITM-0062 | Item `StandingAndWallBlockItem`: torch, soul_torch, copper_torch, tube_coral_fan, brain_coral_fan, bubble_coral_fan (+27) | world/item/StandingAndWallBlockItem.java | #69 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: a stack with block_state is not placed, can_place_on is not read) |
| ITM-0063 | Item `TippedArrowItem`: tipped_arrow | world/item/TippedArrowItem.java | #69 | done | | `game::arrows::tests::a_tipped_arrow_gives_an_eighth_of_its_effects` |
| ITM-0064 | Item `TridentItem`: trident | world/item/TridentItem.java | #69 | done | #941 | game::arrows::tests::a_trident_let_go_after_ten_ticks_is_thrown_worn_by_one, game::arrows::tests::a_trident_about_to_break_or_with_riptide_is_not_drawn |
| ITM-0065 | Item `WindChargeItem`: wind_charge | world/item/WindChargeItem.java | #69 | done | #1200 | `game::wind::tests::a_charge_thrown_flies_straight_and_cools_the_hand_down` |
| ITM-0066 | Item `WritableBookItem`: writable_book | world/item/WritableBookItem.java | #69 | todo | | |
| ITM-0067 | Item `WrittenBookItem`: written_book | world/item/WrittenBookItem.java | #69 | todo | | |
| ITM-0068 | `additional_trade_cost` component | reports/registries.json (data_component_type) | #76 | todo | | |
| ITM-0069 | `attack_animation` component | reports/registries.json (data_component_type) | #76 | done | | `game::combat::tests::a_punch_swings_as_its_item_says` |
| ITM-0070 | `attack_range` component | reports/registries.json (data_component_type) | #76 | done | | `game::combat::tests::a_jab_stops_at_its_range_and_at_what_it_cannot_reach` |
| ITM-0071 | `attribute_modifiers` component | reports/registries.json (data_component_type) | #76 | wip | #749 | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla`, `game::combat::tests::a_weapon_hits_by_its_attributes_and_wears` (lacks: it is not sent to the client) |
| ITM-0072 | `axolotl/variant` component | reports/registries.json (data_component_type) | #76 | todo | | |
| ITM-0073 | `banner_patterns` component | reports/registries.json (data_component_type) | #76 | done | #946 | `game::place::banner_tests::a_woven_banner_keeps_its_patterns_from_the_hand_to_the_ground` |
| ITM-0074 | `base_color` component | reports/registries.json (data_component_type) | #76 | wip |  | (lacks: a test which fails without it beyond crafting and the name of a shield) |
| ITM-0075 | `bees` component | reports/registries.json (data_component_type) | #76 | wip |  | `game::drops::entity::tests::a_hive_with_bees_is_only_broken_with_silk_touch_in_survival`, `game::drops::entity::tests::the_fields_of_a_block_entity_become_components` (lacks: kept on the hive's stack only, no bee comes out) |
| ITM-0076 | `block_entity_data` component | reports/registries.json (data_component_type) | #76 | wip | | `block_entity_data::it_goes_over_the_network_as_the_type_and_a_compound`, `game::place::data_tests::an_item_given_with_data_places_it` (lacks: the operator warning is the client's) |
| ITM-0077 | `block_state` component | reports/registries.json (data_component_type) | #76 | wip | #1221 | `game::hives::tests::a_placed_hive_has_the_honey_and_the_bees_of_its_item` (lacks: it is not sent to the client) |
| ITM-0078 | `block_transformer` component | reports/registries.json (data_component_type) | #76 | wip | #1019 | `the_component_says_what_a_stack_does` (lacks: it is not sent to the client) |
| ITM-0079 | `blocks_attacks` component | reports/registries.json (data_component_type) | #76 | done | | `game::combat::tests::shield::a_raised_shield_stops_a_hit_from_the_front` |
| ITM-0080 | `break_sound` component | reports/registries.json (data_component_type) | #76 | todo | | |
| ITM-0081 | `brewing_fuel` component | reports/registries.json (data_component_type) | #76 | wip | #813 | `brewing::tests::a_stack_can_say_what_it_gives_as_a_fuel` (lacks: it is not sent to the client) |
| ITM-0082 | `bucket_entity_data` component | reports/registries.json (data_component_type) | #76 | todo | | |
| ITM-0083 | `bundle_contents` component | reports/registries.json (data_component_type) | #76 | wip |  | (lacks: nothing goes in or out of a bundle; its contents only spill when it is destroyed, untested with a bundle) |
| ITM-0084 | `can_break` component | reports/registries.json (data_component_type) | #76 | wip |  | `game::breaking::tests::adventure_mode_breaks_what_can_break_names`, `game::breaking::tests::can_break_reads_the_state_and_refuses_data_predicates` (lacks: predicates on block entity data and components are refused) |
| ITM-0085 | `can_place_on` component | reports/registries.json (data_component_type) | #76 | todo | | |
| ITM-0086 | `cat/collar` component | reports/registries.json (data_component_type) | #76 | todo | | |
| ITM-0087 | `cat/sound_variant` component | reports/registries.json (data_component_type) | #76 | todo | | |
| ITM-0088 | `cat/variant` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0089 | `charged_projectiles` component | reports/registries.json (data_component_type) | #77 | done | #824 | `game::crossbow::tests::a_crossbow_loads_one_arrow_and_shoots_it_at_the_next_use`, `game::crossbow::tests::a_loaded_crossbow_is_kept_in_the_player_file_and_its_arrow_in_the_chunk` |
| ITM-0090 | `chicken/sound_variant` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0091 | `chicken/variant` component | reports/registries.json (data_component_type) | #77 | wip | | `game::mobs::fowl::tests::a_thrown_egg_hatches_now_and_then_in_the_look_it_says` |
| ITM-0092 | `compostable` component | reports/registries.json (data_component_type) | #77 | wip | #1130 | `game::composters::tests::a_component_of_the_stack_says_what_it_is_worth` (lacks: it is not sent to the client) |
| ITM-0093 | `consumable` component | reports/registries.json (data_component_type) | #77 | wip | #632 | (missing: a tag of effects and a written sound are not read) |
| ITM-0094 | `container` component | reports/registries.json (data_component_type) | #77 | done |  | `game::drops::entity::tests::a_shulker_box_keeps_what_it_holds`, `game::place::tests::a_placed_container_keeps_the_components_of_its_stack` |
| ITM-0095 | `container_loot` component | reports/registries.json (data_component_type) | #77 | wip | #997 | `container::tests::a_loot_table_component_keeps_its_seed`, `game::shelves::tests::a_shelf_keeps_the_components_of_a_loot_table_and_a_name` (lacks: it is not sent to the client) |
| ITM-0096 | `cooking_fuel` component | reports/registries.json (data_component_type) | #77 | wip |  | `game::furnaces::menu_tests::the_fuel_slot_takes_one_bucket_and_the_result_slot_nothing` (lacks: no test of a stack with its own cooking_fuel) |
| ITM-0097 | `cow/sound_variant` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0098 | `cow/variant` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0099 | `creative_slot_lock` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0100 | `cushion/color` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0101 | `custom_data` component | reports/registries.json (data_component_type) | #77 | done |  | `game::commands::give::a_stack_with_components_is_given_as_vanilla_gives_it` |
| ITM-0102 | `custom_model_data` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0103 | `custom_name` component | reports/registries.json (data_component_type) | #77 | done | #829 | `inventory::texts::tests::a_named_stack_is_sent_as_vanilla_sends_it`, `game::names_tests::a_name_reaches_its_owner_the_others_and_the_ground` |
| ITM-0104 | `damage` component | reports/registries.json (data_component_type) | #77 | done | #894 | game::combat::tests::a_weapon_hits_by_its_attributes_and_wears, game::copper::tests::the_axe_breaks_on_its_last_use_and_an_unbreakable_one_stays |
| ITM-0105 | `damage_resistant` component | reports/registries.json (data_component_type) | #77 | done | #1103 | `game::item_harm::tests::netherite_does_not_burn_and_a_nether_star_does` |
| ITM-0106 | `damage_type` component | reports/registries.json (data_component_type) | #77 | wip | #749 | `game::combat::tests::a_hit_hurts_knocks_back_and_is_heard` (lacks: no test of a stack which names its damage type) |
| ITM-0107 | `death_protection` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0108 | `debug_stick_state` component | reports/registries.json (data_component_type) | #77 | todo | | |
| ITM-0109 | `dispense_behavior` component | reports/registries.json (data_component_type) | #78 | wip | #945 | `game::dispensers::tests::what_has_no_use_of_its_own_is_dropped_and_never_put_into_a_container` (lacks: the item's default alone is read, not the component of a stack) |
| ITM-0110 | `dye` component | reports/registries.json (data_component_type) | #78 | done | #903 | `game::signs::tests::a_dye_is_the_colour_of_its_component` |
| ITM-0111 | `dyed_color` component | reports/registries.json (data_component_type) | #78 | done | #1108 | `game::cauldrons::tests::a_washed_item_is_as_it_came`, `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0112 | `enchantable` component | reports/registries.json (data_component_type) | #78 | done | #851 | game::window::enchanting_tests |
| ITM-0113 | `enchantment_glint_override` component | reports/registries.json (data_component_type) | #78 | done | #941 | `game::arrows::tests::a_saved_trident_remembers_its_hit_and_glints_if_enchanted`, `game::arrows::tests::a_trident_without_glint_or_owner` |
| ITM-0114 | `enchantments` component | reports/registries.json (data_component_type) | #78 | todo | | |
| ITM-0115 | `entity_data` component | reports/registries.json (data_component_type) | #78 | wip | #973 | `game::spawn_eggs::tests::what_the_egg_carries_is_given_to_the_creature` (lacks: read by spawn eggs, not by the other items which place an entity) |
| ITM-0116 | `equippable` component | reports/registries.json (data_component_type) | #78 | wip | #945 | `game::equipping::tests::a_right_click_puts_on_and_changes_places_with_what_is_worn`, `game::dispensers::tests::a_stack_which_names_the_player_is_worn` (lacks: no entity is equipped by an interaction) |
| ITM-0117 | `firework_explosion` component | reports/registries.json (data_component_type) | #78 | done | #1135 | `game::rockets::tests::a_blast_hurts_less_the_farther_and_more_with_more_stars` |
| ITM-0118 | `fireworks` component | reports/registries.json (data_component_type) | #78 | done | #1135 | `game::rockets::tests::it_climbs_ever_faster_until_its_time_is_over`, `game::rockets::tests::a_blast_hurts_less_the_farther_and_more_with_more_stars` |
| ITM-0119 | `food` component | reports/registries.json (data_component_type) | #78 | done | #632 | game::eating::tests::each_consumable_is_eaten_as_vanilla_does, game::eating::tests::the_remainder_of_one_of_a_stack_goes_elsewhere_or_falls |
| ITM-0120 | `fox/variant` component | reports/registries.json (data_component_type) | #78 | todo | | |
| ITM-0121 | `frog/variant` component | reports/registries.json (data_component_type) | #78 | todo | | |
| ITM-0122 | `glider` component | reports/registries.json (data_component_type) | #78 | done | #1164 | `game::gliding::tests` |
| ITM-0123 | `horse/variant` component | reports/registries.json (data_component_type) | #78 | todo | | |
| ITM-0124 | `instrument` component | reports/registries.json (data_component_type) | #78 | todo | | |
| ITM-0125 | `intangible_projectile` component | reports/registries.json (data_component_type) | #78 | done | #1058, #824 | `game::crossbow::tests::multishot_loads_three_for_one_arrow_and_spreads_them`, `game::crossbow::tests::infinity_keeps_the_arrow_which_goes_in` |
| ITM-0126 | `interact_animation` component | reports/registries.json (data_component_type) | #78 | todo | | |
| ITM-0127 | `item_model` component | reports/registries.json (data_component_type) | #78 | todo | | |
| ITM-0128 | `item_name` component | reports/registries.json (data_component_type) | #78 | done | #1277 | `inventory::texts::tests::a_named_stack_is_sent_as_vanilla_sends_it` |
| ITM-0129 | `jukebox_playable` component | reports/registries.json (data_component_type) | #78 | wip | #1157 | game::jukebox::tests::what_plays_is_what_the_component_says (lacks: it is not sent to the client) |
| ITM-0130 | `kinetic_weapon` component | reports/registries.json (data_component_type) | #79 | done | | `game::combat::tests::charge::a_stored_charge_which_the_codec_refuses_leaves_that_of_the_item` |
| ITM-0131 | `llama/variant` component | reports/registries.json (data_component_type) | #79 | todo | | |
| ITM-0132 | `lock` component | reports/registries.json (data_component_type) | #79 | wip | #894 | (missing: the predicate of a lock is not evaluated, so a locked container opens for no item) |
| ITM-0133 | `lodestone_tracker` component | reports/registries.json (data_component_type) | #79 | done | | `a_lodestone_tracker_goes_as_vanilla_writes_it` |
| ITM-0134 | `lore` component | reports/registries.json (data_component_type) | #79 | done | #1277 | `inventory::texts::tests::a_named_stack_is_sent_as_vanilla_sends_it` |
| ITM-0135 | `map_decorations` component | reports/registries.json (data_component_type) | #79 | wip | #932 | `the_marks_of_a_stack_are_shown_on_its_map`: shown on maps, the red cross only |
| ITM-0136 | `map_id` component | reports/registries.json (data_component_type) | #79 | done | #873 | game::maps::tests::a_map_in_hand_is_drawn_and_sent |
| ITM-0137 | `map_post_processing` component | reports/registries.json (data_component_type) | #79 | done | #905 | game::window::cartography_tests |
| ITM-0138 | `max_damage` component | reports/registries.json (data_component_type) | #79 | done | #894 | game::combat::tests::a_weapon_hits_by_its_attributes_and_wears, game::copper::tests::the_axe_breaks_on_its_last_use_and_an_unbreakable_one_stays |
| ITM-0139 | `max_stack_size` component | reports/registries.json (data_component_type) | #79 | done | #894 | items::tests::a_stack_over_64_looks_at_all_its_neighbours, inventory::tests::stacks_match_vanilla |
| ITM-0140 | `minimum_attack_charge` component | reports/registries.json (data_component_type) | #79 | done | | `game::combat::tests::a_jab_needs_a_charged_spear_and_pvp` |
| ITM-0141 | `mob_visibility` component | reports/registries.json (data_component_type) | #79 | todo | | |
| ITM-0142 | `mooshroom/variant` component | reports/registries.json (data_component_type) | #79 | todo | | |
| ITM-0143 | `note_block_sound` component | reports/registries.json (data_component_type) | #79 | done | #971 | `game::sound_blocks::tests::a_custom_head_is_heard_as_its_entry_names_it` |
| ITM-0144 | `ominous_bottle_amplifier` component | reports/registries.json (data_component_type) | #79 | done | #641 | `game::eating::tests::potions::an_ominous_bottle_gives_bad_omen` |
| ITM-0145 | `painting/variant` component | reports/registries.json (data_component_type) | #79 | wip | #1199 | `game::frames::painting_tests::a_painting_item_keeps_the_picture_it_names` (lacks: it is not sent to the client) |
| ITM-0146 | `parrot/variant` component | reports/registries.json (data_component_type) | #79 | todo | | |
| ITM-0147 | `piercing_weapon` component | reports/registries.json (data_component_type) | #79 | done | | `game::combat::tests::a_spear_jabs_through_everyone_in_line` |
| ITM-0148 | `pig/sound_variant` component | reports/registries.json (data_component_type) | #79 | todo | | |
| ITM-0149 | `pig/variant` component | reports/registries.json (data_component_type) | #79 | todo | | |
| ITM-0150 | `pot_decorations` component | reports/registries.json (data_component_type) | #79 | done | #1185 | `game::pots::tests::a_placed_item_brings_its_stack_and_its_sherds`, `game::drops::entity::tests::the_fields_of_a_block_entity_become_components` |
| ITM-0151 | `potion_contents` component | reports/registries.json (data_component_type) | #80 | done | #641, #849, #861 | `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle`, `game::eating::tests::potions::custom_effects_follow_those_of_the_potion_and_durations_are_scaled` |
| ITM-0152 | `potion_duration_scale` component | reports/registries.json (data_component_type) | #80 | done | #641, #861 | `game::eating::tests::potions::custom_effects_follow_those_of_the_potion_and_durations_are_scaled` |
| ITM-0153 | `profile` component | reports/registries.json (data_component_type) | #80 | wip |  | `inventory::texts::tests::a_named_stack_is_sent_as_vanilla_sends_it`, `game::drops::entity::tests::the_fields_of_a_block_entity_become_components` (lacks: the profile of a placed head sent with its block) |
| ITM-0154 | `provides_banner_patterns` component | reports/registries.json (data_component_type) | #80 | done | #771 | `game::window::loom_tests::a_pattern_item_gives_its_pattern_and_stays`, `game::window::loom_tests::the_choice_follows_the_pattern_it_names` |
| ITM-0155 | `provides_pottery_pattern` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0156 | `provides_trim_material` component | reports/registries.json (data_component_type) | #80 | wip | #760 | `game::window::smithing_tests::a_trim_is_made_once_and_the_same_one_is_an_error`, `game::window::smithing_tests::a_swapped_input_changes_the_trim` (lacks: it is not sent to the client) |
| ITM-0157 | `rabbit/variant` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0158 | `rarity` component | reports/registries.json (data_component_type) | #80 | done |  | `game::commands::give::a_stack_with_components_is_given_as_vanilla_gives_it` |
| ITM-0159 | `recipes` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0160 | `repair_cost` component | reports/registries.json (data_component_type) | #80 | done | #894 | game::window::anvil_tests |
| ITM-0161 | `repairable` component | reports/registries.json (data_component_type) | #80 | done | #894 | game::window::anvil_tests |
| ITM-0162 | `salmon/size` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0163 | `sheep/color` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0164 | `shulker/color` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0165 | `sign_text_back` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0166 | `sign_text_front` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0167 | `stored_enchantments` component | reports/registries.json (data_component_type) | #80 | done | #851, #794 | `game::window::enchanting_tests::a_book_becomes_an_enchanted_book`, `game::window::grindstone_tests::every_result_is_what_vanilla_computes` |
| ITM-0168 | `sulfur_cube_content` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0169 | `suspicious_stew_effects` component | reports/registries.json (data_component_type) | #80 | done | #641 | `game::eating::tests::potions::a_suspicious_stew_gives_its_effects` |
| ITM-0170 | `tool` component | reports/registries.json (data_component_type) | #80 | done | #894 | game::breaking::tests::the_speed_follows_the_enchantments_the_water_and_the_ground |
| ITM-0171 | `tooltip_display` component | reports/registries.json (data_component_type) | #80 | todo | | |
| ITM-0172 | `tooltip_style` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0173 | `trim` component | reports/registries.json (data_component_type) | #81 | done | #760 | `game::window::smithing_tests::a_trim_is_made_once_and_the_same_one_is_an_error`, `game::window::smithing_tests::a_swapped_input_changes_the_trim` |
| ITM-0174 | `tropical_fish/base_color` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0175 | `tropical_fish/pattern` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0176 | `tropical_fish/pattern_color` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0177 | `unbreakable` component | reports/registries.json (data_component_type) | #81 | done | #894 | game::combat::tests::a_weapon_hits_by_its_attributes_and_wears, game::copper::tests::the_axe_breaks_on_its_last_use_and_an_unbreakable_one_stays |
| ITM-0178 | `use_cooldown` component | reports/registries.json (data_component_type) | #81 | wip | #632 | game::eating::tests::a_cooldown_refuses_until_it_ends_and_says_so, `game::eating::tests::a_cooldown_refuses_until_it_ends_and_says_so` (lacks: only eating, throwing, rockets, wind charges and shields start a cooldown) |
| ITM-0179 | `use_effects` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0180 | `use_remainder` component | reports/registries.json (data_component_type) | #81 | wip | #632 | game::eating::tests::each_consumable_is_eaten_as_vanilla_does, game::eating::tests::the_remainder_of_one_of_a_stack_goes_elsewhere_or_falls (lacks: it is not sent to the client) |
| ITM-0181 | `villager/variant` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0182 | `villager_food` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0183 | `waxed` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0184 | `weapon` component | reports/registries.json (data_component_type) | #81 | done | #894 | game::combat::tests::a_weapon_hits_by_its_attributes_and_wears, game::combat::tests::shield::an_axe_brings_the_shield_down_for_five_seconds |
| ITM-0185 | `wolf/collar` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0186 | `wolf/sound_variant` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0187 | `wolf/variant` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0188 | `writable_book_content` component | reports/registries.json (data_component_type) | #81 | wip | #1146, #1292 | `inventory::texts::tests::a_named_stack_is_sent_as_vanilla_sends_it`, `game::names_tests::a_written_book_is_opened` (lacks: editing by the client) |
| ITM-0189 | `written_book_content` component | reports/registries.json (data_component_type) | #81 | wip | #1146, #1292 | `inventory::texts::tests::a_named_stack_is_sent_as_vanilla_sends_it`, `game::names_tests::a_written_book_is_opened` (lacks: selectors resolved at the first opening, signing) |
| ITM-0190 | `zombie_nautilus/variant` component | reports/registries.json (data_component_type) | #81 | todo | | |
| ITM-0191 | `ammo_use` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #143 | wip | #779 | `game::arrows::tests::infinity_keeps_the_arrow` (lacks: infinity is asked for by its name, not by its component) |
| ITM-0192 | `armor_effectiveness` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #143 | done | #1101 | `game::combat::tests::breach_weakens_the_armor_of_a_player_and_of_a_creature`, `game::combat::tests::a_shot_arrow_goes_through_armor_by_the_breach_of_its_bow` |
| ITM-0193 | `attributes` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #143 | done | #1031 | `a_sweep_is_enchanted_too`, `equipment_gives_the_attributes_and_the_damage_of_vanilla` |
| ITM-0194 | `block_experience` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #143 | wip |  | (lacks: silk touch is asked for by its name, not by the component) |
| ITM-0195 | `crossbow_charge_time` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #143 | done | | `game::crossbow::tests::quick_charge_shortens_the_draw_and_has_its_own_sound` |
| ITM-0196 | `crossbow_charging_sounds` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | wip | #824 | `game::crossbow::tests::quick_charge_shortens_the_draw_and_has_its_own_sound` (lacks: quick charge is asked for by its name, not by the component) |
| ITM-0197 | `damage` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1031 | `sharpness_adds_to_a_blow_and_shows_its_stars`, `what_smite_and_density_add` |
| ITM-0198 | `damage_immunity` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1031 | `frost_walker_spares_from_magma_and_campfires_but_not_from_fire` |
| ITM-0199 | `damage_protection` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | wip | #894 | game::damage::tests::enchantments_protect_from_what_their_definition_says, `game::damage::tests::enchantments_protect_from_what_their_definition_says`, `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` (lacks: the protection worn by a creature is not counted) |
| ITM-0200 | `equipment_drops` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | todo | | |
| ITM-0201 | `fishing_luck_bonus` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1142 | `game::fishing::tests::lure_and_luck_of_the_sea_are_read_from_the_rod` |
| ITM-0202 | `fishing_time_reduction` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1142 | `game::fishing::tests::lure_and_luck_of_the_sea_are_read_from_the_rod` |
| ITM-0203 | `hit_block` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | todo | | |
| ITM-0204 | `item_damage` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #572 | `game::wear::tests::armor_wears_as_in_vanilla` |
| ITM-0205 | `knockback` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1031 | `knockback_and_fire_aspect_act_on_who_is_struck` |
| ITM-0206 | `location_changed` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | todo | | |
| ITM-0207 | `mob_experience` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | todo | | |
| ITM-0208 | `post_attack` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | wip | #1031 | `knockback_and_fire_aspect_act_on_who_is_struck` (missing: only setting on fire: no effect given or lightning called by it) |
| ITM-0209 | `post_piercing_attack` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | todo | | |
| ITM-0210 | `prevent_armor_change` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | wip |  | `inventory::menu::tests::a_binding_curse_holds_the_armor_outside_creative` (lacks: the curse is asked for by its name, not by the component) |
| ITM-0211 | `prevent_equipment_drop` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | wip |  | `game::death::tests::the_inventory_is_scattered_and_the_cursed_is_destroyed` (lacks: the curse is asked for by its name, not by the component) |
| ITM-0212 | `projectile_count` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1058 | `multishot_loads_three_for_one_arrow_and_spreads_them` |
| ITM-0213 | `projectile_piercing` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1058 | `a_piercing_arrow_goes_through_and_stops_in_one_more` |
| ITM-0214 | `projectile_spawned` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | wip | #1040 | `game::arrows::tests::a_flaming_arrow_burns_lights_its_target_and_goes_out_in_water` (lacks: flame is asked for by its name, not by the component) |
| ITM-0215 | `projectile_spread` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1058 | `multishot_loads_three_for_one_arrow_and_spreads_them` |
| ITM-0216 | `repair_with_xp` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | wip | #572 | mending_takes_the_points_before_the_player (missing: the enchantment is asked for by the name mending, not by its component) |
| ITM-0217 | `smash_damage_per_fallen_block` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | done | #1031 | `what_smite_and_density_add` |
| ITM-0218 | `tick` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | todo | | |
| ITM-0219 | `trident_return_acceleration` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #144 | wip | #961 | `game::arrows::tests::loyalty_brings_a_trident_back_to_the_hand`, `game::arrows::tests::more_loyalty_brings_it_back_sooner` (lacks: loyalty is asked for by its name, not by the component) |
| ITM-0220 | `trident_sound` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #145 | todo | | |
| ITM-0221 | `trident_spin_attack_strength` enchantment effect component | reports/registries.json (enchantment_effect_component_type) | #145 | wip | #976 | `game::arrows::tests::riptide_throws_the_wet_player_and_keeps_the_trident` (lacks: riptide is asked for by its name, not by the component) |
| ITM-0222 | `all_of` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0223 | `apply_exhaustion` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0224 | `apply_impulse` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0225 | `apply_mob_effect` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | wip | #1101 | `game::combat::tests::bane_of_arthropods_slows_what_it_strikes`, `game::combat::tests::the_slowness_of_bane_lasts_between_its_bounds` (lacks: read from post_attack only) |
| ITM-0226 | `change_item_damage` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0227 | `damage_entity` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0228 | `explode` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0229 | `ignite` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | wip | #1031 | `knockback_and_fire_aspect_act_on_who_is_struck` (missing: `ignite` is read from `post_attack` only) |
| ITM-0230 | `play_sound` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0231 | `replace_block` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0232 | `replace_disk` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0233 | `run_function` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0234 | `set_block_properties` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0235 | `spawn_particles` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0236 | `summon_entity` enchantment effect | reports/registries.json (enchantment_entity_effect_type) | #145 | todo | | |
| ITM-0237 | `add` enchantment value effect | reports/registries.json (enchantment_value_effect_type) | #145 | done | #1031, #1142 | `game::combat::tests::sharpness_adds_to_a_blow_and_shows_its_stars`, `game::fishing::tests::lure_and_luck_of_the_sea_are_read_from_the_rod` |
| ITM-0238 | `all_of` enchantment value effect | reports/registries.json (enchantment_value_effect_type) | #145 | todo | | |
| ITM-0239 | `exponential` enchantment value effect | reports/registries.json (enchantment_value_effect_type) | #145 | todo | | |
| ITM-0240 | `multiply` enchantment value effect | reports/registries.json (enchantment_value_effect_type) | #145 | todo | | |
| ITM-0241 | `remove_binomial` enchantment value effect | reports/registries.json (enchantment_value_effect_type) | #145 | done |  | `game::wear::tests::armor_wears_as_in_vanilla` |
| ITM-0242 | `set` enchantment value effect | reports/registries.json (enchantment_value_effect_type) | #145 | todo | | |
| ITM-0243 | `clamped` level-based value | reports/registries.json (enchantment_level_based_value_type) | #145 | todo | | |
| ITM-0244 | `exponent` level-based value | reports/registries.json (enchantment_level_based_value_type) | #145 | todo | | |
| ITM-0245 | `fraction` level-based value | reports/registries.json (enchantment_level_based_value_type) | #146 | done |  | `game::wear::tests::armor_wears_as_in_vanilla` |
| ITM-0246 | `levels_squared` level-based value | reports/registries.json (enchantment_level_based_value_type) | #146 | done |  | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` |
| ITM-0247 | `linear` level-based value | reports/registries.json (enchantment_level_based_value_type) | #146 | done | #1031 | `game::combat::tests::sharpness_adds_to_a_blow_and_shows_its_stars` |
| ITM-0248 | `lookup` level-based value | reports/registries.json (enchantment_level_based_value_type) | #146 | todo | | |
| ITM-0249 | `apply_effects` consume effect | reports/registries.json (consume_effect_type) | #90 | done | #632 | `game::eating::tests::food_and_drinks_give_their_effects`, `game::eating::tests::the_steps_of_a_stack_run_in_order` |
| ITM-0250 | `clear_all_effects` consume effect | reports/registries.json (consume_effect_type) | #90 | done | #632 | `game::eating::tests::milk_clears_every_effect_and_honey_only_poison`, `game::eating::tests::the_steps_of_a_stack_run_in_order` |
| ITM-0251 | `play_sound` consume effect | reports/registries.json (consume_effect_type) | #90 | wip | #632 | `game::eating::tests::a_sound_step_is_heard_by_the_eater_too`; a sound written in the component is not played |
| ITM-0252 | `remove_effects` consume effect | reports/registries.json (consume_effect_type) | #90 | wip | #632 | `game::eating::tests::milk_clears_every_effect_and_honey_only_poison`; a tag of effects is not read |
| ITM-0253 | `teleport_randomly` consume effect | reports/registries.json (consume_effect_type) | #90 | todo | | |
| ITM-0254 | `all_of` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0255 | `apply_exhaustion` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0256 | `apply_impulse` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0257 | `apply_mob_effect` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0258 | `attribute` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | wip |  | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` (lacks: attributes of worn items only, no effect of location_changed) |
| ITM-0259 | `change_item_damage` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0260 | `damage_entity` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0261 | `explode` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0262 | `ignite` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0263 | `play_sound` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0264 | `replace_block` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0265 | `replace_disk` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0266 | `run_function` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0267 | `set_block_properties` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0268 | `spawn_particles` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0269 | `summon_entity` location-based enchantment effect | reports/registries.json (enchantment_location_based_effect_type) | #146 | todo | | |
| ITM-0270 | `by_cost` enchantment provider | reports/registries.json (enchantment_provider_type) | #146 | todo | | |
| ITM-0271 | `by_cost_with_difficulty` enchantment provider | reports/registries.json (enchantment_provider_type) | #146 | todo | | |
| ITM-0272 | `single` enchantment provider | reports/registries.json (enchantment_provider_type) | #146 | todo | | |
| ITM-0273 | `awkward` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0274 | `fire_resistance` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0275 | `freezing` potion | reports/registries.json (potion) | #175 | wip | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` (missing: creatures do not freeze) |
| ITM-0276 | `harming` potion | reports/registries.json (potion) | #175 | done | #1106 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle`, `mob::effects::tests::instant_effects_are_the_reverse_for_the_undead`, `the_undead_are_harmed_by_healing_and_healed_by_harm`, `a_tipped_arrow_of_healing_harms_the_undead` |
| ITM-0277 | `healing` potion | reports/registries.json (potion) | #175 | done | #1106 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle`, `mob::effects::tests::instant_effects_are_the_reverse_for_the_undead`, `the_undead_are_harmed_by_healing_and_healed_by_harm`, `a_tipped_arrow_of_healing_harms_the_undead` |
| ITM-0278 | `infested` potion | reports/registries.json (potion) | #175 | wip | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` (missing: its effect does nothing yet) |
| ITM-0279 | `invisibility` potion | reports/registries.json (potion) | #175 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0280 | `leaping` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0281 | `long_fire_resistance` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0282 | `long_freezing` potion | reports/registries.json (potion) | #175 | wip | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` (missing: creatures do not freeze) |
| ITM-0283 | `long_invisibility` potion | reports/registries.json (potion) | #175 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0284 | `long_leaping` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0285 | `long_night_vision` potion | reports/registries.json (potion) | #175 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0286 | `long_poison` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0287 | `long_regeneration` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0288 | `long_slow_falling` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0289 | `long_slowness` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0290 | `long_strength` potion | reports/registries.json (potion) | #175 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0291 | `long_swiftness` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0292 | `long_turtle_master` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0293 | `long_water_breathing` potion | reports/registries.json (potion) | #175 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0294 | `long_weakness` potion | reports/registries.json (potion) | #175 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0295 | `luck` potion | reports/registries.json (potion) | #175 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0296 | `mundane` potion | reports/registries.json (potion) | #175 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0297 | `night_vision` potion | reports/registries.json (potion) | #176 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0298 | `oozing` potion | reports/registries.json (potion) | #176 | wip | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` (missing: its effect does nothing yet) |
| ITM-0299 | `poison` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0300 | `regeneration` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0301 | `slow_falling` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0302 | `slowness` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0303 | `strength` potion | reports/registries.json (potion) | #176 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0304 | `strong_harming` potion | reports/registries.json (potion) | #176 | done | #1106 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle`, `mob::effects::tests::instant_effects_are_the_reverse_for_the_undead`, `the_undead_are_harmed_by_healing_and_healed_by_harm`, `a_tipped_arrow_of_healing_harms_the_undead` |
| ITM-0305 | `strong_healing` potion | reports/registries.json (potion) | #176 | done | #1106 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle`, `mob::effects::tests::instant_effects_are_the_reverse_for_the_undead`, `the_undead_are_harmed_by_healing_and_healed_by_harm`, `a_tipped_arrow_of_healing_harms_the_undead` |
| ITM-0306 | `strong_leaping` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0307 | `strong_poison` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0308 | `strong_regeneration` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0309 | `strong_slowness` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0310 | `strong_strength` potion | reports/registries.json (potion) | #176 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0311 | `strong_swiftness` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0312 | `strong_turtle_master` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0313 | `swiftness` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0314 | `thick` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0315 | `turtle_master` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0316 | `water` potion | reports/registries.json (potion) | #176 | done | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0317 | `water_breathing` potion | reports/registries.json (potion) | #176 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0318 | `weakness` potion | reports/registries.json (potion) | #176 | done | #822, #849, #861 | brewing::tests::recipes_are_those_of_vanilla, game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle |
| ITM-0319 | `weaving` potion | reports/registries.json (potion) | #176 | wip | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` (missing: its effect does nothing yet) |
| ITM-0320 | `wind_charged` potion | reports/registries.json (potion) | #176 | wip | #822 | `brewing::tests::recipes_are_those_of_vanilla`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` (missing: its effect does nothing yet) |
| ITM-0321 | `abandoned_camp` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0322 | `ancient_city` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0323 | `banner_black` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0324 | `banner_blue` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0325 | `banner_brown` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0326 | `banner_cyan` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0327 | `banner_gray` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0328 | `banner_green` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0329 | `banner_light_blue` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0330 | `banner_light_gray` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0331 | `banner_lime` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0332 | `banner_magenta` map marker | reports/registries.json (map_decoration_type) | #90 | todo | | |
| ITM-0333 | `banner_orange` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0334 | `banner_pink` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0335 | `banner_purple` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0336 | `banner_red` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0337 | `banner_white` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0338 | `banner_yellow` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0339 | `blue_marker` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0340 | `desert_pyramid` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0341 | `frame` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0342 | `jungle_temple` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0343 | `mansion` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0344 | `mineshaft` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0345 | `monument` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0346 | `ocean_ruin_warm` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0347 | `player` map marker | reports/registries.json (map_decoration_type) | #91 | done | #873 | `game::maps::tests::markers_stand_where_vanilla_puts_them`, `game::maps::tests::the_marker_follows_its_player` |
| ITM-0348 | `player_off_limits` map marker | reports/registries.json (map_decoration_type) | #91 | done | #873 | `game::maps::tests::markers_stand_where_vanilla_puts_them` |
| ITM-0349 | `player_off_map` map marker | reports/registries.json (map_decoration_type) | #91 | done | #873 | `game::maps::tests::markers_stand_where_vanilla_puts_them` |
| ITM-0350 | `red_marker` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0351 | `red_x` map marker | reports/registries.json (map_decoration_type) | #91 | done | #932 | `the_chest_opens_once_its_map_is_found` |
| ITM-0352 | `swamp_hut` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0353 | `target_point` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0354 | `target_x` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0355 | `trial_chambers` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0356 | `village_desert` map marker | reports/registries.json (map_decoration_type) | #91 | todo | | |
| ITM-0357 | `village_plains` map marker | reports/registries.json (map_decoration_type) | #92 | todo | | |
| ITM-0358 | `village_savanna` map marker | reports/registries.json (map_decoration_type) | #92 | todo | | |
| ITM-0359 | `village_snowy` map marker | reports/registries.json (map_decoration_type) | #92 | todo | | |
| ITM-0360 | `village_taiga` map marker | reports/registries.json (map_decoration_type) | #92 | todo | | |
| ITM-0361 | `aqua_affinity` enchantment | data/minecraft/enchantment/aqua_affinity.json | #142 | done | #894 | game::breaking::tests::the_speed_follows_the_enchantments_the_water_and_the_ground |
| ITM-0362 | `bane_of_arthropods` enchantment | data/minecraft/enchantment/bane_of_arthropods.json | #142 | done | #1101 | `bane_of_arthropods_slows_what_it_strikes` |
| ITM-0363 | `binding_curse` enchantment | data/minecraft/enchantment/binding_curse.json | #142 | done | #894 | inventory::menu::tests::a_binding_curse_holds_the_armor_outside_creative |
| ITM-0364 | `blast_protection` enchantment | data/minecraft/enchantment/blast_protection.json | #142 | wip | #1025 | `game::explosion::entity_tests::blast_protection_holds_a_player_back`, `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` (lacks: the protection worn by a creature is not counted) |
| ITM-0365 | `breach` enchantment | data/minecraft/enchantment/breach.json | #142 | done | #1101 | `breach_weakens_the_armor_of_a_player_and_of_a_creature`, `breach_of_a_creature_and_of_what_shot_an_arrow` |
| ITM-0366 | `channeling` enchantment (a rod it strikes is not powered yet) | data/minecraft/enchantment/channeling.json | #142 | wip | | `game::bolts::tests::channeling_calls_a_bolt_on_who_is_hurt_under_the_sky_in_a_thunderstorm` |
| ITM-0367 | `density` enchantment | data/minecraft/enchantment/density.json | #142 | done | #1031 | `what_smite_and_density_add` |
| ITM-0368 | `depth_strider` enchantment | data/minecraft/enchantment/depth_strider.json | #142 | done |  | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` |
| ITM-0369 | `efficiency` enchantment | data/minecraft/enchantment/efficiency.json | #142 | done | #894 | game::breaking::tests::the_speed_follows_the_enchantments_the_water_and_the_ground |
| ITM-0370 | `feather_falling` enchantment | data/minecraft/enchantment/feather_falling.json | #142 | wip | #894 | game::damage::tests::enchantments_protect_from_what_their_definition_says, `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: the protection worn by a creature is not counted) |
| ITM-0371 | `fire_aspect` enchantment | data/minecraft/enchantment/fire_aspect.json | #142 | done | #1031 | `knockback_and_fire_aspect_act_on_who_is_struck` |
| ITM-0372 | `fire_protection` enchantment | data/minecraft/enchantment/fire_protection.json | #142 | wip | #894 | game::damage::tests::enchantments_protect_from_what_their_definition_says, `game::damage::tests::enchantments_protect_from_what_their_definition_says`, `game::hazards::tests::fire_protection_shortens_the_burning` (lacks: the protection worn by a creature is not counted) |
| ITM-0373 | `flame` enchantment | data/minecraft/enchantment/flame.json | #142 | done | #1040 | `a_flaming_arrow_burns_lights_its_target_and_goes_out_in_water`, `a_skeleton_shoots_with_the_enchantments_of_its_bow` |
| ITM-0374 | `fortune` enchantment | data/minecraft/enchantment/fortune.json | #142 | done |  | `loot::block_tests::block_drops_match_vanilla_break_after_break` |
| ITM-0375 | `frost_walker` enchantment | data/minecraft/enchantment/frost_walker.json | #142 | wip |  | `game::hazards::tests::frost_walker_spares_from_magma_and_campfires_but_not_from_fire` (lacks: water is not frozen under the feet) |
| ITM-0376 | `impaling` enchantment | data/minecraft/enchantment/impaling.json | #142 | wip | | `game::combat::tests::what_smite_and_density_add` |
| ITM-0377 | `infinity` enchantment | data/minecraft/enchantment/infinity.json | #142 | done | | `game::arrows::tests::infinity_keeps_the_arrow` |
| ITM-0378 | `knockback` enchantment | data/minecraft/enchantment/knockback.json | #142 | done | #1031 | `knockback_and_fire_aspect_act_on_who_is_struck`, `a_weapon_with_knockback_throws_along_the_eyes_of_the_attacker` |
| ITM-0379 | `looting` enchantment | data/minecraft/enchantment/looting.json | #142 | wip | #806, #923 | `game::arrows::tests::looting_in_the_hand_counts_for_a_kill_by_arrow`, `loot::tests::an_enchanted_bonus_follows_the_level` (lacks: the drop chance of equipment is not raised) |
| ITM-0380 | `loyalty` enchantment | data/minecraft/enchantment/loyalty.json | #142 | done | #961 | game::arrows::tests::loyalty_brings_a_trident_back_to_the_hand |
| ITM-0381 | `luck_of_the_sea` enchantment | data/minecraft/enchantment/luck_of_the_sea.json | #142 | wip | #1142 | `game::fishing::tests::lure_and_luck_of_the_sea_are_read_from_the_rod` (lacks: no test that the luck read from the rod changes the catch) |
| ITM-0382 | `lunge` enchantment | data/minecraft/enchantment/lunge.json | #142 | todo | | |
| ITM-0383 | `lure` enchantment | data/minecraft/enchantment/lure.json | #142 | wip | #1142 | `game::fishing::tests::lure_and_luck_of_the_sea_are_read_from_the_rod` (lacks: no test that the lure shortens the wait) |
| ITM-0384 | `mending` enchantment | data/minecraft/enchantment/mending.json | #142 | done | #572 | mending_takes_the_points_before_the_player |
| ITM-0385 | `multishot` enchantment | data/minecraft/enchantment/multishot.json | #143 | done | #1058 | `multishot_loads_three_for_one_arrow_and_spreads_them` |
| ITM-0386 | `piercing` enchantment | data/minecraft/enchantment/piercing.json | #143 | done | #1058 | `a_piercing_arrow_goes_through_and_stops_in_one_more`, `a_piercing_arrow_does_not_meet_again_what_it_went_through` |
| ITM-0387 | `power` enchantment | data/minecraft/enchantment/power.json | #143 | done | #1040 | `power_makes_an_arrow_hurt_more_and_punch_throw_further`, `a_skeleton_shoots_with_the_enchantments_of_its_bow` |
| ITM-0388 | `projectile_protection` enchantment | data/minecraft/enchantment/projectile_protection.json | #143 | wip | #894 | game::damage::tests::enchantments_protect_from_what_their_definition_says, `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` (lacks: the protection worn by a creature is not counted) |
| ITM-0389 | `protection` enchantment | data/minecraft/enchantment/protection.json | #143 | wip | #894 | game::damage::tests::enchantments_protect_from_what_their_definition_says, `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: the protection worn by a creature is not counted) |
| ITM-0390 | `punch` enchantment | data/minecraft/enchantment/punch.json | #143 | done | #1040 | `power_makes_an_arrow_hurt_more_and_punch_throw_further`, `a_skeleton_shoots_with_the_enchantments_of_its_bow` |
| ITM-0391 | `quick_charge` enchantment | data/minecraft/enchantment/quick_charge.json | #143 | done | #894 | game::crossbow::tests::quick_charge_shortens_the_draw_and_has_its_own_sound |
| ITM-0392 | `respiration` enchantment | data/minecraft/enchantment/respiration.json | #143 | done | #894 | game::breathing::tests::respiration_spares_breaths |
| ITM-0393 | `riptide` enchantment | data/minecraft/enchantment/riptide.json | #143 | done | #976 | game::arrows::tests::riptide_throws_the_wet_player_and_keeps_the_trident |
| ITM-0394 | `sharpness` enchantment | data/minecraft/enchantment/sharpness.json | #143 | done | #1031 | `sharpness_adds_to_a_blow_and_shows_its_stars`, `a_thrown_trident_counts_the_damage_enchantments_of_its_data` |
| ITM-0395 | `silk_touch` enchantment | data/minecraft/enchantment/silk_touch.json | #143 | done | #894 | game::drops::entity::tests |
| ITM-0396 | `smite` enchantment | data/minecraft/enchantment/smite.json | #143 | done | #1031 | `what_smite_and_density_add` |
| ITM-0397 | `soul_speed` enchantment | data/minecraft/enchantment/soul_speed.json | #143 | wip | | `game::soul_speed::tests` (lacks: creatures which wear it are not quickened) |
| ITM-0398 | `sweeping_edge` enchantment | data/minecraft/enchantment/sweeping_edge.json | #143 | done | #1031 | `a_sweep_is_enchanted_too` |
| ITM-0399 | `swift_sneak` enchantment | data/minecraft/enchantment/swift_sneak.json | #143 | done |  | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` |
| ITM-0400 | `thorns` enchantment | data/minecraft/enchantment/thorns.json | #143 | todo | | |
| ITM-0401 | `unbreaking` enchantment | data/minecraft/enchantment/unbreaking.json | #143 | done | #894 | `game::wear::tests::armor_wears_as_in_vanilla` |
| ITM-0402 | `vanishing_curse` enchantment | data/minecraft/enchantment/vanishing_curse.json | #143 | done | #894 | game::death::tests::the_inventory_is_scattered_and_the_cursed_is_destroyed |
| ITM-0403 | `wind_burst` enchantment | data/minecraft/enchantment/wind_burst.json | #143 | todo | | |
| ITM-0404 | Writable book: writing and signing with filtered text, hotbar or off hand slots only | server/network/ServerGamePacketListenerImpl.java handleEditBook | #92 | todo | | |
| ITM-0405 | Sign editing: formatting codes removed then filtering | server/network/ServerGamePacketListenerImpl.java handleSignUpdate | #92 | wip | #866 | game::signs::tests::what_is_typed_is_kept_and_shown_to_all (missing: no filtering) |
| ITM-0406 | Destruction: item permission, game master blocks protected, tool wear, loot only with the right tool | server/level/ServerPlayerGameMode.java destroyBlock | #92 | done | #457 | `a_bare_hand_gets_nothing_from_stone_and_creative_gets_nothing_at_all`, `a_pickaxe_gets_cobblestone_and_wears`, `shears_wear_on_every_block_but_fire` |
| ITM-0407 | Periodic update of maps carried in the inventory | server/level/ServerPlayer.java synchronizeSpecialItemUpdates | #92 | done | #873 | `game::maps::tests::those_who_hold_one_map_share_it`, `game::maps::tests::a_map_put_away_keeps_no_marker` |
| ITM-0408 | Opening a written book with resolution of text components | server/level/ServerPlayer.java openItemGui | #92 | todo | | |
| ITM-0409 | Turtle shell: water breathing out of water | world/entity/player/Player.java turtleHelmetTick | #92 | done | | `game::breathing::tests::a_turtle_helmet_gives_ten_seconds_of_breath` |
| ITM-0410 | food component: nutrition, saturation, always edible, sounds and burp | world/food/FoodProperties.java onConsume | #81 | done |  | `game::eating::tests::each_consumable_is_eaten_as_vanilla_does`, `game::eating::tests::a_full_player_eats_only_what_can_always_be` |
| ITM-0411 | Cooldowns by group (use_cooldown component, otherwise item ID) | world/item/ItemCooldowns.java getCooldownGroup | #94 | wip |  | `game::eating::tests::a_cooldown_refuses_until_it_ends_and_says_so` (lacks: no test of a shared cooldown_group) |
| ITM-0412 | Expiry of cooldowns per tick | world/item/ItemCooldowns.java tick | #94 | done |  | `game::eating::tests::a_cooldown_refuses_until_it_ends_and_says_so` |
| ITM-0413 | Armor wear according to damage (damage/4, min 1) | world/entity/LivingEntity.java doHurtEquipment | #92 | done | | `game::wear::tests::armor_wears_as_in_vanilla`, `game::damage::tests::a_hit_wears_the_armor_and_a_piece_which_breaks_protects_no_more` |
| ITM-0414 | Detection of equipment changes: attributes, position enchantments, broadcast | world/entity/LivingEntity.java detectEquipmentUpdates | #146 | wip |  | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla`, `game::visibility::tests::equipment::only_a_different_stack_in_hand_is_sent` (lacks: location enchantments are not run on a change) |
| ITM-0415 | Main hand/off hand swap signaled by a dedicated event | world/entity/LivingEntity.java handleHandSwap | #92 | done |  | `game::visibility::tests::equipment::a_swap_is_two_slots_to_oneself_and_one_event_to_the_others` |
| ITM-0416 | Equipment sound and game event | world/entity/LivingEntity.java onEquipItem | #92 | wip |  | `game::equipping::tests::a_right_click_puts_on_and_changes_places_with_what_is_worn`, `game::equipping::tests::clicks_in_the_inventory_and_the_off_hand_key_are_heard_too` (lacks: the sound only, no game event) |
| ITM-0417 | Equipment breaking: client event and removal of modifiers | world/entity/LivingEntity.java onEquippedItemBroken | #92 | done | | `game::damage::tests::a_hit_wears_the_armor_and_a_piece_which_breaks_protects_no_more` |
| ITM-0418 | Continuous item use: duration, end, release, cancellation on change | world/entity/LivingEntity.java updatingUsingItem | #92 | done | #779 | `game::eating::tests::what_ends_a_use_leaves_the_food_whole`, `game::arrows::tests::another_slot_ends_the_draw` |
| ITM-0419 | Item drop: 40-tick pickup delay, direction according to the look | world/entity/LivingEntity.java createItemStackToDrop | #92 | done | #464 | `a_stack_is_thrown_as_by_vanilla`, `a_thrown_stack_is_picked_up_after_forty_ticks` |
| ITM-0420 | Network serialization of a stack: varint count (0 = empty), id, component patch | world/item/ItemStack.java createOptionalStreamCodec | #94 | done |  | `blazerod-protocol::tests::components::every_vector_reads_writes_and_rewrites_like_vanilla`, `inventory::tests::stacks_match_vanilla` |
| ITM-0421 | Validation of untrusted received stacks: delimited patch then re-encoding by codec for rejection | world/item/ItemStack.java validatedStreamCodec | #94 | done |  | `blazerod-protocol::tests::prediction::set_creative_mode_slot_matches_vanilla`, `inventory::creative::what_vanilla_cannot_read_or_save_is_an_error` |
| ITM-0422 | Stack validation: count ≤ max size, damageable item not stackable, nested contents valid | world/item/ItemStack.java validateStrict | #94 | wip |  | `inventory::creative::empty_and_oversized_counts`, `game::commands::tests::give_refuses_what_it_cannot_give` (lacks: the stacks held by a component are not all validated) |
| ITM-0423 | Persisted count clamped to 1..99 | world/item/ItemStack.java MAP_CODEC | #94 | wip |  | (lacks: no test of a count outside 1 to 99 in a file) |
| ITM-0424 | Failure to apply a component patch: restoration of the old state | world/item/ItemStack.java applyComponentsAndValidate | #95 | todo | | |
| ITM-0425 | Adventure mode: use on a block refused without a matching can_place_on | world/item/ItemStack.java useOn | #95 | wip |  | (lacks: adventure mode places nothing, can_place_on is not read) |
| ITM-0426 | "Item used" statistic awarded only if the use consumes an item interaction | world/item/ItemStack.java useOn | #95 | todo | | |
| ITM-0427 | After use: replacement by the remainder (use_remainder) then application of the cooldown | world/item/ItemStack.java applyAfterUseComponentSideEffects | #95 | done |  | `game::eating::tests::the_remainder_of_one_of_a_stack_goes_elsewhere_or_falls`, `game::eating::tests::a_cooldown_refuses_until_it_ends_and_says_so` |
| ITM-0428 | Durability: ignored in creative, reduced by enchantments, breaks at max with a break event | world/item/ItemStack.java hurtAndBreak | #147 | done | | `game::wear::tests::armor_wears_as_in_vanilla`, `game::damage::tests::creative_players_wear_nothing_out`, `game::damage::tests::a_hit_wears_the_armor_and_a_piece_which_breaks_protects_no_more` |
| ITM-0429 | Wear without breaking (trident) capped at max-1 | world/item/ItemStack.java hurtWithoutBreaking | #95 | done | #941 | game::arrows::tests::a_spent_trident_meets_nobody_and_a_worn_out_one_stays_in_hand |
| ITM-0430 | Conversion into another item on break (carrot on a stick → rod) | world/item/ItemStack.java hurtAndConvertOnBreak | #95 | todo | | |
| ITM-0431 | Weapon: wear per hit according to the weapon component after damage | world/item/ItemStack.java postHurtEnemy | #95 | done | | `game::combat::tests::a_weapon_hits_by_its_attributes_and_wears` |
| ITM-0432 | Damage source defined by the damage_type component, otherwise by the item, otherwise basic attack | world/item/ItemStack.java getDamageSource | #95 | wip | | `game::combat::tests::a_hit_hurts_knocks_back_and_is_heard` (missing: no test of a stack which names its damage type) |
| ITM-0433 | Item resistant to some damage (damage_resistant) on the ground | world/item/ItemStack.java canBeHurtBy | #95 | done | #1103 | `game::item_harm::tests::netherite_does_not_burn_and_a_nether_star_does` |
| ITM-0434 | Rarity raised one step when the item is enchanted | world/item/ItemStack.java getRarity | #95 | done |  | `game::commands::give::a_stack_with_components_is_given_as_vanilla_gives_it` |
| ITM-0435 | Displayed name: custom_name, otherwise written book title, otherwise item_name | world/item/ItemStack.java getCustomName | #95 | wip |  | `game::commands::give::the_item_shown_is_written_as_vanilla_writes_it` (lacks: the title of a written book does not name it) |
| ITM-0436 | Operator warning tooltip for items with sensitive NBT | world/item/ItemStack.java getTooltipLines | #95 | todo | | |
| ITM-0437 | Game vibration emitted on use according to use_effects | world/item/ItemStack.java causeUseVibration | #95 | todo | | |
| ITM-0438 | Default use according to components: consume, equip by swapping, block, kinetic weapon | world/item/Item.java use | #94 | done | | `game::combat::tests::charge::a_right_click_raises_a_spear_which_then_charges_each_tick` |
| ITM-0439 | Durability bar: width 13 and HSV hue according to wear | world/item/Item.java getBarWidth | #94 | todo | | |
| ITM-0440 | Block transformation by block_transformer component (axe, hoe, shovel) | world/item/Item.java useOn | #94 | done | #1019 | `the_component_says_what_a_stack_does`, `an_axe_strips_logs_along_each_axis_and_from_either_hand` |
| ITM-0441 | Mining: tool wear only if the block hardness is non-zero | world/item/Item.java mineBlock | #94 | done | #457 | `what_takes_no_time_and_what_cannot_wear_do_not_wear`, `a_pickaxe_gets_cobblestone_and_wears` |
| ITM-0442 | Tool forbidden to break in creative (can_destroy_blocks_in_creative) | world/item/Item.java canDestroyBlock | #94 | done | #447 | `what_may_not_be_broken_is_sent_back` |
| ITM-0443 | Armor stand placement: forbidden from below, rotation in 45° steps, free space required | world/item/ArmorStandItem.java useOn | #92 | todo | | |
| ITM-0444 | Block placement: canPlace, survival and entity obstruction checks | world/item/BlockItem.java place | #92 | done | #894, #1002 | game::place::tests::what_vanilla_refuses_places_nothing_and_resends_the_blocks, game::place::tests::a_spectator_does_not_stand_in_the_way, plants_are_placed_as_vanilla_places_them, `game::place::tests::creatures_falling_blocks_and_lit_tnt_stand_in_the_way_and_nothing_else` |
| ITM-0445 | Edible block item consumed if placement fails | world/item/BlockItem.java useOn | #92 | todo | | |
| ITM-0446 | Application of state properties (block_state) after placement | world/item/BlockItem.java updateBlockStateFromTag | #92 | todo | | |
| ITM-0447 | block_entity_data applied only if the type is identical; types reserved for operators | world/item/BlockItem.java updateCustomBlockEntityTag | #92 | wip | | `game::place::data_tests::a_spawner_takes_the_data_of_an_operator_in_creative_alone`, `game::place::data_tests::data_of_another_type_is_left_and_data_not_read_keeps_the_item` (lacks: the data of some block entities is not read; spawn eggs and `entity_data` are apart) |
| ITM-0448 | Destruction of a container item (shulker box) on the ground: contents ejected | world/item/BlockItem.java onDestroyed | #92 | done | #1103 | `game::item_harm::tests::a_shulker_box_lets_its_stacks_out_when_it_burns_up` |
| ITM-0449 | placed_block advancement trigger on placement | world/item/BlockItem.java place | #93 | todo | | |
| ITM-0450 | Boat placement by ray (fluids included), refused if player is in an entity box or collision | world/item/BoatItem.java use | #93 | wip | | `game::boats::tests::a_boat_is_not_set_into_another_nor_from_within_one` (missing: chest boats, flowing water is not aimed at) |
| ITM-0451 | Bone meal on crop: consumed even if growth fails by chance | world/item/BoneMealItem.java growCrop | #93 | done | #766 | `game::place::tests::bone_meal_grows_a_tree_nearly_half_the_time_and_is_spent`, `game::place::tests::bone_meal_grows_a_crop_and_is_spent` |
| ITM-0452 | Bone meal underwater: seagrass and corals in warm biomes over 128 attempts | world/item/BoneMealItem.java growWaterPlant | #93 | todo | | |
| ITM-0453 | Glass bottle: pick up dragon's breath from a cloud (radius reduced by 0.5) or water from a source | world/item/BottleItem.java use | #93 | wip | #894 | (missing: no dragon's breath) |
| ITM-0454 | Bow: power (t²+2t)/3 capped at 1, minimum 0.1, critical at full charge | world/item/BowItem.java releaseUsing | #93 | done | | `arrow::tests::the_draw_and_the_turn_are_vanillas` |
| ITM-0455 | Ammunition choice: off hand before main hand | world/item/ProjectileWeaponItem.java getHeldProjectile | #96 | done | | `game::arrows::tests::the_other_hand_is_taken_from_first_and_its_spectral_arrow_flies_as_one` |
| ITM-0456 | Multiple projectiles fanned out according to the enchantment | world/item/ProjectileWeaponItem.java shoot | #147 | wip | #1058 | `game::crossbow::tests::multishot_loads_three_for_one_arrow_and_spreads_them` (lacks: a bow does not read projectile_count) |
| ITM-0457 | Infinite ammunition: intangible projectile that cannot be picked up | world/item/ProjectileWeaponItem.java useAmmo | #96 | done | | `game::arrows::tests::without_arrows_only_creative_draws_and_nothing_is_to_be_had_back` |
| ITM-0458 | Projectile count and weapon wear per projectile | world/item/ProjectileWeaponItem.java draw | #96 | done | #1058 | `multishot_loads_three_for_one_arrow_and_spreads_them` |
| ITM-0459 | Crossbow: 1.25 s charge (reduced by enchantment), storage in charged_projectiles | world/item/CrossbowItem.java onUseTick | #147 | done | | `game::crossbow::tests::a_crossbow_loads_one_arrow_and_shoots_it_at_the_next_use`, `game::crossbow::tests::quick_charge_shortens_the_draw_and_has_its_own_sound` |
| ITM-0460 | Crossbow shot: power 3.15 (arrow) or 1.6 (rocket), wear 3 for a rocket | world/item/CrossbowItem.java performShooting | #93 | done | #1156, #824 | `a_crossbow_loads_one_arrow_and_shoots_it_at_the_next_use`, `multishot_loads_three_for_one_arrow_and_spreads_them`, `game::crossbow::tests::a_rocket_of_a_hand_is_loaded_and_flies_at_1_6`, `game::crossbow::tests::multishot_shoots_three_rockets_and_each_wears_the_crossbow` |
| ITM-0461 | Loading sounds at 20% and 50%, random pitch per projectile | world/item/CrossbowItem.java onUseTick | #93 | done | | `game::crossbow::tests::a_crossbow_loads_one_arrow_and_shoots_it_at_the_next_use`, `game::crossbow::tests::quick_charge_shortens_the_draw_and_has_its_own_sound` |
| ITM-0462 | Brush: a stroke every 10 ticks on a suspicious block, one wear when it is brushed clean | world/item/BrushItem.java onUseTick | #93 | done | #1136 | game::brushing::tests::ten_strokes_free_what_is_inside |
| ITM-0463 | Bucket: pick up a source fluid or a BucketPickup block, with stack conversion | world/item/BucketItem.java use | #93 | done | #562 | `game::buckets::tests::one_bucket_of_a_stack_is_filled_and_goes_elsewhere`, `fluid::tests::buckets_pour_and_take_as_vanillas`, `raycast::tests::lines_meet_what_vanillas_meet` |
| ITM-0464 | Bucket: empty into a containing or replaceable block, otherwise the adjacent face | world/item/BucketItem.java emptyContents | #93 | done | #562 | `fluid::tests::buckets_pour_and_take_as_vanillas`, `game::buckets::tests::a_sneaking_player_pours_beside_the_block_rather_than_into_it` |
| ITM-0465 | Water evaporated according to the water_evaporates environment attribute | world/item/BucketItem.java emptyContents | #93 | done | #562, #1027 | `game::buckets::tests::water_evaporates_where_the_dimension_says`, `game::breaking::tests::silk_touch_creative_and_the_nether_leave_no_water` |
| ITM-0466 | Bucket with a creature: releases the entity with the bucket data | world/item/MobBucketItem.java spawn | #96 | todo | | |
| ITM-0467 | Bundle: insertion and removal by left/right click in the inventory | world/item/BundleItem.java overrideStackedOnOther | #93 | todo | | |
| ITM-0468 | Bundle: selection of an element to remove | world/item/BundleItem.java toggleSelectedItem | #93 | todo | | |
| ITM-0469 | Bundle: held emptying (first item, then every 2 ticks after 10 ticks, 200 max) | world/item/BundleItem.java onUseTick | #93 | todo | | |
| ITM-0470 | Bundle destroyed on the ground: contents ejected | world/item/BundleItem.java onDestroyed | #93 | wip |  | (lacks: the contents spill, but no test with a bundle) |
| ITM-0471 | Compass magnetized on a lodestone, tracking refreshed every tick | world/item/CompassItem.java useOn | #93 | done | | `game::lodestone::tests` |
| ITM-0472 | Cushion placement: top face, special collision shape, no duplicate | world/item/CushionItem.java useOn | #93 | todo | | |
| ITM-0473 | Debug stick: change or choose the property, reserved for creative operators | world/item/DebugStickItem.java handleInteraction | #93 | todo | | |
| ITM-0474 | Dye and ink sacs change a sign's text (color, glow) | world/item/DyeItem.java tryApplyToSign | #93 | done | #866 | game::signs::tests::dyes_ink_and_wax_change_a_sign_and_are_used_up |
| ITM-0475 | Wax: copper blocks and signs frozen, double chests synchronized | world/item/HoneycombItem.java useOn | #94 | done | #866, #1019, #903 | `game::transform::tests`, `game::transform::tests::honeycomb_waxes_both_halves_from_either`, `game::signs::tests::dyes_ink_and_wax_change_a_sign_and_are_used_up` |
| ITM-0476 | Empty map: creation of a filled map centered on the player | world/item/EmptyMapItem.java use | #93 | done | #873 | `game::maps::tests::an_empty_map_becomes_a_filled_one`, `game::maps::tests::the_new_map_goes_where_there_is_room` |
| ITM-0477 | Update of the held map: column sweep, terrain, water depth, ceiling | world/item/MapItem.java update | #95 | wip | #859, #873 | map::tests::maps_are_drawn_as_vanilla_draws_them (missing: the ceiling is always passed as absent) |
| ITM-0478 | Map enlargement and locking applied after crafting | world/item/MapItem.java onCraftedPostProcess | #95 | done | #1108, #905 | `game::window::tests::a_map_extended_at_the_table_gets_its_own_id_when_taken`, `game::window::cartography_tests::a_pane_gives_a_locked_copy_which_nothing_more_is_done_to`, `game::window::cartography_tests::paper_gives_a_blank_map_twice_as_wide` |
| ITM-0479 | Click on a banner: adding or removing a marker on the map | world/item/MapItem.java useOn | #95 | wip | #873 | (missing: no banner marker) |
| ITM-0480 | Explorer map: preview of biome outlines | world/item/MapItem.java renderBiomePreviewMap | #95 | done | #932 | `a_wet_pixel_is_drawn_by_how_much_water_is_around_it`, `an_exploration_map_looks_within_its_radius_and_draws_its_surroundings` |
| ITM-0481 | End crystal on obsidian or bedrock, triggers the dragon's respawn | world/item/EndCrystalItem.java useOn | #93 | todo | | |
| ITM-0482 | Eye of ender: filling the frame and opening the portal when the ring is complete | world/item/EnderEyeItem.java useOn | #93 | done | #1237 | `game::end_frame::tests::the_twelfth_eye_opens_the_portal_for_all_to_hear` |
| ITM-0483 | Eye of ender thrown toward the nearest stronghold (radius 100) | world/item/EnderEyeItem.java use | #94 | todo | | |
| ITM-0484 | Ender pearl throw (speed 1.5) | world/item/EnderpearlItem.java use | #94 | done | | `game::thrown::tests::a_pearl_brings_its_thrower_where_it_fell_and_hurts_them` |
| ITM-0485 | Snowball throw | world/item/SnowballItem.java use | #96 | done | | `game::thrown::tests::a_snowball_is_thrown_from_below_the_eyes_with_its_sound_and_one_is_spent` |
| ITM-0486 | Egg throw | world/item/EggItem.java use | #93 | done | #849 | game::thrown::tests::every_egg_is_thrown_and_looks_as_itself |
| ITM-0487 | Ice ball throw | world/item/IceBallItem.java use | #94 | todo | | |
| ITM-0488 | Wind charge throw by player and dispenser | world/item/WindChargeItem.java use | #96 | done | #1200, #1214 | `game::wind::tests::a_charge_thrown_flies_straight_and_cools_the_hand_down`, `game::wind::tests::a_dispenser_and_an_ominous_spawner_let_charges_go` |
| ITM-0489 | Bottle o' enchanting throw (angle -20°, speed 0.7) | world/item/ExperienceBottleItem.java use | #94 | done | | `game::thrown::tests::a_bottle_of_experience_breaks_into_orbs` |
| ITM-0490 | Splash potion throw | world/item/SplashPotionItem.java use | #96 | done | | `game::thrown::splash::tests::a_thrown_potion_is_raised_slow_and_heavy` |
| ITM-0491 | Lingering potion throw (cloud) | world/item/LingeringPotionItem.java createPotion | #95 | done | | `game::cloud::tests::a_cloud_is_left_with_the_numbers_of_a_lingering_potion` |
| ITM-0492 | Fire charge: lights campfires and candles or places fire | world/item/FireChargeItem.java useOn | #94 | done | #682 | game::ignite::tests::candles_and_campfires_light_out_of_water |
| ITM-0493 | Flint and steel: lights fire/campfire/candle with wear | world/item/FlintAndSteelItem.java useOn | #94 | done | #682 | game::ignite::tests::a_fire_is_lit_on_a_block_and_goes_on |
| ITM-0494 | Rocket while gliding: propulsion and breaking of leashes | world/item/FireworkRocketItem.java use | #94 | wip | #1181 | `game::gliding::tests::a_rocket_used_in_a_glide_pushes_and_stays_with_the_glider` (lacks: there are no leashes to break) |
| ITM-0495 | Rocket fired on the ground from a face | world/item/FireworkRocketItem.java useOn | #94 | done | #1135 | `game::rockets::tests::a_rocket_used_on_a_block_leaves_from_the_face_and_one_is_spent` |
| ITM-0496 | Fishing rod: cast with luck and speed bonus, reel in with variable wear | world/item/FishingRodItem.java use | #94 | done | #1124, #1142 | `game::fishing::tests::a_rod_casts_and_reels_in`, `game::fishing::tests::reeled_off_the_ground_the_rod_wears_by_two`, `game::fishing::tests::lure_and_luck_of_the_sea_are_read_from_the_rod` |
| ITM-0497 | Carrot on a stick: mount boost with wear then turns back into a rod | world/item/FoodOnAStickItem.java use | #94 | todo | | |
| ITM-0498 | Spawn egg on a spawner: type or data (operators), spawner gamerule | world/item/SpawnEggItem.java useOn | #96 | done | #1097 | `an_operators_egg_gives_a_spawner_its_data`, `a_spawner_which_does_not_work_takes_no_egg` |
| ITM-0499 | Egg on liquid and on a parent entity (baby) | world/item/SpawnEggItem.java spawnOffspringFromSpawnEgg | #96 | done | | `an_egg_aimed_at_water_or_lava_spawns_in_it` |
| ITM-0500 | Game master blocks placeable only with permission | world/item/GameMasterBlockItem.java getPlacementState | #94 | todo | | |
| ITM-0501 | Item frames and paintings: vertical placement forbidden, choice of painting variant | world/item/HangingEntityItem.java useOn | #94 | done | #1199, #1184 | `game::frames::painting_tests::a_painting_hangs_on_walls_alone_and_wants_all_of_them_solid`, `game::frames::painting_tests::one_of_the_largest_which_fit_is_hung_and_announced`, `game::frames::tests::a_frame_hangs_on_each_face_and_is_announced_by_its_cell` |
| ITM-0502 | Lead: attach held mobs to a fence (knot) | world/item/LeadItem.java bindPlayerMobs | #95 | todo | | |
| ITM-0503 | Name tag: renames an entity and makes it persistent | world/item/NameTagItem.java interactLivingEntity | #96 | todo | | |
| ITM-0504 | Minecart placed on a rail, refused if collision (experimental movement) | world/item/MinecartItem.java useOn | #96 | todo | | |
| ITM-0505 | Scaffolding: extension in the targeted direction, max distance 7 | world/item/ScaffoldingBlockItem.java updatePlacementContext | #96 | wip | #1102 | `game::place::scaffolding_tests` (missing: a click from inside the block while sneaking, the message at the build limit) |
| ITM-0506 | Blocks placed on water (lily pad) by aiming at the source | world/item/PlaceOnFluidBlockItem.java use | #96 | done | #988 | `game::place::water_plant_tests`, `game::place::water_plant_tests::a_use_aimed_at_a_source_lays_it_on_the_water`, `game::place::water_plant_tests::water_out_of_reach_takes_none_and_creative_reaches_further` |
| ITM-0507 | Powder snow bucket: places a block and returns the bucket | world/item/SolidBucketItem.java useOn | #96 | done | | `game::snacks::tests`, `game::dispensers::tool_tests` |
| ITM-0508 | Shears: stop plant growth | world/item/ShearsItem.java useOn | #96 | todo | | |
| ITM-0509 | Shears: special mining speeds and wear except on fire | world/item/ShearsItem.java createToolProperties | #96 | done |  | `game::drops::tests::shears_wear_on_every_block_but_fire`, `tool::every_item_mines_every_block_as_fast_as_vanilla_says` |
| ITM-0510 | Water potion on dirt: turns it into mud | world/item/PotionItem.java useOn | #176 | done | #1036 | `water_from_any_potion_bottle_makes_mud_and_leaves_what_it_leaves` |
| ITM-0511 | Trident: throw after 10 ticks, refused if about to break | world/item/TridentItem.java releaseUsing | #96 | done | #941 | game::arrows::tests::a_trident_let_go_after_ten_ticks_is_thrown_worn_by_one, game::arrows::tests::a_trident_about_to_break_or_with_riptide_is_not_drawn |
| ITM-0512 | Riptide: propulsion and spin attack, only in water or rain | world/item/TridentItem.java releaseUsing | #96 | done | #976 | `game::arrows::tests::riptide_throws_the_wet_player_and_keeps_the_trident` |
| ITM-0513 | Mace smash attack: damage by fall steps, cancellation of fall damage | world/item/MaceItem.java getAttackDamageBonus | #95 | done | | `game::combat::tests::mace::a_fall_adds_to_the_damage_less_and_less` |
| ITM-0514 | Mace knockback wave (radius 3.5) and particles | world/item/MaceItem.java knockback | #95 | done | | `game::combat::tests::mace::those_around_the_target_are_pushed` |
| ITM-0515 | Goat horn: sound with variable range and cooldown according to the instrument | world/item/InstrumentItem.java use | #94 | todo | | |
| ITM-0516 | Knowledge book: unlocks the listed recipes | world/item/KnowledgeBookItem.java use | #95 | todo | | |
| ITM-0517 | Spyglass: max use 1200 ticks | world/item/SpyglassItem.java getUseDuration | #96 | todo | | |
| ITM-0518 | Opening of the book screen by the server | world/item/WritableBookItem.java use | #96 | todo | | |
| ITM-0519 | can_break/can_place_on predicates with block entity NBT and cache of the last tested block | world/item/AdventureModePredicate.java test | #92 | wip |  | `game::breaking::tests::can_break_reads_the_state_and_refuses_data_predicates` (lacks: can_place_on, block entity data, the cache of the last block) |
| ITM-0520 | Filling a container: stack converted, surplus into the inventory or dropped, creative without duplicate | world/item/ItemUtils.java createFilledResult | #95 | done |  | `game::buckets::tests::one_bucket_of_a_stack_is_filled_and_goes_elsewhere`, `game::buckets::tests::a_creative_player_keeps_his_bucket_and_gets_a_full_one_once` |
| ITM-0521 | Jukebox playback: song duration, event every 20 ticks, automatic stop | world/item/JukeboxSongPlayer.java tick | #95 | done | #1157 | game::jukebox::tests::a_song_stops_a_second_after_its_end_and_the_disc_stays, notes_rise_every_second |
| ITM-0522 | Min/max attack reach per weapon, creative and mob variants, hitbox margin | world/item/component/AttackRange.java isInRange | #96 | wip | | `game::combat::tests::the_reach_is_that_of_the_attribute_with_three_blocks_of_leeway` (missing: creatures do not read their variant of the range) |
| ITM-0523 | Blocking: reduction according to horizontal angle and damage type (base + factor) | world/item/component/BlocksAttacks.java resolveBlockedDamage | #97 | done | | `game::combat::tests::shield::a_shield_stops_nothing_from_behind_or_before_its_delay` |
| ITM-0524 | Blocking active after a delay (block_delay_seconds) | world/item/component/BlocksAttacks.java blockDelayTicks | #97 | done | | `game::combat::tests::shield::a_shield_stops_nothing_from_behind_or_before_its_delay` |
| ITM-0525 | Blocking disabled (axe): cooldown and end of use | world/item/component/BlocksAttacks.java disable | #97 | done | | `game::combat::tests::shield::an_axe_brings_the_shield_down_for_five_seconds` |
| ITM-0526 | Shield wear beyond a damage threshold | world/item/component/BlocksAttacks.java hurtBlockingItem | #97 | done | | `game::combat::tests::shield::the_cooldown_of_a_hit_blocked_pushes_neither_side` |
| ITM-0527 | Weight of a bundle: 1/max size, nested bundle +1/16, full beehive = full | world/item/component/BundleContents.java getWeight | #97 | todo | | |
| ITM-0528 | Insertion into a bundle: merge and placement at the head, weight capacity of 1 | world/item/component/BundleContents.java tryInsert | #97 | todo | | |
| ITM-0529 | Consumption: configurable duration, instant if 0, refused if hunger is full | world/item/component/Consumable.java startConsuming | #97 | done | #515 | `game::eating::tests::each_consumable_is_eaten_as_vanilla_does`, `game::eating::tests::a_meal_of_no_time_is_over_with_its_packet`, `game::eating::tests::the_components_of_a_stack_replace_those_of_its_item`, `game::eating::tests::a_full_player_eats_only_what_can_always_be` |
| ITM-0530 | Consumption particles and sounds every 4 ticks after 22% of the duration | world/item/component/Consumable.java shouldEmitParticlesAndSounds | #97 | done |  | `game::eating::tests::each_consumable_is_eaten_as_vanilla_does` |
| ITM-0531 | End of consumption: statistic, criterion, component listeners then effects | world/item/component/Consumable.java onConsume | #97 | wip |  | `game::eating::tests::food_and_drinks_give_their_effects` (lacks: no statistic nor criterion) |
| ITM-0532 | Suspicious stew: effects applied on consumption (160 ticks by default) | world/item/component/SuspiciousStewEffects.java onConsume | #98 | done |  | `game::eating::tests::potions::a_suspicious_stew_gives_its_effects` |
| ITM-0533 | Death protection (totem): effects applied, regeneration, absorption, fire resistance | world/item/component/DeathProtection.java applyEffects | #97 | todo | | |
| ITM-0534 | Consume effect: application of effects with probability | world/item/consume_effects/ApplyStatusEffectsConsumeEffect.java apply | #98 | done |  | `game::eating::tests::food_and_drinks_give_their_effects`, `game::eating::tests::the_steps_of_a_stack_run_in_order` |
| ITM-0535 | Consume effect: removal of listed effects (milk, honey) | world/item/consume_effects/RemoveStatusEffectsConsumeEffect.java apply | #99 | done |  | `game::eating::tests::milk_clears_every_effect_and_honey_only_poison` |
| ITM-0536 | Consume effect: removal of all effects | world/item/consume_effects/ClearAllStatusEffectsConsumeEffect.java apply | #98 | done |  | `game::eating::tests::milk_clears_every_effect_and_honey_only_poison` |
| ITM-0537 | Random teleport (chorus): 16 attempts, mount dismount, blocks forbidden by tag | world/item/consume_effects/TeleportRandomlyConsumeEffect.java apply | #99 | todo | | |
| ITM-0538 | Kinetic weapon (spear): speed and duration conditions for damage, knockback, dismounting | world/item/component/KineticWeapon.java damageEntities | #98 | done | | `game::combat::tests::charge::a_charge_waits_for_its_delay_and_ends_after_its_longest` |
| ITM-0539 | Recontact delay per target and multiplier on relative velocity | world/item/component/KineticWeapon.java damageEntities | #98 | done | | `game::combat::tests::charge::a_target_is_met_again_only_after_the_contact_cooldown` |
| ITM-0540 | Piercing attack: hits all entities along the aim within reach | world/item/component/PiercingWeapon.java attack | #98 | done | | `game::combat::tests::a_spear_jabs_through_everyone_in_line`, `game::combat::tests::a_wall_stops_a_jab` |
| ITM-0541 | Magnetized compass loses its target if the lodestone is destroyed | world/item/component/LodestoneTracker.java tick | #98 | done | | `game::lodestone::tests::it_forgets_a_lodestone_which_is_gone` |
| ITM-0542 | Tool rules: first matching rule for speed and drops | world/item/component/Tool.java getMiningSpeed | #98 | done |  | `tool::every_item_mines_every_block_as_fast_as_vanilla_says`, `tool::a_tool_component_of_the_stack_replaces_that_of_the_item` |
| ITM-0543 | Remainder after use given only if the stack decreased and outside creative | world/item/component/UseRemainder.java convertIntoRemainder | #98 | done |  | `game::eating::tests::the_remainder_of_one_of_a_stack_goes_elsewhere_or_falls`, `game::eating::tests::creative_eats_and_keeps_the_stack` |
| ITM-0544 | Resolution of the components of a signed book on first opening, max page 32767 | world/item/component/WrittenBookContent.java resolveForItem | #98 | todo | | |
| ITM-0545 | Book copying: generation +1, max 3 | world/item/component/WrittenBookContent.java craftCopy | #98 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0546 | Player head profile resolved asynchronously by name or UUID | world/item/component/ResolvableProfile.java resolveProfile | #98 | todo | | |
| ITM-0547 | Data-driven enchantment effects, iterated over compatible slots | world/item/enchantment/EnchantmentHelper.java runIterationOnItem | #147 | wip |  | `game::damage::tests::enchantments_protect_from_what_their_definition_says`, `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` (lacks: only some effect components iterate the equipment) |
| ITM-0548 | Modification of wear by enchantment (unbreaking) | world/item/enchantment/EnchantmentHelper.java processDurabilityChange | #147 | done | | `game::wear::tests::armor_wears_as_in_vanilla` |
| ITM-0549 | Modification of consumed ammunition (infinity) | world/item/enchantment/EnchantmentHelper.java processAmmoUse | #147 | done | | `game::arrows::tests::infinity_keeps_the_arrow` |
| ITM-0550 | Modification of block and mob XP by enchantment | world/item/enchantment/EnchantmentHelper.java processBlockExperience | #148 | todo | | |
| ITM-0551 | Damage immunity and protection by enchantment | world/item/enchantment/EnchantmentHelper.java getDamageProtection | #148 | wip | #894 | game::damage::tests::enchantments_protect_from_what_their_definition_says, game::hazards::tests::frost_walker_spares_from_magma_and_campfires_but_not_from_fire (missing: creatures wear nothing, so it protects players alone) |
| ITM-0552 | Damage, knockback, armor effectiveness and fall damage modifiers | world/item/enchantment/EnchantmentHelper.java modifyDamage | #148 | done | #1031 | `game::combat::tests::sharpness_adds_to_a_blow_and_shows_its_stars`, `game::combat::tests::the_push_of_knockback_is_half_of_its_amount`, `game::combat::tests::what_smite_and_density_add` |
| ITM-0553 | Post-attack effects on the victim and attacker side | world/item/enchantment/EnchantmentHelper.java doPostAttackEffectsWithItemSourceOnBreak | #148 | wip | #1031 | `game::combat::tests::knockback_and_fire_aspect_act_on_who_is_struck` (lacks: the victim's enchantments (thorns) do not act) |
| ITM-0554 | Effects triggered on position change and stopped when the equipment changes | world/item/enchantment/EnchantmentHelper.java runLocationChangedEffects | #148 | todo | | |
| ITM-0555 | Periodic enchantment effects on each tick | world/item/enchantment/EnchantmentHelper.java tickEffects | #148 | todo | | |
| ITM-0556 | Modification of the equipment drop chance | world/item/enchantment/EnchantmentHelper.java processEquipmentDropChance | #148 | todo | | |
| ITM-0557 | Attribute modifiers from enchantments | world/item/enchantment/EnchantmentHelper.java forEachModifier | #148 | done | | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` |
| ITM-0558 | Repair with XP (Mending): conversion of XP into durability | world/item/enchantment/EnchantmentHelper.java modifyDurabilityToRepairFromXp | #148 | done | #572 | mending_shares_the_points_left_among_the_damaged |
| ITM-0559 | Enchantment cost according to bookshelves (max 15) and slot | world/item/enchantment/EnchantmentHelper.java getEnchantmentCost | #148 | done | #851 | `inventory::menu::enchanting::every_offer_is_what_vanillas_classes_compute`, `game::window::enchanting_tests::bookshelves_two_blocks_away_count_unless_something_is_between` |
| ITM-0560 | Enchantment draw: enchantability bonus, ±15% variation, weight, compatibility, rerolls | world/item/enchantment/EnchantmentHelper.java selectEnchantment | #148 | done | #851, #901 | `inventory::menu::enchanting::every_offer_is_what_vanillas_classes_compute`, `loot::fill_tests::whatever_is_enchanted_with_levels_gets_what_vanilla_gives_it` |
| ITM-0561 | Enchanted book: enchantments stored separately from active ones | world/item/enchantment/EnchantmentHelper.java getComponentType | #148 | done | #851 | `game::window::enchanting_tests::a_book_becomes_an_enchanted_book` |
| ITM-0562 | Mob enchantments by provider according to difficulty | world/item/enchantment/EnchantmentHelper.java enchantItemFromProvider | #148 | todo | | |
| ITM-0563 | Recipe display ids and groups for the book | world/item/crafting/RecipeManager.java unpackRecipeInfo | #99 | done | #1000 | `recipe_book::tests::a_shapeless_recipe_of_a_tag_is_written_as_vanilla_writes_it`, `recipe_book::tests::a_smelting_recipe_has_its_time_and_experience` |
| ITM-0564 | Recipe lookup with a cache of the last one used | world/item/crafting/RecipeManager.java getRecipeFor | #99 | wip |  | `crafting::tests::every_vanilla_recipe_is_found_from_its_ingredients` (lacks: no cache of the last recipe used) |
| ITM-0565 | Shaped recipe: trimmed pattern, mirrored test, exact size match | world/item/crafting/ShapedRecipePattern.java matches | #99 | done |  | `crafting::tests::a_shape_is_trimmed_mirrored_and_keeps_its_holes`, `crafting::tests::every_vanilla_recipe_is_found_from_its_ingredients` |
| ITM-0566 | Shapeless recipe: exact number of ingredients | world/item/crafting/ShapelessRecipe.java matches | #99 | done |  | `crafting::tests::shapeless_gives_each_ingredient_its_own_stack`, `crafting::tests::overlapping_ingredients_are_reassigned` |
| ITM-0567 | Repair by combination: durabilities + 5%, only curses kept | world/item/crafting/RepairItemRecipe.java assemble | #99 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0568 | Signed book copying: allowed generations, original kept | world/item/crafting/BookCloningRecipe.java getRemainingItems | #99 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0569 | Map extension up to scale 4 | world/item/crafting/MapExtendingRecipe.java matches | #99 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0570 | Armor dyeing: color mixing | world/item/crafting/DyeRecipe.java assemble | #99 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0571 | Rocket: 1 to 3 gunpowder (duration) plus stars | world/item/crafting/FireworkRocketRecipe.java assemble | #99 | done | #1122 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0572 | Firework star: shape, colors, trail, twinkle | world/item/crafting/FireworkStarRecipe.java assemble | #99 | done | #1122 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0573 | Star: fade colors added | world/item/crafting/FireworkStarFadeRecipe.java assemble | #99 | done | #1122 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0574 | Decorated pot from 4 sherds in a cross | world/item/crafting/DecoratedPotRecipe.java assemble | #99 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0575 | Shield decorated with a banner (shield without pattern) | world/item/crafting/ShieldDecorationRecipe.java assemble | #99 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0576 | Banner duplication (max 6 patterns, same color) | world/item/crafting/BannerDuplicateRecipe.java matches | #99 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0577 | Tipped arrows from a potion surrounded by 8 items | world/item/crafting/ImbueRecipe.java assemble | #99 | done | | `crafting::tests::arrows_around_a_lingering_potion_take_its_potion` |
| ITM-0578 | Transmutation keeping components, variable material count | world/item/crafting/TransmuteRecipe.java matches | #99 | done |  | `crafting::tests::a_transmutation_keeps_the_components_of_its_input`, `crafting::tests::a_transmutation_needs_its_material` |
| ITM-0579 | Armor trim at the smithing table, refused if identical | world/item/crafting/SmithingTrimRecipe.java applyTrim | #99 | done | #760 | `inventory::menu::smithing::tests::every_result_is_what_vanilla_assembles`, `game::window::smithing_tests::a_trim_is_made_once_and_the_same_one_is_an_error` |
| ITM-0580 | Netherite upgrade keeping components | world/item/crafting/SmithingTransformRecipe.java assemble | #99 | done | #760 | `inventory::menu::smithing::tests::every_result_is_what_vanilla_assembles` |
| ITM-0581 | Trade price: demand × multiplier plus special price, clamped to the stack | world/item/trading/MerchantOffer.java getModifiedCostCount | #99 | done | #1197 | `loot::trade::tests::demand_and_special_price_change_what_is_asked` |
| ITM-0582 | Demand update on restocking | world/item/trading/MerchantOffer.java updateDemand | #99 | todo | | |
| ITM-0583 | Offer exhausted after max_uses, satisfied by two costs | world/item/trading/MerchantOffer.java satisfiedBy | #99 | done | #1197 | `loot::trade::tests::a_price_with_components_takes_the_item_which_has_them`, `game::window::trading_tests::a_click_opens_the_window_and_sends_the_offers` |
| ITM-0584 | Equipping by right click with swap (refused by curse of binding) | world/item/equipment/Equippable.java swapWithEquipmentSlot | #99 | done | | `game::equipping::tests::a_right_click_puts_on_and_changes_places_with_what_is_worn`, `game::equipping::tests::one_item_of_a_stack_is_put_on_and_what_was_there_goes_to_the_bag`, `game::equipping::tests::the_curse_of_binding_and_the_same_item_refuse_the_swap` |
| ITM-0585 | Equipping an entity by interaction (saddle, armor) | world/item/equipment/Equippable.java equipOnTarget | #99 | todo | | |
| ITM-0586 | Potion color: amplifier-weighted average of visible effects | world/item/alchemy/PotionContents.java getColorOptional | #96 | wip | #869 | `game::arrows::tests::a_custom_potion_has_its_colour` (lacks: no test of the amplifier-weighted average, only that a colour is set) |
| ITM-0587 | Potion effects on consumption with duration factor | world/item/alchemy/PotionContents.java applyToLivingEntity | #96 | done |  | `game::eating::tests::potions::custom_effects_follow_those_of_the_potion_and_durations_are_scaled`, `game::eating::tests::potions::a_potion_gives_its_effects_and_leaves_its_bottle` |
| ITM-0588 | Binomial removal: unit draws, normal approximation if n>128 and n·p and n·(1-p) ≥ 20 | world/item/enchantment/effects/RemoveBinomial.java process | #149 | wip |  | `game::wear::tests::armor_wears_as_in_vanilla` (lacks: no test of the normal approximation above 128) |
| ITM-0589 | Enchantment effect: randomly drawn status effect, bounded random duration and amplifier | world/item/enchantment/effects/ApplyMobEffect.java apply | #148 | done | #1101 | `game::combat::tests::bane_of_arthropods_slows_what_it_strikes`, `game::combat::tests::the_slowness_of_bane_lasts_between_its_bounds` |
| ITM-0590 | Impulse according to the look, velocity sent to the player, 10-tick anti-cheat grace period | world/item/enchantment/effects/ApplyEntityImpulse.java apply | #148 | todo | | |
| ITM-0591 | Enchantment effect adding exhaustion to players | world/item/enchantment/effects/ApplyExhaustion.java apply | #148 | todo | | |
| ITM-0592 | Enchantment effect wearing the item, only if it is damageable | world/item/enchantment/effects/ChangeItemDamage.java apply | #148 | todo | | |
| ITM-0593 | Enchantment effect: typed random damage attributed to the wearer | world/item/enchantment/effects/DamageEntity.java apply | #149 | todo | | |
| ITM-0594 | Enchantment explosion: radius, knockback, immune blocks, fire, block interaction, attribution to the wearer | world/item/enchantment/effects/ExplodeEffect.java apply | #149 | todo | | |
| ITM-0595 | Enchantment effect: setting on fire for a duration in seconds | world/item/enchantment/effects/Ignite.java apply | #149 | done | #1031 | `game::combat::tests::knockback_and_fire_aspect_act_on_who_is_struck` |
| ITM-0596 | Enchantment sound chosen by level, mute if the entity is silent | world/item/enchantment/effects/PlaySoundEffect.java apply | #149 | todo | | |
| ITM-0597 | Replacement of a block under a predicate with game event | world/item/enchantment/effects/ReplaceBlock.java apply | #149 | todo | | |
| ITM-0598 | Replacement of a disk of blocks (frost walker), blocked for mobs without mobGriefing | world/item/enchantment/effects/ReplaceDisk.java apply | #149 | todo | | |
| ITM-0599 | Function run by enchantment as gamemaster, at the entity, without output; missing function logged | world/item/enchantment/effects/RunFunction.java apply | #149 | todo | | |
| ITM-0600 | Modification of a block's state properties by enchantment | world/item/enchantment/effects/SetBlockProperties.java apply | #149 | todo | | |
| ITM-0601 | Enchantment particles: position (entity or box) and velocity tied to movement | world/item/enchantment/effects/SpawnParticlesEffect.java apply | #149 | todo | | |
| ITM-0602 | Summoning by enchantment within the world limits: lightning attributed to the player, optional team | world/item/enchantment/effects/SummonEntityEffect.java apply | #149 | wip | #999 | `game::bolts::tests::channeling_calls_a_bolt_on_who_is_hurt_under_the_sky_in_a_thunderstorm` (lacks: only the bolt of channeling, not read from summon_entity) |
| ITM-0603 | Transient enchantment attribute modifiers, ids suffixed by slot, removed on deactivation | world/item/enchantment/effects/EnchantmentAttributeEffect.java onChangedBlock | #149 | done |  | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla`, `game::damage::tests::worn_armor_protects_until_it_is_taken_off` |
| ITM-0604 | Predicate conditions per enchantment effect (damage, item, entity, location, hit block contexts) | world/item/enchantment/Enchantment.java damageContext | #147 | wip |  | `game::damage::tests::enchantments_protect_from_what_their_definition_says` (lacks: only the condition shapes of the effects which are read) |
| ITM-0605 | Location-bound effects: activated or deactivated when the condition or slot changes | world/item/enchantment/Enchantment.java runLocationChangedEffects | #147 | todo | | |
| ITM-0606 | Post-attack effects targeting attacker, direct entity or victim according to who carries the enchantment | world/item/enchantment/Enchantment.java doPostAttack | #147 | wip | #1031 | `game::combat::tests::knockback_and_fire_aspect_act_on_who_is_struck` (lacks: only the victim, for an attacking holder) |
| ITM-0607 | Enchantment name: curses in red, level hidden if max level 1 | world/item/enchantment/Enchantment.java getFullname | #147 | done | #850 | `game::commands::enchant::tests::a_curse_is_named_in_red_and_the_others_in_grey`, `game::commands::enchant::tests::an_enchantment_is_put_on_the_held_item` |
| ITM-0608 | Levels 0-255 capped; upgrade keeps the maximum, zero level removes | world/item/enchantment/ItemEnchantments.java upgrade | #148 | done | #829, #850 | `inventory::menu::anvil::every_result_is_what_vanillas_class_computes`, `game::commands::enchant::tests::a_level_above_255_is_not_written` |
| ITM-0609 | Enchantment tooltip order according to the tooltip_order tag | world/item/enchantment/ItemEnchantments.java addToTooltip | #148 | todo | | |
| ITM-0610 | Attack range: bounds 0-64, margin 0-1, mob factor 0-2, default taken from the interaction attribute | world/item/component/AttackRange.java defaultFor | #96 | wip | #764, #749 | `game::combat::tests::a_stored_reach_out_of_range_leaves_that_of_the_item`, `game::combat::tests::the_reach_is_that_of_the_attribute_with_three_blocks_of_leeway` (lacks: creatures do not read the mob factor) |
| ITM-0611 | Block state properties carried by the item: unknown properties or values ignored | world/item/component/BlockItemStateProperties.java apply | #97 | done | #1221 | `game::hives::tests::a_placed_hive_has_the_honey_and_the_bees_of_its_item` |
| ITM-0612 | Blocking: block sound with random pitch | world/item/component/BlocksAttacks.java onBlocked | #97 | done | | `game::combat::tests::shield::a_raised_shield_stops_a_hit_from_the_front` |
| ITM-0613 | Bundle: selection toggles, removal of the selected or first element | world/item/component/BundleContents.java removeOne | #97 | todo | | |
| ITM-0614 | Bundle: items forbidden in containers refused, excessive weight invalid | world/item/component/BundleContents.java canItemBeInBundle | #97 | todo | | |
| ITM-0615 | custom_data: NBT or SNBT, component removed if empty, partial comparison for predicates | world/item/component/CustomData.java update | #97 | wip |  | `game::commands::tests::a_given_value_stays_on_the_stack` (lacks: no partial comparison for predicates) |
| ITM-0616 | Item immune to the listed damage types (e.g. fire) | world/item/component/DamageResistant.java isResistantTo | #97 | done | #1103 | `game::item_harm::tests::netherite_does_not_burn_and_a_nether_star_does` |
| ITM-0617 | Debug stick: property remembered per block, unknown property rejected | world/item/component/DebugStickState.java withProperty | #97 | todo | | |
| ITM-0618 | Dye mixing: RGB average renormalized by the average intensity | world/item/component/DyedItemColor.java applyDyes | #97 | done | #1108 | `crafting::special::tests::each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves` |
| ITM-0619 | Rocket: flight duration as unsigned byte, 256 explosions max | world/item/component/Fireworks.java Fireworks | #97 | done | #1135 | `rocket::tests::the_flight_and_the_blasts_are_those_the_stack_says_and_bounded` |
| ITM-0620 | Rocket tooltip: consecutive identical stars grouped | world/item/component/Fireworks.java addToTooltip | #97 | todo | | |
| ITM-0621 | Attribute computation: add_value, multiplied_base, multiplied_total in list order | world/item/component/ItemAttributeModifiers.java compute | #97 | done |  | `game::damage::tests::equipment_gives_the_attributes_and_the_damage_of_vanilla` |
| ITM-0622 | Modifier display: default, hidden or replaced text | world/item/component/ItemAttributeModifiers.java forEach | #97 | todo | | |
| ITM-0623 | Item container: positions kept, index 0-255, empty end truncated; 5-line tooltip | world/item/component/ItemContainerContents.java fromItems | #97 | done |  | `game::drops::entity::tests::each_slot_of_a_container_holds_its_last_entry`, `container::tests::what_would_be_lost_is_not_taken`, `game::drops::entity::tests::a_shulker_box_keeps_what_it_holds` |
| ITM-0624 | Lore: 256 lines max, italic purple style by default | world/item/component/ItemLore.java ItemLore | #98 | todo | | |
| ITM-0625 | Worn item changing visibility to some mob types (factor 0-10) | world/item/component/MobVisibility.java MobVisibility | #98 | todo | | |
| ITM-0626 | Ominous bottle: omen of level 0-4 for 120000 ticks | world/item/component/OminousBottleAmplifier.java onConsume | #98 | done |  | `game::eating::tests::potions::an_ominous_bottle_gives_bad_omen` |
| ITM-0627 | Pierceable targets: living, non-invulnerable, excluding own mount and PvP-protected players | world/item/component/PiercingWeapon.java canHitEntity | #98 | done | | `game::combat::tests::a_jab_needs_a_charged_spear_and_pvp` |
| ITM-0628 | Kinetic weapon: 0.2 factor on mob speed thresholds, damage = attack + floor(relative velocity × multiplier) | world/item/component/KineticWeapon.java damageEntities | #98 | wip | | `game::combat::tests::charge::a_charge_hurts_by_the_speed_between_the_two` (missing: no creature charges) |
| ITM-0629 | Container with loot table and seed carried by the item, contents unknown before generation | world/item/component/SeededContainerLoot.java addToTooltip | #98 | done |  | `container::tests::a_loot_table_component_keeps_its_seed`, `container::tests::a_loot_table_not_rolled_leaves_nothing_to_read` |
| ITM-0630 | Tooltip can be hidden entirely or component by component | world/item/component/TooltipDisplay.java shows | #98 | todo | | |
| ITM-0631 | Entity or block entity data merged into the existing one (UUID kept, restoration on failure) | world/item/component/TypedEntityData.java loadInto | #98 | wip | #973 | `game::spawn_eggs::tests::what_the_egg_carries_is_given_to_the_creature` (lacks: no restoration on failure, spawned entities and spawners only) |
| ITM-0632 | Use cooldown in seconds with optional shared group | world/item/component/UseCooldown.java apply | #98 | wip |  | `game::eating::tests::a_cooldown_refuses_until_it_ends_and_says_so` (lacks: no test of a shared group) |
| ITM-0633 | Weapon: wear per attack and blocking disable duration | world/item/component/Weapon.java Weapon | #98 | done | | `game::combat::tests::shield::an_axe_brings_the_shield_down_for_five_seconds` |
| ITM-0634 | Title 32 characters max; resolved page too long or invalid: book marked resolved without change | world/item/component/WrittenBookContent.java resolveForItem | #98 | todo | | |
| ITM-0635 | Configurable swing animation (type, duration 6 ticks by default) | world/item/component/SwingAnimation.java SwingAnimation | #98 | done | #764 | `game::combat::tests::a_punch_swings_as_its_item_says` |
| ITM-0636 | custom_model_data: lists of floats, booleans, strings and colors kept as is | world/item/component/CustomModelData.java CustomModelData | #97 | done |  | `blazerod-protocol::tests::components::every_vector_reads_writes_and_rewrites_like_vanilla` |
| ITM-0637 | Item syntax id[component=snbt,!component] with components removed by ! | commands/arguments/item/ItemParser.java readComponents | #90 | wip | #580 | `values_are_read_as_vanilla_does`, `a_given_value_stays_on_the_stack` (missing: only some components can be written) |
| ITM-0638 | Repeated, unknown or transient component refused in item syntax | commands/arguments/item/ItemParser.java readComponentType | #76 | done |  | `command::item::items_are_read_and_completed_as_vanilla_does` |
| ITM-0639 | Component value decoded by its codec with a positioned error message | commands/arguments/item/ItemParser.java readComponent | #90 | wip |  | `command::item::values_are_read_as_vanilla_does`, `command::item::values_this_server_cannot_read_are_refused` (lacks: only some components are decoded) |
| ITM-0640 | Stack creation by command: refused beyond the max stack and strict validation | commands/arguments/item/ItemInput.java createItemStack | #90 | done |  | `game::commands::tests::give_refuses_what_it_cannot_give` |
| ITM-0641 | Item predicate grammar: id, #tag or *, conditions separated by , (and), \ | (or), ! (not) | commands/arguments/item/ComponentPredicateParser.java createGrammar | #90 | wip | #825 | `command::item::filters_of_items_are_read_and_completed_as_vanilla_does`, `command::item::a_filter_lets_through_what_it_names` (lacks: id, tag and * only, no conditions on components) |
| ITM-0642 | Condition component=value (equality), component alone (presence) or predicate~value | commands/arguments/item/ComponentPredicateParser.java createGrammar | #90 | todo | | |
| ITM-0643 | count pseudo-component and pseudo-predicate with range | commands/arguments/item/ItemPredicateArgument.java lookupComponentType | #90 | todo | | |
| ITM-0644 | ~ predicate on a component type without a dedicated predicate: existence test | commands/arguments/item/ItemPredicateArgument.java lookupPredicateType | #90 | todo | | |
| ITM-0645 | Eating plays the consumption sound then the burp at random volume and pitch | world/food/FoodProperties.java onConsume | #92 | done |  | `game::eating::tests::each_consumable_is_eaten_as_vanilla_does` |
| ITM-0646 | villager_food component: nutritional value for villagers | world/food/VillagerFood.java CODEC | #81 | todo | | |
