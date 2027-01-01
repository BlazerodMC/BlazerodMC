# Parity: Fluids

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| FLU-0001 | `empty` fluid | reports/registries.json (fluid) | #186 | done | #547 | `fluid::tests::what_each_state_holds_and_asks_is_vanillas` |
| FLU-0002 | `lava` fluid | reports/registries.json (fluid) | #186 | done | #547 | `fluid::tests::what_each_state_holds_and_asks_is_vanillas` |
| FLU-0003 | `water` fluid | reports/registries.json (fluid) | #186 | done | #547 | `fluid::tests::what_each_state_holds_and_asks_is_vanillas` |
| FLU-0004 | Recomputation of a non-source fluid then propagation | world/level/material/FlowingFluid.java tick | #186 | done | #547 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0005 | Priority to downward flow, sideways too if 3 adjacent sources | world/level/material/FlowingFluid.java spread | #186 | done | #547 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0006 | Search for the closest slope (water 4, lava 2 or 4) | world/level/material/FlowingFluid.java getSpread | #186 | done | #547 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0007 | Level derived from neighbors, falling column and source formation | world/level/material/FlowingFluid.java getNewLiquid | #186 | done | #547 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0008 | water_source_conversion gamerule | world/level/material/WaterFluid.java canConvertToSource | #186 | done | #547 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0009 | lava_source_conversion gamerule | world/level/material/LavaFluid.java canConvertToSource | #186 | done | #547 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0010 | Flow blocked by the collision shapes of faces | world/level/material/FlowingFluid.java canPassThroughWall | #186 | done | #547 | `fluid::tests::shapes_let_through_as_vanillas` |
| FLU-0011 | Blocks washed away by the fluid with drops; liquid containers filled | world/level/material/FlowingFluid.java spreadTo | #186 | done | #547 | `game::fluids::tests::a_head_washed_away_keeps_whose_it_is`, `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0012 | Water: 5-tick delay, decay 1 | world/level/material/WaterFluid.java getTickDelay | #186 | done | #547 | `game::fluids::tests::water_flows_one_block_every_five_ticks_and_dries_without_its_source` |
| FLU-0013 | Lava: delay 30 (10 if fast), random slowdown when the level rises | world/level/material/LavaFluid.java getSpreadDelay | #186 | done | #547, #1250 | `fluid::tests::whole_flows_are_vanillas_step_by_step`, `game::level::height_tests::lava_is_fast_in_the_nether_and_water_evaporates_only_there`, `game::nether_rules_tests::in_the_nether_water_smokes_away_and_lava_runs_far` |
| FLU-0014 | Lava setting nearby blocks on fire, within the allowed radius around players | world/level/material/LavaFluid.java randomTick | #186 | done | #682 | `block::tests::lava_lights_fires_as_vanilla_does`, `game::fire::tests::lava_sets_planks_alight` |
| FLU-0015 | Lava flowing onto water: stone | world/level/material/LavaFluid.java spreadTo | #186 | done | #552 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0016 | Lava and water contact: obsidian or cobblestone | world/level/block/LiquidBlock.java shouldSpreadLiquid | #186 | done | #552 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0017 | Lava on soul soil touching blue ice: basalt | world/level/block/LiquidBlock.java shouldSpreadLiquid | #186 | done | #552 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0018 | Water in horizontal contact with blue ice: frosted ice | world/level/block/LiquidBlock.java shouldSpreadLiquid | #186 | done | #552 | `fluid::tests::whole_flows_are_vanillas_step_by_step` |
| FLU-0019 | Upward and downward bubble columns | world/level/block/BubbleColumnBlock.java updateColumn | #186 | done | | `post_processing::tests::a_column_rises_when_water_comes_and_falls_with_its_floor` |
| FLU-0020 | Current vector pushing entities and items | world/level/material/FlowingFluid.java getFlow | #186 | wip | #1124, #1205, #1335 | `game::fishing::tests::running_water_carries_a_bobber`, `game::riding::afloat::running_water_carries_a_boat`, `game::item_float_tests::running_water_carries_an_item`, `game::item_float_tests::running_water_carries_an_orb` (lacks: creatures are not pushed) |
| FLU-0021 | Bucket pickup of sources only | world/level/block/LiquidBlock.java pickupBlock | #186 | done | #562 | `fluid::tests::buckets_pour_and_take_as_vanillas` |
