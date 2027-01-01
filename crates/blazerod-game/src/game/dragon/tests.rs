use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, Item, MobEffect};
use blazerod_world::save::GameType;

use crate::arrow::Arrow;
use crate::effect::Instance;
use crate::game::entity_files::EntityJob;
use crate::game::explosion::Interaction;
use crate::game::mobs::tests::{only, run};
use crate::game::movement::tests::{advance, arrive, game_seeing};
use crate::game::{Game, Input};
use crate::inventory::Stack;
use crate::mob::Mob;
use crate::mob::dragon::{FLOOR, NODES, node_place, way};

/// A dragon summoned high over a flat world wide enough for its ring, and the player.
fn summoned(data: &str) -> (Game, i32, i32) {
    let mut game = game_seeing(8);
    let player = arrive(&mut game, GameType::Creative, 1);
    advance(&mut game, &[]);
    advance(&mut game, &[]);
    for job in game.take_entity_jobs() {
        let EntityJob::Read { pos, request } = job else {
            panic!("{job:?}");
        };
        game.entities_read(pos, request, Vec::new());
    }
    game.take_out(player);
    let line = format!("summon ender_dragon 0.5 100 0.5 {data}");
    run(&mut game, line.trim_end());
    let id = only(&game).id;
    (game, player, id)
}

fn ticks(game: &mut Game, count: i32) {
    for _ in 0..count {
        game.tick();
    }
}

fn kind(name: &str) -> u16 {
    DAMAGE_TYPE.registry.id(name).unwrap()
}

#[test]
fn a_summoned_one_hovers_where_it_is_and_keeps_the_ids_of_its_parts() {
    let (mut game, _, id) = summoned("");
    ticks(&mut game, 200);
    let dragon = only(&game);
    assert_eq!((dragon.health, dragon.dragon.phase), (200.0, 10));
    let [x, y, z] = dragon.position;
    assert!(x.abs() < 10.0 && (y - 100.0).abs() < 10.0 && z.abs() < 10.0);
    // The head is ahead of the middle by six blocks and a half, the tail behind.
    let [head, tail] = [0, 5].map(|part| dragon.part_bounds(part));
    let middle = |bounds: crate::collision::Bounds, a: usize| (bounds.min[a] + bounds.max[a]) / 2.0;
    let apart = (middle(head, 0) - middle(tail, 0)).hypot(middle(head, 2) - middle(tail, 2));
    assert!(apart > 10.0, "{apart}");
    run(&mut game, "summon cow 3 -60 3");
    let cow = game.mobs().iter().find(|mob| !mob.is_dragon()).unwrap().id;
    assert!(cow > id + 8, "{cow} {id}");
}

#[test]
fn in_the_holding_pattern_it_circles_over_the_inner_nodes() {
    let (mut game, _, _) = summoned("{DragonPhase:0}");
    let mut seen = [false; 4];
    let mut farthest = 0.0_f64;
    for tick in 0..1500 {
        game.tick();
        let [x, _, z] = only(&game).position;
        if tick > 300 {
            farthest = farthest.max(x.hypot(z));
            seen[usize::from(x > 0.0) * 2 + usize::from(z > 0.0)] = true;
        }
    }
    assert_eq!(seen, [true; 4]);
    assert!(farthest > 20.0 && farthest < 100.0, "{farthest}");
    let nodes = only(&game).dragon.nodes.clone().unwrap();
    assert!(nodes.iter().all(|node| node[1] >= FLOOR));
}

#[test]
fn a_way_goes_from_node_to_node() {
    let nodes: [[i32; 3]; NODES] = std::array::from_fn(|at| {
        let ([x, z], _) = node_place(at);
        [x, FLOOR, z]
    });
    let found = way(&nodes, 12, 16, 12).unwrap();
    assert_eq!((found[0], *found.last().unwrap()), (12, 16));
    assert!(found.len() > 2 && found.iter().all(|&node| node >= 12));
    // The outer ring is kept off even where it is the shorter way.
    let mut near = [[0; 3]; NODES];
    near[13..16].fill([0, 1000, 0]);
    near[17..24].fill([0, 1000, 0]);
    let inner = way(&near, 12, 16, 12).unwrap();
    assert!(inner.iter().all(|&node| node >= 12), "{inner:?}");
    assert!(way(&near, 12, 16, 0).unwrap().iter().any(|&node| node < 12));
    assert_eq!(node_place(0).0, [60, 0]);
    assert_eq!(node_place(12).1, 15);
}

