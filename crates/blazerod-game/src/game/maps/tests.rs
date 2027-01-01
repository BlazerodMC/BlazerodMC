use std::time::Instant;

use blazerod_data::{Block, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{MapIcon, MapItemData, MapPatch};
use blazerod_protocol::{Encode, List, VarInt};
use blazerod_world::ChunkPos;
use blazerod_world::flat::Layer;
use blazerod_world::save::GameType;

use super::*;
use crate::game::Input;
use crate::game::movement::tests::{advance_layers, arrive, game_seeing, packets, world};
use crate::inventory::Slot;

const VECTORS: &str = include_str!("vectors.txt");

fn hold(game: &mut Game, id: i32, slot: usize, stack: Stack) {
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    assert!(inventory.replace(slot, stack));
}

fn map_of(map: i32) -> Stack {
    Stack::plain(Item::FILLED_MAP, 1).with_component("map_id", Some(Tag::Int(map)))
}

fn use_hand(game: &mut Game, id: i32, offhand: bool) {
    let input = Input::UseItem {
        sequence: 1,
        offhand,
        rotation: [0.0; 2],
    };
    game.input(id, input).unwrap();
}

/// The slot of the selected hand.
fn selected(game: &Game, id: i32) -> usize {
    usize::from(game.players[&id].player.selected_slot)
}

/// A world with a player holding a map which they have just made.
fn with_map() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    let slot = selected(&game, id);
    hold(&mut game, id, slot, Stack::plain(Item::MAP, 1));
    use_hand(&mut game, id, false);
    (game, id)
}

fn sent(game: &mut Game, id: i32) -> Vec<MapItemData<'static>> {
    packets(game, id)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::MapItemData(data) => Some(data),
            _ => None,
        })
        .collect()
}

fn tick(game: &mut Game, id: i32) -> Vec<MapItemData<'static>> {
    game.tick();
    sent(game, id)
}

fn here(game: &Game, map: i32) -> &Open {
    match &game.maps.known[&map] {
        Known::Here(open) => open,
        other => panic!("{other:?}"),
    }
}

fn icons(data: &MapItemData) -> Vec<(i32, u8, u8)> {
    let icons = data.icons.as_ref().expect("no icons");
    icons.0.iter().map(|i| (i.kind.0, i.x, i.y)).collect()
}

#[test]
fn an_empty_map_becomes_a_filled_one() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let slot = selected(&game, id);
    hold(&mut game, id, slot, Stack::plain(Item::MAP, 1));
    // The new map is centred on the grid cell its maker stands in, not on the world's origin.
    let position = &mut game.players.get_mut(&id).unwrap().player.position;
    (position[0], position[2]) = (200.5, 300.5);
    packets(&mut game, id);
    use_hand(&mut game, id, false);
    let slots = &mut game
        .players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots;
    let Slot::Stack(filled) = &slots[slot] else {
        panic!("nothing in hand");
    };
    assert_eq!(
        (filled.kind.item, filled.kind.map),
        (Item::FILLED_MAP, Some(0))
    );
    let sound = i32::from(SoundEvent::UI_CARTOGRAPHY_TABLE_TAKE_RESULT.id());
    let told = packets(&mut game, id);
    // The client is told at once what is in its hand now.
    assert!(
        told.iter()
            .any(|p| matches!(p, Clientbound::ContainerSetSlot(_)))
    );
    let heard = told.iter().any(|p| {
        matches!(p, Clientbound::SoundEntity(s) if s.sound.registered() == Some(sound)
                && (s.source.0, s.volume, s.pitch) == (PLAYERS_SOURCE, 1.0, 1.0)
                && s.entity_id.0 == id)
    });
    assert!(heard);
    let map = &here(&game, 0).data;
    assert_eq!((map.center, map.scale, map.locked), ([256, 256], 0, false));
    assert!(map.tracking_position && !map.unlimited_tracking);
    // The new map and its id are to be written before anything is drawn on it.
    let saved: Vec<_> = game.take_maps().into_iter().map(|(id, _)| id).collect();
    assert_eq!(saved, [None, Some(0)]);
    // One use makes one map, whatever the player does next.
    hold(&mut game, id, slot, Stack::plain(Item::MAP, 1));
    game.input(id, Input::HeldSlot(slot as i16)).unwrap();
    assert!(!game.maps.known.contains_key(&1));
}

