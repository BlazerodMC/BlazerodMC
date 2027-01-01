use std::sync::Arc;

use blazerod_data::{Block, CustomStat, EntityType, Item, StatType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::StatCount;
use blazerod_protocol::play::serverbound::{
    ContainerInput, PlayerActionKind as Kind, PlayerCommandAction,
};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use crate::game::breaking::tests::{AT, dig, hold, mine};
use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive, arrive_as, go, packets, world};
use crate::game::window::tests::inventory;
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::stats::{Stat, Statistics};

fn player() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.players.get_mut(&id).unwrap().loading = 0;
    (game, id)
}

fn count(game: &Game, id: i32, stat: CustomStat) -> i32 {
    game.players[&id].player.statistics.get(Stat::custom(stat))
}

/// What is counted of `stat` by `f`.
fn counted(game: &mut Game, id: i32, stat: CustomStat, f: impl FnOnce(&mut Game)) -> i32 {
    let before = count(game, id, stat);
    f(game);
    count(game, id, stat) - before
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

/// The statistics which the client is told when it asks.
fn ask(game: &mut Game, id: i32) -> Vec<StatCount> {
    packets(game, id);
    game.input(id, Input::ClientCommand(1)).unwrap();
    let found = packets(game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::AwardStats(award) => Some(award.stats.0),
            _ => None,
        });
    found.unwrap()
}

#[test]
fn the_client_which_asks_is_told_what_changed() {
    let (mut game, id) = player();
    run(&mut game, 3);
    let first = ask(&mut game, id);
    let custom = |stat: CustomStat| {
        (
            VarInt(StatType::CUSTOM.id().into()),
            VarInt(stat.id().into()),
        )
    };
    let time = first
        .iter()
        .find(|one| (one.kind, one.value) == custom(CustomStat::PLAY_TIME))
        .unwrap();
    assert_eq!(time.count.0, count(&game, id, CustomStat::PLAY_TIME));
    // Nothing has passed since: the answer comes all the same.
    assert_eq!(ask(&mut game, id).len(), 0);
}

#[test]
fn the_times_pass_at_each_tick() {
    let (mut game, id) = player();
    for stat in [
        CustomStat::PLAY_TIME,
        CustomStat::TOTAL_WORLD_TIME,
        CustomStat::TIME_SINCE_DEATH,
        CustomStat::TIME_SINCE_REST,
    ] {
        assert_eq!(
            counted(&mut game, id, stat, |game| run(game, 5)),
            5,
            "{stat:?}"
        );
    }
    let sneaked = |game: &mut Game| run(game, 4);
    assert_eq!(counted(&mut game, id, CustomStat::SNEAK_TIME, sneaked), 0);
    game.input(id, Input::Sneak(true)).unwrap();
    assert_eq!(counted(&mut game, id, CustomStat::SNEAK_TIME, sneaked), 4);
}

#[test]
fn a_death_is_counted_and_starts_the_times_over() {
    let (mut game, id) = player();
    run(&mut game, 5);
    game.run_console("kill @a", false);
    run(&mut game, 3);
    assert_eq!(count(&game, id, CustomStat::DEATHS), 1);
    assert_eq!(count(&game, id, CustomStat::TIME_SINCE_DEATH), 0);
    // The dead do not rest.
    assert_eq!(count(&game, id, CustomStat::TIME_SINCE_REST), 3);
}

#[test]
fn who_leaves_is_counted_once() {
    let (mut game, id) = player();
    let (_, gone) = game.leave(id).unwrap();
    let left = Stat::custom(CustomStat::LEAVE_GAME);
    assert_eq!(gone.statistics.get(left), 1);
}

#[test]
fn a_jump_is_counted() {
    let (mut game, id) = player();
    let [x, _, z] = SPAWN;
    let up = |game: &mut Game| go(game, id, [x, FLOOR + 0.42, z], false);
    assert_eq!(counted(&mut game, id, CustomStat::JUMP, up), 1);
}

/// What one movement of `by` counts as `stat`, after `ready`.
fn moved(ready: impl FnOnce(&mut Game, i32), by: [f64; 3], stat: CustomStat) -> i32 {
    let (mut game, id) = player();
    ready(&mut game, id);
    let [x, y, z] = game.players[&id].player.position;
    let on_ground = game.players[&id].player.on_ground;
    let to = [x + by[0], y + by[1], z + by[2]];
    counted(&mut game, id, stat, |game| go(game, id, to, on_ground))
}

