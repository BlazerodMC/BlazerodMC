use std::sync::Arc;

use blazerod_data::{Block, CustomStat, Item, StatType};
use blazerod_nbt::Compound;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::StatCount;
use blazerod_protocol::play::serverbound::PlayerCommandAction;
use blazerod_world::save::GameType;

use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive_as, go, packets, world};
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