/// Of a stack of two one is used up; the other hand works as the first; a creative player
/// keeps the empty map; a full inventory has the new one thrown.
#[test]
fn the_new_map_goes_where_there_is_room() {
    let count = |game: &mut Game, id, item| {
        let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
        let of = |slot: &Slot| match slot {
            Slot::Stack(stack) if stack.kind.item == item => stack.count,
            _ => 0,
        };
        inventory.slots.iter().map(of).sum::<i32>()
    };
    let (mut game, id) = world(GameType::Survival, &[]);
    hold(&mut game, id, OFFHAND, Stack::plain(Item::MAP, 2));
    use_hand(&mut game, id, true);
    assert_eq!(count(&mut game, id, Item::MAP), 1);
    assert_eq!(count(&mut game, id, Item::FILLED_MAP), 1);

    let (mut game, id) = world(GameType::Creative, &[]);
    let slot = selected(&game, id);
    hold(&mut game, id, slot, Stack::plain(Item::MAP, 1));
    use_hand(&mut game, id, false);
    assert_eq!(count(&mut game, id, Item::MAP), 1);
    assert_eq!(count(&mut game, id, Item::FILLED_MAP), 1);

    let (mut game, id) = world(GameType::Survival, &[]);
    for other in 0..36 {
        hold(&mut game, id, other, Stack::plain(Item::STONE, 64));
    }
    let slot = selected(&game, id);
    hold(&mut game, id, slot, Stack::plain(Item::MAP, 2));
    hold(&mut game, id, OFFHAND, Stack::plain(Item::STONE, 64));
    use_hand(&mut game, id, false);
    assert_eq!(count(&mut game, id, Item::FILLED_MAP), 0);
    assert_eq!(game.items().len(), 1);
}

/// First the whole map and the marker, then only what changes.
#[test]
fn a_map_in_hand_is_drawn_and_sent() {
    let (mut game, id) = with_map();
    packets(&mut game, id);
    let first = tick(&mut game, id);
    let [data] = &first[..] else {
        panic!("{} packets", first.len());
    };
    assert_eq!((data.map, data.scale, data.locked), (VarInt(0), 0, false));
    let [x, _, z] = game.players[&id].player.position;
    let pixel = |at: f64| (at * 2.0 + 0.5) as i32 as u8;
    assert_eq!(icons(data), [(PLAYER, pixel(x), pixel(z))]);
    let patch = data.patch.as_ref().expect("no colors");
    assert_eq!(
        (patch.x, patch.y, patch.width, patch.height),
        (0, 0, 128, 128)
    );
    assert_eq!(patch.colors[..], here(&game, 0).data.colors[..]);
    assert!(patch.colors.iter().any(|&color| color != 0));
    // Sixteen ticks go through every column; then nothing is left to say.
    for _ in 0..32 {
        tick(&mut game, id);
    }
    for _ in 0..32 {
        assert_eq!(tick(&mut game, id), []);
    }
    let [x, y, z] = [3, -59, 5];
    game.chunks
        .change_block([x, y, z], Block::STONE.default_state(), 0);
    let changed: Vec<_> = (0..16).flat_map(|_| tick(&mut game, id)).collect();
    let [data] = &changed[..] else {
        panic!("{} packets", changed.len());
    };
    assert_eq!(data.icons, None);
    let patch = data.patch.as_ref().expect("no colors");
    // The pixel of the block, and the one south of it whose shade depends on its height.
    assert_eq!((patch.x, patch.y), (67, 69));
    assert_eq!((patch.width, patch.height, patch.colors.len()), (1, 2, 2));
}