fn pour(game: &mut Game, block: Block, height: i32) {
    let [x, y, z] = SPAWN.map(|c| c.floor() as i32);
    for dx in -2..=2 {
        for dy in 0..height {
            let line = format!("setblock {} {} {z} {}", x + dx, y + dy, block.name());
            game.run_console(&line, false);
        }
    }
    run(game, 2);
}

#[test]
fn a_movement_counts_by_the_way_it_is_made() {
    let none = |_: &mut Game, _| {};
    let along = [0.5, 0.0, 0.0];
    assert_eq!(moved(none, along, CustomStat::WALK_ONE_CM), 50);
    let sneaking = |game: &mut Game, id| {
        game.input(id, Input::Sneak(true)).unwrap();
        run(game, 2);
    };
    assert_eq!(moved(sneaking, along, CustomStat::CROUCH_ONE_CM), 50);
    let sprinting = |game: &mut Game, id: i32| {
        let playing = game.players.get_mut(&id).unwrap();
        playing.body.data.set_flag(crate::entity_data::SPRINT, true);
    };
    assert_eq!(moved(sprinting, along, CustomStat::SPRINT_ONE_CM), 50);
    let ankle = |game: &mut Game, _| pour(game, Block::WATER, 1);
    assert_eq!(moved(ankle, along, CustomStat::WALK_ON_WATER_ONE_CM), 50);
    let deep = |game: &mut Game, _| pour(game, Block::WATER, 3);
    assert_eq!(moved(deep, along, CustomStat::WALK_UNDER_WATER_ONE_CM), 50);
    let ladder = |game: &mut Game, id: i32| {
        pour(game, Block::LADDER, 3);
        game.players.get_mut(&id).unwrap().player.on_ground = false;
    };
    assert_eq!(
        moved(ladder, [0.0, 0.25, 0.0], CustomStat::CLIMB_ONE_CM),
        25
    );
    assert_eq!(
        moved(ladder, [0.0, -0.25, 0.0], CustomStat::CLIMB_ONE_CM),
        0
    );
    let aloft = |game: &mut Game, id: i32| {
        let playing = game.players.get_mut(&id).unwrap();
        playing.place([SPAWN[0], FLOOR + 20.0, SPAWN[2]]);
        playing.player.on_ground = false;
        run(game, 1);
    };
    assert_eq!(moved(aloft, along, CustomStat::FLY_ONE_CM), 50);
    assert_eq!(moved(aloft, [0.2, 0.0, 0.0], CustomStat::FLY_ONE_CM), 0);
    let swimming = |game: &mut Game, id: i32| {
        pour(game, Block::WATER, 3);
        let playing = game.players.get_mut(&id).unwrap();
        playing
            .body
            .data
            .set_flag(crate::entity_data::SWIMMING, true);
    };
    assert_eq!(
        moved(swimming, [0.3, 0.4, 0.0], CustomStat::SWIM_ONE_CM),
        50
    );
    let gliding = |game: &mut Game, id: i32| {
        aloft(game, id);
        let playing = game.players.get_mut(&id).unwrap();
        let wings = Stack::new(Item::ELYTRA, 1, Compound::new());
        playing.player.inventory_mut().slots[38] = Slot::Stack(wings);
        run(game, 1);
        let command = Input::Command(PlayerCommandAction::StartFallFlying);
        game.input(id, command).unwrap();
    };
    assert_eq!(
        moved(gliding, [0.3, -0.4, 0.0], CustomStat::AVIATE_ONE_CM),
        50
    );
}

#[test]
fn who_lies_down_has_not_been_long_without_rest() {
    let (mut game, id) = player();
    run(&mut game, 5);
    let head @ [x, y, z] = SPAWN.map(|c| c.floor() as i32);
    // By day, or out of a bed, one is woken at once.
    game.run_console("time set midnight", false);
    let bed = format!("setblock {x} {y} {z} red_bed[part=head]");
    game.run_console(&bed, false);
    game.lie_down(id, head, Block::RED_BED.default_state());
    assert_eq!(count(&game, id, CustomStat::TIME_SINCE_REST), 0);
    run(&mut game, 5);
    assert_eq!(count(&game, id, CustomStat::TIME_SINCE_REST), 0);
}

