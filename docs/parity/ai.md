# Parity: AI

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| IA-0001 | Sensor `armadillo_scare_detected` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0002 | Sensor `axolotl_attackables` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0003 | Sensor `breeze_attack_entity_sensor` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0004 | Sensor `dummy` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0005 | Sensor `food_temptations` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0006 | Sensor `frog_attackables` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0007 | Sensor `frog_temptations` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0008 | Sensor `golem_detected` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0009 | Sensor `hoglin_specific_sensor` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0010 | Sensor `hurt_by` | reports/registries.json (sensor_type) | #150 | done |  | `mob::brain::tests::it_stays_in_panic_while_the_one_who_hurt_it_is_within_six_blocks`, `mob::brain::tests::a_dead_or_gone_attacker_is_forgotten` |
| IA-0011 | Sensor `is_in_water` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0012 | Sensor `nautilus_temptations` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0013 | Sensor `nearest_adult` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0014 | Sensor `nearest_adult_any_type` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0015 | Sensor `nearest_bed` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0016 | Sensor `nearest_items` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0017 | Sensor `nearest_living_entities` | reports/registries.json (sensor_type) | #150 | wip |  | `game::mobs::attack::tests::villager::a_villager_minds_the_others_near_it` (lacks: only villagers look others up on demand; no sensor, follow range or sorted list) |
| IA-0018 | Sensor `nearest_players` | reports/registries.json (sensor_type) | #150 | wip |  | `mob::brain::tests::it_looks_at_those_near_and_no_further` (lacks: no sensor) |
| IA-0019 | Sensor `piglin_brute_specific_sensor` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0020 | Sensor `piglin_specific_sensor` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0021 | Sensor `secondary_pois` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0022 | Sensor `villager_babies` | reports/registries.json (sensor_type) | #150 | todo | | |
| IA-0023 | Sensor `villager_hostiles` | reports/registries.json (sensor_type) | #150 | wip |  | `mob::brain::tests::a_zombie_in_sight_makes_it_panic_and_walk_away` (lacks: villager hostiles are zombie and husk only, at one distance) |
| IA-0024 | Sensor `warden_entity_sensor` | reports/registries.json (sensor_type) | #151 | todo | | |
| IA-0025 | Point of interest `armorer` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0026 | Point of interest `bee_nest` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no bees) |
| IA-0027 | Point of interest `beehive` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no bees) |
| IA-0028 | Point of interest `butcher` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0029 | Point of interest `cartographer` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0030 | Point of interest `cleric` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0031 | Point of interest `farmer` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0032 | Point of interest `fisherman` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0033 | Point of interest `fletcher` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0034 | Point of interest `home` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it as home or meeting point) |
| IA-0035 | Point of interest `leatherworker` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0036 | Point of interest `librarian` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0037 | Point of interest `lightning_rod` | reports/registries.json (point_of_interest_type) | #151 | done |  | `game::storms::tests::a_rod_with_nothing_over_it_draws_the_bolt` |
| IA-0038 | Point of interest `lodestone` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no lodestone compass) |
| IA-0039 | Point of interest `mason` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0040 | Point of interest `meeting` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it as home or meeting point) |
| IA-0041 | Point of interest `nether_portal` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no portal uses it) |
| IA-0042 | Point of interest `shepherd` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0043 | Point of interest `test_instance` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: nothing uses it) |
| IA-0044 | Point of interest `toolsmith` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0045 | Point of interest `weaponsmith` | reports/registries.json (point_of_interest_type) | #151 | wip |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` (lacks: no villager claims it or takes the profession) |
| IA-0046 | Goals fully evaluated every other tick (depending on id+tickCount), otherwise only active goals requiring every tick are ticked | world/entity/Mob.java serverAiStep | #151 | done | | `mob::goals::tests::a_head_turned_by_a_command_is_left_for_one_tick`, `mob::goals::tests::a_cow_looks_at_a_player_it_sees_ten_degrees_a_tick` |
| IA-0047 | Disabling of the MOVE/JUMP/LOOK flags when the mob is controlled by a mob passenger or is in a boat (every 5 ticks) | world/entity/Mob.java updateControlFlags | #151 | todo | | |
| IA-0048 | Home area: radius limiting the movements of goals and brains | world/entity/Mob.java isWithinHome | #154 | todo | | |
| IA-0049 | Melee attack of a mob: attribute damage + enchantments + weapon bonus, knockback, post-attack effects | world/entity/Mob.java doHurtTarget | #154 | wip | #963 | `a_creature_with_knockback_throws_its_target_and_slows_down`, `game::mobs::attack::tests::villager::a_zombie_walks_up_to_a_villager_and_strikes_it` (lacks: attack damage of the held weapon, post-attack effects beyond fire and poison, targets other than players and villagers) |
| IA-0050 | Limited rotation toward a target (lookAt) | world/entity/Mob.java lookAt | #154 | done | #963 | `mob::target::tests::it_looks_at_its_target` |
| IA-0051 | Fall height accepted in combat depending on health and difficulty | world/entity/Mob.java getMaxFallDistance | #154 | done |  | `game::mobs::habits::tests::the_way_of_a_hunter_drops_as_far_as_it_dares`, `game::mobs::habits::tests::a_creature_with_a_target_drops_further_the_easier_the_fight_and_the_healthier_it_is` |
| IA-0052 | Pathfinding malus per mob and per PathType, inherited by passengers/mounts | world/entity/Mob.java getPathfindingMalus | #154 | todo | | |
| IA-0053 | Leashed mob: home area around the holder and walking toward it when within the elastic limit, except when panicking | world/entity/PathfinderMob.java closeRangeLeashBehaviour | #154 | todo | | |
| IA-0054 | Tamed animal: team and alliance inherited from the owner, does not attack its owner | world/entity/TamableAnimal.java considersEntityAsAlly | #154 | todo | | |
| IA-0055 | Teleport to the owner at 12 blocks or more: 10 attempts within ±3, on a walkable position without leaves | world/entity/TamableAnimal.java tryToTeleportToOwner | #154 | todo | | |
| IA-0056 | Animal that is sitting, ridden, leashed or whose owner is a spectator does not teleport/follow; panic with teleport | world/entity/TamableAnimal.java unableToMoveToOwner | #154 | todo | | |
| IA-0057 | Persistent anger of neutral mobs: timer in game time, target remembered and saved | world/entity/NeutralMob.java updatePersistentAnger | #154 | todo | | |
| IA-0058 | Gamerules universal_anger and forgive_dead_players; anger dropped in creative/spectator/peaceful | world/entity/NeutralMob.java isAngryAt/playerDied | #154 | todo | | |
| IA-0059 | GoalSelector: numeric priority, exclusive MOVE/LOOK/JUMP/TARGET flags, preemption only by a higher priority over an interruptible goal | world/entity/ai/goal/GoalSelector.java tick | #158 | wip | | (missing: no goal refuses to be interrupted) |
| IA-0060 | GoalSelector: stopping of goals with a disabled flag or that cannot continue, insertion order preserved | world/entity/ai/goal/GoalSelector.java tick | #159 | wip |  | `mob::goals::tests::a_stroll_takes_the_legs_from_looking_around`, `mob::goals::tests::a_stroll_ends_with_its_way_and_takes_it_along` (lacks: no goal flag can be disabled) |
| IA-0061 | Goal delays halved for goals not ticked every tick (reducedTickDelay) | world/entity/ai/goal/Goal.java adjustedTickDelay | #158 | done | | `mob::goals::tests::a_cow_looks_at_a_player_it_sees_ten_degrees_a_tick` |
| IA-0062 | Targeting conditions: visibility, line of sight, range reduced by invisibility/discretion (min 2), allies, peaceful | world/entity/ai/targeting/TargetingConditions.java test | #162 | wip | #963 | `mob::target::tests::visibility_shortens_the_range_down_to_two_blocks`, `mob::target::tests::a_wall_hides_a_player`, `game::mobs::attack::tests::a_zombie_comes_for_a_player_who_can_be_hurt` (lacks: allies, the worn head which hides from one kind) |
| IA-0063 | Keeping a target: follow_range, team, memory of an unseen target 60 ticks, home area | world/entity/ai/goal/target/TargetGoal.java canContinueToUse | #160 | wip | #963 | `mob::target::tests::an_unseen_target_is_kept_for_a_while`, `mob::target::tests::a_target_which_left_or_cannot_be_hurt_is_dropped` (lacks: teams, home area) |
| IA-0064 | Target requiring a reachable path (mustReach) with a temporary cache | world/entity/ai/goal/target/TargetGoal.java canReach | #160 | todo | | |
| IA-0065 | Retaliation: targets the last aggressor and alerts fellow mobs within follow_range (unless universal_anger) | world/entity/ai/goal/target/HurtByTargetGoal.java alertOthers | #160 | wip | #963 | `mob::target::tests::the_one_who_hurt_it_is_taken`, `game::mobs::attack::tests::a_hurt_zombie_calls_the_others` (lacks: `universal_anger`, attackers other than players) |
| IA-0066 | Closest target of a type with a random interval and selector | world/entity/ai/goal/target/NearestAttackableTargetGoal.java findTarget | #160 | wip | #963 | `mob::target::tests::the_nearest_player_in_follow_range_is_wanted`, `game::mobs::attack::tests::villager::a_zombie_notices_a_villager_far_off` (lacks: targets other than players and villagers) |
| IA-0067 | Iron golem: targets players with reputation ≤ -100 among nearby villagers | world/entity/ai/goal/target/DefendVillageTargetGoal.java canUse | #160 | todo | | |
| IA-0068 | Tamed animals: attack the owner's aggressor and the owner's target | world/entity/ai/goal/target/OwnerHurtByTargetGoal.java canUse | #160 | todo | | |
| IA-0069 | Random target only for untamed ones (wolf, cat) | world/entity/ai/goal/target/NonTameRandomTargetGoal.java canUse | #160 | todo | | |
| IA-0070 | Witch: targets players with a cooldown and wounded raiders to heal during a raid | world/entity/ai/goal/target/NearestHealableRaiderTargetGoal.java canUse | #160 | wip | #1137 | targets players with its cooldown (missing: wounded raiders, raids are not there) |
| IA-0071 | Reset of universal anger toward an aggressor player (gamerule universal_anger) | world/entity/ai/goal/target/ResetUniversalAngerTargetGoal.java canUse | #160 | todo | | |
| IA-0072 | Melee attack goal: path recomputation 4-10 ticks (+5/+10 depending on distance, +15 on failure), attack every 20 ticks | world/entity/ai/goal/MeleeAttackGoal.java tick | #159 | done |  | `mob::target::tests::a_way_is_not_searched_again_at_once`, `mob::target::tests::it_strikes_once_a_second_and_raises_its_arms` |
| IA-0073 | Panic: flight within 5×4 after panic-inducing damage; when on fire, search for water within 5 blocks | world/entity/ai/goal/PanicGoal.java canUse | #159 | done | | `mob::panic::tests::a_cow_which_was_hit_runs`, `mob::panic::tests::a_cow_on_fire_runs_to_the_nearest_water` |
| IA-0074 | Fleeing a feared entity (16×7), faster within less than 7 blocks | world/entity/ai/goal/AvoidEntityGoal.java tick | #158 | todo | | |
| IA-0075 | Floating in water and lava (jump) | world/entity/ai/goal/FloatGoal.java canUse | #158 | done | | `mob::goals::tests::a_cow_swims_up_and_stays_at_the_surface` |
| IA-0076 | Random strolling: interval, inhibited after 100 ticks without action | world/entity/ai/goal/RandomStrollGoal.java canUse | #159 | done | #963 | mob::goals::tests::a_stroll_begins_one_time_in_sixty, mob::goals::tests::a_stroll_ends_with_its_way_and_takes_it_along |
| IA-0077 | Water-avoiding strolling (solid ground preferred) and flying variant toward trees | world/entity/ai/goal/WaterAvoidingRandomStrollGoal.java getPosition | #160 | wip | | (missing: no flying creature) |
| IA-0078 | Random swimming for fish/aquatic creatures | world/entity/ai/goal/RandomSwimmingGoal.java getPosition | #159 | todo | | |
| IA-0079 | Looking at the nearby player (40-79 ticks) and random look (2%) | world/entity/ai/goal/LookAtPlayerGoal.java canUse | #159 | done |  | mob::goals::tests::a_cow_looks_at_a_player_it_sees_ten_degrees_a_tick, mob::goals::tests::a_cow_alone_looks_around |
| IA-0080 | Following food held by a player, with a 100-tick calm-down delay and getting spooked if the player moves | world/entity/ai/goal/TemptGoal.java canContinueToUse | #160 | wip | | `mob::goals::tests::tempt::a_cow_walks_to_the_food_and_stops_short_of_it`, `mob::goals::tests::tempt::after_the_food_is_gone_the_cow_waits_before_it_follows_again` (missing: no creature is spooked when the player moves) |
| IA-0081 | Breeding by goal: looks for a partner in love within 8 blocks, 60 ticks within 3 blocks, abandoned on panic | world/entity/ai/goal/BreedGoal.java tick | #158 | done | | `mob::family::tests::the_partner_is_the_nearest_in_love_within_eight_blocks_which_does_not_flee`, `mob::family::tests::a_birth_is_asked_after_thirty_askings_within_three_blocks` |
| IA-0082 | Baby follows a parent between 3 and 16 blocks | world/entity/ai/goal/FollowParentGoal.java canContinueToUse | #158 | done | | `mob::family::tests::a_calf_goes_on_following_between_three_and_sixteen_blocks` |
| IA-0083 | Following the owner (start/stop distances, teleport when far) | world/entity/ai/goal/FollowOwnerGoal.java tick | #158 | todo | | |
| IA-0084 | Order to sit (interrupted if the owner is attacked within 12 blocks) | world/entity/ai/goal/SitWhenOrderedToGoal.java canUse | #160 | todo | | |
| IA-0085 | Parrot perches on the owner's shoulder | world/entity/ai/goal/LandOnOwnersShoulderGoal.java canUse | #159 | todo | | |
| IA-0086 | Schools of fish following a leader | world/entity/ai/goal/FollowFlockLeaderGoal.java tick | #158 | todo | | |
| IA-0087 | Following another mob (parrot) | world/entity/ai/goal/FollowMobGoal.java canUse | #158 | todo | | |
| IA-0088 | Following a riding player (boat/mount) for dolphins/nautiluses | world/entity/ai/goal/FollowPlayerRiddenEntityGoal.java tick | #158 | todo | | |
| IA-0089 | Llama caravan: following in line from a leashed llama, length limit and abandonment beyond 26 blocks | world/entity/ai/goal/LlamaFollowCaravanGoal.java canUse | #159 | todo | | |
| IA-0090 | Eating grass (1/1000, 1/50 for a baby): short grass destroyed or grass block turned into dirt, wool regrows, mob_griefing | world/entity/ai/goal/EatBlockGoal.java tick | #158 | done | | `mob::wool::tests::a_sheep_on_grass_eats_now_and_then_a_lamb_far_more_often`, `game::mobs::wool::tests::a_bite_takes_the_plant_or_the_grass_and_brings_the_wool_back` |
| IA-0091 | Breaking wooden doors (zombies/vindicators) depending on difficulty, mob_griefing and duration | world/entity/ai/goal/BreakDoorGoal.java tick | #158 | todo | | |
| IA-0092 | Opening then closing the doors passed through | world/entity/ai/goal/OpenDoorGoal.java tick | #159 | todo | | |
| IA-0093 | Fleeing the sun to a covered spot and restricting exposed paths | world/entity/ai/goal/FleeSunGoal.java getHidePos | #158 | todo | | |
| IA-0094 | Destroying a targeted block (zombie trampling turtle eggs) | world/entity/ai/goal/RemoveBlockGoal.java tick | #159 | todo | | |
| IA-0095 | Going to a target block with a search by rings and abandonment after a maximum time | world/entity/ai/goal/MoveToBlockGoal.java findNearestBlock | #159 | todo | | |
| IA-0096 | Cat lies on a bed / sits on a chest, lit furnace or bed | world/entity/ai/goal/CatSitOnBlockGoal.java isValidTarget | #158 | todo | | |
| IA-0097 | Leaping at the target between 2 and 4 blocks | world/entity/ai/goal/LeapAtTargetGoal.java canUse | #159 | done | #1039 | `game::mobs::spider_tests::a_spider_leaps_at_a_target_a_few_blocks_away` |
| IA-0098 | Ocelot/cat: stealthy approach and leap onto the prey | world/entity/ai/goal/OcelotAttackGoal.java tick | #159 | todo | | |
| IA-0099 | Generic ranged attack with a cadence depending on distance | world/entity/ai/goal/RangedAttackGoal.java tick | #159 | wip |  | `game::mobs::witch_tests::a_witch_goes_for_a_player_and_throws` (lacks: only the witch, at one interval) |
| IA-0100 | Bow: keeping distance, sideways movement (strafe), cadence depending on difficulty | world/entity/ai/goal/RangedBowAttackGoal.java tick | #159 | wip | #1022 | `mob::bow::tests::it_keeps_its_distance`, `mob::bow::tests::it_shoots_every_three_seconds`, `mob::bow::tests::a_strafe_moves_sideways` (lacks: the pull by the time the bow was drawn, which is always full here; a creature it rides) |
| IA-0101 | Crossbow: charge, wait, shoot, approach if out of range | world/entity/ai/goal/RangedCrossbowAttackGoal.java tick | #159 | todo | | |
| IA-0102 | Spear used in a charge by mobs, approach then retreat | world/entity/ai/goal/SpearUseGoal.java tick | #160 | todo | | |
| IA-0103 | Using an item (drinking a potion/milk) on a condition | world/entity/ai/goal/UseItemGoal.java canUse | #160 | todo | | |
| IA-0104 | Creeper: swelling within 3 blocks, cancelled beyond 7 or without sight | world/entity/ai/goal/SwellGoal.java tick | #160 | done | #1048 | `mob::creeper::tests::it_swells_near_its_target`, `mob::creeper::tests::it_goes_down_for_a_target_it_cannot_see_or_has_lost` |
| IA-0105 | Breathing: going up for air when oxygen drops below 140 | world/entity/ai/goal/BreathAirGoal.java canUse | #158 | todo | | |
| IA-0106 | Climbing through powder snow | world/entity/ai/goal/ClimbOnTopOfPowderSnowGoal.java canUse | #158 | todo | | |
| IA-0107 | Dolphin jump out of the water | world/entity/ai/goal/DolphinJumpGoal.java tick | #158 | todo | | |
| IA-0108 | Finding a liquid (returning into water/lava) | world/entity/ai/goal/TryFindLiquidGoal.java start | #160 | todo | | |
| IA-0109 | Returning to home when outside the home area | world/entity/ai/goal/MoveTowardsRestrictionGoal.java canUse | #159 | todo | | |
| IA-0110 | Golem: moves closer to the target within range | world/entity/ai/goal/MoveTowardsTargetGoal.java canUse | #159 | todo | | |
| IA-0111 | Golem: strolling in the village, returning to the village and toward villagers | world/entity/ai/goal/GolemRandomStrollInVillageGoal.java getPosition | #159 | todo | | |
| IA-0112 | Golem offers a poppy to a baby villager (1/8000) | world/entity/ai/goal/OfferFlowerGoal.java tick | #159 | todo | | |
| IA-0113 | Moving/strolling across the village POIs (raid mobs and zombies) | world/entity/ai/goal/MoveThroughVillageGoal.java canUse | #159 | todo | | |
| IA-0114 | Strolling toward a village (foxes) | world/entity/ai/goal/StrollThroughVillageGoal.java tick | #160 | todo | | |
| IA-0115 | Trader: stays facing the player while trading and motionless | world/entity/ai/goal/TradeWithPlayerGoal.java canUse | #160 | todo | | |
| IA-0116 | Untamed horse: runs wild, throws off the rider, temper increasing until tamed | world/entity/ai/goal/RunAroundLikeCrazyGoal.java tick | #159 | todo | | |
| IA-0117 | Horse rears randomly when idle | world/entity/ai/goal/RandomStandGoal.java canUse | #159 | todo | | |
| IA-0118 | Wolf begs (tilts its head) in front of a player holding meat/bone | world/entity/ai/goal/BegGoal.java canUse | #158 | todo | | |
| IA-0119 | Raiders join the raid and recruit the others | world/entity/ai/goal/PathfindToRaidGoal.java tick | #159 | todo | | |
| IA-0120 | MoveControl: max rotation 90°/tick, jump if step higher than step_height or low obstacle | world/entity/ai/control/MoveControl.java tick | #158 | done | | `mob::walk::tests::a_cow_jumps_up_a_step_on_its_way` |
| IA-0121 | MoveControl: sideways movement (strafe) cancelled if the targeted cell is not walkable | world/entity/ai/control/MoveControl.java tick | #158 | done |  | `mob::bow::tests::a_strafe_moves_sideways` |
| IA-0122 | LookControl: max rotation speeds, pitch reset, clamping of the head to the body while navigating | world/entity/ai/control/StandardLookControl.java tick | #158 | done |  | `mob::walk::tests::the_head_stays_within_75_degrees_of_the_body_while_walking`, `mob::goals::tests::a_cow_looks_at_a_player_it_sees_ten_degrees_a_tick`, `mob::goals::tests::a_head_with_nothing_to_look_at_comes_back_to_the_body` |
| IA-0123 | Body rotation: follows the head beyond 75°, realigns after 10 ticks of stable head | world/entity/ai/control/BodyRotationControl.java clientTick | #157 | done |  | `mob::goals::tests::the_body_follows_the_head_then_faces_where_it_stays` |
| IA-0124 | JumpControl: jump impulse applied once per request | world/entity/ai/control/JumpControl.java tick | #157 | done |  | `mob::goals::tests::a_cow_jumps_from_the_ground_and_not_again_for_ten_ticks` |
| IA-0125 | Flight control (flying speed, gravity off, hovering) | world/entity/ai/control/FlyingMoveControl.java tick | #157 | todo | | |
| IA-0126 | Smooth swimming control (limited pitch, speed depending on the remaining angle) | world/entity/ai/control/SmoothSwimmingMoveControl.java tick | #158 | todo | | |
| IA-0127 | Smooth swimming look limited around the body | world/entity/ai/control/SmoothSwimmingLookControl.java tick | #158 | todo | | |
| IA-0128 | Random positions: 10 attempts weighted by walk target value, direction toward/away from a point | world/entity/ai/util/RandomPos.java generateRandomPos | #162 | wip |  | `mob::walk::tests::spots::the_spots_are_those_vanilla_picks` (lacks: positions toward a point) |
| IA-0129 | Ground positions: rejected if outside the home area, water, unstable or malus cell, moved out of solid blocks | world/entity/ai/util/LandRandomPos.java generateRandomPosTowardDirection | #162 | wip |  | `mob::walk::tests::spots::the_spots_are_those_vanilla_picks`, `mob::walk::tests::a_stroll_goes_to_grass_and_keeps_out_of_water` (lacks: home area) |
| IA-0130 | Air/water and hover positions for flyers | world/entity/ai/util/HoverRandomPos.java getPos | #162 | todo | | |
| IA-0131 | Search limit: max length = max(follow_range, 16), visited nodes = length × 16 | world/entity/ai/navigation/PathNavigation.java updatePathfinderMaxVisitedNodes | #161 | done | | `mob::path::tests::one_search_looks_at_sixteen_nodes_a_block_of_follow_range_at_most` `game::mobs::habits::tests::a_way_is_sought_with_the_creatures_own_follow_range_and_nature` |
| IA-0132 | Path recomputation at most every 20 ticks after a block change near the route | world/entity/ai/navigation/PathNavigation.java recomputePath/shouldRecomputePath | #161 | todo | | |
| IA-0133 | Path following: distance to the node depending on width, corner cutting except fire/door | world/entity/ai/navigation/PathNavigation.java followThePath | #161 | done | | `mob::walk::tests::a_calf_counts_a_node_as_reached_from_a_little_farther`, `mob::walk::tests::a_corner_beside_fire_is_not_cut` |
| IA-0134 | Stuck detection (100 ticks) and per-node expiration (3× estimated time) | world/entity/ai/navigation/PathNavigation.java doStuckDetection | #161 | done | | `mob::walk::tests::a_cow_which_gets_nowhere_gives_its_way_up` |
| IA-0135 | Cauldrons: nodes raised by one block | world/entity/ai/navigation/PathNavigation.java trimPath | #161 | todo | | |
| IA-0136 | Path types with default malus (water 8, fire 16, dangerous neighbor 8, breach 4, sticky 8, blocked -1) | world/level/pathfinder/PathType.java | #167 | wip | | (missing: no breach type) |
| IA-0137 | Classification of a block into a path type by tags, fluid, fire, doors (wooden/iron/open), fences, walls, fence gates | world/level/pathfinder/WalkNodeEvaluator.java getPathTypeFromState | #167 | done | | `mob::path::tests::vectors::the_ways_are_those_vanilla_finds` |
| IA-0138 | Open cell above the ground: type inherited from the block below and the neighbors (damage, fire/lava, water edge) | world/level/pathfinder/WalkNodeEvaluator.java getPathTypeStatic/checkNeighbourBlocks | #167 | done | | `mob::path::tests::each_block_is_of_its_kind`, `mob::path::tests::vectors::the_ways_are_those_vanilla_finds` |
| IA-0139 | Path type over the mob's box: fence/rail priority, maximum malus, case of large mobs near danger (missing: large mobs near danger) | world/level/pathfinder/WalkNodeEvaluator.java getPathTypeOfMob | #167 | wip |  | `mob::path::tests::vectors::the_ways_are_those_vanilla_finds` (lacks: no test of a large mob near danger) |
| IA-0140 | Walkable neighbors: 4 cardinals + diagonals with corner rules (doors, large mobs, posts) | world/level/pathfinder/WalkNodeEvaluator.java getNeighbors/isDiagonalValid | #167 | wip |  | `mob::path::tests::a_diagonal_does_not_cut_a_corner`, `mob::path::tests::vectors::the_ways_are_those_vanilla_finds`, `mob::path::tests::a_wide_body_goes_through_a_gap_of_two_and_not_of_one` (lacks: no test of a diagonal for a walker over one block wide) |
| IA-0141 | One-block jump (height max(1.125, step)) with a collision test for narrow mobs | world/level/pathfinder/WalkNodeEvaluator.java tryJumpOn | #167 | done | | `mob::path::tests::a_wall_is_gone_around_and_a_step_climbed`, `mob::path::tests::vectors::the_ways_are_those_vanilla_finds` |
| IA-0142 | Fall limited to the mob's max fall height; going down underwater for mobs that do not float | world/level/pathfinder/WalkNodeEvaluator.java tryFindFirstGroundNodeBelow | #167 | done | | `mob::path::tests::a_way_drops_no_further_than_the_walker_dares` `mob::path::tests::only_one_which_does_not_swim_goes_down_into_the_water` |
| IA-0143 | Partial passage: fences and closed doors tested by swept collision | world/level/pathfinder/WalkNodeEvaluator.java canReachWithoutCollision | #167 | todo | | |
| IA-0144 | Doors: opening, passing, floating, walking over fences configurable per mob | world/level/pathfinder/NodeEvaluator.java | #167 | wip |  | `mob::brain::tests::a_door_is_not_held_from_far_and_only_villagers_open_them`, `mob::path::tests::only_one_which_does_not_swim_goes_down_into_the_water` (lacks: walking over fences) |
| IA-0145 | Start node depending on position on the ground, in water or corners of the box | world/level/pathfinder/WalkNodeEvaluator.java getStart | #167 | done | | `mob::path::tests::vectors::the_ways_are_those_vanilla_finds` |
| IA-0146 | A*: heuristic ×1.5, cost = distance + malus, stop at reachRange (Manhattan), limit on visited nodes and on length | world/level/pathfinder/PathFinder.java findPath | #167 | done | | `mob::path::tests::one_search_looks_at_256_nodes_at_most`, `mob::path::tests::vectors::the_ways_are_those_vanilla_finds` |
| IA-0147 | Partial path toward the best target when none is reached (choice among several targets) | world/level/pathfinder/PathFinder.java findPath/reconstructPath | #167 | wip | | (missing: one target a search) |
| IA-0148 | Binary heap extraction order (cost ties) reproducing the same paths | world/level/pathfinder/BinaryHeap.java | #167 | done | | `mob::path::tests::vectors::the_ways_are_those_vanilla_finds` |
| IA-0149 | Flying evaluator: 26 3D neighbors with validation of the adjacent faces | world/level/pathfinder/FlyNodeEvaluator.java getNeighbors | #167 | todo | | |
| IA-0150 | Swimming evaluator: 3D neighbors in water, jump out of water (dolphin) and extra cost out of water | world/level/pathfinder/SwimNodeEvaluator.java getNeighbors | #167 | todo | | |
| IA-0151 | Amphibious evaluator: temporary malus land 6 and edge 4, deep water penalized depending on preference | world/level/pathfinder/AmphibiousNodeEvaluator.java prepare/getNeighbors | #167 | todo | | |
| IA-0152 | Path type cache at world level, invalidated on block changes | world/level/pathfinder/PathTypeCache.java getOrCompute/invalidate | #167 | todo | | |
| IA-0153 | Ground navigation: target adjusted to the surface, loaded chunk required, floating, sun avoidance | world/entity/ai/navigation/GroundPathNavigation.java createPath/trimPath | #160 | wip | | (missing: no sun avoidance) |
| IA-0154 | Climbing navigation (spider): keeps going toward the target without a path, climbing walls | world/entity/ai/navigation/WallClimberNavigation.java tick | #161 | done | #1039 | `game::mobs::spider_tests::a_spider_climbs_the_wall_between_it_and_its_target` |
| IA-0155 | Flying navigation with direct movement if the line is clear | world/entity/ai/navigation/FlyingPathNavigation.java tick | #160 | todo | | |
| IA-0156 | Water and amphibious navigation, specific stable destinations | world/entity/ai/navigation/WaterBoundPathNavigation.java | #161 | todo | | |
| IA-0157 | Path malus specific to each species (testable table: bee, blaze, strider, warden, fox, etc.) | world/entity/Mob.java setPathfindingMalus | #154 | todo | | |
| IA-0158 | Brain: tick order (memory expiration, sensors, starting behaviors by priority, ticking the active ones) | world/entity/ai/Brain.java tick | #154 | wip |  | `mob::brain::tests::the_behaviours_of_a_kind_are_by_priority`, `mob::brain::tests::a_memory_with_a_time_to_live_is_forgotten_at_its_end` (lacks: no test of the order of the steps of a tick) |
| IA-0159 | Memories with time to live, present/absent/registered statuses, empty collections erased | world/entity/ai/Brain.java setMemoryInternal | #154 | wip |  | `mob::brain::tests::a_memory_with_a_time_to_live_is_forgotten_at_its_end` (lacks: registered and absent statuses, collections, no behaviour sets an expiry) |
| IA-0160 | Activities: core always active + one activity depending on memory conditions, erasure of memories on stop | world/entity/ai/Brain.java setActiveActivityIfPossible | #154 | wip |  | `mob::brain::tests::a_panic_at_night_ends_in_rest`, `mob::brain::tests::the_start_of_a_panic_drops_what_it_was_at` (lacks: activities by memory conditions, erasure on stop) |
| IA-0161 | Schedule: activity taken from an environment attribute re-evaluated at most every 20 ticks | world/entity/ai/Brain.java updateActivityFromSchedule | #154 | wip |  | `mob::brain::tests::a_new_hour_is_read_after_a_second` (lacks: not read from the environment attribute; work and meet stand as idle) |
| IA-0162 | Persistence of the brain's serializable memories with TTL | world/entity/ai/Brain.java pack | #154 | todo | | |
| IA-0163 | Behavior: random min-max duration, entry conditions, timeout | world/entity/ai/behavior/Behavior.java tryStart | #155 | done |  | `mob::brain::tests::a_target_is_looked_at_for_a_while_only`, `mob::brain::tests::a_child_at_play_gives_a_walk_up_sooner` |
| IA-0164 | GateBehavior: fixed or weighted shuffled order, run only one or all | world/entity/ai/behavior/GateBehavior.java tryStart | #155 | wip |  | `mob::brain::tests::every_choice_of_a_full_run_one_is_tried` (lacks: ordered and run-all gates) |
| IA-0165 | Shuffled weighted list (draw random^(1/weight)) | world/entity/ai/behavior/ShufflingList.java shuffle | #156 | done |  | `mob::brain::tests::the_heavier_choices_mostly_come_first`, `mob::brain::tests::every_choice_of_a_full_run_one_is_tried` |
| IA-0166 | Sensors: period of 20 ticks by default with a random initial offset | world/entity/ai/sensing/Sensor.java tick | #161 | wip |  | `mob::brain::tests::what_is_new_is_noticed_at_the_next_reading_only` (lacks: no test of the period nor of the random first offset) |
| IA-0167 | Line of sight cache per tick | world/entity/ai/sensing/Sensing.java hasLineOfSight | #161 | todo | | |
| IA-0168 | Nearby living entities sensor (follow_range range), sorted by distance, visibility remembered | world/entity/ai/sensing/NearestLivingEntitySensor.java doTick | #161 | wip |  | `game::mobs::attack::tests::villager::a_villager_minds_the_others_near_it` (lacks: only villagers look others up on demand; no sensor, follow range or sorted list) |
| IA-0169 | Player sensor: nearby, nearest visible, nearest attackable | world/entity/ai/sensing/PlayerSensor.java doTick | #161 | wip |  | `mob::brain::tests::it_looks_at_those_near_and_no_further` (lacks: no sensor) |
| IA-0170 | Nearest wanted item sensor (32×16×32, visible) | world/entity/ai/sensing/NearestItemSensor.java doTick | #161 | todo | | |
| IA-0171 | Last damage and aggressor sensor, erased if dead or out of the world | world/entity/ai/sensing/HurtBySensor.java doTick | #161 | done |  | `mob::brain::tests::it_stays_in_panic_while_the_one_who_hurt_it_is_within_six_blocks`, `mob::brain::tests::a_dead_or_gone_attacker_is_forgotten` |
| IA-0172 | Tempter sensor (item held by a player, tempt_range attribute range) | world/entity/ai/sensing/TemptingSensor.java doTick | #161 | todo | | |
| IA-0173 | Nearest adult sensor (following an adult), any-type variant | world/entity/ai/sensing/AdultSensor.java doTick | #161 | todo | | |
| IA-0174 | Villager hostiles sensor with a distance per type | world/entity/ai/sensing/VillagerHostilesSensor.java isClose | #162 | wip |  | `mob::brain::tests::a_zombie_in_sight_makes_it_panic_and_walk_away` (lacks: villager hostiles are zombie and husk only, at one distance) |
| IA-0175 | Visible baby villagers sensor | world/entity/ai/sensing/VillagerBabiesSensor.java doTick | #162 | todo | | |
| IA-0176 | Detected golem sensor (golem_detected_recently memory) | world/entity/ai/sensing/GolemSensor.java checkForNearbyGolem | #161 | todo | | |
| IA-0177 | Nearest free bed sensor for babies | world/entity/ai/sensing/NearestBedSensor.java doTick | #161 | todo | | |
| IA-0178 | Secondary job sites sensor (farmer) | world/entity/ai/sensing/SecondaryPoiSensor.java doTick | #161 | todo | | |
| IA-0179 | Piglin sensor: gold worn, visible hoglins/piglins, enemies, repellents, counts | world/entity/ai/sensing/PiglinSpecificSensor.java doTick | #161 | todo | | |
| IA-0180 | Piglin brute sensor: nemesis and nearby adult piglins | world/entity/ai/sensing/PiglinBruteSpecificSensor.java doTick | #161 | todo | | |
| IA-0181 | Hoglin sensor: repellent, visible adults and piglins | world/entity/ai/sensing/HoglinSpecificSensor.java doTick | #161 | todo | | |
| IA-0182 | Axolotl and frog attackables sensors | world/entity/ai/sensing/AxolotlAttackablesSensor.java isMatchingEntity | #161 | todo | | |
| IA-0183 | Breeze and warden attackable sensor (targets with players prioritized) | world/entity/ai/sensing/WardenEntitySensor.java doTick | #162 | todo | | |
| IA-0184 | Presence in water sensor and generic nearby mobs sensor (armadillo) | world/entity/ai/sensing/MobSensor.java doTick | #161 | todo | | |
| IA-0185 | MoveToTargetSink: computes and follows the path to walk_target, remembers unreachability, cooldown up to 40 ticks | world/entity/ai/behavior/MoveToTargetSink.java checkExtraStartConditions | #155 | wip |  | `mob::brain::tests::one_walk_runs_at_a_time`, `mob::brain::tests::a_way_is_dropped_once_walked_and_taken_again_as_the_target_moves` (lacks: unreachability remembered, cooldown) |
| IA-0186 | LookAtTargetSink: turns the head toward look_target | world/entity/ai/behavior/LookAtTargetSink.java tick | #155 | done |  | `mob::brain::tests::the_nearest_in_sight_is_the_one_looked_at_and_the_head_turns`, `mob::brain::tests::what_is_looked_at_is_dropped_out_of_sight` |
| IA-0187 | Brain random strolling (10×7), land/water/flight and swimming variants | world/entity/ai/behavior/RandomStroll.java stroll | #156 | wip |  | `mob::brain::tests::a_calm_one_strolls_and_rests_by_turns` (lacks: water, flight and swimming variants) |
| IA-0188 | Walk target from the look target | world/entity/ai/behavior/SetWalkTargetFromLookTarget.java create | #156 | wip |  | (lacks: no test of it alone) |
| IA-0189 | Sometimes looking at a nearby entity / interacting with it | world/entity/ai/behavior/SetEntityLookTargetSometimes.java create | #156 | wip |  | `mob::brain::tests::it_walks_up_to_another_villager_and_stops_two_blocks_off` (lacks: the interval of "sometimes") |
| IA-0190 | RunOne, DoNothing, TriggerGate: weighted choice of a waiting behavior | world/entity/ai/behavior/TriggerGate.java triggerOneShuffled | #157 | wip |  | `mob::brain::tests::every_choice_of_a_full_run_one_is_tried`, `mob::brain::tests::a_calm_one_strolls_and_rests_by_turns` (lacks: TriggerGate) |
| IA-0191 | Animal panic (100-120 ticks, 5×4) | world/entity/ai/behavior/AnimalPanic.java start | #154 | todo | | |
| IA-0192 | Breeding by brain: partner within 3 blocks, 60-110 ticks | world/entity/ai/behavior/AnimalMakeLove.java tick | #154 | todo | | |
| IA-0193 | Following a tempter with a 100-tick cooldown | world/entity/ai/behavior/FollowTemptation.java tick | #155 | todo | | |
| IA-0194 | Baby following an adult within a distance range | world/entity/ai/behavior/BabyFollowAdult.java create | #154 | todo | | |
| IA-0195 | Starting an attack on the target chosen by the mob | world/entity/ai/behavior/StartAttacking.java create | #156 | todo | | |
| IA-0196 | Abandonment of a target that is invalid or unreachable for 200 ticks | world/entity/ai/behavior/StopAttackingIfTargetInvalid.java create | #156 | todo | | |
| IA-0197 | Melee attack by brain with a cooldown memory | world/entity/ai/behavior/MeleeAttack.java create | #155 | todo | | |
| IA-0198 | Approaching an out-of-range target and backing off if too close (shooters) | world/entity/ai/behavior/BackUpIfTooClose.java create | #154 | todo | | |
| IA-0199 | Crossbow shooting by brain | world/entity/ai/behavior/CrossbowAttack.java tick | #155 | todo | | |
| IA-0200 | Spear by brain: approach, charge, retreat | world/entity/ai/behavior/SpearAttack.java tick | #156 | todo | | |
| IA-0201 | Attack charge with cooldown (zoglin, nautilus) | world/entity/ai/behavior/ChargeAttack.java tick | #155 | todo | | |
| IA-0202 | Fleeing a remembered position/entity | world/entity/ai/behavior/SetWalkTargetAwayFrom.java create | #156 | todo | | |
| IA-0203 | Temporary pacification | world/entity/ai/behavior/BecomePassiveIfMemoryPresent.java create | #155 | todo | | |
| IA-0204 | Celebration if the target is dead, forgiveness according to gamerule | world/entity/ai/behavior/StartCelebratingIfTargetDead.java create | #156 | todo | | |
| IA-0205 | Going to the wanted item with a cooldown | world/entity/ai/behavior/GoToWantedItem.java create | #155 | todo | | |
| IA-0206 | Wooden door opened/closed along the path, held open for others | world/entity/ai/behavior/InteractWithDoor.java create | #155 | done |  | `game::mobs::attack::tests::villager::a_villager_opens_a_door_goes_through_and_shuts_it`, `mob::brain::tests::a_door_behind_it_is_shut_unless_another_comes_through` |
| IA-0207 | Long jump to a random position or a preferred block (goat, frog) | world/entity/ai/behavior/LongJumpToRandomPos.java tick | #155 | todo | | |
| IA-0208 | Goat charge (ramming): preparation, impact, knockback | world/entity/ai/behavior/RamTarget.java tick | #156 | todo | | |
| IA-0209 | Frog croaking | world/entity/ai/behavior/Croak.java tick | #155 | todo | | |
| IA-0210 | Laying frogspawn on water near land | world/entity/ai/behavior/TryLaySpawnOnFluidNearLand.java create | #157 | todo | | |
| IA-0211 | Search for land / water by brain | world/entity/ai/behavior/TryFindLand.java create | #157 | todo | | |
| IA-0212 | Mounting a targeted mount and dismounting it | world/entity/ai/behavior/Mount.java create | #155 | todo | | |
| IA-0213 | Staying close to a followed target (flight/happy ghast/allay) | world/entity/ai/behavior/StayCloseToTarget.java create | #156 | todo | | |
| IA-0214 | Carrying and throwing items to the target (allay) | world/entity/ai/behavior/GoAndGiveItemsToTarget.java tick | #155 | todo | | |
| IA-0215 | Copper golem: transport of items between containers, visited/unreachable positions remembered, max stack 16 | world/entity/ai/behavior/TransportItemsBetweenContainers.java tick | #157 | todo | | |
| IA-0216 | Buoyancy swimming by brain | world/entity/ai/behavior/Swim.java tick | #156 | wip |  | `mob::goals::tests::a_cow_swims_up_and_stays_at_the_surface` (lacks: no test of a villager floating) |
| IA-0217 | Villager: acquisition of a free POI within 48 blocks with batched attempts and exponential backoff of failures | world/entity/ai/behavior/AcquirePoi.java create | #154 | todo | | |
| IA-0218 | Villager: taking a profession from the potential job site and losing the profession without a job site or XP | world/entity/ai/behavior/AssignProfessionFromJobSite.java create | #154 | todo | | |
| IA-0219 | Villager: giving up a profession (ResetProfession) | world/entity/ai/behavior/ResetProfession.java create | #156 | todo | | |
| IA-0220 | Villager: going to the potential job site (timeout 1200) | world/entity/ai/behavior/GoToPotentialJobSite.java tick | #155 | todo | | |
| IA-0221 | Villager: yielding its potential job site to a compatible fellow without a profession | world/entity/ai/behavior/YieldJobSite.java create | #157 | todo | | |
| IA-0222 | Villager: competition for the same job site, the most experienced keeps it | world/entity/ai/behavior/PoiCompetitorScan.java create | #155 | todo | | |
| IA-0223 | Villager: validation of remembered POIs within 16 blocks, occupied bed released | world/entity/ai/behavior/ValidateNearbyPoi.java create | #157 | todo | | |
| IA-0224 | Villager: working at the job site (300-tick cooldown), restocking of trades | world/entity/ai/behavior/WorkAtPoi.java start | #157 | todo | | |
| IA-0225 | Farmer: composting and bread making at the composter | world/entity/ai/behavior/WorkAtComposter.java useWorkstation | #157 | todo | | |
| IA-0226 | Farmer: harvesting and replanting crops (mob_griefing, 200 ticks) | world/entity/ai/behavior/HarvestFarmland.java tick | #155 | todo | | |
| IA-0227 | Farmer: fertilizer (bone meal) on crops | world/entity/ai/behavior/UseBonemeal.java tick | #157 | todo | | |
| IA-0228 | Villager: strolling around the job site and secondary job sites | world/entity/ai/behavior/StrollAroundPoi.java create | #156 | todo | | |
| IA-0229 | Villager: returning to the nearest bed, otherwise indoor strolling or, outside the village, toward the village | world/entity/ai/behavior/SetClosestHomeAsWalkTarget.java create | #156 | todo | | |
| IA-0230 | Villager: moving to a remembered block (POI abandoned if unreachable for too long) | world/entity/ai/behavior/SetWalkTargetFromBlockMemory.java create | #156 | todo | | |
| IA-0231 | Villager: sleeping in the bed, waking up, 100-tick cooldown after waking | world/entity/ai/behavior/SleepInBed.java checkExtraStartConditions | #156 | wip |  | `mob::brain::tests::one_saved_asleep_stays_until_something_frightens_it` (lacks: no villager goes to bed; cooldown after waking) |
| IA-0232 | Villager: waking up outside the rest period | world/entity/ai/behavior/WakeUp.java create | #157 | done |  | `mob::brain::tests::one_saved_asleep_wakes_with_the_day`, `game::mobs::attack::tests::villager::a_bed_is_free_again_once_its_sleeper_is_up` |
| IA-0233 | Babies: jumping on beds (3-6 jumps) | world/entity/ai/behavior/JumpOnBed.java tick | #155 | todo | | |
| IA-0234 | Babies: playing tag (max 5 chasers) | world/entity/ai/behavior/PlayTagWithOtherKids.java create | #155 | todo | | |
| IA-0235 | Villagers: gathering and chatting at the bell (exchange of gossips) | world/entity/ai/behavior/SocializeAtBell.java create | #156 | todo | | |
| IA-0236 | Villagers: trading between villagers (sharing of food and gossips) | world/entity/ai/behavior/TradeWithVillager.java tick | #157 | todo | | |
| IA-0237 | Villagers: breeding (enough food, free bed, love 275-325 ticks) | world/entity/ai/behavior/VillagerMakeLove.java tick | #157 | todo | | |
| IA-0238 | Villagers: showing trade items to the player | world/entity/ai/behavior/ShowTradesToPlayer.java tick | #156 | todo | | |
| IA-0239 | Villagers: following and looking at the player during trading | world/entity/ai/behavior/LookAndFollowTradingPlayerSink.java tick | #155 | todo | | |
| IA-0240 | Villagers: gifts to the hero of the village (600-6600 ticks, table per profession) | world/entity/ai/behavior/GiveGiftToHero.java tick | #155 | todo | | |
| IA-0241 | Villagers: panic (injury or nearby hostile), golem summoning, calm at 36² of distance | world/entity/ai/behavior/VillagerPanicTrigger.java tick | #157 | wip |  | `game::mobs::attack::tests::villager::a_villager_flees_a_zombie`, `mob::brain::tests::it_stays_in_panic_while_the_one_who_hurt_it_is_within_six_blocks` (lacks: golem summoning) |
| IA-0242 | Villagers: calming down | world/entity/ai/behavior/VillagerCalmDown.java create | #157 | done |  | `mob::brain::tests::a_zombie_past_eight_blocks_or_hidden_leaves_it_calm`, `mob::brain::tests::a_panic_at_night_ends_in_rest` |
| IA-0243 | Bell: hearing it, hide activity, hiding 300 ticks | world/entity/ai/behavior/SetHiddenState.java create | #156 | todo | | |
| IA-0244 | Villagers: ringing the bell when a raid approaches (95%) | world/entity/ai/behavior/RingBell.java create | #156 | todo | | |
| IA-0245 | Villagers: reacting to the bell outside a raid | world/entity/ai/behavior/ReactToBell.java create | #156 | todo | | |
| IA-0246 | Villagers: finding a hiding place (bed) during a raid | world/entity/ai/behavior/LocateHidingPlace.java create | #155 | todo | | |
| IA-0247 | Villagers: switching to pre-raid / raid and back | world/entity/ai/behavior/SetRaidStatus.java create | #156 | todo | | |
| IA-0248 | Villagers: celebration after victory (fireworks) | world/entity/ai/behavior/CelebrateVillagersSurvivedRaid.java tick | #155 | todo | | |
| IA-0249 | Villagers: strolling bounded to the village and toward the closest village | world/entity/ai/behavior/VillageBoundRandomStroll.java create | #157 | wip |  | `mob::brain::tests::a_calm_one_strolls_and_rests_by_turns` (lacks: not bounded to the village nor toward the closest one) |
| IA-0250 | Villager activity packages (core, work, play, rest, meet, idle, panic, pre_raid, raid, hide) with priorities | world/entity/ai/behavior/VillagerGoalPackages.java | #157 | wip |  | `mob::brain::tests::the_schedule_of_the_grown_and_of_children` (lacks: work, meet, pre_raid, raid, hide) |
| IA-0251 | Warden: emerging, digging away after absence of stimulus, sniffing, roar, sonic boom | world/entity/ai/behavior/warden/SonicBoom.java tick | #157 | todo | | |
| IA-0252 | Warden: emerging on spawn | world/entity/ai/behavior/warden/Emerging.java start | #157 | todo | | |
| IA-0253 | Warden: burrowing and disappearing | world/entity/ai/behavior/warden/Digging.java stop | #157 | todo | | |
| IA-0254 | Warden: sniffing and locating a target | world/entity/ai/behavior/warden/Sniffing.java stop | #157 | todo | | |
| IA-0255 | Warden: roar before attack and forced dismount | world/entity/ai/behavior/warden/Roar.java tick | #157 | todo | | |
| IA-0256 | Monsters in full light accumulate inaction faster (accelerated despawn) | world/entity/monster/Monster.java updateNoActionTime | #165 | done |  | `game::mobs::habits::tests::the_light_tires_a_monster_left_alone` |
| IA-0257 | Slimes/magma cubes: periodic jump, random direction, chase, floating | world/entity/monster/cubemob/AbstractCubeMob.java getJumpDelay | #165 | wip | #1173, #1269 | `game::mobs::cube_tests`, `game::mobs::magma_tests` (lacks: golems, passengers) |
| IA-0258 | Sulfur cube: looks for items, attracted by temptation | world/entity/monster/cubemob/SulfurCube.java SulfurCubeSearchForItemsGoal | #165 | todo | | |
| IA-0259 | Zombie reinforcements on hard when injured: 50 position attempts at 7-40 blocks, cumulative chance penalty | world/entity/monster/zombie/Zombie.java hurtServer | #166 | todo | | |
| IA-0260 | Zombie tramples and destroys turtle eggs | world/entity/monster/zombie/Zombie.java ZombieAttackTurtleEggGoal | #166 | todo | | |
| IA-0261 | Drowned: return to water by day, beach by night, swimming to the surface, attacking only at night or a target in water | world/entity/monster/zombie/Drowned.java okTarget | #166 | done | #1228, #1259 | `game::mobs::drowned_tests` |
| IA-0262 | Drowned with a trident at range | world/entity/monster/zombie/Drowned.java performRangedAttack | #166 | todo | | |
| IA-0263 | Frostbite: ranged attack and slowing/freezing | world/entity/monster/zombie/Frostbite.java performRangedAttack | #166 | todo | | |
| IA-0264 | Zombified piglin: alerts fellow mobs, persistent anger, spawn in the Nether | world/entity/monster/zombie/ZombifiedPiglin.java alertOthers | #166 | todo | | |
| IA-0265 | Skeleton: bow or melee depending on the weapon, fleeing the sun and wolves | world/entity/monster/skeleton/AbstractSkeleton.java reassessWeaponGoal | #166 | wip | #1022 | `game::mobs::attack::tests::bow::a_skeleton_shoots_a_player`, `game::mobs::attack::tests::bow::it_shoots_only_with_a_bow_and_lowers_it` (lacks: melee without a bow, fleeing the sun and wolves, the drop of its bow) |
| IA-0266 | Wither skeleton: stone sword, wither effect, targets piglins | world/entity/monster/skeleton/WitherSkeleton.java doHurtTarget | #166 | done | #1310 | `game::mobs::wither_tests` |
| IA-0267 | Spider: neutral in full light, leap, climbing, unaffected by cobwebs | world/entity/monster/spider/Spider.java SpiderTargetGoal | #166 | wip | #1039 | `game::mobs::spider_tests::a_spider_leaves_a_player_alone_in_the_light` (missing: cobwebs hold no creature yet, so none to be unaffected by) |
| IA-0268 | Cave spider: poison depending on difficulty | world/entity/monster/spider/CaveSpider.java doHurtTarget | #166 | done | #1039 | `game::mobs::spider_tests::the_bite_of_a_cave_spider_poisons_by_the_difficulty` |
| IA-0269 | Enderman: provoked by being looked at (except with a pumpkin), freezes and teleports, neutral with universal_anger | world/entity/monster/Enderman.java isBeingStaredBy | #164 | todo | | |
| IA-0270 | Enderman: random teleport ±32, avoids water, dodges projectiles, flees by day | world/entity/monster/Enderman.java teleport | #164 | todo | | |
| IA-0271 | Enderman: picks up and places blocks (tag, mob_griefing), persistent while carrying | world/entity/monster/Enderman.java EndermanTakeBlockGoal | #164 | todo | | |
| IA-0272 | Silverfish: hides in stone and wakes infested fellows when hurt | world/entity/monster/Silverfish.java SilverfishWakeUpFriendsGoal | #165 | todo | | |
| IA-0273 | Blaze: volleys of 3 fireballs with a charge, levitation above the target | world/entity/monster/Blaze.java BlazeAttackGoal | #164 | todo | | |
| IA-0274 | Ghast: random flight, fireball with a charge | world/entity/monster/Ghast.java GhastShootFireballGoal | #165 | todo | | |
| IA-0275 | Guardian: charged laser, spikes, swimming, targets players/squids/axolotls | world/entity/monster/Guardian.java GuardianAttackGoal | #165 | todo | | |
| IA-0276 | Elder guardian: periodic mining fatigue on nearby players | world/entity/monster/ElderGuardian.java customServerAiStep | #164 | todo | | |
| IA-0277 | Phantom: circles around an anchor point, dive, scared by cats | world/entity/monster/Phantom.java PhantomSweepAttackGoal | #165 | todo | | |
| IA-0278 | Shulker: attaches to a face, opening, shots, teleport if unsupported or hurt, duplication by bullet | world/entity/monster/Shulker.java teleportSomewhere/hitByShulkerBullet | #165 | todo | | |
| IA-0279 | Vex: passes through blocks, charge, limited lifetime | world/entity/monster/Vex.java VexChargeAttackGoal | #165 | todo | | |
| IA-0280 | Witch: drinks potions depending on the situation, throws potions depending on the target | world/entity/monster/Witch.java aiStep | #165 | done | #1137 | `game::mobs::witch_tests` |
| IA-0281 | Ravager: charge, breaks leaves/crops, roar after being parried, stun | world/entity/monster/Ravager.java aiStep | #165 | todo | | |
| IA-0282 | Strider: walks on lava, shivers out of lava, saddle, zombified piglin rider/baby strider on spawn | world/entity/monster/Strider.java floatStrider/finalizeSpawn | #165 | done |  | `mob::strider::tests::a_strider_stands_on_lava_and_comes_up_out_of_it` |
| IA-0283 | Zoglin: brain attacking everything except zoglins/creepers | world/entity/monster/Zoglin.java findNearestValidAttackTarget | #165 | todo | | |
| IA-0284 | Breeze: activities, long jump, sliding, wind charge shots, shot if stuck | world/entity/monster/breeze/BreezeAi.java initFightActivity | #165 | todo | | |
| IA-0285 | Creaking: motionless when observed, activation/deactivation, bound to a heart | world/entity/monster/creaking/Creaking.java checkCanMove | #165 | todo | | |
| IA-0286 | Hoglin: attack, fleeing a repellent or outnumbering piglins, launching | world/entity/monster/hoglin/HoglinAi.java updateActivity | #165 | todo | | |
| IA-0287 | Piglin: hostile without gold worn, admiring gold items and bartering via loot table | world/entity/monster/piglin/PiglinAi.java stopHoldingOffHandItem | #166 | todo | | |
| IA-0288 | Piglin: group hoglin hunting, dancing, memory of a killed hoglin | world/entity/monster/piglin/StartHuntingHoglin.java create | #166 | todo | | |
| IA-0289 | Piglin: group anger on opening chests or mining guarded gold | world/entity/monster/piglin/PiglinAi.java angerNearbyPiglins | #166 | todo | | |
| IA-0290 | Piglin: flees soul fire and zombified piglins, babies riding baby hoglins | world/entity/monster/piglin/PiglinAi.java avoidRepellent | #166 | todo | | |
| IA-0291 | Piglin brute: guards a home, always attacks, ignores gold | world/entity/monster/piglin/PiglinBruteAi.java findNearestValidAttackTarget | #166 | todo | | |
| IA-0292 | Patrollers: moving to a distant target behind the leader, despawn beyond 128 without a raid | world/entity/monster/PatrollingMonster.java LongDistancePatrolGoal | #165 | todo | | |
| IA-0293 | Vindicator: breaks doors during a raid, Johnny mode (name) attacking everything | world/entity/monster/illager/Vindicator.java VindicatorJohnnyAttackGoal | #166 | todo | | |
| IA-0294 | Evoker: spells (fangs in a line/circle, summoning vexes, sheep wololo) | world/entity/monster/illager/Evoker.java EvokerAttackSpellGoal | #165 | todo | | |
| IA-0295 | Illusioner: mirror images, blindness, bow | world/entity/monster/illager/Illusioner.java IllusionerMirrorSpellGoal | #165 | todo | | |
| IA-0296 | Casting cycle (preparation, duration, cooldown) of spellcaster illagers | world/entity/monster/illager/SpellcasterIllager.java SpellcasterUseSpellGoal | #166 | todo | | |
| IA-0297 | Warden: anger per entity (0-150) with decay, agitation/anger thresholds, persisted | world/entity/monster/warden/AngerManagement.java increaseAnger | #166 | todo | | |
| IA-0298 | Warden: listening to vibrations and contact increasing anger, periodic blinding (darkness) | world/entity/monster/warden/Warden.java increaseAngerAt/applyDarknessAround | #166 | todo | | |
| IA-0299 | Walk target value of animals: grass 10, otherwise a light-dependent cost | world/entity/animal/Animal.java getWalkTargetValue | #162 | done |  | `mob::walk::tests::a_monster_strolls_to_the_dark_and_an_animal_to_the_light`, `mob::walk::tests::a_stroll_goes_to_grass_and_keeps_out_of_water` |
| IA-0300 | Wolf: does not want to attack creepers, ghasts, armor stands, allied pets | world/entity/animal/wolf/Wolf.java wantsToAttack | #164 | todo | | |
| IA-0301 | Wolf: targets sheep, foxes, rabbits, baby turtles and skeletons; flees strong llamas | world/entity/animal/wolf/Wolf.java registerGoals | #164 | todo | | |
| IA-0302 | Wolf: angry pack, increased health/attributes once tamed, shaking off after water | world/entity/animal/wolf/Wolf.java applyTamingSideEffects | #164 | todo | | |
| IA-0303 | Cat: lies on the sleeping owner and offers a gift on waking (loot table, environment chance) | world/entity/animal/feline/Cat.java CatRelaxOnOwnerGoal | #163 | todo | | |
| IA-0304 | Cat: hisses at phantoms, scares creepers away; flees players except with food | world/entity/animal/feline/Cat.java hiss | #163 | todo | | |
| IA-0305 | Ocelot: trust gained with fish, hunts chickens and baby turtles | world/entity/animal/feline/Ocelot.java mobInteract | #163 | todo | | |
| IA-0306 | Parrot: taming with seeds, death by cookie, imitation of mobs, dancing to the jukebox | world/entity/animal/parrot/Parrot.java mobInteract/imitateNearbyMobs | #163 | todo | | |
| IA-0307 | Skeleton trap: visual lightning and 4 riders within 10 blocks of a player, expires after 18000 ticks | world/entity/animal/equine/SkeletonTrapGoal.java tick | #163 | todo | | |
| IA-0308 | Zombie horse: mount of zombies on spawn, dedicated speed and jump | world/entity/animal/equine/ZombieHorse.java finalizeSpawn | #163 | todo | | |
| IA-0309 | Trader llama: defends the trader, despawn tied to the trader if not tamed | world/entity/animal/equine/TraderLlama.java maybeDespawn | #163 | todo | | |
| IA-0310 | Camel husk: hostile mount with riders | world/entity/animal/camel/CamelHusk.java removeWhenFarAway | #162 | todo | | |
| IA-0311 | Pig and strider steered with an item on a stick, boost | world/entity/animal/pig/Pig.java boost | #164 | wip | (lacks: block effects and step sounds while steered) | `game::mobs::stick_tests::a_boost_wears_the_stick_and_ends_by_itself` |
| IA-0312 | Rabbit: own hopping, carrot raiding, fleeing, hostile killer variant | world/entity/animal/rabbit/Rabbit.java RaidGardenGoal | #164 | todo | | |
| IA-0313 | Fox: stalking and pouncing on prey, sleeping by day, shelter, trust toward the breeder | world/entity/animal/fox/Fox.java StalkPreyGoal | #163 | todo | | |
| IA-0314 | Panda: dominant/recessive genes and personalities (lazy, playful, aggressive, weak, worried) | world/entity/animal/panda/Panda.java finalizeSpawn | #163 | todo | | |
| IA-0315 | Panda: sneezing, rolling, lying on its back, eating bamboo, breeding near bamboo | world/entity/animal/panda/Panda.java PandaBreedGoal | #163 | todo | | |
| IA-0316 | Polar bear: defending cubs, standing up before attacking | world/entity/animal/polarbear/PolarBear.java PolarBearAttackPlayersGoal | #164 | todo | | |
| IA-0317 | Turtle: home beach, laying eggs in sand, travel at sea, return | world/entity/animal/turtle/Turtle.java TurtleLayEggGoal | #164 | todo | | |
| IA-0318 | Bee: hive (search, entry, exit, memory), hives near fire avoided | world/entity/animal/bee/Bee.java BeeEnterHiveGoal | #162 | todo | | |
| IA-0319 | Bee: pollination of flowers and crop growth with nectar | world/entity/animal/bee/Bee.java BeeGrowCropGoal | #162 | todo | | |
| IA-0320 | Bee: group anger triggered around the hive | world/entity/animal/bee/Bee.java BeeBecomeAngryTargetGoal | #162 | todo | | |
| IA-0321 | Allay: collecting identical items, delivering to the player or a liked note block | world/entity/animal/allay/AllayAi.java hearNoteblock | #162 | todo | | |
| IA-0322 | Armadillo: rolls up in front of threats, sheds scutes, brushing | world/entity/animal/armadillo/Armadillo.java customServerAiStep | #162 | todo | | |
| IA-0323 | Axolotl: aquatic hunting, plays dead, helps the player (regeneration), drying out outside water | world/entity/animal/axolotl/AxolotlAi.java initPlayDeadActivity | #162 | todo | | |
| IA-0324 | Frog: tongue eating small slimes/magma cubes (froglight), frogspawn | world/entity/animal/frog/ShootTongue.java eatEntity | #163 | todo | | |
| IA-0325 | Goat: long jumps, horn ramming, lost horn, 2% screaming variant | world/entity/animal/goat/GoatAi.java initRamActivity | #163 | todo | | |
| IA-0326 | Sniffer: sniffs, digs ancient seeds, memory of explored positions, egg on breeding | world/entity/animal/sniffer/SnifferAi.java initDigActivity | #164 | todo | | |
| IA-0327 | Dolphin: leads to treasure, dolphin's grace, plays with items, drying out and air | world/entity/animal/dolphin/Dolphin.java DolphinSwimToTreasureGoal | #162 | todo | | |
| IA-0328 | Fish: swimming, schools, fleeing players, suffocation outside water | world/entity/animal/fish/AbstractFish.java | #163 | todo | | |
| IA-0329 | Pufferfish: inflating and poison nearby | world/entity/animal/fish/Pufferfish.java touch | #163 | todo | | |
| IA-0330 | Squid: own swimming, fleeing and ink squirt; glow squid spawns in the dark below y 30 | world/entity/animal/squid/Squid.java spawnInk | #164 | todo | | |
| IA-0331 | Nautilus: taming, saddle, dash, breath effect on the rider | world/entity/animal/nautilus/AbstractNautilus.java tryToTame | #163 | todo | | |
| IA-0332 | Zombie nautilus: drowned mount, combat | world/entity/animal/nautilus/ZombieNautilusAi.java initFightActivity | #163 | todo | | |
| IA-0333 | Happy ghast: harness, flying mount with several passengers, motionless if a player is on top, continuous healing, home area | world/entity/animal/happyghast/HappyGhast.java continuousHeal | #163 | todo | | |
| IA-0334 | Bat: hanging from the ceiling, woken by a player within 4 blocks, erratic flight | world/entity/ambient/Bat.java customServerAiStep | #162 | todo | | |
| IA-0335 | Raider joins a nearby raid every 20 ticks; natural witches excluded | world/entity/raid/Raider.java aiStep/finalizeSpawn | #167 | todo | | |
| IA-0336 | Raider: picks up the banner of the dead leader and becomes leader | world/entity/raid/Raider.java ObtainRaidLeaderBannerGoal | #167 | todo | | |
| IA-0337 | Raider: roams the village, celebrates victory, holds its position outside a raid | world/entity/raid/Raider.java RaiderMoveThroughVillageGoal/HoldGroundAttackGoal | #167 | todo | | |
| IA-0338 | POI: 13 job sites, bed, bell (32 tickets, range 6), hives, portal, lodestone, lightning rod and their block states | world/entity/ai/village/poi/PoiTypes.java register | #162 | done |  | `blazerod_world::poi::tests::the_kinds_are_those_of_vanilla` |
| IA-0339 | POI: tickets (take/release), search by radius, square, chunk, closest, random | world/entity/ai/village/poi/PoiManager.java take/findClosest | #162 | wip | #1148 | `loaded_chunks::poi::tests::claims_are_taken_and_given_back_and_their_chunk_is_to_be_written`, `loaded_chunks::poi::tests::the_order_is_by_chunk_then_height_and_the_closest_comes_first` (missing: random) |
| IA-0340 | POI: distance in sections to the village (propagation 0-6) defining isVillage/isCloseToVillage | world/entity/ai/village/poi/PoiManager.java sectionsToVillage | #162 | done | #1148 | `loaded_chunks::poi::tests::a_village_is_near_a_claimed_bed_bell_or_job_block` |
| IA-0341 | POI: update on block placement/breaking and verification on chunk load | world/entity/ai/village/poi/PoiManager.java checkConsistencyWithBlocks | #162 | done | #1131 | `chunks::save::tests::a_point_of_interest_placed_is_saved_and_removed_with_its_block`, `chunks::save::tests::a_section_left_not_valid_is_read_again_and_written` |
| IA-0342 | POI: saving per section (poi files) with validity and free tickets | world/entity/ai/village/poi/PoiSection.java pack | #162 | done |  | `blazerod::chunks::save::tests::a_point_of_interest_placed_is_saved_and_removed_with_its_block`, `blazerod_world::poi::tests::the_file_is_written_as_vanilla_writes_it_and_read_back` |
| IA-0343 | Gossips: 5 types with weight, cap, daily decay and loss on transfer | world/entity/ai/gossip/GossipType.java | #160 | todo | | |
| IA-0344 | Gossips: transfer of 10 entries max drawn by weight, threshold 2, once per 1200 ticks | world/entity/ai/gossip/GossipContainer.java transferFrom | #160 | todo | | |
| IA-0345 | Gossips: decay every 24000 ticks and persistence | world/entity/npc/villager/Villager.java maybeDecayGossip | #166 | todo | | |
| IA-0346 | Reputation: villager curing, trading, injury and killing events (witnesses) | world/entity/npc/villager/Villager.java onReputationEventFrom | #167 | todo | | |
| IA-0347 | Iron golem summoned by gossip/panic: 5 villagers (or 3 when panicking) having slept recently, LEGACY_IRON_GOLEM position | world/entity/npc/villager/Villager.java spawnGolemIfNeeded | #167 | todo | | |
| IA-0348 | Wandering trader: drinks an invisibility potion at night and milk by day, flees zombies and illagers | world/entity/npc/wanderingtrader/WanderingTrader.java registerGoals | #167 | todo | | |
| IA-0349 | Wither: three heads with independent targets within 30 blocks, random shots at nothing on normal/hard | world/entity/boss/wither/WitherBoss.java customServerAiStep | #164 | done | #1349 | `wither::fight_tests::its_side_heads_take_the_living_but_not_the_undead`, `wither::fight_tests::on_hard_a_head_with_nothing_to_shoot_at_shoots_anywhere`, `wither::fight_tests::no_head_takes_a_ghast` |
| IA-0350 | Wither: flight above the target, rare blue skull (0.1%) from the central head | world/entity/boss/wither/WitherBoss.java aiStep/performRangedAttack | #164 | done | #1349 | `wither::fight_tests::it_looks_at_a_player_flies_over_them_and_its_skulls_wither` |
| IA-0351 | Dragon: graph of 24 nodes on three rings and its own pathfinding | world/entity/boss/enderdragon/EnderDragon.java findClosestNode/findPath | #164 | done | #1370 | `dragon::tests::a_way_goes_from_node_to_node`, `dragon::tests::in_the_holding_pattern_it_circles_over_the_inner_nodes` |
| IA-0352 | Dragon holding pattern phase: orbit, choice of landing or strafing depending on remaining crystals | world/entity/boss/enderdragon/phases/DragonHoldingPatternPhase.java findNewTarget | #164 | wip | #1370 | `dragon::tests::in_the_holding_pattern_it_circles_over_the_inner_nodes` (lacks: landing and strafing) |
| IA-0353 | Dragon strafe phase: fireball after 5 ticks of alignment | world/entity/boss/enderdragon/phases/DragonStrafePlayerPhase.java doServerTick | #164 | todo | | |
| IA-0354 | Dragon approach and landing phases on the portal | world/entity/boss/enderdragon/phases/DragonLandingApproachPhase.java doServerTick | #164 | todo | | |
| IA-0355 | Dragon perched phase: sweep, roar, breath (damage cloud), 4 breaths then takeoff | world/entity/boss/enderdragon/phases/DragonSittingFlamingPhase.java doServerTick | #164 | todo | | |
| IA-0356 | Perched dragon: immunity to projectiles, takeoff after cumulative damage (25% of health) | world/entity/boss/enderdragon/phases/AbstractDragonSittingPhase.java onHurt | #164 | todo | | |
| IA-0357 | Dragon takeoff, player charge and hovering phases | world/entity/boss/enderdragon/phases/DragonChargePlayerPhase.java doServerTick | #164 | todo | | |
| IA-0358 | Dragon: reaction to destroyed crystals (strafing the player) | world/entity/boss/enderdragon/phases/DragonHoldingPatternPhase.java onCrystalDestroyed | #164 | todo | | |
| IA-0359 | Path drawing and speed reduced to the walk_target memory: acceptable end distance and speed | world/entity/ai/memory/WalkTarget.java | #160 | wip |  | `mob::brain::tests::a_way_is_dropped_once_walked_and_taken_again_as_the_target_moves`, `mob::brain::tests::it_walks_up_to_another_villager_and_stops_two_blocks_off` (lacks: no test of the speed of the way) |
| IA-0360 | Remembered visible entities: search for the closest/all matching a predicate | world/entity/ai/memory/NearestVisibleLivingEntities.java | #160 | todo | | |
| IA-0361 | Camel brain: panic, random sitting wait, strolling, temptation | world/entity/animal/camel/CamelAi.java updateActivity | #162 | todo | | |
| IA-0362 | Happy ghast brain: panic, temptation, flight near home | world/entity/animal/happyghast/HappyGhastAi.java updateActivity | #163 | todo | | |
| IA-0363 | Allay brain: following the player or the liked note block, picking up, delivering | world/entity/animal/allay/AllayAi.java initIdleActivity | #162 | todo | | |
| IA-0364 | Frog brain: swim, spawn laying, long jump, tongue activities | world/entity/animal/frog/FrogAi.java updateActivity | #163 | todo | | |
| IA-0365 | Tadpole brain: panic, temptation, swimming | world/entity/animal/frog/TadpoleAi.java initIdleActivity | #163 | todo | | |
| IA-0366 | Nautilus brain: tamed/wild, temptation, combat | world/entity/animal/nautilus/NautilusAi.java updateActivity | #163 | todo | | |
| IA-0367 | Hoglin/zoglin/piglin brain: priority of the fight, flee, celebrate, admire activities | world/entity/monster/piglin/PiglinAi.java updateActivity | #166 | todo | | |
| IA-0368 | Warden brain: priority emerging, digging, roar, fight, investigation, sniffing | world/entity/monster/warden/WardenAi.java updateActivity | #166 | todo | | |
| IA-0369 | Husk/stray/parched/bogged: arrows with their own effects (slowness, poison, weakness) | world/entity/monster/skeleton/Parched.java getArrow | #166 | wip |  | `game::mobs::skeleton_kinds_tests::the_arrows_of_a_stray_slow_and_those_of_a_bogged_poison` (lacks: parched) |
| IA-0370 | Dolphin: plays and throws items, swims with the player (dolphin's grace) | world/entity/animal/dolphin/Dolphin.java DolphinSwimWithPlayerGoal | #163 | todo | | |
| IA-0371 | Vex: copies its summoner's target | world/entity/monster/Vex.java VexCopyOwnerTargetGoal | #165 | todo | | |
| IA-0372 | Strider: goes to lava and adjusts speed depending on cold | world/entity/monster/Strider.java StriderGoToLavaGoal | #165 | done | | `mob::strider::tests::a_strider_goes_to_the_lava_it_finds` |
| IA-0373 | Vindicator/pillager: illagers allied with each other and do not attack each other | world/entity/monster/illager/AbstractIllager.java considersEntityAsAlly | #165 | todo | | |
| IA-0374 | Giant: no AI behavior | world/entity/monster/Giant.java | #165 | todo | | |
| IA-0375 | Villager schedule by timeline: adult rest/work/gathering/idling, baby with play slots | world/timeline/Timelines.java VILLAGER_SCHEDULE | #167 | done |  | `mob::brain::tests::the_schedule_of_the_grown_and_of_children` |
| IA-0376 | Trap skeleton horse: triggered by a nearby player, spawns lightning and skeleton riders | world/entity/animal/equine/SkeletonTrapGoal.java tick | #163 | todo | | |
| IA-0377 | Warden: anger per suspect capped at 150, calm/agitated (40)/angry (80) levels | world/entity/monster/warden/AngerManagement.java increaseAnger | #166 | todo | | |