/// Each call draws one column in sixteen and those which follow a change, one call a tick for
/// each hand which holds the map, none for a map put away or locked.
#[test]
fn a_map_is_drawn_once_a_tick_for_each_hand_which_holds_it() {
    let (mut game, id) = with_map();
    let selected = selected(&game, id);
    let steps = |game: &Game| here(game, 0).holders[&id].step;
    game.tick();
    assert_eq!(steps(&game), 1);
    hold(&mut game, id, OFFHAND, map_of(0));
    game.tick();
    assert_eq!(steps(&game), 3);
    for slot in [OFFHAND, selected] {
        hold(&mut game, id, slot, Stack::plain(Item::STONE, 1));
    }
    hold(&mut game, id, 20, map_of(0));
    game.tick();
    assert_eq!(steps(&game), 3);
    hold(&mut game, id, selected, map_of(0));
    let Some(Known::Here(open)) = game.maps.known.get_mut(&0) else {
        panic!("no map");
    };
    open.data.locked = true;
    open.data.colors.fill(0);
    game.tick();
    assert_eq!(steps(&game), 3);
    assert_eq!(*here(&game, 0).data.colors, [0; crate::map::PIXELS]);
}

/// Both holders are sent both markers, and each the colours which the other drew.
#[test]
fn those_who_hold_one_map_share_it() {
    let (mut game, first) = with_map();
    game.tick();
    let second = arrive(&mut game, GameType::Survival, 2);
    hold(&mut game, second, 9, map_of(0));
    packets(&mut game, first);
    packets(&mut game, second);
    game.tick();
    let [to_second] = &sent(&mut game, second)[..] else {
        panic!("one packet for the second");
    };
    assert_eq!(icons(to_second).len(), 2);
    assert_eq!(
        to_second.patch.as_ref().map(|p| p.colors.len()),
        Some(16384)
    );
    // The first hears of the second marker at their next turn for icons.
    let told: Vec<_> = (0..5).flat_map(|_| tick(&mut game, first)).collect();
    assert_eq!(told.last().unwrap().icons, to_second.icons);

    // A carved pumpkin worn hides the marker from the others, not from the one who wears it.
    hold(&mut game, second, 39, Stack::plain(Item::CARVED_PUMPKIN, 1));
    packets(&mut game, second);
    let hidden: Vec<_> = (0..5).flat_map(|_| tick(&mut game, first)).collect();
    assert_eq!(icons(hidden.last().unwrap()).len(), 1);
    assert_eq!(icons(sent(&mut game, second).last().unwrap()).len(), 2);
    // Somebody to hide from: the icons are told again and again, though nobody moves.
    let again: Vec<_> = (0..10).flat_map(|_| tick(&mut game, first)).collect();
    assert_eq!(again.iter().filter(|data| data.icons.is_some()).count(), 2);
    // The pumpkin taken off, the marker is back.
    hold(&mut game, second, 39, Stack::plain(Item::STONE, 1));
    let shown: Vec<_> = (0..5).flat_map(|_| tick(&mut game, first)).collect();
    assert_eq!(icons(shown.last().unwrap()).len(), 2);
    // Who holds it no more has no marker on it, and is sent nothing.
    hold(&mut game, second, 39, Stack::plain(Item::STONE, 1));
    for _ in 0..10 {
        game.tick();
    }
    hold(&mut game, second, 9, Stack::plain(Item::STONE, 1));
    packets(&mut game, second);
    let without: Vec<_> = (0..5).flat_map(|_| tick(&mut game, first)).collect();
    assert_eq!(icons(without.last().unwrap()).len(), 1);
    assert_eq!(sent(&mut game, second), []);
    assert_eq!(here(&game, 0).holders.len(), 1);
}

/// A worn pumpkin hides nothing from a player alone with the map, and a marker which moves is
/// sent at most every fifth tick.
#[test]
fn the_marker_follows_its_player() {
    let (mut game, id) = with_map();
    hold(&mut game, id, 39, Stack::plain(Item::CARVED_PUMPKIN, 1));
    assert_eq!(icons(&tick(&mut game, id)[0]).len(), 1);
    let mut times = Vec::new();
    for at in 1..=15 {
        game.players.get_mut(&id).unwrap().player.position[0] = f64::from(at);
        let data = tick(&mut game, id);
        if data.iter().any(|data| data.icons.is_some()) {
            times.push(at);
        }
    }
    assert_eq!(times, [5, 10, 15]);
    // Nobody to hide from: a player who stands still is told nothing.
    for _ in 0..10 {
        game.tick();
    }
    sent(&mut game, id);
    for _ in 0..10 {
        assert_eq!(tick(&mut game, id), []);
    }
    // Each stack of the map counts its own ticks, as in vanilla.
    hold(&mut game, id, 20, map_of(0));
    let mut times = Vec::new();
    for at in 16..=30 {
        game.players.get_mut(&id).unwrap().player.position[0] = f64::from(at);
        let data = tick(&mut game, id);
        if data.iter().any(|data| data.icons.is_some()) {
            times.push(at);
        }
    }
    assert!(times.len() > 3, "{times:?}");
}