fn entry(game: &Game, id: i32, kind: StatType, value: u16) -> i32 {
    game.players[&id]
        .player
        .statistics
        .get(Stat::of(kind, value))
}

/// A hurt of `damage` on a player with `effect`: what is counted as resisted, absorbed, taken.
fn hurt_with(effect: &str, damage: f32) -> [i32; 3] {
    let (mut game, id) = player();
    if !effect.is_empty() {
        game.run_console(&format!("effect give @a {effect} 100 0"), false);
        run(&mut game, 1);
    }
    game.hurt(id, "minecraft:generic", damage);
    [
        CustomStat::DAMAGE_RESISTED,
        CustomStat::DAMAGE_ABSORBED,
        CustomStat::DAMAGE_TAKEN,
    ]
    .map(|stat| count(&game, id, stat))
}

#[test]
fn damage_is_counted_in_tenths_by_what_became_of_it() {
    assert_eq!(hurt_with("", 5.0), [0, 0, 50]);
    // A half of a tenth counts, as `Math.round` of a `float`.
    assert_eq!(hurt_with("", 0.45), [0, 0, 5]);
    assert_eq!(hurt_with("minecraft:resistance", 5.0), [10, 0, 40]);
    assert_eq!(hurt_with("minecraft:absorption", 5.0), [0, 40, 10]);
}

/// A creature summoned two blocks south of the player, who then hits it once.
fn hit(data: &str) -> (Game, i32) {
    let (mut game, id) = player();
    run(&mut game, 20);
    let [x, y, z] = game.players[&id].player.position;
    let line = format!("summon cow {x:?} {y:?} {:?} {data}", z + 2.0);
    game.run_console(&line, false);
    let cow = game.mobs().iter().last().unwrap().id;
    game.input(id, Input::Attack(cow)).unwrap();
    (game, id)
}

#[test]
fn a_blow_and_a_kill_are_counted() {
    let cow = EntityType::COW.id();
    let (game, id) = hit("{NoAI:1b}");
    assert_eq!(count(&game, id, CustomStat::DAMAGE_DEALT), 10);
    assert_eq!(entry(&game, id, StatType::KILLED, cow), 0);
    // Only what it had left is dealt.
    let (game, id) = hit("{NoAI:1b,Health:0.5f}");
    assert_eq!(count(&game, id, CustomStat::DAMAGE_DEALT), 5);
    assert_eq!(count(&game, id, CustomStat::MOB_KILLS), 1);
    assert_eq!(count(&game, id, CustomStat::PLAYER_KILLS), 0);
    assert_eq!(entry(&game, id, StatType::KILLED, cow), 1);
}

#[test]
fn a_player_who_kills_another_is_counted_on_both_sides() {
    let (mut game, id) = player();
    let friend = arrive(&mut game, GameType::Survival, 2);
    run(&mut game, 20);
    let [x, y, z] = game.players[&id].player.position;
    let them = game.players.get_mut(&friend).unwrap();
    them.loading = 0;
    them.place([x, y, z + 2.0]);
    them.player.health = 0.5;
    game.input(id, Input::Attack(friend)).unwrap();
    run(&mut game, 1);
    let human = EntityType::PLAYER.id();
    assert_eq!(count(&game, id, CustomStat::PLAYER_KILLS), 1);
    assert_eq!(count(&game, id, CustomStat::MOB_KILLS), 0);
    // `killedEntity` is not told of a player.
    assert_eq!(entry(&game, id, StatType::KILLED, human), 0);
    assert_eq!(entry(&game, friend, StatType::KILLED_BY, human), 1);
    assert_eq!(count(&game, friend, CustomStat::DEATHS), 1);
}

#[test]
fn a_creature_which_kills_is_counted() {
    let (mut game, id) = player();
    let [x, y, z] = game.players[&id].player.position;
    let line = format!("summon zombie {x:?} {y:?} {:?}", z + 1.5);
    game.run_console("time set midnight", false);
    // What the creature draws is the same at each run.
    game.entities.random = LegacyRandom::new(7);
    game.run_console(&line, false);
    game.players.get_mut(&id).unwrap().player.health = 1.0;
    for _ in 0..100 {
        run(&mut game, 1);
        if count(&game, id, CustomStat::DEATHS) > 0 {
            break;
        }
    }
    let zombie = EntityType::ZOMBIE.id();
    assert_eq!(entry(&game, id, StatType::KILLED_BY, zombie), 1);
}

