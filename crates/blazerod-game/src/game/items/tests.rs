use crate::experience_orb::Surroundings;
use std::collections::HashMap;

use blazerod_data::EntityType;
use blazerod_protocol::play::Clientbound;
use blazerod_worldgen::random::LegacyRandom;

use blazerod_data::{BlockState, Item};
use blazerod_nbt::Compound;
use blazerod_protocol::Encode;

use super::*;
use crate::entities::Store;
use crate::game::entities::MIN_Y;
use crate::game::{Out, chunk_of};
use crate::inventory::Stack;
use crate::item_entity::ItemEntity;

mod visibility;
use crate::collision::{BlockView, Collider};
use crate::game::tests::{advance, game, game_with, join};

fn stone() -> Stack {
    Stack::new(
        Item::from_name("minecraft:stone").unwrap(),
        1,
        Compound::new(),
    )
}

#[test]
fn an_item_falls_on_the_floor_of_a_ticking_chunk() {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    // Far enough that its hop does not bring it to the player, who would pick it up.
    let id = game.spawn_item([8.5, -55.0, 8.5], stone());
    assert_eq!(id, player + 1);
    for _ in 0..40 {
        game.tick();
    }
    let item = game.items().get(id).unwrap();
    // The flat floor of the tests is four blocks of stone from -64.
    assert_eq!(
        (item.position[1], item.on_ground, item.age),
        (-60.0, true, 40)
    );
}

#[test]
fn an_item_out_of_ticking_range_waits() {
    let mut game = game();
    join(&mut game, 1);
    advance(&mut game);
    let id = game.spawn_item([10_000.5, -55.0, 2.5], stone());
    game.tick();
    let item = game.items().get(id).unwrap();
    assert_eq!((item.position[1], item.age), (-55.0, 0));
}

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

#[derive(Default)]
struct Scenario {
    name: String,
    world: World,
    items: Store,
    collider: Collider,
}

fn triple(words: &[&str]) -> [f64; 3] {
    [0, 1, 2].map(|a| f64::from_bits(u64::from_str_radix(words[a], 16).unwrap()))
}

fn number<T: std::str::FromStr<Err: std::fmt::Debug>>(word: &str) -> T {
    word.parse().unwrap()
}

/// `id name body` of a packet, as the vectors write it.
fn written(id: i32, packet: &Clientbound) -> String {
    let name = match packet {
        Clientbound::AddEntity(_) => "add_entity",
        Clientbound::SetEntityData(_) => "set_entity_data",
        Clientbound::SetEntityMotion(_) => "set_entity_motion",
        Clientbound::MoveEntityPos(_) => "move_entity_pos",
        Clientbound::EntityPositionSync(_) => "entity_position_sync",
        other => panic!("{other:?}"),
    };
    let mut bytes = Vec::new();
    packet.encode(&mut bytes).unwrap();
    // The packet ID comes first: a VarInt.
    let body = bytes.iter().position(|byte| byte & 0x80 == 0).unwrap() + 1;
    let body: String = bytes[body..].iter().map(|b| format!("{b:02x}")).collect();
    format!("{id} {name} {body}")
}

/// `packets.txt`: vanilla's `ServerEntity` following vanilla's items on the worlds and items of
/// `item_entity/vectors.txt`, run on its classes outside the repository. `pair` is what a newcomer
/// receives at creation, `send` what `sendChanges` sends after each tick; the packet body follows
/// its name, without the ID.
#[test]
fn items_are_announced_as_by_vanilla() {
    let mut scenario = Scenario::default();
    let mut random = LegacyRandom::new(42);
    let (mut expected, mut found) = (Vec::new(), Vec::new());
    let mut tick = String::new();
    let mut compared = 0;
    let lines = include_str!("packets.txt").lines().chain(["scenario end"]);
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        if matches!(words[0], "scenario" | "tick") {
            assert_eq!(found, expected, "{} tick {tick}", scenario.name);
            compared += expected.len();
            expected.clear();
            found.clear();
        }
        match words[0] {
            "scenario" => {
                scenario = Scenario {
                    name: words[1].to_owned(),
                    ..Scenario::default()
                };
                random = LegacyRandom::new(42);
            }
            "block" => {
                let at = [1, 2, 3].map(|a| number(words[a]));
                let state = BlockState::from_id(number(words[4])).unwrap();
                scenario.world.0.insert(at, state);
            }
            "item" => {
                let id = number(words[1]);
                let kind = Item::from_name(words[8]).unwrap();
                let stack = Stack::new(kind, number(words[9]), Compound::new());
                let (position, velocity) = (triple(&words[2..]), triple(&words[5..]));
                let uuid = 7 << 64 | u128::from(id as u32);
                let mut item = ItemEntity::new(id, uuid, position, velocity, stack);
                item.yaw = (id * 37) as f32;
                item.age = number(words[10]);
                item.pickup_delay = number(words[11]);
                item.dirty = true;
                let at = scenario.items.insert(item);
                let tracked = &scenario.items.entry(at).tracked;
                let kind = EntityType::from_name("minecraft:item").unwrap();
                found.push(written(id, &tracked.mirror.add(kind, uuid)));
                found.push(written(id, &tracked.set_data()));
            }
            "tick" => {
                tick = words[1].to_owned();
                let Scenario {
                    world,
                    items,
                    collider,
                    ..
                } = &mut scenario;
                items.tick(
                    world,
                    collider,
                    &mut random,
                    &Surroundings::alone(MIN_Y),
                    |_| true,
                );
                items.sweep(|_| {});
                let mut updates = Vec::new();
                for entry in items.live_mut() {
                    entry.tracked.announce(&mut entry.entity, &mut updates);
                    let id = entry.entity.id();
                    let sent = updates.drain(..).map(|u| written(id, &u.packet));
                    found.extend(sent);
                }
            }
            "pair" | "send" => expected.push(line[words[0].len() + 1..].to_owned()),
            _ => {}
        }
    }
    assert!(compared > 500, "{compared} packets compared");
}