/// A map which nobody carries any more keeps no holder, so no marker of who is gone.
#[test]
fn a_map_put_away_keeps_no_marker() {
    let (mut game, first) = with_map();
    game.tick();
    let slot = selected(&game, first);
    hold(&mut game, first, slot, Stack::plain(Item::STONE, 1));
    game.tick();
    let second = arrive(&mut game, GameType::Survival, 2);
    hold(&mut game, second, 9, map_of(0));
    packets(&mut game, second);
    let [data] = &tick(&mut game, second)[..] else {
        panic!("one packet");
    };
    assert_eq!(icons(data).len(), 1);
}

#[test]
fn a_map_in_an_open_container_or_in_a_grid_is_not_carried() {
    let (mut game, _) = with_map();
    game.tick();
    let second = arrive(&mut game, GameType::Survival, 2);
    packets(&mut game, second);
    let inventory = game
        .players
        .get_mut(&second)
        .unwrap()
        .player
        .inventory_mut();
    let mut held = vec![Slot::Empty; 27];
    held[3] = Slot::Stack(map_of(0));
    inventory.show_container(&mut held);
    // The first slot of the 2 × 2 grid.
    inventory.slots[SLOTS + 1] = Slot::Stack(map_of(0));
    for _ in 0..10 {
        game.tick();
    }
    assert_eq!(sent(&mut game, second), []);
    assert_eq!(here(&game, 0).holders.len(), 1);
}

/// With `keepInventory` the dead keep their map for the twenty ticks of their body.
#[test]
fn a_dead_player_leaves_the_map_with_their_body() {
    let (mut game, id) = with_map();
    game.tick();
    game.rules.keep_inventory = true;
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    let steps = |game: &Game| here(game, 0).holders.get(&id).map(|holder| holder.step);
    for _ in 0..40 {
        game.tick();
    }
    assert_eq!(steps(&game), None);
}

/// What is drawn after the map was saved is saved again; another dimension and a map which
/// tracks nothing draw no marker and, for the former, nothing at all.
#[test]
fn what_is_drawn_is_saved_and_the_data_of_the_map_is_heeded() {
    let (mut game, id) = with_map();
    game.tick();
    game.take_maps();
    assert!(game.take_maps().is_empty());
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position[0] += 40.0;
    let open = game.maps.known.get_mut(&0).unwrap();
    let Known::Here(open) = open else {
        panic!("not loaded");
    };
    open.data.colors.fill(0);
    for _ in 0..16 {
        game.tick();
    }
    assert!(game.take_maps().iter().any(|(map, _)| *map == Some(0)));

    for (dimension, tracking) in [
        ("minecraft:the_nether", true),
        ("minecraft:overworld", false),
    ] {
        let (mut game, id) = with_map();
        let Some(Known::Here(open)) = game.maps.known.get_mut(&0) else {
            panic!("not loaded");
        };
        open.data.dimension = dimension.into();
        open.data.tracking_position = tracking;
        open.data.colors.fill(0);
        packets(&mut game, id);
        let told: Vec<_> = (0..6).flat_map(|_| tick(&mut game, id)).collect();
        assert!(
            told.iter()
                .all(|data| data.icons.as_ref().is_none_or(|i| i.0.is_empty()))
        );
        let drawn = here(&game, 0).data.colors.iter().any(|&color| color != 0);
        assert_eq!(drawn, !tracking, "{dimension}");
    }
}

