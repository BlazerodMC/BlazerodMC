//! Who sees which item: every way a pairing can start or end, one by one then at random.

use std::collections::{BTreeMap, BTreeSet};

use blazerod_protocol::play::Clientbound;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::game::Input;
use crate::game::movement::tests::{self as movement, FLOOR, arrive, game_seeing, go};
use crate::game::visibility::within_reach;
use blazerod_world::save::GameType;

/// Ticks until the player `id` has received all their chunks.
fn send_chunks(game: &mut Game, id: i32) {
    for _ in 0..4 {
        game.update_view(id);
        movement::advance(game, &[]);
        game.input(id, Input::ChunkBatch(64.0)).unwrap();
    }
}

/// A game and a player at spawn who sees `view` chunks away, all of them received.
fn watching(view: i32) -> (Game, i32) {
    let mut game = game_seeing(view);
    let id = arrive(&mut game, GameType::Creative, 1);
    send_chunks(&mut game, id);
    game.take_out(id);
    (game, id)
}

/// A step of the player, followed by what the binary does with it.
fn walk(game: &mut Game, id: i32, x: f64) {
    go(game, id, [x, FLOOR, 0.5], true);
    game.update_view(id);
}

/// An item `x` blocks along the axis the players stand on, without its hop.
fn still(game: &mut Game, x: f64, speed: f64) -> i32 {
    let id = game.spawn_item([x, FLOOR, 0.5], stone());
    let item = game.entities.store.get_mut::<ItemEntity>(id);
    item.unwrap().velocity = [speed, 0.0, 0.0];
    id
}

// With a view distance of 2 chunks, items are seen up to 32 blocks away.
#[test]
fn walking_into_and_out_of_range_pairs_and_unpairs() {
    let (mut game, player) = watching(2);
    still(&mut game, 33.0, 0.0);
    assert!(received(&mut game, player).is_empty());
    walk(&mut game, player, 1.5);
    assert_eq!(received(&mut game, player), ["add", "data"]);
    walk(&mut game, player, 0.5);
    assert_eq!(received(&mut game, player), ["remove"]);
}

#[test]
fn an_item_that_slides_across_the_range_is_seen_without_a_step() {
    let (mut game, player) = watching(2);
    still(&mut game, 33.5, -1.5);
    assert!(received(&mut game, player).is_empty());
    for _ in 0..5 {
        game.tick();
    }
    assert_eq!(received(&mut game, player)[..2], ["add", "data"]);
}

#[test]
fn a_newcomer_is_told_where_the_item_is_now() {
    let (mut game, _) = watching(2);
    let id = still(&mut game, 10.0, 1.0);
    for _ in 0..40 {
        game.tick();
    }
    let at = game.items().get(id).unwrap().position;
    assert!(at[0] > 11.0, "{at:?}");
    let second = arrive(&mut game, GameType::Creative, 2);
    send_chunks(&mut game, second);
    walk(&mut game, second, 0.6);
    let added = game.take_out(second).into_iter().find_map(|out| {
        let Out::Packet(body) = out else {
            return None;
        };
        match Clientbound::decode(&body) {
            Ok(Clientbound::AddEntity(add)) if add.entity_id.0 == id => Some(add.position),
            _ => None,
        }
    });
    let added = added.expect("shown to the newcomer");
    assert!((added.x - at[0]).abs() < 0.01, "{added:?} {at:?}");
}

#[test]
fn nothing_is_shown_in_a_chunk_not_yet_sent() {
    let mut game = game_seeing(2);
    let player = arrive(&mut game, GameType::Creative, 1);
    game.take_out(player);
    still(&mut game, 3.0, 0.0);
    assert!(received(&mut game, player).is_empty());
    send_chunks(&mut game, player);
    game.take_out(player);
    walk(&mut game, player, 0.6);
    assert_eq!(received(&mut game, player), ["add", "data"]);
}

// `clientTrackingRange(6)`: 96 blocks, inside a view distance of 10 chunks.
#[test]
fn items_are_seen_up_to_96_blocks_away() {
    let (mut game, player) = watching(10);
    still(&mut game, 97.0, 0.0);
    assert!(received(&mut game, player).is_empty());
    still(&mut game, 96.0, 0.0);
    assert_eq!(received(&mut game, player), ["add", "data"]);
}

#[test]
fn a_player_who_leaves_is_no_longer_a_viewer() {
    let (mut game, player) = watching(2);
    let id = still(&mut game, 3.0, 0.0);
    assert_eq!(game.entities.tracked(id).viewers, [player]);
    game.leave(player);
    assert!(game.entities.tracked(id).viewers.is_empty());
}

/// What each client holds, following the items it was told of.
#[derive(Default)]
struct Clients {
    held: BTreeMap<i32, BTreeSet<i32>>,
    items: BTreeSet<i32>,
}

