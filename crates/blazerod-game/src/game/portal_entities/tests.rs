use std::sync::Arc;

use blazerod_data::Block;
use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::GameType;

use crate::boat::Boat;
use crate::entities::Entity;
use crate::game::movement::tests::{FLOOR, world};
use crate::game::{Game, LEVELS};
use crate::item_entity::ItemEntity;
use crate::loaded_chunks::LoadedChunk;
use crate::mob::Mob;

const Y: i32 = FLOOR as i32;
const NETHER: &str = "minecraft:the_nether";

/// A lit portal in the overworld at x 2 and 3, the Nether open, and a player away from it.
fn portal() -> Game {
    standing_by().0
}

/// The same, with the id of the player.
fn standing_by() -> (Game, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    assert!(game.open_dimension(NETHER));
    for command in [
        format!("fill 1 {} 0 4 {} 0 obsidian", Y - 1, Y + 3),
        format!("fill 2 {Y} 0 3 {} 0 air", Y + 2),
        format!("setblock 2 {Y} 0 fire"),
    ] {
        game.run_console(&command, true);
    }
    (game, id)
}

/// A tick, with what the server does for the chunks, the records and the files asked.
fn serve(game: &mut Game) {
    game.tick();
    for search in game.take_portal_searches(8) {
        game.portals_read(search.request, Vec::new());
    }
    for name in LEVELS {
        game.in_dimension(name, |level| {
            let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
            let layers = vec![Layer {
                height: 4,
                block: Block::STONE,
            }];
            let generator = FlatSettings { layers, biome: 0 }.generator(-64, 384, biomes);
            let light = Arc::new(generator.light(true));
            for (pos, wanted) in level.take_chunk_requests() {
                if wanted {
                    let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
                    level.chunk_loaded(pos, Ok(Arc::new(chunk)));
                }
            }
            for job in level.take_entity_jobs() {
                if let crate::game::EntityJob::Read { pos, request } = job {
                    level.entities_read(pos, request, Vec::new());
                }
            }
        });
    }
}

fn serve_for(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        serve(game);
    }
}

/// How many entities of each dimension there are that `count` takes.
fn held(game: &mut Game, count: impl Fn(&Entity) -> bool) -> [usize; 2] {
    [LEVELS[0], LEVELS[1]].map(|name| {
        let found = game.in_dimension(name, |level| {
            let store = &mut level.entities.store;
            store
                .live_mut()
                .filter(|entry| count(&entry.entity))
                .count()
        });
        found.unwrap_or(0)
    })
}

fn items(game: &mut Game) -> [usize; 2] {
    held(game, |entity| matches!(entity, Entity::Item(_)))
}

fn drop_items(game: &mut Game, count: usize) {
    for at in 0..count {
        // Apart enough in kind not to merge.
        game.run_console(
            &format!(
                "summon item 2.5 {FLOOR} 0.5 {{Item:{{id:\"minecraft:stone\",count:1,\
                 components:{{\"minecraft:custom_data\":{{n:{at}}}}}}}}}"
            ),
            true,
        );
    }
}

#[test]
fn an_item_crosses_once_and_rests_in_the_portal_it_comes_out_of() {
    let mut game = portal();
    drop_items(&mut game, 1);
    assert_eq!(items(&mut game), [1, 0]);
    serve_for(&mut game, 20);
    assert_eq!(items(&mut game), [0, 1]);
    // An eighth of the way out, not eight times.
    let x = game.in_dimension(NETHER, |level| {
        let store = &mut level.entities.store;
        store.live_mut().next().unwrap().entity.body().position[0]
    });
    assert!(x.is_some_and(|x| x.abs() < 6.0), "{x:?}");
    // Its cooldown does not run out while it stays.
    serve_for(&mut game, 200);
    assert_eq!(items(&mut game), [0, 1]);
    let cooldown = game.in_dimension(NETHER, |level| {
        let store = &mut level.entities.store;
        let entry = store.live_mut().next().unwrap();
        entry.entity.body().portal_cooldown
    });
    assert_eq!(cooldown, Some(300));
}

#[test]
fn two_hundred_items_are_one_search_and_none_is_lost() {
    let mut game = portal();
    drop_items(&mut game, 200);
    assert_eq!(items(&mut game), [200, 0]);
    serve_for(&mut game, 20);
    assert_eq!(items(&mut game), [0, 200]);
    let [exits, records] = game.entities.ways.counted;
    assert_eq!(records, 1);
    // One for each tick and target it was looked for, not one for each item.
    assert!(exits < 20, "{exits}");
}