#[test]
fn a_map_comes_from_its_file_and_goes_back_there() {
    let (mut game, id) = with_map();
    game.tick();
    let saved = game.take_maps();
    assert_eq!(
        saved.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [None, Some(0)]
    );
    assert_eq!(game.take_maps(), []);

    let (mut other, id_there) = world(GameType::Survival, &[]);
    assert!(other.load_map_counter(&saved[0].1));
    assert!(!other.load_map_counter(&Tag::Int(3)));
    hold(&mut other, id_there, 0, map_of(0));
    other.tick();
    assert_eq!(other.take_map_requests(), [0]);
    other.tick();
    // Asked for once, and nothing sent until it has come.
    assert_eq!(other.take_map_requests(), Vec::<i32>::new());
    assert_eq!(sent(&mut other, id_there), []);
    other.map_read(0, Some(&saved[1].1));
    // What was just read is not to be written back.
    assert_eq!(other.take_maps(), []);
    let data = tick(&mut other, id_there);
    let patch = data[0].patch.as_ref().expect("no colors");
    assert_eq!(patch.colors[..], here(&game, 0).data.colors[..]);
    // Read a second time, the file changes nothing.
    other.map_read(0, None);
    assert_eq!(here(&other, 0).holders.len(), 1);
    // The next map takes the next id.
    hold(&mut other, id_there, 1, Stack::plain(Item::MAP, 1));
    other
        .players
        .get_mut(&id_there)
        .unwrap()
        .player
        .selected_slot = 1;
    use_hand(&mut other, id_there, false);
    assert!(other.maps.known.contains_key(&1));
    let _ = id;
}

/// A creative client may name any map: only ids which were given out are looked for, and a map
/// whose file cannot be read is never written over.
#[test]
fn a_made_up_map_costs_nothing() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let mut counter = Compound::new();
    counter.insert("map", Tag::Int(2));
    assert!(game.load_map_counter(&Tag::Compound(counter)));
    for (slot, map) in [-1, i32::MIN, 3, i32::MAX, 2].into_iter().enumerate() {
        hold(&mut game, id, slot, map_of(map));
    }
    game.tick();
    assert_eq!(game.take_map_requests(), [2]);
    assert_eq!(game.maps.known.len(), 1);
    game.map_read(2, Some(&Tag::Int(0)));
    game.map_read(7, None);
    game.tick();
    assert_eq!(game.take_maps(), []);
    assert_eq!(sent(&mut game, id), []);
    assert_eq!(game.maps.known.len(), 1);
}

fn blank(scale: u8, unlimited: bool) -> MapData {
    let mut map = MapData::new(crate::game::OVERWORLD, [0.0, 0.0], scale);
    map.unlimited_tracking = unlimited;
    map
}

#[test]
fn markers_stand_where_vanilla_puts_them() {
    let mut cases = 0;
    for line in VECTORS.lines().filter_map(|l| l.strip_prefix("icon ")) {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |at: usize| words[at].parse::<f64>().unwrap();
        let map = blank(words[0].parse().unwrap(), words[1] == "1");
        let yaw = words[4].parse::<f32>().unwrap();
        let expected = (words[5] != "none").then(|| Icon {
            kind: words[5].parse().unwrap(),
            at: [6, 7].map(|at| words[at].parse().unwrap()),
            turn: words[8].parse().unwrap(),
        });
        assert_eq!(
            icon(&map, [number(2), number(3)], yaw, 0),
            expected,
            "{line}"
        );
        cases += 1;
    }
    assert_eq!(cases, 200);
}

#[test]
fn the_packet_is_written_as_vanilla_writes_it() {
    let icon = |kind, x, y, turn| MapIcon {
        kind: VarInt(kind),
        x,
        y,
        turn,
        name: None,
    };
    let data = |map, scale, locked, icons, patch| MapItemData {
        map: VarInt(map),
        scale,
        locked,
        icons,
        patch,
    };
    let patch = MapPatch {
        width: 3,
        height: 2,
        x: 5,
        y: 6,
        colors: vec![1, 2, 3, 255, 254, 253],
    };
    let ours = [
        data(
            300,
            4,
            true,
            Some(List(vec![icon(0, 128, 127, 15), icon(7, 3, 253, 0)])),
            Some(patch),
        ),
        data(0, 0, false, None, None),
        data(2, 1, false, Some(List(Vec::new())), None),
    ];
    let vanilla = VECTORS.lines().filter_map(|l| l.strip_prefix("packet "));
    let mut cases = 0;
    for (data, expected) in ours.iter().zip(vanilla) {
        let mut body = Vec::new();
        data.encode(&mut body).unwrap();
        let hex: String = body.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(hex, expected);
        cases += 1;
    }
    assert_eq!(cases, 3);
}