#[test]
fn what_is_dropped_by_hand_is_counted() {
    let (mut game, id) = player();
    let playing = game.players.get_mut(&id).unwrap();
    let slot = playing.hand_slot(false);
    let sticks = Stack::new(Item::STICK, 3, Compound::new());
    playing.player.inventory_mut().slots[slot] = Slot::Stack(sticks);
    playing.drop_held(true);
    assert_eq!(entry(&game, id, StatType::DROPPED, Item::STICK.id()), 3);
    assert_eq!(count(&game, id, CustomStat::DROP), 1);
}

#[test]
fn a_fall_of_two_blocks_or_more_is_counted() {
    for (height, counted) in [(1.5, 0), (8.0, 800)] {
        let (mut game, id) = player();
        let [x, y, z] = game.players[&id].player.position;
        go(&mut game, id, [x, y + height, z], false);
        go(&mut game, id, [x, y, z], true);
        run(&mut game, 1);
        assert_eq!(count(&game, id, CustomStat::FALL_ONE_CM), counted);
    }
}

#[test]
fn who_joins_is_told_all_their_statistics_at_the_first_request() {
    let (mut game, id) = player();
    // A jump, which nothing counts again afterwards.
    let [x, _, z] = SPAWN;
    go(&mut game, id, [x, FLOOR + 0.42, z], false);
    ask(&mut game, id);
    let (_, gone) = game.leave(id).unwrap();
    let written = gone.statistics.write().unwrap();
    // While their save waits, then once it is read from the file.
    let waiting = gone.statistics.clone();
    for statistics in [waiting, Arc::new(Statistics::read(&written, 1))] {
        let mut back = (*gone).clone();
        back.statistics = statistics;
        let id = arrive_as(&mut game, back, 1);
        advance(&mut game, &[]);
        game.players.get_mut(&id).unwrap().loading = 0;
        let told = ask(&mut game, id);
        let jumps = (
            VarInt(StatType::CUSTOM.id().into()),
            VarInt(CustomStat::JUMP.id().into()),
        );
        let told_jumps = told.iter().find(|one| (one.kind, one.value) == jumps);
        assert_eq!(told_jumps.map(|one| one.count.0), Some(1), "{told:?}");
        game.leave(id);
    }
}

#[test]
fn a_creature_which_has_died_since_is_not_named() {
    let (mut game, id) = player();
    let [x, y, z] = game.players[&id].player.position;
    let line = format!("summon zombie {x:?} {y:?} {:?}", z + 1.5);
    game.run_console("time set midnight", false);
    // What the creature draws is the same at each run.
    game.entities.random = LegacyRandom::new(7);
    game.run_console(&line, false);
    let health = game.players[&id].player.health;
    for _ in 0..100 {
        run(&mut game, 1);
        if game.players[&id].player.health < health {
            break;
        }
    }
    assert!(game.players[&id].damage.slayer.is_some());
    game.run_console("kill @e[type=zombie]", false);
    game.run_console("kill @a", false);
    assert_eq!(count(&game, id, CustomStat::DEATHS), 1);
    let zombie = EntityType::ZOMBIE.id();
    assert_eq!(entry(&game, id, StatType::KILLED_BY, zombie), 0);
}

#[test]
fn who_kills_themselves_is_no_player_kill() {
    let (mut game, id) = player();
    let generic = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:player_explosion")
        .unwrap();
    game.damaged(id, generic, 100.0, Some(id));
    let human = EntityType::PLAYER.id();
    assert_eq!(entry(&game, id, StatType::KILLED_BY, human), 1);
    assert_eq!(count(&game, id, CustomStat::PLAYER_KILLS), 0);
}

#[test]
fn what_falls_from_the_dead_is_not_dropped_by_them() {
    let (mut game, id) = player();
    let playing = game.players.get_mut(&id).unwrap();
    let slot = playing.hand_slot(false);
    let sticks = Stack::new(Item::STICK, 3, Compound::new());
    playing.player.inventory_mut().slots[slot] = Slot::Stack(sticks);
    game.run_console("kill @a", false);
    run(&mut game, 2);
    assert_eq!(count(&game, id, CustomStat::DROP), 0);
    assert_eq!(entry(&game, id, StatType::DROPPED, Item::STICK.id()), 0);
}