#[test]
fn a_cart_takes_its_rider_and_a_chest_boat_keeps_what_it_holds() {
    let mut game = portal();
    game.run_console(
        &format!("summon minecart 2.5 {FLOOR} 0.5 {{Passengers:[{{id:\"minecraft:zombie\"}}]}}"),
        true,
    );
    game.run_console(
        &format!(
            "summon oak_chest_boat 3.2 {FLOOR} 0.5 \
             {{Items:[{{Slot:0b,id:\"minecraft:diamond\",count:3}}]}}"
        ),
        true,
    );
    serve_for(&mut game, 20);
    let zombies = held(&mut game, |entity| matches!(entity, Entity::Mob(_)));
    assert_eq!(zombies, [0, 1]);
    // Nothing fell out on the way.
    assert_eq!(items(&mut game), [0, 0]);
    assert_eq!(held(&mut game, |e| matches!(e, Entity::Boat(_))), [0, 1]);
    let kept = game.in_dimension(NETHER, |level| {
        let store = &mut level.entities.store;
        let found = store.live_mut().find_map(|entry| match &entry.entity {
            Entity::Boat(boat) => Some(Boat::save(boat).get("Items").is_some()),
            _ => None,
        });
        let rider = store.live_mut().find_map(|entry| match &entry.entity {
            Entity::Mob(mob) => mob.vehicle,
            _ => None,
        });
        (found, rider.is_some())
    });
    assert_eq!(kept, Some((Some(true), true)));
}

#[test]
fn a_marker_stays_and_so_does_all_while_the_nether_is_shut() {
    let mut game = portal();
    game.run_console(
        &format!("summon armor_stand 2.5 {FLOOR} 0.5 {{Marker:1b}}"),
        true,
    );
    serve_for(&mut game, 20);
    let stands = held(&mut game, |e| matches!(e, Entity::ArmorStand(_)));
    assert_eq!(stands, [1, 0]);
    let mut game = portal();
    game.run_console("gamerule allow_entering_nether_using_portals false", true);
    drop_items(&mut game, 1);
    serve_for(&mut game, 20);
    assert_eq!(items(&mut game), [1, 0]);
}

#[test]
fn a_cooldown_is_saved_and_read_back() {
    let mut data = blazerod_nbt::Compound::new();
    let mut item: Entity = {
        let mut game = portal();
        drop_items(&mut game, 1);
        let store = &mut game.entities.store;
        store.live_mut().next().unwrap().entity.clone()
    };
    item.body_mut().portal_cooldown = 7;
    data.clone_from(&item.save());
    let read = Entity::load(900, &data, 1).unwrap();
    assert_eq!(read.body().portal_cooldown, 7);
    assert!(ItemEntity::load(901, &data, 2).is_some());
    assert!(Mob::load(902, &data, 3).is_none());
}

#[test]
fn a_player_in_a_cart_goes_through_with_it_and_sits_in_it_again() {
    let (mut game, id) = standing_by();
    game.run_console(&format!("summon minecart 2.5 {FLOOR} 0.5"), true);
    let cart = {
        let store = &mut game.entities.store;
        store.live_mut().next().unwrap().entity.id()
    };
    game.players.get_mut(&id).unwrap().player.position = [2.5, FLOOR, 1.5];
    game.board_cart(id, cart);
    assert_eq!(game.players[&id].riding(), Some(cart));
    serve_for(&mut game, 20);
    let there = game.in_dimension(NETHER, |level| {
        let riding = level.players.get(&id)?.riding()?;
        let store = &mut level.entities.store;
        let entry = store.live_mut().find(|entry| entry.entity.id() == riding)?;
        match &entry.entity {
            Entity::Minecart(cart) => Some(cart.riders == [id]),
            _ => None,
        }
    });
    assert_eq!(there, Some(Some(true)));
    assert_eq!(
        held(&mut game, |e| matches!(e, Entity::Minecart(_))),
        [0, 1]
    );
    // Neither comes back while it stays.
    serve_for(&mut game, 100);
    assert_eq!(
        held(&mut game, |e| matches!(e, Entity::Minecart(_))),
        [0, 1]
    );
}

#[test]
fn a_projectile_waits_two_ticks_and_not_three_hundred() {
    let mut game = portal();
    let summon = format!("summon arrow 2.5 {FLOOR} 0.5 {{NoGravity:1b}}");
    game.run_console(&summon, true);
    serve_for(&mut game, 20);
    assert_eq!(held(&mut game, |e| matches!(e, Entity::Arrow(_))), [0, 1]);
    let cooldown = game.in_dimension(NETHER, |level| {
        let store = &mut level.entities.store;
        store
            .live_mut()
            .next()
            .unwrap()
            .entity
            .body()
            .portal_cooldown
    });
    assert_eq!(cooldown, Some(2));
}