/// A sea from the floor of the flat world up to the sea level, as far as the maps reach.
fn flood(game: &mut Game) {
    let water = Block::WATER.default_state();
    for x in -176..176 {
        for z in -176..176 {
            for y in -60..=62 {
                game.chunks.change_block([x, y, z], water, 0);
            }
        }
    }
}

/// Run by hand on a quiet machine, in release.
#[test]
#[ignore = "a measure"]
fn what_maps_cost_a_tick() {
    let measure = |what: &str, maps: i32, players: i32, sea: bool, spread: bool| {
        // Players far apart have their own chunks: fewer each, to hold them all.
        let mut game = game_seeing(if spread { 9 } else { 12 });
        let ids: Vec<i32> = (0..players)
            .map(|n| arrive(&mut game, GameType::Survival, n as u128 + 1))
            .collect();
        // Or side by side, or each half a kilometre from the next.
        let place = move |n: i32| {
            let [step, first] = if spread { [512, -2304] } else { [8, -40] };
            [n % 10, n / 10].map(|at| f64::from(at * step + first))
        };
        if spread {
            for (n, &id) in ids.iter().enumerate() {
                let [x, z] = place(n as i32);
                let position = &mut game.players.get_mut(&id).unwrap().player.position;
                (position[0], position[2]) = (x, z);
                // As the server does after a movement.
                game.update_view(ids[n]);
            }
            // The same sea as `flood` pours, as layers.
            let layer = |height, block| Layer { height, block };
            for _ in 0..40 {
                let water = sea.then(|| layer(123, Block::WATER));
                let layers = std::iter::once(layer(4, Block::STONE)).chain(water);
                advance_layers(&mut game, layers.collect());
                for &id in &ids {
                    game.take_out(id);
                }
            }
            for n in 0..players {
                let [x, z] = place(n).map(|at| (at as i32) >> 4);
                for [dx, dz] in [[-8, 0], [6, 6], [0, 8]] {
                    let pos = ChunkPos {
                        x: x + dx,
                        z: z + dz,
                    };
                    assert!(game.chunks.get(pos).is_some(), "{pos:?}");
                }
            }
        } else {
            crate::game::movement::tests::advance(&mut game, &[]);
            if sea {
                flood(&mut game);
            }
        }
        for (n, &id) in ids.iter().enumerate() {
            let n = n as i32;
            let [x, z] = place(n);
            let position = &mut game.players.get_mut(&id).unwrap().player.position;
            (position[0], position[2]) = (x, z);
            let slot = selected(&game, id);
            if n < maps {
                hold(&mut game, id, slot, Stack::plain(Item::MAP, 1));
                use_hand(&mut game, id, false);
            } else {
                hold(&mut game, id, slot, map_of(n % maps));
            }
        }
        let start = Instant::now();
        game.tick_maps();
        let first = start.elapsed();
        // Every holder draws, or the figures mean nothing.
        for &id in &ids {
            let slot = selected(&game, id);
            let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
            assert!(
                matches!(&inventory.slots[slot], Slot::Stack(stack) if stack.kind.map.is_some())
            );
        }
        let mut worst_start = std::time::Duration::ZERO;
        let mut times = Vec::new();
        for step in 0..440 {
            // Walking about, at the pace of a walk.
            for &id in &ids {
                let position = &mut game.players.get_mut(&id).unwrap().player.position;
                position[0] += if step % 160 < 80 { 0.216 } else { -0.216 };
                game.take_out(id);
            }
            let start = Instant::now();
            game.tick_maps();
            let took = start.elapsed();
            if step < 40 {
                worst_start = worst_start.max(took);
            } else {
                times.push(took);
            }
        }
        times.sort();
        println!(
            "{what}: {players} players, {maps} maps: first tick {first:?}, then median {:?}, 99th \
             {:?}, worst of the ticks 2 to 41 {worst_start:?}",
            times[200], times[396]
        );
    };
    measure("land", 100, 100, false, false);
    measure("sea", 100, 100, true, false);
    measure("sea", 1, 50, true, false);
    measure("land, far apart", 100, 100, false, true);
    measure("sea, far apart", 100, 100, true, true);
}