#[test]
fn a_block_broken_is_mined_and_the_tool_used() {
    for (mode, counted) in [(GameType::Survival, 1), (GameType::Creative, 0)] {
        let (mut game, id, _) = mine(mode, Block::TORCH);
        hold(&mut game, id, 0, "minecraft:iron_pickaxe", None);
        dig(&mut game, id, Kind::StartDestroyBlock, AT, 1);
        let torch = Block::TORCH.id();
        assert_eq!(entry(&game, id, StatType::MINED, torch), counted);
        let pickaxe = Item::IRON_PICKAXE.id();
        assert_eq!(entry(&game, id, StatType::USED, pickaxe), counted);
    }
}

#[test]
fn a_tool_which_wears_out_is_broken() {
    let (mut game, id) = player();
    let mut worn = Compound::new();
    worn.insert("minecraft:damage", Tag::Int(249));
    hold(&mut game, id, 0, "minecraft:iron_pickaxe", Some(worn));
    game.damage_item(id, 0, 1);
    let pickaxe = Item::IRON_PICKAXE.id();
    assert_eq!(entry(&game, id, StatType::BROKEN, pickaxe), 1);
}

#[test]
fn what_is_picked_up_is_counted_by_how_many() {
    let (mut game, id) = player();
    let at = game.players[&id].player.position;
    game.spawn_item(at, Stack::new(Item::STICK, 3, Compound::new()));
    run(&mut game, 15);
    let stick = Item::STICK.id();
    assert_eq!(entry(&game, id, StatType::PICKED_UP, stick), 3);
}

#[test]
fn what_is_taken_from_a_grid_is_crafted() {
    let (mut game, id) = player();
    hold(&mut game, id, 9, "minecraft:oak_planks", None);
    let mut click = |slot: i16, button: i8, input| {
        let input = Input::Click {
            container: 0,
            slot,
            button,
            input,
            seen: Default::default(),
        };
        game.input(id, input).unwrap();
    };
    // The one plank in the hand goes into two cells, as half of two would.
    click(9, 0, ContainerInput::Pickup);
    click(1, 0, ContainerInput::Pickup);
    click(1, 1, ContainerInput::Pickup);
    click(3, 0, ContainerInput::Pickup);
    click(0, 0, ContainerInput::Pickup);
    let button = Item::OAK_BUTTON.id();
    assert_eq!(entry(&game, id, StatType::CRAFTED, button), 1);
}

#[test]
fn a_blow_with_a_weapon_uses_it() {
    let (mut game, id) = player();
    hold(&mut game, id, 0, "minecraft:iron_sword", None);
    run(&mut game, 30);
    let [x, y, z] = game.players[&id].player.position;
    let line = format!("summon cow {x:?} {y:?} {:?} {{NoAI:1b}}", z + 2.0);
    game.run_console(&line, false);
    let cow = game.mobs().iter().last().unwrap().id;
    game.input(id, Input::Attack(cow)).unwrap();
    assert_eq!(entry(&game, id, StatType::USED, Item::IRON_SWORD.id()), 1);
}

#[test]
fn a_shift_click_which_fits_in_part_counts_what_moved() {
    let (mut game, id) = player();
    // Room for two sticks alone.
    let mut stacks: Vec<(i8, &str, i32)> =
        (0..36).map(|slot| (slot, "minecraft:dirt", 64)).collect();
    stacks[9] = (9, "minecraft:stick", 62);
    stacks[10] = (10, "minecraft:oak_planks", 3);
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = inventory(&stacks);
    let mut click = |slot: i16, button: i8, input| {
        let input = Input::Click {
            container: 0,
            slot,
            button,
            input,
            seen: Default::default(),
        };
        game.input(id, input).unwrap();
    };
    click(10, 0, ContainerInput::Pickup);
    click(1, 1, ContainerInput::Pickup);
    click(3, 1, ContainerInput::Pickup);
    click(10, 0, ContainerInput::Pickup);
    click(0, 0, ContainerInput::QuickMove);
    let stick = Item::STICK.id();
    assert_eq!(entry(&game, id, StatType::CRAFTED, stick), 2);
}