/// The packets of `id` among what the player has received: add, data, motion, move, remove.
fn received(game: &mut Game, player: i32) -> Vec<&'static str> {
    let out = game.take_out(player);
    let name = |out: &Out| {
        let Out::Packet(body) = out else {
            return None;
        };
        match Clientbound::decode(body).unwrap() {
            Clientbound::AddEntity(_) => Some("add"),
            Clientbound::SetEntityData(data) if data.values[0].0 == DATA_ITEM => Some("data"),
            Clientbound::RemoveEntities(_) => Some("remove"),
            Clientbound::EntityPositionSync(_) | Clientbound::MoveEntityPos(_) => Some("move"),
            _ => None,
        }
    };
    out.iter().filter_map(name).collect()
}

#[test]
fn a_player_in_range_sees_the_item_until_it_despawns() {
    let mut game = game();
    let player = join(&mut game, 1);
    for _ in 0..30 {
        advance(&mut game);
    }
    game.take_out(player);
    let [x, _, z] = game.players[&player].player.position;
    let id = game.spawn_item([x + 1.0, -55.0, z], stone());
    assert_eq!(received(&mut game, player), ["add", "data"]);
    game.tick();
    assert_eq!(received(&mut game, player), ["move", "data"]);
    // Out of range, nothing more; back, it appears again.
    game.players.get_mut(&player).unwrap().player.position[0] += 200.0;
    game.reconsider_entities(player);
    assert_eq!(received(&mut game, player), ["remove"]);
    game.players.get_mut(&player).unwrap().player.position[0] -= 200.0;
    game.reconsider_entities(player);
    assert_eq!(received(&mut game, player), ["add", "data"]);
    for item in game.entities.store.all_mut::<ItemEntity>() {
        item.age = 5999;
    }
    game.tick();
    assert_eq!(received(&mut game, player), ["remove"]);
    assert!(game.items().get(id).is_none() && game.entities.store.live().next().is_none());
}

#[test]
fn the_simulation_distance_says_how_far_items_tick() {
    let age = |distance| {
        let mut game = game_with(|rules| {
            rules.view_distance = 5;
            rules.simulation_distance = distance;
        });
        join(&mut game, 1);
        for _ in 0..30 {
            advance(&mut game);
        }
        // Four chunks from the player: in sight, and ticking or not.
        let id = game.spawn_item([66.5, -55.0, 2.5], stone());
        game.tick();
        game.items().get(id).unwrap().age
    };
    assert_eq!((age(10), age(2)), (1, 0));
}

#[test]
fn the_broadcast_range_percentage_hides_the_items_farther_off() {
    let seen = |percentage| {
        let mut game = game_with(|rules| {
            rules.view_distance = 5;
            rules.entity_broadcast_range_percentage = percentage;
        });
        let player = join(&mut game, 1);
        for _ in 0..30 {
            advance(&mut game);
        }
        game.take_out(player);
        let [x, _, z] = game.players[&player].player.position;
        // Twenty blocks off: within the 96 of an item, beyond a tenth of it.
        game.spawn_item([x + 20.0, -55.0, z], stone());
        received(&mut game, player)
    };
    assert_eq!(seen(100), ["add", "data"]);
    assert_eq!(seen(10), [""; 0]);
}