/// The `map_decorations` of a stack of an exploration map, with one mark at `x`, `z`.
fn marks(name: &str, kind: &str, x: f64, z: f64) -> Tag {
    let mut mark = Compound::new();
    mark.insert("type", Tag::String(kind.into()));
    mark.insert("x", Tag::Double(x));
    mark.insert("z", Tag::Double(z));
    mark.insert("rotation", Tag::Float(180.0));
    let mut marks = Compound::new();
    marks.insert(name, Tag::Compound(mark));
    Tag::Compound(marks)
}

fn treasure_map(item: Item, map: i32, decorations: Tag) -> Stack {
    Stack::plain(item, 1)
        .with_component("map_id", Some(Tag::Int(map)))
        .with_component("map_decorations", Some(decorations))
}

/// A mark is put on the map by the stack which carries it, clamped to the edge when the
/// structure is beyond it, and once per name.
#[test]
fn the_marks_of_a_stack_are_shown_on_its_map() {
    let (mut game, id) = with_map();
    let slot = selected(&game, id);
    let unlimited = game.maps.chart(
        "minecraft:overworld",
        [0, 0],
        0,
        Box::new([0; crate::map::PIXELS]),
    );
    let stack = treasure_map(
        Item::BURIED_TREASURE_MAP,
        unlimited,
        marks("+", "minecraft:red_x", 1000.0, 10.0),
    );
    hold(&mut game, id, slot, stack);
    let data = tick(&mut game, id).pop().expect("nothing sent");
    let shown = icons(&data);
    // Beyond the east edge: clamped to 127, and a mark of its own type, not a player's.
    assert!(shown.contains(&(26, 127, 20)), "{shown:?}");
    // The same name again changes nothing.
    let stack = treasure_map(
        Item::BURIED_TREASURE_MAP,
        unlimited,
        marks("+", "minecraft:red_x", 10.0, 10.0),
    );
    hold(&mut game, id, slot, stack);
    for _ in 0..20 {
        for data in tick(&mut game, id) {
            if data.icons.is_some() {
                assert!(icons(&data).contains(&(26, 127, 20)));
                assert!(!icons(&data).contains(&(26, 20, 20)));
            }
        }
    }
}

/// An item which is no map does not put anything on the map whose id it has, and is not sent
/// it either.
#[test]
fn what_is_no_map_shows_nothing() {
    let (mut game, id) = with_map();
    let slot = selected(&game, id);
    let chart = game.maps.chart(
        "minecraft:overworld",
        [0, 0],
        0,
        Box::new([0; crate::map::PIXELS]),
    );
    for item in [Item::PAPER, Item::MAP] {
        let stack = treasure_map(item, chart, marks("+", "minecraft:red_x", 10.0, 10.0));
        hold(&mut game, id, slot, stack);
        for _ in 0..20 {
            assert!(tick(&mut game, id).iter().all(|data| data.map.0 != chart));
        }
    }
    assert!(here(&game, chart).marks.is_empty());
    // Nor do the marks of one map go on another.
    let other = game.maps.chart(
        "minecraft:overworld",
        [0, 0],
        0,
        Box::new([0; crate::map::PIXELS]),
    );
    let stack = treasure_map(
        Item::FILLED_MAP,
        other,
        marks("+", "minecraft:red_x", 9.0, 9.0),
    );
    let held = treasure_map(Item::FILLED_MAP, chart, Tag::Compound(Compound::new()));
    hold(&mut game, id, slot, stack);
    hold(&mut game, id, 8, held);
    game.tick();
    assert_eq!(here(&game, other).marks.len(), 1);
    assert!(here(&game, chart).marks.is_empty());
}

