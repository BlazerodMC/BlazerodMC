mod carried;

use std::sync::Arc;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::GameType;

use crate::boat::Boat;
use crate::entities::Entity;
use crate::game::Input;
use crate::game::breaking::tests::hold;
use crate::game::movement::tests::{FLOOR, world};
use crate::game::{Game, LEVELS};
use crate::inventory::Inventory;
use crate::item_entity::ItemEntity;
use crate::loaded_chunks::LoadedChunk;
use crate::mob::Mob;

const Y: i32 = FLOOR as i32;
const NETHER: &str = "minecraft:the_nether";

/// A lit portal in the overworld at x 2 and 3, the Nether open, and a player away from it.
pub(super) fn portal() -> Game {
    standing_by().0
}

/// The same, with the id of the player.
pub(super) fn standing_by() -> (Game, i32) {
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
pub(super) fn serve(game: &mut Game) {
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

pub(super) fn serve_for(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        serve(game);
    }
}

/// How many entities of each dimension there are that `count` takes.
pub(super) fn held(game: &mut Game, count: impl Fn(&Entity) -> bool) -> [usize; 2] {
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

pub(super) fn drop_items(game: &mut Game, count: usize) {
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
    let mut data = Compound::new();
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

/// `along` the portal and `across` it, as x and z: it spans x, or z if `turned`.
fn flat(turned: bool, along: f64, across: f64) -> [f64; 2] {
    match turned {
        true => [across, along],
        false => [along, across],
    }
}

/// The yaw which looks through the portal.
fn through(turned: bool) -> f32 {
    if turned { -90.0 } else { 0.0 }
}

/// A lit portal along x, or along z if `turned`, cells 2 and 3 of it; the player stands well
/// before it.
fn open(turned: bool) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.open_dimension(NETHER));
    let cell = |along: i32, y: i32| match turned {
        true => format!("0 {y} {along}"),
        false => format!("{along} {y} 0"),
    };
    for command in [
        format!("fill {} {} obsidian", cell(1, Y - 1), cell(4, Y + 3)),
        format!("fill {} {} air", cell(2, Y), cell(3, Y + 2)),
        format!("setblock {} fire", cell(2, Y)),
    ] {
        game.run_console(&command, true);
    }
    let [x, z] = flat(turned, 3.0, -8.0);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [x, FLOOR, z];
    playing.loading = 0;
    (game, id)
}

fn stand(game: &mut Game, id: i32, turned: bool, along: f64, across: f64) {
    let [x, z] = flat(turned, along, across);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [x, FLOOR, z];
    (playing.player.yaw, playing.player.pitch) = (through(turned), 0.0);
}

/// Summons `kind` before or in the portal, moving through it at `speed`.
fn send(game: &mut Game, turned: bool, kind: &str, across: f64, speed: f64) {
    let [x, z] = flat(turned, 3.0, across);
    let [dx, dz] = flat(turned, 0.0, speed);
    let line = format!("summon {kind} {x} {FLOOR} {z} {{Motion:[{dx}d,0.0d,{dz}d]}}");
    game.run_console(&line, true);
}

fn action(game: &mut Game, id: i32, action: Kind) {
    let input = Input::Action {
        action,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, input).unwrap();
}

#[test]
fn an_item_thrown_from_the_hand_goes_through() {
    for turned in [false, true] {
        let (mut game, id) = open(turned);
        stand(&mut game, id, turned, 3.0, -1.5);
        hold(&mut game, id, 0, "minecraft:stone", None);
        action(&mut game, id, Kind::DropItem);
        assert_eq!(items(&mut game), [1, 0]);
        serve_for(&mut game, 30);
        assert_eq!(items(&mut game), [0, 1], "turned: {turned}");
    }
}

#[test]
fn an_arrow_shot_goes_through() {
    for turned in [false, true] {
        let (mut game, id) = open(turned);
        stand(&mut game, id, turned, 3.0, -4.0);
        let entry = |slot: i8, item: &str| {
            let mut entry = Compound::new();
            entry.insert("Slot", Tag::Byte(slot));
            entry.insert("id", Tag::String(item.into()));
            entry.insert("count", Tag::Int(1));
            Tag::Compound(entry)
        };
        let mut file = Compound::new();
        let slots = vec![entry(0, "minecraft:bow"), entry(9, "minecraft:arrow")];
        file.insert("Inventory", Tag::List(slots));
        let player = &mut game.players.get_mut(&id).unwrap().player;
        *player.inventory_mut() = Inventory::read(&file);
        let draw = Input::UseItem {
            sequence: 1,
            offhand: false,
            rotation: [through(turned), 0.0],
        };
        game.input(id, draw).unwrap();
        serve_for(&mut game, 25);
        action(&mut game, id, Kind::ReleaseUseItem);
        let mut crossed = false;
        for _ in 0..20 {
            serve(&mut game);
            // It flies on, out of what the crossing keeps loaded.
            crossed |= held(&mut game, |e| matches!(e, Entity::Arrow(_))) == [0, 1];
        }
        assert!(crossed, "turned: {turned}");
    }
}

#[test]
fn a_cart_at_speed_and_a_creature_which_is_pushed_go_through_both_ways() {
    for turned in [false, true] {
        for way in [1.0, -1.0] {
            let (mut game, _) = open(turned);
            send(&mut game, turned, "minecart", 0.5 - 1.4 * way, 1.2 * way);
            serve_for(&mut game, 30);
            let carts = held(&mut game, |e| matches!(e, Entity::Minecart(_)));
            assert_eq!(carts, [0, 1], "turned: {turned}, {way}");
            send(&mut game, turned, "cow", 0.5 - 1.5 * way, 0.8 * way);
            serve_for(&mut game, 30);
            let cows = held(&mut game, |e| matches!(e, Entity::Mob(_)));
            assert_eq!(cows, [0, 1], "turned: {turned}, {way}");
        }
    }
}

#[test]
fn a_creature_which_walks_in_goes_through() {
    for turned in [false, true] {
        let (mut game, id) = open(turned);
        stand(&mut game, id, turned, 3.0, 3.5);
        hold(&mut game, id, 0, "minecraft:wheat", None);
        let [x, z] = flat(turned, 3.0, -3.5);
        game.run_console(&format!("summon cow {x} {FLOOR} {z}"), true);
        let mut crossed = false;
        for _ in 0..300 {
            serve(&mut game);
            crossed |= held(&mut game, |e| matches!(e, Entity::Mob(_))) == [0, 1];
        }
        assert!(crossed, "turned: {turned}");
    }
}

#[test]
fn what_brushes_the_portal_goes_and_what_passes_beside_it_stays() {
    // A cow reaches 0.45 to each side of where it stands.
    for (across, there) in [(1.4, [0, 1]), (1.5, [1, 0]), (-0.4, [0, 1]), (-0.5, [1, 0])] {
        let mut game = open(false).0;
        let summon = format!("summon cow 3.0 {FLOOR} {across} {{NoAI:1b}}");
        game.run_console(&summon, true);
        serve_for(&mut game, 20);
        assert_eq!(
            held(&mut game, |e| matches!(e, Entity::Mob(_))),
            there,
            "{across}"
        );
    }
}

#[test]
fn a_marker_off_the_grid_and_the_dead_do_not_go() {
    let mut game = portal();
    let y = FLOOR + 0.5;
    game.run_console(
        &format!("summon armor_stand 2.5 {y} 0.5 {{Marker:1b}}"),
        true,
    );
    game.run_console(&format!("summon cow 3.0 {FLOOR} 0.5 {{Health:0.0f}}"), true);
    // Before its death is over.
    serve_for(&mut game, 5);
    let stands = held(&mut game, |e| matches!(e, Entity::ArmorStand(_)));
    assert_eq!(stands, [1, 0]);
    assert_eq!(held(&mut game, |e| matches!(e, Entity::Mob(_))), [1, 0]);
}

#[test]
fn what_cannot_cross_is_not_held() {
    let mut game = portal();
    game.others.clear();
    send(&mut game, false, "item_display", 0.5, 0.0);
    game.run_console(
        &format!("summon item 2.5 {FLOOR} -1.0 {{Item:{{id:\"minecraft:stone\"}},Motion:[0.0d,0.0d,0.5d]}}"),
        true,
    );
    serve_for(&mut game, 30);
    assert_eq!(items(&mut game), [1, 0]);
    let store = &mut game.entities.store;
    assert!(
        store
            .live_mut()
            .all(|entry| entry.entity.body().held.is_none())
    );
}

#[test]
fn between_portals_which_lie_differently_the_motion_turns_with_them() {
    let mut game = portal();
    // The first makes a portal along x on the other side.
    drop_items(&mut game, 1);
    serve_for(&mut game, 20);
    assert_eq!(items(&mut game), [0, 1]);
    // One along z in its place here.
    game.run_console(&format!("fill 1 {} -4 4 {} 4 air", Y - 1, Y + 3), true);
    for command in [
        format!("fill 0 {} 1 0 {} 4 obsidian", Y - 1, Y + 3),
        format!("fill 0 {Y} 2 0 {} 3 air", Y + 2),
        format!("setblock 0 {Y} 2 fire"),
    ] {
        game.run_console(&command, true);
    }
    serve_for(&mut game, 20);
    let line = format!(
        "summon item -0.5 {FLOOR} 3.0 {{Item:{{id:\"minecraft:dirt\"}},Motion:[0.6d,0.0d,0.0d]}}"
    );
    game.run_console(&line, true);
    let thrown = |e: &Entity| matches!(e, Entity::Item(item) if item.stack.kind.item == Item::DIRT);
    let mut motion = None;
    for _ in 0..10 {
        serve(&mut game);
        if held(&mut game, thrown)[1] == 1 {
            motion = game.in_dimension(NETHER, |level| {
                let store = &mut level.entities.store;
                let found = store.live_mut().find(|entry| thrown(&entry.entity))?;
                Some(found.entity.body().velocity)
            });
            break;
        }
    }
    let [x, _, z] = motion.flatten().unwrap();
    assert!(z > 0.1 && x.abs() < 0.05, "{x} {z}");
}

#[test]
fn a_player_keeps_the_one_seat_of_a_chest_boat_though_a_creature_waits_at_the_other_end() {
    let (mut game, id) = standing_by();
    // The portal of the other side, and a creature beside it.
    drop_items(&mut game, 1);
    serve_for(&mut game, 20);
    let at = game.in_dimension(NETHER, |level| {
        let store = &mut level.entities.store;
        store.live_mut().next().unwrap().entity.body().position
    });
    let [x, y, z] = at.unwrap();
    game.in_dimension(NETHER, |level| {
        level.run_console(&format!("summon cow {x} {y} {} {{NoAI:1b}}", z + 0.8), true);
    });
    game.run_console(&format!("summon oak_chest_boat 2.5 {FLOOR} 2.0"), true);
    let boat = {
        let store = &mut game.entities.store;
        store.live_mut().next().unwrap().entity.id()
    };
    game.players.get_mut(&id).unwrap().player.position = [2.5, FLOOR, 2.5];
    game.board(id, boat);
    assert_eq!(game.players[&id].riding(), Some(boat));
    let store = &mut game.entities.store;
    let moving = store.live_mut().find(|entry| entry.entity.id() == boat);
    moving.unwrap().entity.body_mut().position = [2.5, FLOOR, 0.5];
    serve_for(&mut game, 20);
    let there = game.in_dimension(NETHER, |level| {
        let riding = level.players.get(&id)?.riding()?;
        let store = &mut level.entities.store;
        let entry = store.live_mut().find(|entry| entry.entity.id() == riding)?;
        match &entry.entity {
            Entity::Boat(boat) => Some(boat.riders == [id]),
            _ => None,
        }
    });
    assert_eq!(there, Some(Some(true)));
}

#[test]
fn what_flies_past_in_its_first_tick_is_held_where_it_was_then_and_crosses() {
    let mut game = portal();
    let summon = format!("summon arrow 2.5 {Y} -1.5 {{NoGravity:1b,Motion:[0.0d,0.0d,3.0d]}}");
    game.run_console(&summon, true);
    let body = |game: &mut Game| {
        let live = game.entities.store.live_mut().next().unwrap();
        (live.entity.body().position, live.entity.body().held)
    };
    // Nothing is answered: it waits, clear past the portal, and does not move.
    game.tick();
    let (position, held_by) = body(&mut game);
    assert!(position[2] > 1.25 && held_by.is_some(), "{position:?}");
    for _ in 0..5 {
        game.tick();
    }
    assert_eq!(body(&mut game).0, position);
    serve_for(&mut game, 5);
    assert_eq!(held(&mut game, |e| matches!(e, Entity::Arrow(_))), [0, 1]);
}

#[test]
fn a_stack_of_three_crosses_whole_and_once() {
    let mut game = portal();
    game.run_console(
        &format!(
            "summon cow 3.0 {FLOOR} 0.5 {{NoAI:1b,Passengers:[{{id:\"minecraft:chicken\",\
             Passengers:[{{id:\"minecraft:pig\"}}]}}]}}"
        ),
        true,
    );
    let mobs = |e: &Entity| matches!(e, Entity::Mob(_));
    assert_eq!(held(&mut game, mobs), [3, 0]);
    serve_for(&mut game, 20);
    assert_eq!(held(&mut game, mobs), [0, 3]);
    // Each still on the one under it.
    let seated = |e: &Entity| matches!(e, Entity::Mob(mob) if mob.vehicle.is_some());
    assert_eq!(held(&mut game, seated), [0, 2]);
}

#[test]
fn a_player_in_a_boat_with_a_creature_which_carries_one_crosses_with_the_whole_stack() {
    let (mut game, id) = standing_by();
    game.run_console(
        &format!(
            "summon oak_boat 2.5 {FLOOR} 2.0 {{Passengers:[{{id:\"minecraft:cow\",\
             Passengers:[{{id:\"minecraft:chicken\"}}]}}]}}"
        ),
        true,
    );
    let boat = {
        let store = &mut game.entities.store;
        let mut live = store.live_mut();
        let found = live.find(|entry| matches!(entry.entity, Entity::Boat(_)));
        found.unwrap().entity.id()
    };
    game.players.get_mut(&id).unwrap().player.position = [2.5, FLOOR, 2.5];
    game.board(id, boat);
    assert_eq!(game.players[&id].riding(), Some(boat));
    let store = &mut game.entities.store;
    let moving = store.live_mut().find(|entry| entry.entity.id() == boat);
    moving.unwrap().entity.body_mut().position = [2.5, FLOOR, 0.5];
    serve_for(&mut game, 20);
    let mobs = |e: &Entity| matches!(e, Entity::Mob(_));
    assert_eq!(held(&mut game, mobs), [0, 2]);
    let there = game.in_dimension(NETHER, |level| level.players.get(&id)?.riding());
    assert!(there.flatten().is_some());
}
