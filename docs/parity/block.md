# Parity: Blocks

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| BLK-0001 | Block `AirBlock`: air, void_air, cave_air | world/level/block/AirBlock.java | #55 | todo | | |
| BLK-0002 | Block `AmethystBlock`: amethyst_block | world/level/block/AmethystBlock.java | #55 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: no chime when a projectile hits it) |
| BLK-0003 | Block `AmethystClusterBlock`: amethyst_cluster, large_amethyst_bud, medium_amethyst_bud, small_amethyst_bud | world/level/block/AmethystClusterBlock.java | #55 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: no chime when a projectile hits it) |
| BLK-0004 | Block `AnvilBlock`: anvil, chipped_anvil, damaged_anvil | world/level/block/AnvilBlock.java | #55 | done | #947 | game::falling::tests |
| BLK-0005 | Block `AttachedStemBlock`: attached_pumpkin_stem, attached_melon_stem | world/level/block/AttachedStemBlock.java | #55 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0006 | Block `AzaleaBlock`: azalea, flowering_azalea | world/level/block/AzaleaBlock.java | #55 | done | #527, #766 | plants_hold_and_break_as_vanilla_says, bone_meal_grows_saplings_and_azaleas_as_vanilla_does |
| BLK-0007 | Block `BambooSaplingBlock`: bamboo_sapling | world/level/block/BambooSaplingBlock.java | #55 | done | #527, #894 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, growing_blocks_tick_at_random_as_vanilla_does, a_bamboo_sapling_and_stalk_follow_their_neighbours |
| BLK-0008 | Block `BambooStalkBlock`: bamboo | world/level/block/BambooStalkBlock.java | #55 | done | #527, #894 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, growing_blocks_tick_at_random_as_vanilla_does, a_bamboo_sapling_and_stalk_follow_their_neighbours |
| BLK-0009 | Block `BannerBlock`: white_banner, orange_banner, magenta_banner, light_blue_banner, yellow_banner, lime_banner (+10) | world/level/block/BannerBlock.java | #55 | done | #946 | game::place::banner_tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0010 | Block `BarrelBlock`: barrel | world/level/block/BarrelBlock.java | #55 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: piglins are not angered) |
| BLK-0011 | Block `BarrierBlock`: barrier | world/level/block/BarrierBlock.java | #55 | done | #900, #965 | every_block_item_is_placed_as_vanilla_places_it, game::buckets::tests::a_creative_player_alone_takes_the_water_of_a_barrier |
| BLK-0012 | Block `BaseCoralFanBlock`: dead_tube_coral_fan, dead_brain_coral_fan, dead_bubble_coral_fan, dead_fire_coral_fan, dead_horn_coral_fan | world/level/block/BaseCoralFanBlock.java | #55 | wip #1059 | #900 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0013 | Block `BaseCoralPlantBlock`: dead_tube_coral, dead_brain_coral, dead_bubble_coral, dead_fire_coral, dead_horn_coral | world/level/block/BaseCoralPlantBlock.java | #55 | wip #1059 | #900 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0014 | Block `BaseCoralWallFanBlock`: dead_tube_coral_wall_fan, dead_brain_coral_wall_fan, dead_bubble_coral_wall_fan, dead_fire_coral_wall_fan, dead_horn_coral_wall_fan | world/level/block/BaseCoralWallFanBlock.java | #55 | wip #1059 | #900 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0015 | Block `BeaconBlock`: beacon | world/level/block/BeaconBlock.java | #55 | done | #PRNUM | game::beacons::tests |
| BLK-0016 | Block `BedBlock`: white_bed, orange_bed, magenta_bed, light_blue_bed, yellow_bed, lime_bed (+10) | world/level/block/BedBlock.java | #55 | todo | | |
| BLK-0017 | Block `BeehiveBlock`: bee_nest, beehive | world/level/block/BeehiveBlock.java | #55 | todo | | |
| BLK-0018 | Block `BeetrootBlock`: beetroots | world/level/block/BeetrootBlock.java | #55 | wip | #527, #556 | plants_hold_and_break_as_vanilla_says, growing_blocks_tick_at_random_as_vanilla_does (missing: a ravager does not trample it) |
| BLK-0019 | Block `BellBlock`: bell | world/level/block/BellBlock.java | #55 | wip | #971 | `game::sound_blocks::tests` (missing: no wind charge rings it) |
| BLK-0020 | Block `BigDripleafBlock`: big_dripleaf | world/level/block/BigDripleafBlock.java | #56 | wip #988 | | `game::place::water_plant_tests` |
| BLK-0021 | Block `BigDripleafStemBlock`: big_dripleaf_stem | world/level/block/BigDripleafStemBlock.java | #56 | todo | | |
| BLK-0022 | Block `BlastFurnaceBlock`: blast_furnace | world/level/block/BlastFurnaceBlock.java | #56 | done | #551, #894 | a_furnace_smelts_where_it_stands, a_furnace_takes_and_gives_by_its_faces, a_broken_furnace_leaves_the_experience_it_owes |
| BLK-0023 | Block `Block`: stone, granite, polished_granite, diorite, polished_diorite, andesite (+182) | world/level/block/Block.java | #56 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: piglins are not angered by breaking the gold ones) |
| BLK-0024 | Block `BonemealableFeaturePlacerBlock`: moss_block, pale_moss_block | world/level/block/BonemealableFeaturePlacerBlock.java | #56 | todo | | |
| BLK-0025 | Block `BrewingStandBlock`: brewing_stand | world/level/block/BrewingStandBlock.java | #56 | done | #813 | `game::furnaces::brewing_tests::a_stand_brews_where_it_stands_and_shows_its_bottles` |
| BLK-0026 | Block `BrittleIceBlock`: brittle_ice | world/level/block/BrittleIceBlock.java | #56 | todo | | |
| BLK-0027 | Block `BrushableBlock`: suspicious_sand, suspicious_gravel | world/level/block/BrushableBlock.java | #56 | done | #1136 | game::brushing::tests, game::falling::tests::suspicious_blocks_fall_and_break_leaving_nothing |
| BLK-0028 | Block `BubbleColumnBlock`: bubble_column | world/level/block/BubbleColumnBlock.java | #56 | wip |  | `post_processing::tests::a_column_rises_when_water_comes_and_falls_with_its_floor` (missing: does not drag creatures or items) |
| BLK-0029 | Block `BuddingAmethystBlock`: budding_amethyst | world/level/block/BuddingAmethystBlock.java | #56 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: no chime when a projectile hits it) |
| BLK-0030 | Block `BushBlock`: bush, red_shrub | world/level/block/BushBlock.java | #56 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0031 | Block `ButtonBlock`: stone_button, oak_button, spruce_button, birch_button, jungle_button, acacia_button (+9) | world/level/block/ButtonBlock.java | #56 | wip | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it, `game::buttons::tests` (missing: a wind charge does not work it) |
| BLK-0032 | Block `CactusBlock`: cactus | world/level/block/CactusBlock.java | #56 | wip | #527, #556 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, growing_blocks_tick_at_random_as_vanilla_does (missing: dropped items are not destroyed) |
| BLK-0033 | Block `CactusFlowerBlock`: cactus_flower | world/level/block/CactusFlowerBlock.java | #56 | done | #527 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them |
| BLK-0034 | Block `CakeBlock`: cake | world/level/block/CakeBlock.java | #56 | done | #900 | `game::snacks::tests` |
| BLK-0035 | Block `CalibratedSculkSensorBlock`: calibrated_sculk_sensor | world/level/block/CalibratedSculkSensorBlock.java | #56 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: placed only: no vibrations) |
| BLK-0036 | Block `CampfireBlock`: campfire, soul_campfire | world/level/block/CampfireBlock.java | #56 | done | #962, #1040 | `game::hazards::tests::contact_with_a_block_hurts_by_its_damage`, `game::mobs::harm::tests::the_blocks_which_hurt_a_player_hurt_a_creature`, `game::campfires::tests` |
| BLK-0037 | Block `CandleBlock`: candle, white_candle, orange_candle, magenta_candle, light_blue_candle, yellow_candle (+11) | world/level/block/CandleBlock.java | #56 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0038 | Block `CandleCakeBlock`: candle_cake, white_candle_cake, orange_candle_cake, magenta_candle_cake, light_blue_candle_cake, yellow_candle_cake (+11) | world/level/block/CandleCakeBlock.java | #56 | done | #892 | `game::snacks::tests`, an_empty_hand_puts_a_candle_out |
| BLK-0039 | Block `CarpetBlock`: moss_carpet | world/level/block/CarpetBlock.java | #56 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0040 | Block `CarrotBlock`: carrots | world/level/block/CarrotBlock.java | #56 | wip | #527, #556 | plants_hold_and_break_as_vanilla_says, growing_blocks_tick_at_random_as_vanilla_does (missing: a ravager does not trample it) |
| BLK-0041 | Block `CartographyTableBlock`: cartography_table | world/level/block/CartographyTableBlock.java | #56 | done | #905 | `game::place::tests::a_cartography_table_is_placed_and_opens`, `game::window::cartography_tests::a_right_click_opens_the_table` |
| BLK-0042 | Block `CarvedPumpkinBlock`: carved_pumpkin, jack_o_lantern | world/level/block/CarvedPumpkinBlock.java | #57 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: no golem is made) |
| BLK-0043 | Block `CauldronBlock`: cauldron | world/level/block/CauldronBlock.java | #57 | wip | #573 | `game::cauldrons::tests::cauldrons_take_and_give_as_vanillas_do` (missing: a stalactite above does not fill it) |
| BLK-0044 | Block `CaveVinesBlock`: cave_vines | world/level/block/CaveVinesBlock.java | #57 | done | #974 | `game::place::plant_tests`, `game::snacks::tests` |
| BLK-0045 | Block `CaveVinesPlantBlock`: cave_vines_plant | world/level/block/CaveVinesPlantBlock.java | #57 | done | #974 | `game::snacks::tests` |
| BLK-0046 | Block `CeilingHangingSignBlock`: oak_hanging_sign, spruce_hanging_sign, birch_hanging_sign, acacia_hanging_sign, cherry_hanging_sign, jungle_hanging_sign (+7) | world/level/block/CeilingHangingSignBlock.java | #57 | done | #866 | block::signs::tests::a_hanging_sign_hangs_from_chains_or_from_the_middle, a_sign_falls_with_what_holds_it |
| BLK-0047 | Block `ChainBlock`: iron_chain, waxed_copper_chain, waxed_exposed_copper_chain, waxed_weathered_copper_chain, waxed_oxidized_copper_chain | world/level/block/ChainBlock.java | #57 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0048 | Block `ChestBlock`: chest | world/level/block/ChestBlock.java | #57 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: piglins are not angered) |
| BLK-0049 | Block `ChiseledBookShelfBlock`: chiseled_bookshelf | world/level/block/ChiseledBookShelfBlock.java | #57 | done | #1170 | game::bookshelves::tests |
| BLK-0050 | Block `ChorusFlowerBlock`: chorus_flower | world/level/block/ChorusFlowerBlock.java | #57 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: a projectile does not break it) |
| BLK-0051 | Block `ChorusPlantBlock`: chorus_plant | world/level/block/ChorusPlantBlock.java | #57 | done | #894 | chorus_is_held_and_joins_as_vanilla_says, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0052 | Block `CocoaBlock`: cocoa | world/level/block/CocoaBlock.java | #57 | done | #527, #556 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0053 | Block `ColoredFallingBlock`: gravel | world/level/block/ColoredFallingBlock.java | #57 | done | #947 | game::falling::tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0054 | Block `CommandBlock`: command_block, repeating_command_block, chain_command_block | world/level/block/CommandBlock.java | #57 | todo | | |
| BLK-0055 | Block `ComparatorBlock`: comparator | world/level/block/ComparatorBlock.java | #57 | done | #841 | block::redstone::tests::circuits_as_in_vanilla |
| BLK-0056 | Block `ComposterBlock`: composter | world/level/block/ComposterBlock.java | #57 | wip | #892 | `game::composters::tests` (missing: farmers do not use it) |
| BLK-0057 | Block `ConcretePowderBlock`: white_concrete_powder, orange_concrete_powder, magenta_concrete_powder, light_blue_concrete_powder, yellow_concrete_powder, lime_concrete_powder (+10) | world/level/block/ConcretePowderBlock.java | #57 | done | #931 | concrete_powder_hardens_in_the_first_water_it_meets, concrete_powder_hardens_as_it_lands_beside_water |
| BLK-0058 | Block `ConduitBlock`: conduit | world/level/block/ConduitBlock.java | #57 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: gives no power) |
| BLK-0059 | Block `CopperBulbBlock`: waxed_copper_bulb, waxed_exposed_copper_bulb, waxed_weathered_copper_bulb, waxed_oxidized_copper_bulb | world/level/block/CopperBulbBlock.java | #57 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: a signal does not light it) |
| BLK-0060 | Block `CopperChestBlock`: waxed_copper_chest, waxed_exposed_copper_chest, waxed_weathered_copper_chest, waxed_oxidized_copper_chest | world/level/block/CopperChestBlock.java | #57 | done | #892 | game::copper::tests::a_placed_chest_and_the_one_it_joins_become_the_newer_of_the_two |
| BLK-0061 | Block `CopperGolemStatueBlock`: waxed_copper_golem_statue, waxed_exposed_copper_golem_statue, waxed_weathered_copper_golem_statue, waxed_oxidized_copper_golem_statue | world/level/block/CopperGolemStatueBlock.java | #57 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: a click does not change its pose) |
| BLK-0062 | Block `CoralBlock`: tube_coral_block, brain_coral_block, bubble_coral_block, fire_coral_block, horn_coral_block | world/level/block/CoralBlock.java | #57 | wip #1059 | #900 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0063 | Block `CoralFanBlock`: tube_coral_fan, brain_coral_fan, bubble_coral_fan, fire_coral_fan, horn_coral_fan | world/level/block/CoralFanBlock.java | #57 | wip #1059 | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: bone meal under water in a biome which gives corals does not grow it) |
| BLK-0064 | Block `CoralPlantBlock`: tube_coral, brain_coral, bubble_coral, fire_coral, horn_coral | world/level/block/CoralPlantBlock.java | #57 | wip #1059 | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: bone meal under water in a biome which gives corals does not grow it) |
| BLK-0065 | Block `CoralWallFanBlock`: tube_coral_wall_fan, brain_coral_wall_fan, bubble_coral_wall_fan, fire_coral_wall_fan, horn_coral_wall_fan | world/level/block/CoralWallFanBlock.java | #57 | wip | #1059 | every_block_item_is_placed_as_vanilla_places_it (missing: bone meal under water in a biome which gives corals does not grow it) |
| BLK-0066 | Block `CrafterBlock`: crafter | world/level/block/CrafterBlock.java | #58 | done | | game::crafters::tests::a_signal_crafts_four_ticks_later_once_and_shows_it_for_six, game::window::crafter_tests::a_placed_crafter_faces_who_places_it |
| BLK-0067 | Block `CraftingTableBlock`: crafting_table | world/level/block/CraftingTableBlock.java | #58 | done | #894 | game::window::tests::a_right_click_opens_the_table_and_shows_its_slots, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0068 | Block `CreakingHeartBlock`: creaking_heart | world/level/block/CreakingHeartBlock.java | #58 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: no creaking and no resin) |
| BLK-0069 | Block `CropBlock`: wheat | world/level/block/CropBlock.java | #58 | wip | #527, #556 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, growing_blocks_tick_at_random_as_vanilla_does (missing: a ravager does not trample it) |
| BLK-0070 | Block `CryingObsidianBlock`: crying_obsidian | world/level/block/CryingObsidianBlock.java | #58 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0071 | Block `DaylightDetectorBlock`: daylight_detector | world/level/block/DaylightDetectorBlock.java | #58 | done | #1110 | game::daylight::tests |
| BLK-0072 | Block `DecoratedPotBlock`: decorated_pot | world/level/block/DecoratedPotBlock.java | #58 | done | #1185 | game::pots::tests |
| BLK-0073 | Block `DetectorRailBlock`: detector_rail | world/level/block/DetectorRailBlock.java | #58 | wip | #914 | (missing: no minecart presses it) |
| BLK-0074 | Block `DispenserBlock`: dispenser | world/level/block/DispenserBlock.java | #58 | done | #908, #964 | game::dispensers::tests, game::dispensers::tool_tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0075 | Block `DoorBlock`: oak_door, iron_door, spruce_door, birch_door, jungle_door, acacia_door (+12) | world/level/block/DoorBlock.java | #58 | wip | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it (missing: a wind charge does not work it) |
| BLK-0076 | Block `DoublePlantBlock`: tall_grass, large_fern, pitcher_plant | world/level/block/DoublePlantBlock.java | #58 | done | #527, #894 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, bone_meal_drops_a_tall_flower_and_turns_netherrack, neighbour_updates_match_vanilla |
| BLK-0077 | Block `DragonEggBlock`: dragon_egg | world/level/block/DragonEggBlock.java | #58 | todo | | |
| BLK-0078 | Block `DriedGhastBlock`: dried_ghast | world/level/block/DriedGhastBlock.java | #58 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: does not dry, hydrate or hatch) |
| BLK-0079 | Block `DropExperienceBlock`: gold_ore, deepslate_gold_ore, iron_ore, deepslate_iron_ore, coal_ore, deepslate_coal_ore (+10) | world/level/block/DropExperienceBlock.java | #58 | done | #894 | an_ore_that_gives_experience_leaves_orbs, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0080 | Block `DropperBlock`: dropper | world/level/block/DropperBlock.java | #58 | done | #908 | game::droppers::tests::what_is_thrown_goes_out_of_each_face_as_vanillas_does |
| BLK-0081 | Block `DryVegetationBlock`: dead_bush | world/level/block/DryVegetationBlock.java | #58 | done | #527 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them |
| BLK-0082 | Block `EnchantingTableBlock`: enchanting_table | world/level/block/EnchantingTableBlock.java | #58 | done | #894 | game::window::enchanting_tests::a_right_click_opens_the_table_and_tells_its_ten_values, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0083 | Block `EndGatewayBlock`: end_gateway | world/level/block/EndGatewayBlock.java | #58 | todo | | |
| BLK-0084 | Block `EndPortalBlock`: end_portal | world/level/block/EndPortalBlock.java | #58 | todo | | |
| BLK-0085 | Block `EndPortalFrameBlock`: end_portal_frame | world/level/block/EndPortalFrameBlock.java | #58 | todo | | |
| BLK-0086 | Block `EndRodBlock`: end_rod | world/level/block/EndRodBlock.java | #58 | done | #900, #894 | every_block_item_is_placed_as_vanilla_places_it, game::place::small_tests |
| BLK-0087 | Block `EnderChestBlock`: ender_chest | world/level/block/EnderChestBlock.java | #58 | wip | #968 | game::window::ender_tests (missing: piglins are not angered) |
| BLK-0088 | Block `EyeblossomBlock`: open_eyeblossom, closed_eyeblossom | world/level/block/EyeblossomBlock.java | #58 | wip | #527 | plants_hold_and_break_as_vanilla_says (missing: does not open or close with the hour) |
| BLK-0089 | Block `FarmlandBlock`: farmland | world/level/block/FarmlandBlock.java | #59 | wip | #556 | growing_blocks_tick_at_random_as_vanilla_does, a_field_is_tilled_sown_and_harvested (missing: nothing tramples it) |
| BLK-0090 | Block `FenceBlock`: oak_fence, nether_brick_fence, spruce_fence, birch_fence, jungle_fence, acacia_fence (+8) | world/level/block/FenceBlock.java | #59 | wip | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it (missing: no lead knot) |
| BLK-0091 | Block `FenceGateBlock`: oak_fence_gate, spruce_fence_gate, birch_fence_gate, jungle_fence_gate, acacia_fence_gate, cherry_fence_gate (+7) | world/level/block/FenceGateBlock.java | #59 | wip | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it (missing: a wind charge does not work it) |
| BLK-0092 | Block `FireBlock`: fire | world/level/block/FireBlock.java | #59 | done | #677 | fire_ages_burns_and_spreads_as_vanilla_does |
| BLK-0093 | Block `FireflyBushBlock`: firefly_bush | world/level/block/FireflyBushBlock.java | #59 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0094 | Block `FlowerBedBlock`: pink_petals, wildflowers | world/level/block/FlowerBedBlock.java | #59 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0095 | Block `FlowerBlock`: dandelion, golden_dandelion, torchflower, poppy, blue_orchid, allium (+8) | world/level/block/FlowerBlock.java | #59 | done | #527 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them |
| BLK-0096 | Block `FlowerPotBlock`: flower_pot, potted_torchflower, potted_oak_sapling, potted_spruce_sapling, potted_birch_sapling, potted_jungle_sapling (+34) | world/level/block/FlowerPotBlock.java | #59 | wip | #892 | `game::flower_pots::tests` (missing: potted eyeblossoms do not open or close) |
| BLK-0097 | Block `FrogspawnBlock`: frogspawn | world/level/block/FrogspawnBlock.java | #59 | wip | #527 | plants_hold_and_break_as_vanilla_says (missing: never hatches) |
| BLK-0098 | Block `FrostedIceBlock`: frosted_ice | world/level/block/FrostedIceBlock.java | #59 | todo | | |
| BLK-0099 | Block `FurnaceBlock`: furnace | world/level/block/FurnaceBlock.java | #59 | done | #551, #894 | a_furnace_smelts_where_it_stands, a_furnace_takes_and_gives_by_its_faces, a_broken_furnace_leaves_the_experience_it_owes |
| BLK-0100 | Block `GlazedTerracottaBlock`: white_glazed_terracotta, orange_glazed_terracotta, magenta_glazed_terracotta, light_blue_glazed_terracotta, yellow_glazed_terracotta, lime_glazed_terracotta (+10) | world/level/block/GlazedTerracottaBlock.java | #59 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0101 | Block `GlowLichenBlock`: glow_lichen | world/level/block/GlowLichenBlock.java | #59 | wip |  | `game::place::plant_tests` (missing: bone meal does not spread it) |
| BLK-0102 | Block `GrassBlock`: grass_block | world/level/block/GrassBlock.java | #59 | wip | #556 | growing_blocks_tick_at_random_as_vanilla_does (missing: bone meal does nothing) |
| BLK-0103 | Block `GrindstoneBlock`: grindstone | world/level/block/GrindstoneBlock.java | #59 | done | #890 | a_grindstone_is_placed_on_every_face_and_needs_no_support, a_right_click_opens_the_grindstone |
| BLK-0104 | Block `HalfTransparentBlock`: blue_ice | world/level/block/HalfTransparentBlock.java | #59 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0105 | Block `HangingMossBlock`: pale_hanging_moss | world/level/block/HangingMossBlock.java | #59 | done | #900, #894 | game::place::small_tests, bone_meal_lengthens_hanging_moss |
| BLK-0106 | Block `HangingRootsBlock`: hanging_roots | world/level/block/HangingRootsBlock.java | #59 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: no test of it going with its support) |
| BLK-0107 | Block `HayBlock`: hay_block | world/level/block/HayBlock.java | #59 | done | #894 | every_block_item_is_placed_as_vanilla_places_it, game::damage::tests |
| BLK-0108 | Block `HeavyCoreBlock`: heavy_core | world/level/block/HeavyCoreBlock.java | #59 | done | #900, #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0109 | Block `HoneyBlock`: honey_block | world/level/block/HoneyBlock.java | #59 | todo | | |
| BLK-0110 | Block `HopperBlock`: hopper | world/level/block/HopperBlock.java | #59 | done | #907 | an_item_goes_through_every_eight_ticks, a_signal_stops_a_hopper_and_its_wait_is_written_with_it |
| BLK-0111 | Block `HugeMushroomBlock`: brown_mushroom_block, red_mushroom_block, mushroom_stem | world/level/block/HugeMushroomBlock.java | #59 | done | #900, #894 | every_block_item_is_placed_as_vanilla_places_it, game::place::small_tests |
| BLK-0112 | Block `IceBlock`: ice | world/level/block/IceBlock.java | #60 | wip #1027 | #894 | every_block_item_is_placed_as_vanilla_places_it, ice_broken_over_something_leaves_water |
| BLK-0113 | Block `IceCrystalBlock`: ice_crystal | world/level/block/IceCrystalBlock.java | #60 | todo | | |
| BLK-0114 | Block `IcicleBlock`: icicle | world/level/block/IcicleBlock.java | #60 | wip | #696 | growing_blocks_tick_at_random_as_vanilla_does, speleothems_change_shape_as_vanilla_does, a_speleothem_points_away_from_the_look_and_joins_the_one_it_meets (missing: a projectile does not break it) |
| BLK-0115 | Block `InfestedBlock`: infested_stone, infested_cobblestone, infested_stone_bricks, infested_mossy_stone_bricks, infested_cracked_stone_bricks, infested_chiseled_stone_bricks | world/level/block/InfestedBlock.java | #60 | todo | | |
| BLK-0116 | Block `InfestedRotatedPillarBlock`: infested_deepslate | world/level/block/InfestedRotatedPillarBlock.java | #60 | todo | | |
| BLK-0117 | Block `IronBarsBlock`: iron_bars, waxed_copper_bars, waxed_exposed_copper_bars, waxed_weathered_copper_bars, waxed_oxidized_copper_bars, glass_pane | world/level/block/IronBarsBlock.java | #60 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0118 | Block `JigsawBlock`: jigsaw | world/level/block/JigsawBlock.java | #60 | todo | | |
| BLK-0119 | Block `JukeboxBlock`: jukebox | world/level/block/JukeboxBlock.java | #60 | done | #1157 | game::jukebox::tests |
| BLK-0120 | Block `KelpBlock`: kelp | world/level/block/KelpBlock.java | #60 | done | #974 | game::place::plant_tests, kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does, bone_meal_grows_as_vanilla_does |
| BLK-0121 | Block `KelpPlantBlock`: kelp_plant | world/level/block/KelpPlantBlock.java | #60 | done | #974 | game::place::plant_tests, kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does, bone_meal_grows_as_vanilla_does |
| BLK-0122 | Block `LadderBlock`: ladder | world/level/block/LadderBlock.java | #60 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0123 | Block `LanternBlock`: lantern, soul_lantern, waxed_copper_lantern, waxed_exposed_copper_lantern, waxed_weathered_copper_lantern, waxed_oxidized_copper_lantern | world/level/block/LanternBlock.java | #60 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0124 | Block `LavaCauldronBlock`: lava_cauldron | world/level/block/LavaCauldronBlock.java | #60 | wip | #573 | `game::cauldrons::tests::cauldrons_take_and_give_as_vanillas_do` (missing: creatures in it are not burnt) |
| BLK-0125 | Block `LayeredCauldronBlock`: water_cauldron, powder_snow_cauldron | world/level/block/LayeredCauldronBlock.java | #60 | wip | #573 | `game::cauldrons::tests::cauldrons_take_and_give_as_vanillas_do` (missing: does not put out a burning creature) |
| BLK-0126 | Block `LeafLitterBlock`: leaf_litter | world/level/block/LeafLitterBlock.java | #60 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0127 | Block `LeavesBlock`: spruce_leaves | world/level/block/LeavesBlock.java | #60 | done | #627 | distances_follow_the_log_as_it_goes_and_comes_back, leaves_too_far_decay_and_drop |
| BLK-0128 | Block `LecternBlock`: lectern | world/level/block/LecternBlock.java | #60 | done | #1146 | game::lectern::tests |
| BLK-0129 | Block `LeverBlock`: lever | world/level/block/LeverBlock.java | #60 | wip | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it (missing: a wind charge does not work it) |
| BLK-0130 | Block `LightBlock`: light | world/level/block/LightBlock.java | #60 | todo | | |
| BLK-0131 | Block `LightningRodBlock`: waxed_lightning_rod, waxed_exposed_lightning_rod, waxed_weathered_lightning_rod, waxed_oxidized_lightning_rod | world/level/block/LightningRodBlock.java | #60 | todo | | |
| BLK-0132 | Block `LilyPadBlock`: lily_pad | world/level/block/LilyPadBlock.java | #60 | wip | #527 | plants_hold_and_break_as_vanilla_says (missing: a boat does not break it) |
| BLK-0133 | Block `LiquidBlock`: water, lava | world/level/block/LiquidBlock.java | #60 | todo | | |
| BLK-0134 | Block `LoomBlock`: loom | world/level/block/LoomBlock.java | #60 | done | #894 | game::window::loom_tests::a_right_click_opens_the_loom_with_no_pattern, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0135 | Block `MagmaBlock`: magma_block | world/level/block/MagmaBlock.java | #61 | done |  | `game::hazards::tests::contact_with_a_block_hurts_by_its_damage`, `game::mobs::harm::tests::the_blocks_which_hurt_a_player_hurt_a_creature` |
| BLK-0136 | Block `MangroveLeavesBlock`: mangrove_leaves | world/level/block/MangroveLeavesBlock.java | #61 | done | #627, #631 | bone_meal_grows_as_vanilla_does |
| BLK-0137 | Block `MangrovePropaguleBlock`: mangrove_propagule | world/level/block/MangrovePropaguleBlock.java | #61 | done | #527, #766 | plants_hold_and_break_as_vanilla_says, a_propagule_ages_where_it_hangs_and_grows_where_it_stands |
| BLK-0138 | Block `MangroveRootsBlock`: mangrove_roots | world/level/block/MangroveRootsBlock.java | #61 | done | #900, #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0139 | Block `MossyCarpetBlock`: pale_moss_carpet | world/level/block/MossyCarpetBlock.java | #61 | wip #988 | | `game::place::water_plant_tests` |
| BLK-0140 | Block `MudBlock`: mud | world/level/block/MudBlock.java | #61 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0141 | Block `MultifaceBlock`: resin_clump | world/level/block/MultifaceBlock.java | #61 | done | #974 | game::place::plant_tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0142 | Block `MushroomBlock`: brown_mushroom, red_mushroom | world/level/block/MushroomBlock.java | #61 | wip | #527 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them (missing: bone meal grows no huge mushroom) |
| BLK-0143 | Block `MyceliumBlock`: mycelium | world/level/block/MyceliumBlock.java | #61 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does, grass_stops_spreading_when_the_light_of_the_evening_falls_under_9, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0144 | Block `NetherFungusBlock`: warped_fungus, crimson_fungus | world/level/block/NetherFungusBlock.java | #61 | wip | #527 | plants_hold_and_break_as_vanilla_says (missing: bone meal grows no huge fungus) |
| BLK-0145 | Block `NetherPortalBlock`: nether_portal | world/level/block/NetherPortalBlock.java | #61 | todo | | |
| BLK-0146 | Block `NetherRootsBlock`: warped_roots, crimson_roots | world/level/block/NetherRootsBlock.java | #61 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0147 | Block `NetherSproutsBlock`: nether_sprouts | world/level/block/NetherSproutsBlock.java | #61 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0148 | Block `NetherWartBlock`: nether_wart | world/level/block/NetherWartBlock.java | #61 | done | #527, #548 | plants_hold_and_break_as_vanilla_says, warts_grow_at_the_speed_of_the_game_rule |
| BLK-0149 | Block `NetherrackBlock`: netherrack | world/level/block/NetherrackBlock.java | #61 | done | #894 | bone_meal_grows_as_vanilla_does, bone_meal_drops_a_tall_flower_and_turns_netherrack |
| BLK-0150 | Block `NoteBlock`: note_block | world/level/block/NoteBlock.java | #61 | done | #971 | game::sound_blocks::tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0151 | Block `NyliumBlock`: warped_nylium, crimson_nylium | world/level/block/NyliumBlock.java | #61 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: bone meal does nothing) |
| BLK-0152 | Block `ObserverBlock`: observer | world/level/block/ObserverBlock.java | #61 | done | #845 | block::redstone::tests::circuits_as_in_vanilla |
| BLK-0153 | Block `PathBlock`: dirt_path | world/level/block/PathBlock.java | #61 | done | #556 | a_covered_dirt_path_turns_to_dirt, whole_flows_are_vanillas_step_by_step |
| BLK-0154 | Block `PiglinWallSkullBlock`: piglin_wall_head | world/level/block/PiglinWallSkullBlock.java | #61 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0155 | Block `PitcherCropBlock`: pitcher_crop | world/level/block/PitcherCropBlock.java | #61 | wip | #527, #556 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, growing_blocks_tick_at_random_as_vanilla_does (missing: a ravager does not trample it) |
| BLK-0156 | Block `PlayerHeadBlock`: player_head | world/level/block/PlayerHeadBlock.java | #61 | done | #900, #1054 | every_block_item_is_placed_as_vanilla_places_it, `every_skull_says_whether_a_signal_reaches_it_from_any_side` |
| BLK-0157 | Block `PlayerWallHeadBlock`: player_wall_head | world/level/block/PlayerWallHeadBlock.java | #61 | done | #900, #1054 | every_block_item_is_placed_as_vanilla_places_it, `every_skull_says_whether_a_signal_reaches_it_from_any_side` |
| BLK-0158 | Block `PointedDripstoneBlock`: pointed_dripstone | world/level/block/PointedDripstoneBlock.java | #62 | wip | #696 | growing_blocks_tick_at_random_as_vanilla_does, speleothems_change_shape_as_vanilla_does, a_speleothem_points_away_from_the_look_and_joins_the_one_it_meets (missing: a projectile does not break it) |
| BLK-0159 | Block `PotatoBlock`: potatoes | world/level/block/PotatoBlock.java | #62 | wip | #527, #556 | plants_hold_and_break_as_vanilla_says, growing_blocks_tick_at_random_as_vanilla_does (missing: a ravager does not trample it) |
| BLK-0160 | Block `PotentSulfurBlock`: potent_sulfur | world/level/block/PotentSulfurBlock.java | #62 | todo | | |
| BLK-0161 | Block `PowderSnowBlock`: powder_snow | world/level/block/PowderSnowBlock.java | #62 | todo | | |
| BLK-0162 | Block `PoweredBlock`: redstone_block | world/level/block/PoweredBlock.java | #62 | done | #894 | block::redstone::tests::circuits_as_in_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0163 | Block `PoweredRailBlock`: powered_rail, activator_rail | world/level/block/PoweredRailBlock.java | #62 | done | #914 | block::rail::tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0164 | Block `PressurePlateBlock`: stone_pressure_plate, oak_pressure_plate, spruce_pressure_plate, birch_pressure_plate, jungle_pressure_plate, acacia_pressure_plate (+9) | world/level/block/PressurePlateBlock.java | #62 | done | #894 | game::plates::tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0165 | Block `PumpkinBlock`: pumpkin | world/level/block/PumpkinBlock.java | #62 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: shears do not carve it) |
| BLK-0166 | Block `RailBlock`: rail | world/level/block/RailBlock.java | #62 | done | #914 | block::rail::tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0167 | Block `RedStoneOreBlock`: redstone_ore, deepslate_redstone_ore | world/level/block/RedStoneOreBlock.java | #62 | todo | | |
| BLK-0168 | Block `RedstoneLampBlock`: redstone_lamp | world/level/block/RedstoneLampBlock.java | #62 | done | #894 | block::redstone::tests::circuits_as_in_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0169 | Block `RedstoneTorchBlock`: redstone_torch | world/level/block/RedstoneTorchBlock.java | #62 | done | #894 | block::redstone::tests::circuits_as_in_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0170 | Block `RedstoneWallTorchBlock`: redstone_wall_torch | world/level/block/RedstoneWallTorchBlock.java | #62 | done | #894 | block::redstone::tests::circuits_as_in_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0171 | Block `RedstoneWireBlock`: redstone_wire | world/level/block/RedstoneWireBlock.java | #62 | done | #894 | block::redstone::tests::circuits_as_in_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0172 | Block `RepeaterBlock`: repeater | world/level/block/RepeaterBlock.java | #62 | done | #835 | block::redstone::tests::circuits_as_in_vanilla |
| BLK-0173 | Block `RespawnAnchorBlock`: respawn_anchor | world/level/block/RespawnAnchorBlock.java | #62 | todo | | |
| BLK-0174 | Block `RootedDirtBlock`: rooted_dirt | world/level/block/RootedDirtBlock.java | #62 | done | #894 | bone_meal_grows_as_vanilla_does, bone_meal_drops_a_tall_flower_and_turns_netherrack |
| BLK-0175 | Block `RotatedPillarBlock`: pale_oak_wood, oak_log, spruce_log, birch_log, jungle_log, acacia_log (+55) | world/level/block/RotatedPillarBlock.java | #62 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0176 | Block `SandBlock`: sand, red_sand | world/level/block/SandBlock.java | #62 | done | #947 | game::falling::tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0177 | Block `SaplingBlock`: oak_sapling, spruce_sapling, birch_sapling, jungle_sapling, acacia_sapling, cherry_sapling (+3) | world/level/block/SaplingBlock.java | #62 | done | #527, #752, #766 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, saplings_grow_into_the_trees_vanilla_grows, bone_meal_grows_saplings_and_azaleas_as_vanilla_does |
| BLK-0178 | Block `ScaffoldingBlock`: scaffolding | world/level/block/ScaffoldingBlock.java | #62 | wip | #892 | game::place::scaffolding_tests (missing: a click from inside the block while sneaking, the message at the build limit) |
| BLK-0179 | Block `SculkBlock`: sculk | world/level/block/SculkBlock.java | #62 | todo | | |
| BLK-0180 | Block `SculkCatalystBlock`: sculk_catalyst | world/level/block/SculkCatalystBlock.java | #62 | todo | | |
| BLK-0181 | Block `SculkSensorBlock`: sculk_sensor | world/level/block/SculkSensorBlock.java | #63 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: placed only: no vibrations) |
| BLK-0182 | Block `SculkShriekerBlock`: sculk_shrieker | world/level/block/SculkShriekerBlock.java | #63 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: placed only: no vibrations) |
| BLK-0183 | Block `SculkVeinBlock`: sculk_vein | world/level/block/SculkVeinBlock.java | #63 | wip | #974 | `game::place::plant_tests` (missing: no sculk spreading) |
| BLK-0184 | Block `SeaPickleBlock`: sea_pickle | world/level/block/SeaPickleBlock.java | #63 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0185 | Block `SeagrassBlock`: seagrass | world/level/block/SeagrassBlock.java | #63 | done | #527, #894 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, bone_meal_grows_as_vanilla_does |
| BLK-0186 | Block `ShelfBlock`: acacia_shelf, bamboo_shelf, birch_shelf, cherry_shelf, crimson_shelf, dark_oak_shelf (+7) | world/level/block/ShelfBlock.java | #63 | done | #892 | `game::shelves::tests::a_placed_shelf_faces_the_player_and_takes_the_signal_and_water_it_finds` |
| BLK-0187 | Block `ShelfMushroomBlock`: shelf_mushroom | world/level/block/ShelfMushroomBlock.java | #63 | done | #974 | game::place::plant_tests, bone_meal_grows_as_vanilla_does |
| BLK-0188 | Block `ShortDryGrassBlock`: short_dry_grass | world/level/block/ShortDryGrassBlock.java | #63 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0189 | Block `ShulkerBoxBlock`: shulker_box, white_shulker_box, orange_shulker_box, magenta_shulker_box, light_blue_shulker_box, yellow_shulker_box (+11) | world/level/block/ShulkerBoxBlock.java | #63 | wip | #979 | `game::window::shulker_tests` (missing: piglins are not angered) |
| BLK-0190 | Block `SkullBlock`: skeleton_skull, zombie_head, creeper_head, dragon_head, piglin_head | world/level/block/SkullBlock.java | #63 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0191 | Block `SlabBlock`: white_wool_slab, orange_wool_slab, magenta_wool_slab, light_blue_wool_slab, yellow_wool_slab, lime_wool_slab (+96) | world/level/block/SlabBlock.java | #63 | done | #894 | every_block_item_is_placed_as_vanilla_places_it, neighbour_updates_match_vanilla, a_slab_takes_the_water_and_gives_it_back |
| BLK-0192 | Block `SlimeBlock`: slime_block | world/level/block/SlimeBlock.java | #63 | todo | | |
| BLK-0193 | Block `SmallDripleafBlock`: small_dripleaf | world/level/block/SmallDripleafBlock.java | #63 | wip | #527 | plants_hold_and_break_as_vanilla_says (missing: bone meal does nothing) |
| BLK-0194 | Block `SmithingTableBlock`: smithing_table | world/level/block/SmithingTableBlock.java | #63 | done | #894 | game::window::smithing_tests::a_right_click_opens_the_table_without_an_error, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0195 | Block `SmokerBlock`: smoker | world/level/block/SmokerBlock.java | #63 | done | #551, #894 | a_furnace_smelts_where_it_stands, a_furnace_takes_and_gives_by_its_faces, a_broken_furnace_leaves_the_experience_it_owes |
| BLK-0196 | Block `SnifferEggBlock`: sniffer_egg | world/level/block/SnifferEggBlock.java | #63 | todo | | |
| BLK-0197 | Block `SnowLayerBlock`: snow | world/level/block/SnowLayerBlock.java | #63 | done | #900, #556 | every_block_item_is_placed_as_vanilla_places_it, game::place::small_tests, ice_snow_and_nylium_change_at_their_thresholds |
| BLK-0198 | Block `SnowyBlock`: podzol | world/level/block/SnowyBlock.java | #63 | todo | | |
| BLK-0199 | Block `SoulFireBlock`: soul_fire | world/level/block/SoulFireBlock.java | #63 | done | #677 | soul_fire_has_no_tick_and_stays |
| BLK-0200 | Block `SoulSandBlock`: soul_sand | world/level/block/SoulSandBlock.java | #63 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0201 | Block `SpawnerBlock`: spawner | world/level/block/SpawnerBlock.java | #63 | todo | | |
| BLK-0202 | Block `SpongeBlock`: sponge | world/level/block/SpongeBlock.java | #63 | done | #568 | `fluid::tests::sponges_drink_as_vanillas_do` |
| BLK-0203 | Block `SporeBlossomBlock`: spore_blossom | world/level/block/SporeBlossomBlock.java | #63 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: no test of it going with its support) |
| BLK-0204 | Block `StainedGlassBlock`: white_stained_glass, orange_stained_glass, magenta_stained_glass, light_blue_stained_glass, yellow_stained_glass, lime_stained_glass (+10) | world/level/block/StainedGlassBlock.java | #63 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0205 | Block `StainedGlassPaneBlock`: white_stained_glass_pane, orange_stained_glass_pane, magenta_stained_glass_pane, light_blue_stained_glass_pane, yellow_stained_glass_pane, lime_stained_glass_pane (+10) | world/level/block/StainedGlassPaneBlock.java | #64 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0206 | Block `StairBlock`: white_wool_stairs, orange_wool_stairs, magenta_wool_stairs, light_blue_wool_stairs, yellow_wool_stairs, lime_wool_stairs (+92) | world/level/block/StairBlock.java | #64 | done | #894 | every_block_item_is_placed_as_vanilla_places_it, neighbour_updates_match_vanilla, a_slab_takes_the_water_and_gives_it_back |
| BLK-0207 | Block `StandingSignBlock`: oak_sign, spruce_sign, birch_sign, acacia_sign, cherry_sign, jungle_sign (+7) | world/level/block/StandingSignBlock.java | #64 | done | #866 | block::signs::tests::a_sign_stands_on_a_solid_block_and_hangs_on_a_solid_wall, a_sign_turns_to_its_player_as_vanillas_does |
| BLK-0208 | Block `StemBlock`: pumpkin_stem, melon_stem | world/level/block/StemBlock.java | #64 | done | #527, #556 | plants_hold_and_break_as_vanilla_says, growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0209 | Block `StonecutterBlock`: stonecutter | world/level/block/StonecutterBlock.java | #64 | done | #894 | game::window::stonecutter_tests::a_right_click_opens_the_stonecutter_and_says_nothing_is_chosen, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0210 | Block `StrawBedBlock`: straw_bed | world/level/block/StrawBedBlock.java | #64 | todo | | |
| BLK-0211 | Block `StructureBlock`: structure_block | world/level/block/StructureBlock.java | #64 | todo | | |
| BLK-0212 | Block `StructureVoidBlock`: structure_void | world/level/block/StructureVoidBlock.java | #64 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0213 | Block `SugarCaneBlock`: sugar_cane | world/level/block/SugarCaneBlock.java | #64 | done | #527, #556 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0214 | Block `SulfurSpikeBlock`: sulfur_spike | world/level/block/SulfurSpikeBlock.java | #64 | wip | #696 | growing_blocks_tick_at_random_as_vanilla_does, speleothems_change_shape_as_vanilla_does (missing: a projectile does not break it) |
| BLK-0215 | Block `SweetBerryBushBlock`: sweet_berry_bush | world/level/block/SweetBerryBushBlock.java | #64 | wip | #527, #556 | plants_hold_and_break_as_vanilla_says, growing_blocks_tick_at_random_as_vanilla_does, `game::snacks::tests` (missing: creatures are not slowed or hurt) |
| BLK-0216 | Block `TallDryGrassBlock`: tall_dry_grass | world/level/block/TallDryGrassBlock.java | #64 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0217 | Block `TallFlowerBlock`: sunflower, lilac, rose_bush, peony | world/level/block/TallFlowerBlock.java | #64 | done | #527, #894 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, bone_meal_drops_a_tall_flower_and_turns_netherrack, neighbour_updates_match_vanilla |
| BLK-0218 | Block `TallGrassBlock`: short_grass, fern | world/level/block/TallGrassBlock.java | #64 | done | #527 | plants_hold_and_break_as_vanilla_says |
| BLK-0219 | Block `TallSeagrassBlock`: tall_seagrass | world/level/block/TallSeagrassBlock.java | #64 | done | #527, #894 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, bone_meal_grows_as_vanilla_does |
| BLK-0220 | Block `TargetBlock`: target | world/level/block/TargetBlock.java | #64 | done | #928 | a_target_gives_a_signal_20_ticks_after_an_arrow_and_8_after_a_snowball, the_middle_of_a_target_gives_15_and_its_edge_1 |
| BLK-0221 | Block `TestBlock`: test_block | world/level/block/TestBlock.java | #64 | todo | | |
| BLK-0222 | Block `TestInstanceBlock`: test_instance_block | world/level/block/TestInstanceBlock.java | #64 | todo | | |
| BLK-0223 | Block `TintedGlassBlock`: tinted_glass | world/level/block/TintedGlassBlock.java | #64 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0224 | Block `TintedParticleLeavesBlock`: oak_leaves, birch_leaves, jungle_leaves, acacia_leaves, dark_oak_leaves | world/level/block/TintedParticleLeavesBlock.java | #64 | done | #627 | distances_follow_the_log_as_it_goes_and_comes_back, leaves_too_far_decay_and_drop |
| BLK-0225 | Block `TntBlock`: tnt | world/level/block/TntBlock.java | #64 | done | #1097 | `a_signal_lights_it_and_it_goes_after_its_fuse`, `flint_and_steel_and_fire_charges_light_it`, `fire_eats_it_without_lighting_it_with_the_rule_off`, `an_unstable_tnt_is_lit_by_who_breaks_it` |
| BLK-0226 | Block `TorchBlock`: torch, soul_torch, copper_torch | world/level/block/TorchBlock.java | #64 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0227 | Block `TorchflowerCropBlock`: torchflower_crop | world/level/block/TorchflowerCropBlock.java | #64 | wip | #527, #556 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, growing_blocks_tick_at_random_as_vanilla_does (missing: a ravager does not trample it) |
| BLK-0228 | Block `TransparentBlock`: glass | world/level/block/TransparentBlock.java | #65 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0229 | Block `TrapDoorBlock`: oak_trapdoor, spruce_trapdoor, birch_trapdoor, jungle_trapdoor, acacia_trapdoor, cherry_trapdoor (+12) | world/level/block/TrapDoorBlock.java | #65 | wip | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it (missing: a wind charge does not work it) |
| BLK-0230 | Block `TrappedChestBlock`: trapped_chest | world/level/block/TrappedChestBlock.java | #65 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: piglins are not angered) |
| BLK-0231 | Block `TrialSpawnerBlock`: trial_spawner | world/level/block/TrialSpawnerBlock.java | #1109 | done | | `it_wakes_on_its_second_and_tells_of_each_player_once`, `hard_blocks_and_water_hold` |
| BLK-0232 | Block `TripWireBlock`: tripwire | world/level/block/TripWireBlock.java | #65 | wip #1089 | #892 | game::plates::string_tests |
| BLK-0233 | Block `TripWireHookBlock`: tripwire_hook | world/level/block/TripWireHookBlock.java | #65 | wip #1089 | #892 | game::plates::string_tests |
| BLK-0234 | Block `TurtleEggBlock`: turtle_egg | world/level/block/TurtleEggBlock.java | #65 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: nothing tramples or hatches it) |
| BLK-0235 | Block `TwistingVinesBlock`: twisting_vines | world/level/block/TwistingVinesBlock.java | #65 | done | #974 | game::place::plant_tests, kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does, bone_meal_grows_as_vanilla_does |
| BLK-0236 | Block `TwistingVinesPlantBlock`: twisting_vines_plant | world/level/block/TwistingVinesPlantBlock.java | #65 | done | #974 | game::place::plant_tests, kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does, bone_meal_grows_as_vanilla_does |
| BLK-0237 | Block `UntintedParticleLeavesBlock`: cherry_leaves, pale_oak_leaves, red_poplar_leaves, orange_poplar_leaves, yellow_poplar_leaves, azalea_leaves (+1) | world/level/block/UntintedParticleLeavesBlock.java | #65 | done | #627 | distances_follow_the_log_as_it_goes_and_comes_back, leaves_too_far_decay_and_drop |
| BLK-0238 | Block `VaultBlock`: vault | world/level/block/VaultBlock.java | #65 | done | | game/vaults/tests.rs |
| BLK-0239 | Block `VineBlock`: vine | world/level/block/VineBlock.java | #65 | done | #737 | a_vine_holds_and_loses_its_faces_as_in_vanilla, a_vine_is_placed_as_vanilla_places_it |
| BLK-0240 | Block `WallBannerBlock`: white_wall_banner, orange_wall_banner, magenta_wall_banner, light_blue_wall_banner, yellow_wall_banner, lime_wall_banner (+10) | world/level/block/WallBannerBlock.java | #65 | done | #946 | game::place::banner_tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0241 | Block `WallBlock`: snow_brick_wall, resin_brick_wall, cobblestone_wall, mossy_cobblestone_wall, packed_ice_brick_wall, brick_wall (+31) | world/level/block/WallBlock.java | #65 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0242 | Block `WallHangingSignBlock`: oak_wall_hanging_sign, spruce_wall_hanging_sign, birch_wall_hanging_sign, acacia_wall_hanging_sign, cherry_wall_hanging_sign, jungle_wall_hanging_sign (+7) | world/level/block/WallHangingSignBlock.java | #65 | done | #866 | block::signs::tests::a_hanging_sign_beside_a_block_goes_across_the_clicked_face |
| BLK-0243 | Block `WallSignBlock`: oak_wall_sign, spruce_wall_sign, birch_wall_sign, acacia_wall_sign, cherry_wall_sign, jungle_wall_sign (+7) | world/level/block/WallSignBlock.java | #65 | done | #866 | block::signs::tests::a_sign_stands_on_a_solid_block_and_hangs_on_a_solid_wall, a_sign_falls_with_what_holds_it |
| BLK-0244 | Block `WallSkullBlock`: skeleton_wall_skull, zombie_wall_head, creeper_wall_head, dragon_wall_head | world/level/block/WallSkullBlock.java | #65 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0245 | Block `WallTorchBlock`: wall_torch, soul_wall_torch, copper_wall_torch | world/level/block/WallTorchBlock.java | #65 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0246 | Block `WaterloggedTransparentBlock`: waxed_copper_grate, waxed_exposed_copper_grate, waxed_weathered_copper_grate, waxed_oxidized_copper_grate | world/level/block/WaterloggedTransparentBlock.java | #65 | done | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0247 | Block `WeatheringCopperBarsBlock`: copper_bars, exposed_copper_bars, weathered_copper_bars, oxidized_copper_bars | world/level/block/WeatheringCopperBarsBlock.java | #65 | done | #1047 | `every_block_item_is_placed_as_vanilla_places_it`, `every_copper_which_is_not_waxed_goes_one_stage_further_until_the_last` |
| BLK-0248 | Block `WeatheringCopperBulbBlock`: copper_bulb, exposed_copper_bulb, weathered_copper_bulb, oxidized_copper_bulb | world/level/block/WeatheringCopperBulbBlock.java | #65 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it (missing: a signal does not light it) |
| BLK-0249 | Block `WeatheringCopperChainBlock`: copper_chain, exposed_copper_chain, weathered_copper_chain, oxidized_copper_chain | world/level/block/WeatheringCopperChainBlock.java | #65 | done | #1047 | `every_block_item_is_placed_as_vanilla_places_it`, `every_copper_which_is_not_waxed_goes_one_stage_further_until_the_last` |
| BLK-0250 | Block `WeatheringCopperChestBlock`: copper_chest, exposed_copper_chest, weathered_copper_chest, oxidized_copper_chest | world/level/block/WeatheringCopperChestBlock.java | #65 | done | #892 | game::copper::tests::a_chest_alone_weathers_a_stage_and_keeps_what_it_holds |
| BLK-0251 | Block `WeatheringCopperDoorBlock`: copper_door, exposed_copper_door, weathered_copper_door, oxidized_copper_door | world/level/block/WeatheringCopperDoorBlock.java | #66 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0252 | Block `WeatheringCopperFullBlock`: copper_block, exposed_copper, weathered_copper, oxidized_copper, cut_copper, exposed_cut_copper (+6) | world/level/block/WeatheringCopperFullBlock.java | #66 | done | #1047 | `every_block_item_is_placed_as_vanilla_places_it`, `every_copper_which_is_not_waxed_goes_one_stage_further_until_the_last` |
| BLK-0253 | Block `WeatheringCopperGolemStatueBlock`: copper_golem_statue, exposed_copper_golem_statue, weathered_copper_golem_statue, oxidized_copper_golem_statue | world/level/block/WeatheringCopperGolemStatueBlock.java | #66 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: a click does not change its pose) |
| BLK-0254 | Block `WeatheringCopperGrateBlock`: copper_grate, exposed_copper_grate, weathered_copper_grate, oxidized_copper_grate | world/level/block/WeatheringCopperGrateBlock.java | #66 | done | #1047 | `every_block_item_is_placed_as_vanilla_places_it`, `every_copper_which_is_not_waxed_goes_one_stage_further_until_the_last` |
| BLK-0255 | Block `WeatheringCopperSlabBlock`: cut_copper_slab, exposed_cut_copper_slab, weathered_cut_copper_slab, oxidized_cut_copper_slab | world/level/block/WeatheringCopperSlabBlock.java | #66 | done | #1047 | `every_block_item_is_placed_as_vanilla_places_it`, `every_copper_which_is_not_waxed_goes_one_stage_further_until_the_last` |
| BLK-0256 | Block `WeatheringCopperStairBlock`: cut_copper_stairs, exposed_cut_copper_stairs, weathered_cut_copper_stairs, oxidized_cut_copper_stairs | world/level/block/WeatheringCopperStairBlock.java | #66 | done | #1047 | `every_block_item_is_placed_as_vanilla_places_it`, `every_copper_which_is_not_waxed_goes_one_stage_further_until_the_last` |
| BLK-0257 | Block `WeatheringCopperTrapDoorBlock`: copper_trapdoor, exposed_copper_trapdoor, weathered_copper_trapdoor, oxidized_copper_trapdoor | world/level/block/WeatheringCopperTrapDoorBlock.java | #66 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0258 | Block `WeatheringLanternBlock`: copper_lantern, exposed_copper_lantern, weathered_copper_lantern, oxidized_copper_lantern | world/level/block/WeatheringLanternBlock.java | #66 | done | #1047 | `every_block_item_is_placed_as_vanilla_places_it`, `every_copper_which_is_not_waxed_goes_one_stage_further_until_the_last` |
| BLK-0259 | Block `WeatheringLightningRodBlock`: lightning_rod, exposed_lightning_rod, weathered_lightning_rod, oxidized_lightning_rod | world/level/block/WeatheringLightningRodBlock.java | #66 | wip | #894 | every_block_item_is_placed_as_vanilla_places_it |
| BLK-0260 | Block `WebBlock`: cobweb | world/level/block/WebBlock.java | #66 | todo | | |
| BLK-0261 | Block `WeepingVinesBlock`: weeping_vines | world/level/block/WeepingVinesBlock.java | #66 | done | #974 | game::place::plant_tests, kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does, bone_meal_grows_as_vanilla_does |
| BLK-0262 | Block `WeepingVinesPlantBlock`: weeping_vines_plant | world/level/block/WeepingVinesPlantBlock.java | #66 | done | #974 | game::place::plant_tests, kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does, bone_meal_grows_as_vanilla_does |
| BLK-0263 | Block `WeightedPressurePlateBlock`: light_weighted_pressure_plate, heavy_weighted_pressure_plate | world/level/block/WeightedPressurePlateBlock.java | #66 | done | #894 | game::plates::tests, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0264 | Block `WetSpongeBlock`: wet_sponge | world/level/block/WetSpongeBlock.java | #66 | done | #568 | `game::fluids::tests::a_sponge_tears_up_water_plants_and_dries_where_water_evaporates` |
| BLK-0265 | Block `WitherRoseBlock`: wither_rose | world/level/block/WitherRoseBlock.java | #66 | wip | #527 | plants_hold_and_break_as_vanilla_says (missing: no wither on contact) |
| BLK-0266 | Block `WitherSkullBlock`: wither_skeleton_skull | world/level/block/WitherSkullBlock.java | #66 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: no wither is made) |
| BLK-0267 | Block `WitherWallSkullBlock`: wither_skeleton_wall_skull | world/level/block/WitherWallSkullBlock.java | #66 | wip | #900 | every_block_item_is_placed_as_vanilla_places_it (missing: no wither is made) |
| BLK-0268 | Block `WoolCarpetBlock`: white_carpet, orange_carpet, magenta_carpet, light_blue_carpet, yellow_carpet, lime_carpet (+10) | world/level/block/WoolCarpetBlock.java | #66 | done | #894 | neighbour_updates_match_vanilla, every_block_item_is_placed_as_vanilla_places_it |
| BLK-0269 | Block `MovingPistonBlock`: moving_piston | world/level/block/piston/MovingPistonBlock.java | #66 | done | #862 | block::redstone::tests::pistons::pistons_as_in_vanilla |
| BLK-0270 | Block `PistonBaseBlock`: sticky_piston, piston | world/level/block/piston/PistonBaseBlock.java | #66 | done | #862 | block::redstone::tests::pistons::pistons_as_in_vanilla |
| BLK-0271 | Block `PistonHeadBlock`: piston_head | world/level/block/piston/PistonHeadBlock.java | #66 | done | #862 | block::redstone::tests::pistons::pistons_as_in_vanilla |
| BLK-0272 | Block entity `banner` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0273 | Block entity `barrel` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0274 | Block entity `beacon` | reports/registries.json (block_entity_type) | #182 | done | #PRNUM | game::beacons::tests::setblock_takes_its_powers_and_its_name, the_choice_is_paid_saved_and_told |
| BLK-0275 | Block entity `beehive` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0276 | Block entity `bell` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0277 | Block entity `blast_furnace` | reports/registries.json (block_entity_type) | #182 | done | #551 | a_furnace_is_kept_with_all_its_fields |
| BLK-0278 | Block entity `brewing_stand` | reports/registries.json (block_entity_type) | #182 | done | #813 | `game::furnaces::brewing_tests::a_stand_is_kept_with_all_its_fields`, `game::furnaces::brewing_tests::a_stand_goes_on_after_its_chunk_comes_back`, `game::furnaces::brewing_tests::a_broken_stand_lets_out_what_it_holds` |
| BLK-0279 | Block entity `brushable_block` | reports/registries.json (block_entity_type) | #182 | done | #1136 | game::brushing::tests::the_first_stroke_draws_from_the_table |
| BLK-0280 | Block entity `calibrated_sculk_sensor` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0281 | Block entity `campfire` | reports/registries.json (block_entity_type) | #182 | done | #962 | campfire::tests, game::campfires::tests |
| BLK-0282 | Block entity `chest` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0283 | Block entity `chiseled_bookshelf` | reports/registries.json (block_entity_type) | #182 | done | #1170 | game::bookshelves::tests::the_books_and_the_slot_last_touched_are_saved_and_fall_out |
| BLK-0284 | Block entity `command_block` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0285 | Block entity `comparator` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0286 | Block entity `conduit` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0287 | Block entity `copper_golem_statue` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0288 | Block entity `crafter` | reports/registries.json (block_entity_type) | #182 | done | | game::crafters::tests::the_entry_says_the_signal_and_the_ticks_left_and_they_are_read_back |
| BLK-0289 | Block entity `creaking_heart` | reports/registries.json (block_entity_type) | #182 | todo | | |
| BLK-0290 | Block entity `daylight_detector` | reports/registries.json (block_entity_type) | #182 | done | #1110 | game::daylight::tests |
| BLK-0291 | Block entity `decorated_pot` | reports/registries.json (block_entity_type) | #182 | done | #1185 | game::pots::tests::its_stack_is_saved_as_item_and_leaves_with_the_last, a_placed_item_brings_its_stack_and_its_sherds |
| BLK-0292 | Block entity `dispenser` | reports/registries.json (block_entity_type) | #182 | done | #908 | game::dispensers::tests::a_dispenser_is_saved_as_a_container |
| BLK-0293 | Block entity `dropper` | reports/registries.json (block_entity_type) | #183 | done | #908 | game::droppers::tests::a_dropper_is_saved_and_compared_as_a_container |
| BLK-0294 | Block entity `enchanting_table` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0295 | Block entity `end_gateway` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0296 | Block entity `end_portal` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0297 | Block entity `ender_chest` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0298 | Block entity `furnace` | reports/registries.json (block_entity_type) | #183 | done | #551 | a_furnace_is_kept_with_all_its_fields |
| BLK-0299 | Block entity `hanging_sign` | reports/registries.json (block_entity_type) | #183 | done | #866 | game::signs::tests::a_hanging_sign_goes_under_another_and_beside_its_plank, chunk_packet::tests |
| BLK-0300 | Block entity `hopper` | reports/registries.json (block_entity_type) | #183 | done | #907 | a_hopper_reads_its_wait_from_its_entry |
| BLK-0301 | Block entity `jigsaw` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0302 | Block entity `jukebox` | reports/registries.json (block_entity_type) | #183 | done | #1157 | game::jukebox::tests::a_saved_jukebox_goes_on_with_its_song |
| BLK-0303 | Block entity `lectern` | reports/registries.json (block_entity_type) | #183 | done | #1146 | game::lectern::tests::a_book_is_put_down_from_the_hand_and_saved |
| BLK-0304 | Block entity `mob_spawner` | reports/registries.json (block_entity_type) | #183 | wip | | `its_count_down_is_written_and_a_removed_block_takes_it_away` |
| BLK-0305 | Block entity `piston` | reports/registries.json (block_entity_type) | #183 | done | #862 | block::redstone::tests::pistons::pistons_as_in_vanilla |
| BLK-0306 | Block entity `potent_sulfur` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0307 | Block entity `sculk_catalyst` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0308 | Block entity `sculk_sensor` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0309 | Block entity `sculk_shrieker` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0310 | Block entity `shelf` | reports/registries.json (block_entity_type) | #183 | done | #892 | `game::shelves::tests::others_see_what_lies_on_it_and_it_is_saved` |
| BLK-0311 | Block entity `shulker_box` | reports/registries.json (block_entity_type) | #183 | wip | #979 | |
| BLK-0312 | Block entity `sign` | reports/registries.json (block_entity_type) | #183 | done | #866 | game::signs::tests::what_is_typed_is_kept_and_shown_to_all, chunk_packet::tests |
| BLK-0313 | Block entity `skull` | reports/registries.json (block_entity_type) | #183 | todo | | |
| BLK-0314 | Block entity `smoker` | reports/registries.json (block_entity_type) | #184 | done | #551 | a_furnace_is_kept_with_all_its_fields |
| BLK-0315 | Block entity `structure_block` | reports/registries.json (block_entity_type) | #184 | todo | | |
| BLK-0316 | Block entity `test_block` | reports/registries.json (block_entity_type) | #184 | todo | | |
| BLK-0317 | Block entity `test_instance_block` | reports/registries.json (block_entity_type) | #184 | todo | | |
| BLK-0318 | Block entity `trapped_chest` | reports/registries.json (block_entity_type) | #184 | todo | | |
| BLK-0319 | Block entity `trial_spawner` | reports/registries.json (block_entity_type) | #1109 | done | | `it_shows_its_creature_and_waits`, `a_chunk_tells_what_turns_in_the_cage` |
| BLK-0320 | Block entity `vault` | reports/registries.json (block_entity_type) | #184 | done | | vault/tests.rs what_it_keeps_is_read_back_as_written |
| BLK-0321 | setBlock with flags (neighbors, clients, invisible, known shape, drops, piston, block entity, onPlace) and their effects | world/level/Level.java setBlock | #112 | todo | | |
| BLK-0322 | Recursion limit of shape updates (512) | world/level/Level.java setBlock | #112 | todo | | |
| BLK-0323 | Internal order of a placement: section, heightmaps, light, removal of the block entity, affectNeighborsAfterRemoval, onPlace, new block entity | world/level/chunk/LevelChunk.java setBlockState | #116 | todo | | |
| BLK-0324 | Destruction: particles, drops, replacement by the fluid present, game event | world/level/Level.java destroyBlock | #112 | todo | | |
| BLK-0325 | Block turned to air by a shape update: destroyed with drops according to the suppression flag | world/level/block/Block.java updateOrDestroy | #56 | todo | | |
| BLK-0326 | Post-processing on becoming a full chunk: deferred fluid ticks and shape updates | world/level/chunk/LevelChunk.java postProcessGeneration | #116 | done | | `post_processing::tests` |
| BLK-0327 | Cauldrons filled by rain or snow | world/level/block/CauldronBlock.java handlePrecipitation | #113 | done | #672 | cauldrons_fill_with_what_falls |
| BLK-0328 | Block events sent to the server and executed after the chunk tick | world/level/Level.java blockEvent | #112 | done | #539 | `block_events_are_told_after_the_block_changes` |
| BLK-0329 | Block event ignored if the block changed, postponed outside the ticked area, broadcast within 64 blocks on success | server/level/ServerLevel.java runBlockEvents | #111 | done | #539 | `a_block_event_is_told_within_64_blocks_while_the_block_is_there`, `a_block_event_waits_for_its_chunk_to_tick` |
| BLK-0330 | Bed rule per dimension and biome: sleep, set spawn, explosion | world/attribute/BedRule.java canSleep | #111 | todo | | |
| BLK-0331 | Shrieker: warning level, response, summoning of the Warden | world/level/block/entity/SculkShriekerBlockEntity.java tryShriek | #185 | todo | | |
| BLK-0332 | Catalyst absorbing the XP of nearby deaths and starting the spread | world/level/block/entity/SculkCatalystBlockEntity.java handleGameEvent | #185 | todo | | |
| BLK-0333 | Sculk spread by charged cursors, with generated sensors and shriekers | world/level/block/SculkSpreader.java updateCursors | #115 | todo | | |
| BLK-0334 | Rail shapes: connections, curves and slopes, switching by redstone | world/level/block/RailState.java place | #115 | todo | | |
| BLK-0335 | Waterlogging: placing and removing water, scheduled fluid tick | world/level/block/SimpleWaterloggedBlock.java placeLiquid | #115 | todo | | |
| BLK-0336 | Sponge: breadth-first absorption with depth and count limits | world/level/block/SpongeBlock.java removeWaterBreadthFirstSearch | #115 | done | #568 | `fluid::tests::sponges_drink_as_vanillas_do` |
| BLK-0337 | Fire: age, extinguishing by rain, spread through a volume, rate of 30 to 39 ticks | world/level/block/FireBlock.java tick | #114 | done | #677, #955 | fire_ages_burns_and_spreads_as_vanilla_does, fire_burns_planks_and_spreads, fire_which_eats_it_lights_it |
| BLK-0338 | Fire: consumption of flammable blocks and priming of TNT | world/level/block/FireBlock.java checkBurnOut | #114 | done | #677, #955 | fire_ages_burns_and_spreads_as_vanilla_does, fire_burns_planks_and_spreads, fire_which_eats_it_lights_it |
| BLK-0339 | Table of ignition and burn probabilities | world/level/block/FireBlock.java bootStrap | #114 | done | #677 | fire_ages_burns_and_spreads_as_vanilla_does |
| BLK-0340 | Gamerule of the fire spread radius around players | server/level/ServerLevel.java canSpreadFireAround | #111 | done | #677 | the_game_rule_and_the_distance_of_players_stop_fire |
| BLK-0341 | Choice of fire: soul fire depending on the support, fire on faces | world/level/block/BaseFireBlock.java getState | #112 | done | #677 | a_fire_without_its_floor_goes_without_particles |
| BLK-0342 | Lighting a Nether portal with fire | world/level/block/BaseFireBlock.java onPlace | #113 | todo | | |
| BLK-0343 | Entities in fire: ignition and damage | world/level/block/BaseFireBlock.java entityInside | #113 | wip |  | `game::hazards::tests::fire_catches_after_a_second_burns_after_and_water_puts_it_out` (missing: dropped items are not burnt) |
| BLK-0344 | Campfire: lighting by a flaming projectile | world/level/block/CampfireBlock.java onProjectileHit | #113 | todo | | |
| BLK-0345 | Campfire: extinguishing by water and ejection | world/level/block/CampfireBlock.java douse | #113 | todo | | |
| BLK-0346 | TNT: priming by redstone, fire or projectile, gamerule tnt_explodes | world/level/block/TntBlock.java prime | #116 | done |  | a_signal_lights_it_and_it_goes_after_its_fuse, fire_which_eats_it_lights_it, flint_and_steel_lights_the_tnt_in_front_and_wears, a_burning_arrow_lights_tnt |
| BLK-0347 | TNT primed by an explosion with a shortened delay | world/level/block/TntBlock.java wasExploded | #116 | done | | another_tnt_goes_off_soon_after |
| BLK-0348 | Bed: sleep, spawn, explosion where the rule requires it | world/level/block/AbstractBedBlock.java useWithoutItem | #112 | todo | | |
| BLK-0349 | Respawn anchor: charging | world/level/block/RespawnAnchorBlock.java useItemOn | #115 | todo | | |
| BLK-0350 | Respawn anchor: explosion outside the allowed dimension | world/level/block/RespawnAnchorBlock.java explode | #115 | todo | | |
| BLK-0351 | Search for a respawn position near the anchor | world/level/block/RespawnAnchorBlock.java findStandUpPosition | #115 | todo | | |
| BLK-0352 | Portal destroyed if the frame is broken | world/level/block/NetherPortalBlock.java updateShape | #115 | todo | | |
| BLK-0353 | Pattern of the 12 frames with eyes of the End portal | world/level/block/EndPortalFrameBlock.java getOrCreatePortalShape | #114 | todo | | |
| BLK-0354 | Placing the eyes and activating the End portal | world/item/EnderEyeItem.java useOn | #111 | todo | | |
| BLK-0355 | Maps: decorations of players and item frames | world/level/saveddata/maps/MapItemSavedData.java tickCarriedBy | #116 | wip | #873 | `game::maps::tests::markers_stand_where_vanilla_puts_them` (missing: no item frames) |
| BLK-0356 | Maps: incremental sending of pixels and decorations | world/level/saveddata/maps/MapItemSavedData.java getUpdatePacket | #116 | done | #873 | `game::maps::tests::a_map_in_hand_is_drawn_and_sent` |
| BLK-0357 | Maps: banner markers | world/level/saveddata/maps/MapItemSavedData.java toggleBanner | #116 | todo | | |
| BLK-0358 | Maps: drawing the terrain around the holder | world/item/MapItem.java update | #111 | done | #859, #873 | `map::tests::maps_are_drawn_as_vanilla_draws_them` |
| BLK-0359 | Trial vault: states depending on player proximity | world/level/block/entity/vault/VaultState.java tickAndGetNext | #185 | done | | game/vaults/tests.rs it_wakes_for_a_player_close_by |
| BLK-0360 | Vault: key, per-player loot, a single reward | world/level/block/entity/vault/VaultBlockEntity.java tryInsertKey | #185 | done | | game/vaults/tests.rs a_key_opens_it |
| BLK-0361 | Block entity: full NBT and identifier | world/level/block/entity/BlockEntity.java saveWithFullMetadata | #184 | todo | | |
| BLK-0362 | Block entity: client update packet and tag | world/level/block/entity/BlockEntity.java getUpdatePacket | #184 | todo | | |
| BLK-0363 | Transfer of components between item and block entity on placement and breaking | world/level/block/entity/BlockEntity.java collectComponents | #184 | todo | | |
| BLK-0364 | Container contents dropped on removal | world/level/block/entity/BlockEntity.java preRemoveSideEffects | #184 | todo | | |
| BLK-0365 | Deferred loot generated on first access with a seed | world/level/block/entity/RandomizableContainerBlockEntity.java getItem | #738 | wip | | `game::window::loot_tests`: chests and barrels, on opening, breaking and removal; not the other containers |
| BLK-0366 | Containers locked by an item predicate | world/level/block/entity/BaseContainerBlockEntity.java canOpen | #184 | todo | | |
| BLK-0367 | Opener count: sounds, open state and periodic recheck | world/level/block/entity/ContainerOpenersCounter.java recheckOpeners | #185 | todo | | |
| BLK-0368 | Double chests: pairing and combined inventory | world/level/block/ChestBlock.java combine | #113 | done | | `a_double_chest_is_one_container_its_right_half_first`, `a_double_chest_has_two_lids_and_one_sound` |
| BLK-0369 | Chest blocked by a block above or a cat | world/level/block/ChestBlock.java isChestBlockedAt | #113 | wip | | `a_block_which_conducts_redstone_above_keeps_it_shut` (missing: a sitting cat does not keep it shut) |
| BLK-0370 | Hopper: 8-tick cooldown, push then suck | world/level/block/entity/HopperBlockEntity.java pushItemsTick | #185 | done | #907 | an_item_goes_through_every_eight_ticks |
| BLK-0371 | Hopper: cooldown adjustment between hoppers | world/level/block/entity/HopperBlockEntity.java tryMoveInItem | #185 | done | #907 | an_empty_hopper_given_an_item_waits_less_if_it_has_had_its_tick |
| BLK-0372 | Insertion and extraction by face of containers | world/level/block/entity/HopperBlockEntity.java canPlaceItemInContainer | #185 | done | #907 | a_furnace_takes_and_gives_by_its_faces, a_brewing_stand_takes_by_its_faces |
| BLK-0373 | Hopper: items on the ground and container entities | world/level/block/entity/HopperBlockEntity.java suckInItems | #185 | wip | #907 | only_what_lies_over_a_hopper_is_taken_and_some_blocks_do_not_cover_it (missing: no container entities) |
| BLK-0374 | Furnaces: XP accumulated per recipe | world/level/block/entity/AbstractFurnaceBlockEntity.java awardUsedRecipesAndPopExperience | #184 | done | #557, #894 | taking_the_result_gives_its_experience_once, a_broken_furnace_leaves_the_experience_it_owes |
| BLK-0375 | Beacon: pyramid levels | world/level/block/entity/BeaconBlockEntity.java updateBase | #184 | done | #PRNUM | game::beacons::tests::the_levels_are_the_whole_layers_under_it |
| BLK-0376 | Beacon: beam, occlusion and colors | world/level/block/entity/BeaconBlockEntity.java tick | #184 | done | #PRNUM | game::beacons::tests::what_is_opaque_over_it_stops_the_beam_and_glass_does_not |
| BLK-0377 | Beacon: effects and range depending on the level | world/level/block/entity/BeaconBlockEntity.java applyEffects | #184 | done | #PRNUM | game::beacons::tests::it_gives_its_power_as_far_as_its_levels_say, four_levels_double_the_power_or_add_regeneration |
| BLK-0378 | Conduit: activation, effect and attack of monsters | world/level/block/entity/ConduitBlockEntity.java serverTick | #185 | todo | | |
| BLK-0379 | Beehive: stored bees, durations, honey and exit conditions | world/level/block/entity/BeehiveBlockEntity.java tickOccupants | #184 | todo | | |
| BLK-0380 | Beehive: harvesting, smoke and aggressive bees | world/level/block/BeehiveBlock.java angerNearbyBees | #113 | todo | | |
| BLK-0381 | Bell: alert and highlighting of raiders | world/level/block/entity/BellBlockEntity.java updateEntities | #184 | todo | | |
| BLK-0382 | Jukebox: playback and signal | world/level/block/entity/JukeboxBlockEntity.java tickWithRecord | #185 | done | #1157 | game::jukebox::tests::a_disc_put_in_plays_and_gives_its_signals |
| BLK-0383 | Jukebox: playlist and looping | world/level/block/entity/JukeboxBlockEntity.java advancePlaylist | #185 | todo | | |
| BLK-0384 | Lectern: page, pulse and comparator signal | world/level/block/entity/LecternBlockEntity.java setPage | #185 | done | #1146 | game::lectern::tests::the_signal_follows_the_page, a_turned_page_gives_a_pulse |
| BLK-0385 | Signs: editing, editor lock and filtering | world/level/block/entity/SignBlockEntity.java updateSignText | #185 | wip | #866 | game::signs::tests::what_is_typed_is_kept_and_shown_to_all, an_editor_closes_on_who_goes_and_on_a_block_which_changes (missing: no filtering) |
| BLK-0386 | Signs: commands on click and wax | world/level/block/entity/SignBlockEntity.java executeClickCommandsIfPresent | #185 | wip | #866 | game::signs::tests::a_click_runs_the_commands_only_of_a_sign_which_may (missing: no dialog or custom click) |
| BLK-0387 | Command blocks: impulse, chain, repeat, conditional modes | world/level/block/entity/CommandBlockEntity.java scheduleTick | #184 | todo | | |
| BLK-0388 | Execution and output of a command block | world/level/BaseCommandBlock.java performCommand | #112 | todo | | |
| BLK-0389 | Structure block: saving an area as a template | world/level/block/entity/StructureBlockEntity.java saveStructure | #66 | todo | | |
| BLK-0390 | Structure block: loading with rotation, mirror and integrity | world/level/block/entity/StructureBlockEntity.java placeStructure | #66 | todo | | |
| BLK-0391 | Jigsaw block: manual generation | world/level/block/entity/JigsawBlockEntity.java generate | #66 | todo | | |
| BLK-0392 | Suspicious sand and gravel: brushing and loot | world/level/block/entity/BrushableBlockEntity.java brush | #184 | done | #1136 | game::brushing::tests |
| BLK-0393 | Creaking heart: protector, resin and signal | world/level/block/entity/CreakingHeartBlockEntity.java serverTick | #185 | todo | | |
| BLK-0394 | Shulker box: opening pushing entities | world/level/block/entity/ShulkerBoxBlockEntity.java moveCollidedEntities | #185 | todo | | |
| BLK-0395 | Shulker box: contents kept on breaking | world/level/block/ShulkerBoxBlock.java playerWillDestroy | #115 | done | #492, #979 | `game::drops::entity::tests::a_shulker_box_keeps_what_it_holds` |
| BLK-0396 | Shelf: item swapping | world/level/block/entity/ShelfBlockEntity.java swapItemNoUpdate | #185 | done | #892 | `game::shelves::tests::each_third_takes_the_whole_stack_and_gives_it_back` |
| BLK-0397 | Shelf: chains of powered shelves swapping with the hotbar | world/level/block/ShelfBlock.java useItemOn | #115 | done | #892 | `game::shelves::tests::a_powered_row_swaps_the_right_end_of_the_hotbar` |
| BLK-0398 | Chiseled bookshelf: slots and signal | world/level/block/entity/ChiseledBookShelfBlockEntity.java updateState | #184 | done | #1170 | game::bookshelves::tests::a_book_goes_into_the_slot_clicked, a_comparator_reads_the_slot_last_touched |
| BLK-0399 | Decorated pot: insertion and wobbling | world/level/block/entity/DecoratedPotBlockEntity.java wobble | #185 | done | #1185 | game::pots::tests::it_takes_one_of_one_kind_at_a_time, a_full_one_and_an_empty_hand_only_shake_it |
| BLK-0400 | Decorated pot broken by a projectile, sherds | world/level/block/DecoratedPotBlock.java onProjectileHit | #114 | done | #1185 | game::pots::tests::a_projectile_breaks_it_unless_the_rule_or_its_shooter_says_no |
| BLK-0401 | Potent sulfur: nauseating gas | world/level/block/entity/PotentSulfurBlockEntity.java applyNauseaEffect | #185 | todo | | |
| BLK-0402 | Potent sulfur: source and range of the gas | world/level/block/entity/PotentSulfurBlockEntity.java findNoxiousGasSourceBlock | #185 | todo | | |
| BLK-0403 | Ender chest: per-player inventory | world/level/block/EnderChestBlock.java useWithoutItem | #114 | done | | `what_is_put_in_follows_the_player_from_chest_to_chest`, `it_opens_as_three_rows_with_its_lid_and_its_sounds` |
| BLK-0404 | Composter: per-item probabilities and ripening | world/level/block/ComposterBlock.java insertItem | #113 | done | #892 | `game::composters::tests::each_kind_of_item_rises_as_often_as_vanillas_provider_says` |
| BLK-0405 | Cauldron filled by a stalactite (water, lava) | world/level/block/AbstractCauldronBlock.java tick | #112 | todo | | |
| BLK-0406 | Item and cauldron interactions | core/cauldron/CauldronInteraction.java interact | #191 | done | #573 | `game::cauldrons::tests::cauldrons_take_and_give_as_vanillas_do` |
| BLK-0407 | Dispenser: registry of behaviors per item | core/dispenser/DispenseBehavior.java dispense | #191 | wip | #908 | (missing: boats, minecarts and others have no behaviour) |
| BLK-0408 | Dispenser: shooting projectiles | core/dispenser/ShootProjectileDispenseBehavior.java execute | #191 | wip | #908 | game::dispensers::tests::what_is_shot_leaves_each_face_as_vanillas_does (missing: not every projectile) |
| BLK-0409 | Dispenser: spawn eggs | core/dispenser/SpawnMobDispenseBehavior.java execute | #191 | done | #973 | `a_dispenser_spawns_from_every_face_but_the_powered_one` |
| BLK-0410 | Dispenser: buckets (filling) | core/dispenser/FillBucketDispenseBehavior.java execute | #191 | done | #908, #964 | game::dispensers::tool_tests::a_bucket_takes_a_source_from_every_side |
| BLK-0411 | Dispenser: buckets (emptying) | core/dispenser/EmptyBucketDispenseBehavior.java execute | #191 | wip | #908 | game::dispensers::tool_tests::a_full_bucket_is_poured (missing: no creature buckets) |
| BLK-0412 | Dispenser: equipping entities | core/dispenser/EquipDispenseBehavior.java execute | #191 | wip | #908 | game::dispensers::tests::a_player_in_front_is_dressed_from_every_side (missing: only players are dressed) |
| BLK-0413 | Dispenser: boats and minecarts | core/dispenser/PlaceBoatDispenseBehavior.java execute | #191 | todo | | |
| BLK-0414 | Dispenser: building the wither and golems | core/dispenser/SpawnWitherFromWitherSkeletonSkullDispenseBehavior.java execute | #191 | todo | | |
| BLK-0415 | Dispenser: shearing, brush, bone meal and other tools | core/dispenser/ShearDispenseBehavior.java execute | #191 | wip | #908 | game::dispensers::tool_tests::bone_meal_grows_what_takes_it game::dispensers::tool_tests::shears_harvest_a_full_hive_and_wear (missing: no brushing) |
| BLK-0416 | Anvil: fall and damage to entities | world/level/block/AnvilBlock.java falling | #112 | done | | an_anvil_hurts_what_it_lands_on |
| BLK-0417 | Anvil: deterioration | world/level/block/AnvilBlock.java damage | #112 | done | #829 | `game::window::anvil_tests::a_taking_may_wear_the_block_until_it_breaks` |
| BLK-0418 | Gravity blocks: falling entity after 2 ticks | world/level/block/FallingBlock.java tick | #114 | done | #947 | game::falling::tests |
| BLK-0419 | Concrete powder hardened on contact with water | world/level/block/ConcretePowderBlock.java updateShape | #113 | done | #931 | concrete_powder_hardens_in_the_first_water_it_meets, concrete_powder_hardens_as_it_lands_beside_water |
| BLK-0420 | Scaffolding: support distance 7 and falling | world/level/block/ScaffoldingBlock.java tick | #115 | wip | #892 | game::place::scaffolding_tests (missing: a click from inside the block while sneaking, the message at the build limit) |
| BLK-0421 | Leaves: distance to logs and decay | world/level/block/LeavesBlock.java randomTick | #114 | done | #627 | distances_follow_the_log_as_it_goes_and_comes_back, leaves_too_far_decay_and_drop |
| BLK-0422 | Crops: growth depending on light | world/level/block/CropBlock.java randomTick | #113 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0423 | Growth speed depending on moist soil and neighbors | world/level/block/CropBlock.java getGrowthSpeed | #114 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0424 | Farmland: moisture and reverting to dirt | world/level/block/FarmlandBlock.java randomTick | #114 | done | #556 | `growing_blocks_tick_at_random_as_vanilla_does`, `a_field_is_tilled_sown_and_harvested`, `game::weather::tests::farmland_in_the_rain_is_watered` |
| BLK-0425 | Trampling of farmland depending on size, fall and griefing | world/level/block/FarmlandBlock.java fallOn | #114 | todo | | |
| BLK-0426 | Pumpkin and melon stems: maturity and fruit | world/level/block/StemBlock.java randomTick | #116 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0427 | Saplings: stages and tree generation | world/level/block/SaplingBlock.java advanceTree | #115 | done | #752, #766 | `saplings_grow_into_the_trees_vanilla_grows`, `a_sapling_moves_on_with_light_one_tick_in_seven`, bone_meal_grows_saplings_and_azaleas_as_vanilla_does |
| BLK-0428 | Tree choice, 2x2 trunks and variant with flowers | world/level/block/grower/TreeGrower.java growTree | #116 | done | #752, #766 | `saplings_grow_into_the_trees_vanilla_grows`, `of_two_squares_the_one_to_the_south_east_is_taken`, `a_flower_counts_two_blocks_to_the_sides_and_one_up_or_down`, bone_meal_grows_saplings_and_azaleas_as_vanilla_does |
| BLK-0429 | Mushrooms: spread limited by density | world/level/block/MushroomBlock.java randomTick | #115 | done | #714 | growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0430 | Sugar cane: growth up to 3 | world/level/block/SugarCaneBlock.java randomTick | #116 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0431 | Cactus: growth and cactus flower | world/level/block/CactusBlock.java randomTick | #113 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0432 | Cactus: contact damage | world/level/block/CactusBlock.java entityInside | #113 | done |  | `game::hazards::tests::contact_with_a_block_hurts_by_its_damage`, `game::mobs::harm::tests::the_blocks_which_hurt_a_player_hurt_a_creature` |
| BLK-0433 | Bamboo: growth up to 16 | world/level/block/BambooStalkBlock.java randomTick | #112 | done | #655 | growing_blocks_tick_at_random_as_vanilla_does, bamboo_grows_to_its_height_and_stops |
| BLK-0434 | Nether vines, cave vines and kelp: age and growth | world/level/block/GrowingPlantHeadBlock.java randomTick | #114 | done | #648 | kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does, a_head_and_its_body_turn_into_each_other |
| BLK-0435 | Vine spread, gamerule spread_vines | world/level/block/VineBlock.java randomTick | #116 | done | #737 | kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does, vines_spread_only_with_their_rule |
| BLK-0436 | Chorus: branching growth | world/level/block/ChorusFlowerBlock.java randomTick | #113 | done | #694 | kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does |
| BLK-0437 | Cocoa: stages | world/level/block/CocoaBlock.java randomTick | #113 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0438 | Nether wart: stages | world/level/block/NetherWartBlock.java randomTick | #115 | done | #548, #556 | warts_grow_at_the_speed_of_the_game_rule, growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0439 | Berry bush: growth | world/level/block/SweetBerryBushBlock.java randomTick | #116 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does |
| BLK-0440 | Berry bush: slowing and damage | world/level/block/SweetBerryBushBlock.java entityInside | #116 | wip | | `game::mobs::harm::tests::the_blocks_which_hurt_a_player_hurt_a_creature` (missing: creatures are not slowed) |
| BLK-0441 | Budding amethyst: crystal growth | world/level/block/BuddingAmethystBlock.java randomTick | #113 | done | #692 | kelp_vines_crystals_and_chorus_grow_at_random_as_vanilla_does |
| BLK-0442 | Grass and mycelium: spread and death without light | world/level/block/SpreadingSnowyBlock.java randomTick | #116 | done | #556 | growing_blocks_tick_at_random_as_vanilla_does, grass_stops_spreading_when_the_light_of_the_evening_falls_under_9 |
| BLK-0443 | Nylium turning back into netherrack | world/level/block/NyliumBlock.java randomTick | #115 | done | #660 | ice_snow_and_nylium_change_at_their_thresholds |
| BLK-0444 | Bone meal: effect per plant and per block | world/level/block/BonemealableBlock.java performBonemeal | #113 | todo | | |
| BLK-0445 | Copper oxidation depending on neighbors at Manhattan distance 4 | world/level/block/ChangeOverTimeBlock.java getNextState | #113 | done | #892 | `the_copper_within_four_steps_slows_hurries_or_stops_it`, `newer_copper_within_four_steps_holds_it_back` |
| BLK-0446 | Removing one stage of copper oxidation (scraping) | world/level/block/WeatheringCopper.java getPrevious | #116 | done | #1019 | `an_axe_takes_wax_off_and_scrapes_one_stage_at_a_time` |
| BLK-0447 | Ice melting in light | world/level/block/IceBlock.java randomTick | #114 | done | #660 | ice_snow_and_nylium_change_at_their_thresholds |
| BLK-0448 | Snow melting in light | world/level/block/SnowLayerBlock.java randomTick | #115 | done | #660 | ice_snow_and_nylium_change_at_their_thresholds |
| BLK-0449 | Frost walker ice: cracks and chain melting | world/level/block/FrostedIceBlock.java tick | #114 | todo | | |
| BLK-0450 | Stalactites and stalagmites: growth | world/level/block/SpeleothemBlock.java randomTick | #115 | done | #696 | growing_blocks_tick_at_random_as_vanilla_does, speleothems_change_shape_as_vanilla_does |
| BLK-0451 | Stalactites: fall and breaking | world/level/block/SpeleothemBlock.java tick | #115 | done | #696 | a_column_without_its_hold_breaks_one_piece_at_a_time, a_stalactite_falls_whole_and_its_tip_hits_by_its_length, a_falling_stalactite_hurts_and_breaks_into_its_item |
| BLK-0452 | Dripping: transfer of water and lava | world/level/block/PointedDripstoneBlock.java maybeTransferFluid | #115 | todo | | |
| BLK-0453 | Icicles: melting and falling | world/level/block/IcicleBlock.java randomTick | #114 | done | #696 | an_icicle_melts_but_not_the_one_the_others_hang_from, a_stalactite_falls_whole_and_its_tip_hits_by_its_length, a_falling_stalactite_hurts_and_breaks_into_its_item |
| BLK-0454 | Big dripleaf: tilting and straightening back | world/level/block/BigDripleafBlock.java tick | #113 | wip #998 | | `game::tilting::tests` |
| BLK-0455 | Eyeblossom open or closed depending on the time, spread to neighbors | world/level/block/EyeblossomBlock.java tryChangingState | #114 | todo | | |
| BLK-0456 | Turtle eggs: hatching | world/level/block/TurtleEggBlock.java randomTick | #116 | todo | | |
| BLK-0457 | Turtle eggs: trampling | world/level/block/TurtleEggBlock.java destroyEgg | #116 | todo | | |
| BLK-0458 | Frogspawn: hatching | world/level/block/FrogspawnBlock.java tick | #114 | todo | | |
| BLK-0459 | Sniffer egg: stages and hatching | world/level/block/SnifferEggBlock.java tick | #115 | todo | | |
| BLK-0460 | Dried ghast: hydration and birth | world/level/block/DriedGhastBlock.java tick | #114 | todo | | |
| BLK-0461 | Mangrove propagule | world/level/block/MangrovePropaguleBlock.java randomTick | #115 | done | #766 | a_propagule_ages_where_it_hangs_and_grows_where_it_stands, bone_meal_grows_saplings_and_azaleas_as_vanilla_does |
| BLK-0462 | Redstone ore lit on contact, random extinguishing | world/level/block/RedStoneOreBlock.java stepOn | #115 | todo | | |
| BLK-0463 | XP of ores on breaking | world/level/block/DropExperienceBlock.java spawnAfterBreak | #114 | todo | | |
| BLK-0464 | Infested block releasing a silverfish | world/level/block/InfestedBlock.java spawnAfterBreak | #60 | todo | | |
| BLK-0465 | Building golems | world/level/block/CarvedPumpkinBlock.java trySpawnGolem | #113 | todo | | |
| BLK-0466 | Building the wither | world/level/block/WitherSkullBlock.java checkSpawn | #116 | todo | | |
| BLK-0467 | Slime: bouncing and no fall damage | world/level/block/SlimeBlock.java fallOn | #115 | todo | | |
| BLK-0468 | Honey: sliding down the sides | world/level/block/HoneyBlock.java entityInside | #114 | todo | | |
| BLK-0469 | Hay: reduced fall damage | world/level/block/HayBlock.java fallOn | #114 | todo | | |
| BLK-0470 | Magma: damage on the ground | world/level/block/MagmaBlock.java stepOn | #114 | done |  | `game::hazards::tests::contact_with_a_block_hurts_by_its_damage`, `game::hazards::tests::magma_spares_who_sneaks`, `game::mobs::harm::tests::the_blocks_which_hurt_a_player_hurt_a_creature` |
| BLK-0471 | Cobweb: slowing | world/level/block/WebBlock.java entityInside | #116 | todo | | |
| BLK-0472 | Powder snow: freezing and passing through | world/level/block/PowderSnowBlock.java entityInside | #115 | todo | | |
| BLK-0473 | Powder snow: collision depending on boots and fall | world/level/block/PowderSnowBlock.java getCollisionShape | #115 | done | | `game::hazards::tests::leather_boots_stand_on_powder_snow` |
| BLK-0474 | Wither rose: effect on contact | world/level/block/WitherRoseBlock.java entityInside | #116 | todo | | |
| BLK-0475 | Double blocks: linked halves and a single drop | world/level/block/DoublePlantBlock.java updateShape | #114 | done | #527 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them, a_tall_plant_broken_by_hand_drops_once_from_either_half, a_tall_plant_that_falls_is_rolled_once, every_block_of_two_halves_goes_whole_with_one_drop |
| BLK-0476 | Support rules per block (faces, tags) | world/level/block/state/BlockBehaviour.java canSurvive | #116 | wip | #527 | plants_hold_and_break_as_vanilla_says, plants_are_placed_as_vanilla_places_them (missing: some blocks have no rule) |
| BLK-0477 | Breaking speed depending on tool and hardness | world/level/block/state/BlockBehaviour.java getDestroyProgress | #116 | todo | | |
| BLK-0478 | Drops via loot table with tool, gamerule block_drops | world/level/block/Block.java dropResources | #113 | todo | | |
| BLK-0479 | Random position and velocity of block drops | world/level/block/Block.java popResource | #113 | todo | | |
| BLK-0480 | Entities moved up when a block grows under them | world/level/block/Block.java pushEntitiesUp | #113 | todo | | |
| BLK-0481 | Cake and candle on cake | world/level/block/CakeBlock.java eat | #113 | done | | `game::snacks::tests` |
| BLK-0482 | Candles: lighting and extinguishing | world/level/block/AbstractCandleBlock.java onProjectileHit | #112 | todo | | |
| BLK-0483 | Bell ringing by click, projectile, redstone and explosion | world/level/block/BellBlock.java onHit | #113 | wip | #971 | `game::sound_blocks::tests` (missing: no wind charge rings it) |
| BLK-0484 | Dragon egg teleported on click | world/level/block/DragonEggBlock.java teleport | #114 | todo | | |
| BLK-0485 | Enchanting table: detection of bookshelves | world/level/block/EnchantingTableBlock.java isValidBookShelf | #114 | done | #833 | `game::window::enchanting_tests::bookshelves_two_blocks_away_count_unless_something_is_between` |
| BLK-0486 | Order of use: item on block, then block without item, then item | world/level/block/state/BlockBehaviour.java useItemOn | #116 | todo | | |
| BLK-0487 | Placing a block by item: context, validation, survival, consumption, sound and game event | world/item/BlockItem.java place | #111 | todo | | |
| BLK-0488 | Placement refused if an entity obstructs the collision shape | world/item/BlockItem.java canPlace | #111 | todo | | |
| BLK-0489 | Block state imposed by the block_state component on placement | world/item/BlockItem.java updateBlockStateFromTag | #111 | todo | | |
| BLK-0490 | Block entity data carried by the item applied on placement, reserved to operators for some types | world/item/BlockItem.java updateCustomBlockEntityTag | #111 | todo | | |
| BLK-0491 | Orientation of a placed block depending on look direction and clicked face | world/item/context/BlockPlaceContext.java getNearestLookingDirections | #112 | todo | | |
| BLK-0492 | Choice between ground variant and wall variant | world/item/StandingAndWallBlockItem.java getPlacementState | #112 | todo | | |
| BLK-0493 | Placing tall blocks with preparation of the upper half | world/item/DoubleHighBlockItem.java placeBlock | #111 | todo | | |
| BLK-0494 | Scaffolding placement extended at a distance | world/item/ScaffoldingBlockItem.java updatePlacementContext | #112 | wip | #892 | game::place::scaffolding_tests (missing: a click from inside the block while sneaking, the message at the build limit) |
| BLK-0495 | Knowledge book unlocking recipes | world/item/KnowledgeBookItem.java use | #111 | todo | | |
| BLK-0496 | Opening and resolving a written book | world/item/WrittenBookItem.java use | #112 | todo | | |
| BLK-0497 | Falling block: creation, fall, placement if replaceable, otherwise item dropped | world/entity/item/FallingBlockEntity.java tick | #55 | done | #947 | game::falling::tests |
| BLK-0498 | Concrete powder: stops on contact with water while falling | world/entity/item/FallingBlockEntity.java tick | #111 | done | #931 | concrete_powder_hardens_in_the_first_water_it_meets |
| BLK-0499 | Falling block: damage to entities, wear of anvils | world/entity/item/FallingBlockEntity.java causeFallDamage | #55 | done | | an_anvil_hurts_what_it_lands_on, an_anvil_wears_as_it_lands_and_breaks_in_the_end, the_entry_says_how_much_a_falling_block_hurts |
| BLK-0500 | Falling block: restoring the block entity, max lifetime, portal passage to the End | world/entity/item/FallingBlockEntity.java tick | #55 | wip | #947 | one_which_stays_too_long_in_the_air_is_given_up (missing: no passage to the End) |
| BLK-0501 | Primed TNT: fuse, physics, explosion 4, gamerule tnt_explodes | world/entity/item/PrimedTnt.java tick | #111 | wip |  | it_hops_as_it_is_lit_and_comes_down, a_tnt_which_burns_down_digs_a_hole, a_tnt_is_thrown_and_keeps_its_fuse (missing: currents do not push it) |
| BLK-0502 | TNT that went through a portal: does not damage portals | world/entity/item/PrimedTnt.java USED_PORTAL_DAMAGE_CALCULATOR | #111 | todo | | |
| BLK-0503 | Block collisions: sweeping a box, neighbors with overflowing shapes and moving piston | world/level/BlockCollisions.java computeNext | #112 | done | #917, #894 | a_piston_which_faces_up_lifts_what_is_on_it, no_shape_reaches_further_than_the_lazy_reading_looks, collision::tests |
| BLK-0504 | Main supporting block under an entity | world/level/CollisionGetter.java findSupportingBlock | #55 | todo | | |
| BLK-0505 | Block placement prevented by blocking entities | world/level/EntityGetter.java isUnobstructed | #112 | todo | | |
| BLK-0506 | Collision depending on the entity (sneaking, above, held item, walking on fluid) | world/phys/shapes/EntityCollisionContext.java isAbove | #116 | todo | | |
| BLK-0507 | Minecart: ignores the block below the rail and the slope | world/phys/shapes/MinecartCollisionContext.java getCollisionShape | #116 | todo | | |
| BLK-0508 | Bucket: picking up a source (water, lava, powder snow), criterion and gameevent | world/item/BucketItem.java use | #111 | todo | | |
| BLK-0509 | Bucket: placing a fluid, filling a waterloggable block, breaking the replaceable block | world/item/BucketItem.java emptyContents | #111 | todo | | |
| BLK-0510 | Powder snow bucket: places and gives back the empty bucket | world/item/SolidBucketItem.java useOn | #112 | done | | `game::snacks::tests`, `game::dispensers::tool_tests` |
| BLK-0511 | Flint and steel: lights fire, campfire, candles and uses durability | world/item/FlintAndSteelItem.java useOn | #111 | todo | | |
| BLK-0512 | Fire charge: lights, or projectile from a dispenser | world/item/FireChargeItem.java useOn | #111 | todo | | |
| BLK-0513 | Bone meal: growing fertilizable blocks, consumption | world/item/BoneMealItem.java growCrop | #111 | todo | | |
| BLK-0514 | Bone meal underwater: seagrass and corals depending on the biome | world/item/BoneMealItem.java growWaterPlant | #111 | todo | | |
| BLK-0515 | Spawn egg on a spawner: changes the mob | world/item/SpawnEggItem.java useOn | #112 | done | #985 | `an_egg_sets_what_a_spawner_spawns`, `an_operators_egg_gives_a_spawner_its_data`, `a_spawner_which_does_not_work_takes_no_egg` |
| BLK-0516 | Water bottle on dirt: mud | world/item/PotionItem.java useOn | #112 | done | #1036 | `water_from_any_potion_bottle_makes_mud_and_leaves_what_it_leaves` |
| BLK-0517 | Shears: stopping the growth of a plant, wear when mining | world/item/ShearsItem.java useOn | #112 | todo | | |
| BLK-0518 | Dye, ink, glow ink and wax on a sign | world/item/SignApplicator.java tryApplyToSign | #112 | done | #866 | game::signs::tests::dyes_ink_and_wax_change_a_sign_and_are_used_up |
| BLK-0519 | Wax on copper (double chests included) | world/item/HoneycombItem.java useOn | #111 | wip #1019 | | `game::transform::tests` |
| BLK-0520 | Brush: progressive brushing of suspicious blocks | world/item/BrushItem.java onUseTick | #111 | done | #1136 | game::brushing::tests::ten_strokes_free_what_is_inside |
| BLK-0521 | Debug stick: cycles a block's properties | world/item/DebugStickItem.java useOn | #111 | todo | | |
| BLK-0522 | Placing on a fluid (lily pad, frogspawn) | world/item/PlaceOnFluidBlockItem.java use | #111 | wip #988 | | `game::place::water_plant_tests` |
| BLK-0523 | Shovel, axe, hoe: data-driven block transformations (conditions, face, loot, sound, wear) | world/item/component/BlockTransformers.java bootstrap | #112 | done | #1019 | `every_transformer_of_the_datapack_is_read_whole`, `an_axe_strips_logs_along_each_axis_and_from_either_hand`, `a_shovel_digs_a_path_under_air_from_any_face_but_below` |
| BLK-0524 | Axe on copper: deoxidation and wax removal, doors and double chests | world/item/component/BlockTransformers.java copper | #112 | wip #1019 | | `game::transform::tests` |
| BLK-0525 | Compass on a lodestone: binding and target tracking | world/item/CompassItem.java useOn | #111 | todo | | |