/// Within the edges of any map, beyond them only of one which shows all, and nothing of
/// what is not a mark or is not of the types handled.
#[test]
fn what_a_stack_marks_is_checked() {
    let (mut game, id) = with_map();
    let slot = selected(&game, id);
    let plain = here(&game, 0).data.center;
    let hold_marks = |game: &mut Game, decorations: Tag| {
        let stack = treasure_map(Item::FILLED_MAP, 0, decorations);
        hold(game, id, slot, stack);
        game.tick();
    };
    let [x, z] = plain.map(f64::from);
    let refused = [
        marks("a", "minecraft:red_x", x + 200.0, z),
        marks("b", "minecraft:stone", x, z),
        marks("c", "minecraft:red_x", f64::NAN, z),
        Tag::Int(1),
    ];
    for decorations in refused {
        hold_marks(&mut game, decorations.clone());
        assert!(here(&game, 0).marks.is_empty(), "{decorations:?}");
    }
    hold_marks(&mut game, marks("d", "minecraft:red_x", x + 10.0, z));
    let kept = &here(&game, 0).marks;
    assert_eq!(kept.len(), 1);
    assert_eq!((kept["d"].kind, kept["d"].at), (26, [20, 0]));
    // No more than the limit, whatever the names.
    for n in 0..100 {
        hold_marks(&mut game, marks(&n.to_string(), "minecraft:red_x", x, z));
    }
    assert_eq!(here(&game, 0).marks.len(), MARKS);
}

/// Each dimension has its pass over the maps, which are the server's: it leaves alone who
/// has their turn elsewhere.
#[test]
fn an_open_dimension_leaves_the_maps_of_the_others_as_they_are() {
    let (mut game, id) = with_map();
    let (mut alone, other) = with_map();
    assert!(game.open_dimension("minecraft:the_nether"));
    for tick_of in 0..12 {
        let expected = tick(&mut alone, other);
        let told = tick(&mut game, id);
        assert_eq!(format!("{told:?}"), format!("{expected:?}"), "{tick_of}");
        assert_eq!(here(&game, 0).holders.len(), 1, "{tick_of}");
    }
    // Put away, the holder goes as it does with one dimension.
    let slot = selected(&game, id);
    hold(&mut game, id, slot, Stack::plain(Item::STICK, 1));
    game.tick();
    assert!(here(&game, 0).holders.is_empty());
}

/// A map made in the nether is of it: its marker turns with the time and not with the player.
#[test]
fn a_map_made_in_the_nether_is_of_the_nether() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.dimension = 1;
    let slot = selected(&game, id);
    hold(&mut game, id, slot, Stack::plain(Item::MAP, 1));
    use_hand(&mut game, id, false);
    for _ in 0..25 {
        game.tick();
    }
    let open = here(&game, 0);
    assert_eq!(open.data.dimension, "minecraft:the_nether");
    let turn = open.holders[&id].icon.expect("shown").turn;
    assert_eq!(turn, spin(game.time));
    // Looking elsewhere changes nothing of it.
    game.players.get_mut(&id).unwrap().player.yaw = 90.0;
    game.tick();
    let turn = here(&game, 0).holders[&id].icon.expect("shown").turn;
    assert_eq!(turn, spin(game.time));
}

/// `s * s * 34187121 + s * 121`, in Java's 32 bits, its bits 15 to 18.
#[test]
fn the_spin_of_a_mark_in_the_nether() {
    // s = 0 gives 0; s = 1 gives 34187242, whose bits from 15 are 1043, hence 3.
    assert_eq!([spin(0), spin(9), spin(10), spin(19)], [0, 0, 3, 3]);
    // s = 100 overflows 32 bits.
    let wrapped = 10_000_i32.wrapping_mul(34_187_121).wrapping_add(12_100);
    assert_eq!(spin(1009), (wrapped >> 15 & 15) as u8);
    assert_eq!(spin(1009), spin(1000));
}

/// Under a roof the land is not what is drawn: dirt and stone by the noise of the column, over
/// flat ground of stone which shows no dirt in the overworld.
#[test]
fn a_map_of_the_nether_is_drawn_as_under_a_roof() {
    let dirt = |dimension| {
        let (mut game, id) = world(GameType::Survival, &[]);
        game.dimension = dimension;
        let slot = selected(&game, id);
        hold(&mut game, id, slot, Stack::plain(Item::MAP, 1));
        use_hand(&mut game, id, false);
        for _ in 0..80 {
            game.tick();
        }
        // The map colour of dirt is 10, in one of its four shades.
        let colors = &here(&game, 0).data.colors;
        colors.iter().filter(|&&color| color / 4 == 10).count()
    };
    assert_eq!(dirt(0), 0);
    assert!(dirt(1) > 0);
}