impl Clients {
    fn read(&mut self, game: &mut Game) {
        for (&player, held) in &mut self.held {
            for out in game.take_out(player) {
                let Out::Packet(body) = out else {
                    continue;
                };
                match Clientbound::decode(&body).unwrap() {
                    Clientbound::AddEntity(add) if self.items.contains(&add.entity_id.0) => {
                        assert!(held.insert(add.entity_id.0), "added twice");
                    }
                    Clientbound::RemoveEntities(removed) => {
                        for id in removed.entity_ids.0 {
                            let known = !self.items.contains(&id.0) || held.remove(&id.0);
                            assert!(known, "removed without being added");
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn check(&self, game: &Game, step: usize) {
        for (&player, held) in &self.held {
            let viewer = &game.players[&player];
            let seen = |item: &&ItemEntity| {
                within_reach(
                    viewer,
                    item.position,
                    game.entities
                        .tracked(item.id)
                        .range(game.rules.entity_broadcast_range_percentage),
                    game.rules.view_distance,
                ) && viewer.chunks.is_tracked(chunk_of(item.position))
            };
            let expected: BTreeSet<i32> = game.items().iter().filter(seen).map(|i| i.id).collect();
            assert_eq!(held, &expected, "player {player}, step {step}");
        }
    }
}

#[test]
fn clients_hold_what_they_should_see_whatever_happens() {
    let (mut game, first) = watching(2);
    let mut random = LegacyRandom::new(139);
    let mut clients = Clients::default();
    clients.held.insert(first, BTreeSet::new());
    let mut uuid = 1;
    for step in 0..400 {
        let players: Vec<i32> = clients.held.keys().copied().collect();
        let player = players[random.next_int_bounded(players.len() as i32) as usize];
        // Far enough on both sides for items to be out of range and out of view.
        let x = random.next_double() * 100.0 - 50.0;
        let items: Vec<i32> = game.items().iter().map(|item| item.id).collect();
        let pick = |random: &mut LegacyRandom| {
            (!items.is_empty()).then(|| items[random.next_int_bounded(items.len() as i32) as usize])
        };
        let mut moved = None;
        match random.next_int_bounded(8) {
            0 | 1 => {
                clients.items.insert(game.last_entity_id + 1);
                still(&mut game, x, 0.0);
            }
            // An item goes elsewhere without any player moving, always to another section.
            2 => {
                if let Some(id) = pick(&mut random) {
                    let items = &mut game.entities.store;
                    let item = items.get_mut::<ItemEntity>(id).unwrap();
                    item.velocity = [0.0; 3];
                    let mut position = item.position;
                    position[0] += if position[0] < 0.0 { 24.0 } else { -24.0 };
                    items.teleport(id, position);
                }
            }
            3 => {
                if let Some(id) = pick(&mut random) {
                    let item = game.entities.store.get_mut::<ItemEntity>(id);
                    item.unwrap().age = 5999;
                }
            }
            4 if players.len() < 3 => {
                uuid += 1;
                let id = arrive(&mut game, GameType::Creative, uuid);
                clients.held.insert(id, BTreeSet::new());
                moved = Some(id);
            }
            5 if players.len() > 1 => {
                clients.held.remove(&player);
                game.leave(player);
            }
            _ => {
                let from = movement::at(&game, player)[0];
                walk(&mut game, player, from + (x - from).clamp(-8.0, 8.0));
                moved = Some(player);
            }
        }
        game.tick();
        if let Some(player) = moved {
            // Vanilla pairs on movement: one more step once the chunks are there.
            send_chunks(&mut game, player);
            let from = movement::at(&game, player)[0];
            walk(&mut game, player, from + 0.01);
        }
        clients.read(&mut game);
        clients.check(&game, step);
    }
    assert!(clients.held.values().any(|held| !held.is_empty()));
}

/// `ChunkMap.tick` announces what has changed section, its chunk ticking or not.
#[test]
fn an_item_in_a_new_section_of_a_chunk_which_does_not_tick_is_announced() {
    let (mut game, player) = watching(10);
    game.tickets.set_simulation_distance(2);
    movement::advance(&mut game, &[]);
    let id = still(&mut game, 1.0, 0.0);
    game.tick_entities();
    game.take_out(player);
    let age = game.items().get(id).unwrap().age;

    game.entities.store.teleport(id, [66.0, FLOOR, 0.5]);
    game.follow_ticking_chunks();
    for item in game.entities.store.all_mut::<ItemEntity>() {
        item.dirty = true;
    }
    game.tick_entities();
    assert_eq!(game.items().get(id).unwrap().age, age, "it does not tick");
    assert_eq!(received(&mut game, player), ["move", "data"]);
}