#[test]
fn a_head_takes_a_hit_whole_and_the_rest_a_quarter() {
    let (mut game, player, id) = summoned("{DragonPhase:0}");
    ticks(&mut game, 5);
    let health = |game: &Game| only(game).health;
    assert!(game.hurt_mob(id + 1, kind("minecraft:player_attack"), 8.0, Some(player)));
    assert_eq!(health(&game), 192.0);
    ticks(&mut game, 25);
    assert!(game.hurt_mob(id + 6, kind("minecraft:player_attack"), 8.0, Some(player)));
    assert_eq!(health(&game), 189.0);
    ticks(&mut game, 25);
    // Nothing but a player, or what always hurts one, does it harm.
    game.hurt_mob(id + 1, kind("minecraft:generic"), 8.0, None);
    assert_eq!(health(&game), 189.0);
    ticks(&mut game, 25);
    game.hurt_mob(id + 1, kind("minecraft:explosion"), 8.0, None);
    assert_eq!(health(&game), 181.0);
}

#[test]
fn a_player_in_reach_of_a_part_strikes_it() {
    let (mut game, player, id) = summoned("");
    ticks(&mut game, 40);
    let head = only(&game).part_bounds(0);
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.position = [head.min[0] - 0.5, head.min[1] - 1.0, head.min[2]];
    game.input(player, Input::Loaded).unwrap();
    // The charge of the hand.
    ticks(&mut game, 30);
    let head = only(&game).part_bounds(0);
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.position = [head.min[0] - 0.5, head.min[1] - 1.0, head.min[2]];
    game.attack_packet(player, id + 1);
    assert!(only(&game).health < 200.0);
    assert!(game.expelled.is_empty());
}

#[test]
fn an_arrow_strikes_a_part() {
    let (mut game, player, id) = summoned("");
    ticks(&mut game, 40);
    let wing = only(&game).part_bounds(6);
    let from = [
        (wing.min[0] + wing.max[0]) / 2.0,
        wing.max[1] + 1.0,
        (wing.min[2] + wing.max[2]) / 2.0,
    ];
    let mut arrow = Arrow::new(9000, 9000, from, Stack::plain(Item::ARROW, 1));
    arrow.velocity = [0.0, -2.0, 0.0];
    arrow.owner = Some(game.players[&player].uuid);
    game.add_entity(arrow);
    ticks(&mut game, 3);
    assert!(game.arrows().get(9000).is_none());
    // Four of the arrow: a quarter and one on a wing.
    assert!(game.mobs().get(id).unwrap().health < 200.0);
}

#[test]
fn a_blast_at_the_head_counts_whole() {
    let (mut game, _, id) = summoned("");
    ticks(&mut game, 40);
    let head = only(&game).part_bounds(0);
    let centre = [0, 1, 2].map(|a| (head.min[a] + head.max[a]) / 2.0);
    game.explode(centre, 5.0, Interaction::None);
    // A quarter of the most it could be is under twenty.
    let health = game.mobs().get(id).unwrap().health;
    assert!(health < 160.0, "{health}");
}

#[test]
fn one_which_hovers_is_not_thrown() {
    let (mut game, _, id) = summoned("");
    ticks(&mut game, 5);
    let before = only(&game).velocity;
    game.throw_mob(id, 1.0, [1.0, 0.0]);
    assert_eq!(only(&game).velocity, before);
}

#[test]
fn no_effect_takes_hold_of_it_and_kill_takes_it_out_at_once() {
    let (mut game, _, id) = summoned("");
    let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
    assert!(!mob.add_effect(MobEffect::POISON, Instance::new(600, 0)));
    run(&mut game, "kill @e[type=ender_dragon]");
    ticks(&mut game, 1);
    assert_eq!(game.mobs().iter().count(), 0);
}

#[test]
fn its_phase_is_saved() {
    let (mut game, _, id) = summoned("");
    // A phase it came to since it was summoned.
    game.entities.store.get_mut::<Mob>(id).unwrap().dragon.phase = 0;
    ticks(&mut game, 3);
    let saved = only(&game).save();
    let number = |key| saved.get(key).and_then(blazerod_nbt::Tag::as_int);
    assert_eq!(number("DragonPhase"), Some(0));
    assert_eq!(only(&game).species.kind, EntityType::ENDER_DRAGON);
}

#[test]
fn it_pushes_nobody_and_nobody_pushes_it() {
    let (mut game, _, id) = summoned("");
    ticks(&mut game, 5);
    let [x, y, z] = only(&game).position;
    run(
        &mut game,
        &format!("summon cow {} {} {} {{NoGravity:1b}}", x + 1.0, y + 1.0, z),
    );
    let cow = game.mobs().iter().find(|mob| !mob.is_dragon()).unwrap();
    let (cow, before) = (cow.id, cow.position);
    // Alone it would keep where it is; the dragon's flight is the same as without it.
    let (mut alone, _, _) = summoned("");
    ticks(&mut alone, 5);
    ticks(&mut alone, 5);
    ticks(&mut game, 5);
    assert_eq!(game.mobs().get(id).unwrap().position, only(&alone).position);
    let after = game.mobs().get(cow).unwrap().position;
    assert_eq!([after[0], after[2]], [before[0], before[2]]);
}
