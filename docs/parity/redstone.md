# Parity: Redstone

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| RED-0001 | `brush_armadillo` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | todo | | |
| RED-0002 | `charge_respawn_anchor` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | done | | game::dispensers::tool_tests::glowstone_charges_an_anchor_up_to_four |
| RED-0003 | `convert_to_mud` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | done | #908 | game::dispensers::tool_tests::a_bottle_of_water_makes_dirt_mud |
| RED-0004 | `drop_item` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | done | #908 | game::dispensers::tests::what_has_no_use_of_its_own_is_dropped_and_never_put_into_a_container |
| RED-0005 | `empty_bucket` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | wip | #908 | game::dispensers::tool_tests::a_full_bucket_is_poured (missing: fish and powder snow buckets are not poured) |
| RED-0006 | `equip` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | wip | #908 | game::dispensers::tests::who_may_not_be_dressed_is_passed_by (missing: creatures are not dressed) |
| RED-0007 | `equip_chest` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | todo | | |
| RED-0008 | `equip_sulfur_cube` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | todo | | |
| RED-0009 | `fill_bottle` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | done | #908 | game::dispensers::tool_tests::a_full_hive_fills_the_bottle_with_honey |
| RED-0010 | `fill_bucket` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | done | #908 | game::dispensers::tool_tests::a_bucket_takes_a_source_from_every_side |
| RED-0011 | `grow_plant` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | wip | #908 | game::dispensers::tool_tests::bone_meal_grows_what_takes_it (missing: no fungi, mushrooms, moss, nylium or flowers on grass) |
| RED-0012 | `ignite` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | done | #1024 | `flint_and_steel_sets_fire_and_wears`, `flint_and_steel_lights_the_tnt_in_front_and_wears` |
| RED-0013 | `insert_into_container` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | todo | | |
| RED-0014 | `place_armor_stand` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | todo | | |
| RED-0015 | `place_block` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | done | | game::dispensers::tool_tests::a_shulker_box_is_placed_with_what_it_holds |
| RED-0016 | `place_boat` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | todo | | |
| RED-0017 | `place_minecart` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | todo | | |
| RED-0018 | `shear` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | wip | | game::dispensers::tool_tests::shears_harvest_a_full_hive_and_wear, shears_take_the_wool_of_the_sheep_in_front (missing: leashes, other shearable creatures) |
| RED-0019 | `shoot_projectile` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | wip | #908 | game::dispensers::tests::what_is_shot_leaves_each_face_as_vanillas_does (missing: no wind charge, fire charge or firework rocket) |
| RED-0020 | `spawn_golem_from_carved_pumpkin` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | todo | | |
| RED-0021 | `spawn_mob` dispenser behavior | reports/registries.json (dispense_behavior_type) | #187 | done | #973 | `a_dispenser_spawns_from_every_face_but_the_powered_one`, `a_dispenser_keeps_an_egg_which_makes_nothing` |
| RED-0022 | `spawn_tnt` dispenser behavior | reports/registries.json (dispense_behavior_type) | #188 | done | | game::dispensers::tool_tests::tnt_comes_out_lit_in_front_of_every_face, neither_lights_tnt_where_the_rules_forbid_it |
| RED-0023 | `spawn_wither_from_wither_skeleton_skull` dispenser behavior | reports/registries.json (dispense_behavior_type) | #188 | todo | | |
| RED-0024 | `transform_block` dispenser behavior | reports/registries.json (dispense_behavior_type) | #188 | todo | | |
| RED-0025 | Neighbor update order: west, east, down, up, north, south | world/level/redstone/NeighborUpdater.java updateNeighborsAtExceptFromFacing | #190 | done | #782 | world_change::tests::neighbour_updates_match_vanilla, block::redstone::tests::circuits_as_in_vanilla |
| RED-0026 | Shape updates in an order distinct from that of neighbor updates | world/level/block/state/BlockBehaviour.java updateNeighbourShapes | #190 | done | #782 | world_change::tests::neighbour_updates_match_vanilla |
| RED-0027 | Depth-first queue: generated updates go before the rest, in their emission order | world/level/redstone/CollectingNeighborUpdater.java runUpdates | #190 | done | #782 | block::redstone::tests::circuits_as_in_vanilla |
| RED-0028 | Limit of chained updates (max-chained-neighbor-updates), excess ignored with an error | world/level/redstone/CollectingNeighborUpdater.java addAndRun | #190 | done | #782 | world_change::tests::the_chain_stops_at_the_configured_number_of_updates |
| RED-0029 | Comparators notified through a conductive block when an analog signal changes | world/level/Level.java updateNeighbourForOutputSignal | #188 | done | #841 | block::redstone::tests::comparators::a_container_which_changes_tells_the_comparator_by_itself |
| RED-0030 | "Run during this tick" test used by redstone | world/ticks/LevelTicks.java willTickThisTick | #190 | done | #803 | block::redstone::tests::a_torch_about_to_tick_asks_for_no_other_tick |
| RED-0031 | Vibration frequencies 1 to 15 per game event | world/level/gameevent/vibrations/VibrationSystem.java getGameEventFrequency | #190 | todo | | |
| RED-0032 | Vibration ignored if another one is in flight | world/level/gameevent/vibrations/VibrationSystem.java handleGameEvent | #190 | todo | | |
| RED-0033 | Occlusion of vibrations by wool | world/level/gameevent/vibrations/VibrationSystem.java isOccluded | #190 | todo | | |
| RED-0034 | Vibrations suppressed: sneaking, spectator, dampening entity or block | world/level/gameevent/vibrations/VibrationSystem.java isValidVibration | #190 | todo | | |
| RED-0035 | Selection between vibrations of the same tick by distance then frequency | world/level/gameevent/vibrations/VibrationSelector.java shouldReplaceVibration | #190 | todo | | |
| RED-0036 | Travel time of one tick per block, neighboring chunks required to be ticked on reception | world/level/gameevent/vibrations/VibrationSystem.java tick | #190 | todo | | |
| RED-0037 | Sculk sensor: power according to distance and remembered frequency | world/level/block/entity/SculkSensorBlockEntity.java onReceiveVibration | #189 | todo | | |
| RED-0038 | Sculk sensor: active and cooldown phases, resonance through amethyst | world/level/block/SculkSensorBlock.java activate | #189 | todo | | |
| RED-0039 | Calibrated sensor: frequency filter by back signal | world/level/block/entity/CalibratedSculkSensorBlockEntity.java canReceiveVibration | #189 | todo | | |
| RED-0040 | Redstone wire: incoming power from neighboring blocks | world/level/block/RedstoneWireBlock.java getBlockSignal | #189 | done | #786 | block::redstone::tests::circuits_as_in_vanilla |
| RED-0041 | Redstone wire: going up, going down and decay of 1 | world/level/redstone/RedstoneWireEvaluator.java getIncomingWireSignal | #190 | done | #786 | block::redstone::tests::wire_loses_one_of_its_power_at_each_block, block::redstone::tests::circuits_as_in_vanilla |
| RED-0042 | Default evaluator: neighbor updates in the iteration order of a HashSet of positions | world/level/redstone/DefaultRedstoneWireEvaluator.java updatePowerStrength | #190 | done | #786 | block::redstone::tests::circuits_as_in_vanilla |
| RED-0043 | Experimental evaluator (redstone_experiments flag): ordered turning off then turning on | world/level/redstone/ExperimentalRedstoneWireEvaluator.java updatePowerStrength | #190 | todo | | |
| RED-0044 | Experimental orientation drawn at random when the source is unknown | world/level/redstone/Orientation.java random | #190 | todo | | |
| RED-0045 | Strong and weak power through conductive blocks | world/level/SignalGetter.java getSignal | #188 | done | #782 | block::redstone::tests::circuits_as_in_vanilla |
| RED-0046 | Maximum signal of the six neighbors | world/level/SignalGetter.java getBestNeighborSignal | #188 | done | #786 | block::redstone::tests::circuits_as_in_vanilla |
| RED-0047 | Diodes: tick priorities according to orientation and state | world/level/block/DiodeBlock.java checkTickOnNeighbor | #188 | done | #841 | block::redstone::tests::circuits_as_in_vanilla |
| RED-0048 | Repeater: short pulse extended to its delay duration | world/level/block/DiodeBlock.java tick | #188 | done | #835 | block::redstone::tests::a_pulse_shorter_than_the_delay_comes_out_as_long_as_the_delay |
| RED-0049 | Locking a repeater from the side | world/level/block/RepeaterBlock.java isLocked | #189 | done | #841 | block::redstone::tests::comparators::a_comparator_at_its_side_holds_a_repeater |
| RED-0050 | Comparator: comparison and subtraction modes | world/level/block/ComparatorBlock.java calculateOutputSignal | #188 | done | #841 | block::redstone::tests::comparators::what_comes_from_the_side_is_compared_or_taken_away |
| RED-0051 | Comparator: analog signal reading through a block and item frames | world/level/block/ComparatorBlock.java getInputSignal | #188 | wip | #841 | block::redstone::tests::comparators::a_block_behind_or_behind_a_conductor_shows_how_full_it_is (missing: no item frames) |
| RED-0052 | Torch: 2-tick delay, burnout after 8 toggles in 60 ticks, recovery after 160 | world/level/block/RedstoneTorchBlock.java tick | #189 | done | #803 | block::redstone::tests::a_torch_remembers_its_toggles_for_sixty_ticks, block::redstone::tests::circuits_as_in_vanilla |
| RED-0053 | Observer: 2-tick pulse on shape change | world/level/block/ObserverBlock.java tick | #189 | done | #845 | block::redstone::tests::an_observer_pulses_for_two_ticks_two_ticks_after_what_it_watches_changes |
| RED-0054 | Lamp: delayed turning off | world/level/block/RedstoneLampBlock.java tick | #189 | done | #782 | block::redstone::tests::a_lever_lights_a_lamp_which_goes_out_four_ticks_later |
| RED-0055 | Copper bulb: toggles on rising edge | world/level/block/CopperBulbBlock.java checkAndFlip | #188 | todo | | |
| RED-0056 | Buttons: duration per material, activation by arrows | world/level/block/ButtonBlock.java checkPressed | #188 | wip | #894 | block::redstone::tests::a_button_lets_go_by_itself (missing: arrows press no button) |
| RED-0057 | Pressure plates: detection, hold, weighted signal | world/level/block/BasePressurePlateBlock.java checkPressed | #188 | done | | game::plates::tests::a_player_presses_a_plate_which_comes_up_after_they_leave |
<<<<<<< HEAD
| RED-0058 | Tripwire hooks and tripwires: arming the line and disarming | world/level/block/TripWireHookBlock.java calculateState | #189 | todo | | |
| RED-0059 | Daylight detector: sun angle and inverted mode | world/level/block/DaylightDetectorBlock.java updateSignalStrength | #188 | done | #188 | game::daylight::tests |
=======
| RED-0058 | Tripwire hooks and tripwires: arming the line and disarming | world/level/block/TripWireHookBlock.java calculateState | #189 | wip #1089 | | game::plates::string_tests |
| RED-0059 | Daylight detector: sun angle and inverted mode | world/level/block/DaylightDetectorBlock.java updateSignalStrength | #188 | todo | | |
>>>>>>> origin/main
| RED-0060 | Target: power according to impact accuracy, duration according to the projectile | world/level/block/TargetBlock.java updateRedstoneOutput | #189 | done | #928 | a_target_gives_a_signal_20_ticks_after_an_arrow_and_8_after_a_snowball, the_middle_of_a_target_gives_15_and_its_edge_1 |
| RED-0061 | Lightning rod: pulse on impact | world/level/block/LightningRodBlock.java onLightningStrike | #189 | todo | | |
| RED-0062 | Trapped chest: signal according to the number of openers | world/level/block/TrappedChestBlock.java getSignal | #189 | todo | | |
| RED-0063 | Detector rail and analog signal of minecarts | world/level/block/DetectorRailBlock.java checkPressed | #188 | todo | | |
| RED-0064 | Powered rails: limited-distance propagation along the track | world/level/block/PoweredRailBlock.java findPoweredRailSignal | #189 | todo | | |
| RED-0065 | Note block: instrument according to the block below or the head above, through block event | world/level/block/NoteBlock.java triggerEvent | #189 | done | #971 | game::sound_blocks::tests::the_instrument_is_that_of_the_head_above_or_of_the_block_below, game::sound_blocks::tests::a_signal_which_comes_plays_it_once |
| RED-0066 | Dispenser: delay, random slot and item behavior | world/level/block/DispenserBlock.java dispenseFrom | #188 | wip | #908 | game::dispensers::tests::a_signal_makes_a_dispenser_act_four_ticks_later (missing: several items have no behaviour yet, see the rows above) |
| RED-0067 | Dispenser and dropper: quasi-connectivity | world/level/block/DispenserBlock.java neighborChanged | #188 | done | #908 | game::droppers::tests::a_signal_to_the_cell_above_counts_at_the_next_update |
| RED-0068 | Dropper: transfer to a container or ejection | world/level/block/DropperBlock.java getDispenseMethods | #188 | done | #908 | game::droppers::tests::a_dropper_feeds_on_every_side_without_a_sound |
| RED-0069 | Crafter: redstone trigger, ejection of the result and remainders | world/level/block/CrafterBlock.java dispenseFrom | #188 | done | | game::crafters::tests::a_signal_crafts_four_ticks_later_once_and_shows_it_for_six, what_is_made_comes_out_of_the_front_whichever_way_it_is, what_a_recipe_leaves_behind_comes_out_too |
| RED-0070 | Crafter: disabled slots and item distribution | world/level/block/entity/CrafterBlockEntity.java setSlotState | #189 | done | | game::window::crafter_tests::a_hopper_fills_the_slots_which_are_on_evenly, a_hopper_evens_out_what_holds_less |
| RED-0071 | Crafter: comparator signal | world/level/block/entity/CrafterBlockEntity.java getRedstoneSignal | #189 | done | | game::window::crafter_tests::a_comparator_counts_the_slots_taken_and_turned_off |
| RED-0072 | Redstone-controlled doors, with sounds and game events | world/level/block/DoorBlock.java neighborChanged | #188 | wip | | block::redstone::tests::power_on_either_half_opens_a_door_and_its_loss_closes_it (missing: no game event) |
| RED-0073 | Redstone-controlled trapdoors | world/level/block/TrapDoorBlock.java neighborChanged | #189 | done | | block::redstone::tests::circuits_as_in_vanilla |
| RED-0074 | Redstone-controlled fence gates | world/level/block/FenceGateBlock.java neighborChanged | #188 | done | | block::redstone::tests::circuits_as_in_vanilla |
| RED-0075 | Piston: quasi-connectivity (powering of the block above) | world/level/block/piston/PistonBaseBlock.java getNeighborSignal | #189 | done | #862 | block::redstone::tests::pistons::power_above_reaches_a_piston_only_once_it_is_updated, block::redstone::tests::pistons::pistons_as_in_vanilla |
| RED-0076 | Piston: extend, retract and drop events (a short pulse releases the block) | world/level/block/piston/PistonBaseBlock.java checkIfExtend | #189 | done | #862 | block::redstone::tests::pistons::a_sticky_piston_pulls_its_block_back_and_leaves_it_after_a_short_pulse, block::redstone::tests::pistons::pistons_as_in_vanilla |
| RED-0077 | Piston: signal rechecked on event execution, moving blocks finalized | world/level/block/piston/PistonBaseBlock.java triggerEvent | #189 | done | #862 | block::redstone::tests::pistons::pistons_as_in_vanilla, block::redstone::tests::pistons::two_pistons_which_want_the_same_block_neither_double_nor_lose_it |
| RED-0078 | Push reactions: immovable, destroyed, push only, block entities, limits and border | world/level/block/piston/PistonBaseBlock.java isPushable | #189 | done | #862 | block::redstone::tests::pistons::what_holds_items_and_what_cannot_be_moved_stops_a_piston, block::redstone::tests::pistons::nothing_is_pushed_out_of_the_loaded_world_or_past_its_border |
| RED-0079 | Limit of 12 blocks and movement order | world/level/block/piston/PistonStructureResolver.java resolve | #190 | done | #862 | block::redstone::tests::pistons::twelve_blocks_move_and_thirteen_do_not, block::redstone::tests::pistons::pistons_as_in_vanilla |
| RED-0080 | Sticky slime and honey, not sticking to each other | world/level/block/piston/PistonStructureResolver.java addBranchingBlocks | #190 | done | #862 | block::redstone::tests::pistons::slime_drags_what_is_beside_it_but_not_honey, block::redstone::tests::pistons::pistons_as_in_vanilla |
| RED-0081 | Reordering on collision of sticky lines | world/level/block/piston/PistonStructureResolver.java reorderListAtCollision | #190 | done | #862 | block::redstone::tests::pistons::colliding_columns_as_in_vanilla, block::redstone::tests::pistons::two_columns_which_run_into_each_other_are_ordered_as_in_vanilla |
| RED-0082 | Order of placements, drops and updates of a piston movement | world/level/block/piston/PistonBaseBlock.java moveBlocks | #190 | done | #862 | block::redstone::tests::pistons::pistons_as_in_vanilla |
| RED-0083 | Moving block: progress of 0.5 per tick, final placement, loss of waterlogging | world/level/block/piston/PistonMovingBlockEntity.java tick | #190 | done | #862 | block::redstone::tests::pistons::a_piston_pushes_in_three_ticks_and_draws_its_head_back, block::redstone::tests::pistons::a_move_survives_its_chunk_being_unloaded_or_saved_and_loaded_again |
| RED-0084 | Entity pushing by the piston, bounce on slime | world/level/block/piston/PistonMovingBlockEntity.java moveCollidedEntities | #190 | done | #867 | game::pistons::tests::what_stands_before_a_piston_is_put_past_where_its_head_goes, game::pistons::tests::a_slime_block_throws_what_it_meets |
| RED-0085 | Entity transport on honey | world/level/block/piston/PistonMovingBlockEntity.java moveStuckEntities | #190 | todo | | |