/// `cargo test --release -p blazerod-game --lib cost_of_items -- --ignored --nocapture`.
///
/// Items at rest on 40 by 40 blocks, seen by all players, stackable enough to look for each other
/// but never to merge. Then the same with all players moving on every tick.
#[test]
#[ignore = "benchmark"]
fn cost_of_items_on_the_ground() {
    for (count, players) in [0, 1_000, 10_000]
        .into_iter()
        .flat_map(|n| [(n, 1), (n, 100)])
    {
        let mut game = game();
        let ids: Vec<i32> = (0..players).map(|i| join(&mut game, i + 1)).collect();
        for _ in 0..100 {
            advance(&mut game);
            for &id in &ids {
                game.players.get_mut(&id).unwrap().loading = 0;
                game.take_out(id);
            }
        }
        let [x, _, z] = game.players[&ids[0]].player.position;
        let side = (f64::from(count)).sqrt().ceil().max(1.0);
        for i in 0..count {
            let at = [f64::from(i) % side, (f64::from(i) / side).floor()];
            // Within the tracking range and the two chunks of view of the test players.
            let at = at.map(|c| c / side * 40.0 - 20.0);
            let kind = Item::from_name("minecraft:stone").unwrap();
            let stack = Stack::new(kind, 40, Compound::new());
            game.spawn_item([x + at[0], -59.9, z + at[1]], stack);
        }
        for _ in 0..100 {
            game.tick();
            ids.iter().for_each(|&id| drop(game.take_out(id)));
        }
        let seen: usize = game
            .entities
            .store
            .live()
            .map(|e| e.tracked.viewers.len())
            .sum();
        let (mut entities, mut moves, mut packets) = (0.0, 0.0, 0);
        let ticks = 400;
        for _ in 0..ticks {
            let start = std::time::Instant::now();
            game.tick_entities();
            entities += start.elapsed().as_secs_f64();
            let start = std::time::Instant::now();
            ids.iter().for_each(|&id| game.reconsider_entities(id));
            moves += start.elapsed().as_secs_f64();
            ids.iter()
                .for_each(|&id| packets += game.take_out(id).len());
        }
        println!(
            "{count} items, {players} players, {seen} pairs: tick {:.3} ms, all players moving \
             {:.3} ms, {} packets per tick",
            entities * 1e3 / f64::from(ticks),
            moves * 1e3 / f64::from(ticks),
            packets / ticks as usize
        );
    }
}

#[test]
fn a_newcomer_is_told_that_an_item_has_no_gravity() {
    let mut item = ItemEntity::new(1, 2, [0.0; 3], [0.0; 3], stone());
    assert_eq!(data(&item).len(), 1);
    item.no_gravity = true;
    let told = data(&item);
    assert_eq!(told[0], (DATA_NO_GRAVITY, EntityValue::Boolean(true)));
    assert_eq!(told[1].0, DATA_ITEM);
}

#[test]
fn an_item_ticks_once_its_chunk_comes_to_tick() {
    let mut game = game();
    join(&mut game, 1);
    advance(&mut game);
    let id = game.spawn_item([320.5, -55.0, 2.5], stone());
    advance(&mut game);
    assert_eq!(game.items().get(id).unwrap().age, 0);
    let chunk = blazerod_world::ChunkPos { x: 20, z: 0 };
    assert!(game.tickets.set_forced(chunk, true));
    for _ in 0..3 {
        advance(&mut game);
    }
    assert!(game.items().get(id).unwrap().age > 0);
}

/// Vanilla tells of a removal as the entity is discarded, during the loop over the list.
#[test]
fn removals_are_told_in_the_order_the_entities_went() {
    let mut game = game();
    let player = join(&mut game, 1);
    for _ in 0..30 {
        advance(&mut game);
    }
    let [x, _, z] = game.players[&player].player.position;
    let spawn = |game: &mut Game, dx: f64, count| {
        let mut stack = stone();
        stack.count = count;
        game.spawn_item([x + dx, -60.0, z], stack)
    };
    // The first absorbs the third when it ticks, and the second only then despawns.
    let first = spawn(&mut game, 5.0, 2);
    let second = spawn(&mut game, -5.0, 1);
    let third = spawn(&mut game, 5.0, 1);
    for (id, age, ticks) in [(first, 0, 39), (second, 5999, 0), (third, 0, 0)] {
        let item = game.entities.store.get_mut::<ItemEntity>(id).unwrap();
        (item.age, item.ticks, item.velocity, item.on_ground) = (age, ticks, [0.0; 3], true);
        item.position = [item.position[0], -60.0, z];
    }
    game.take_out(player);
    game.tick_entities();
    let removed: Vec<i32> = game
        .take_out(player)
        .iter()
        .filter_map(|out| match out {
            Out::Packet(body) => match Clientbound::decode(body).unwrap() {
                Clientbound::RemoveEntities(gone) => Some(gone.entity_ids.0[0].0),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(removed, [third, second]);
}
