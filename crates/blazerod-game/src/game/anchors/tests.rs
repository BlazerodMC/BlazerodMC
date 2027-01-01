use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use blazerod_data::{Block, SoundEvent, properties};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::GameEventKind;
use blazerod_protocol::{BlockPos, Identifier};
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::give;
use crate::game::window::tests::use_block;
use crate::game::{Game, Input};
use crate::inventory::Slot;
use crate::loaded_chunks::LoadedChunk;
use crate::respawn::RespawnPoint;
use crate::world_change::UPDATE_ALL;

const AT: [i32; 3] = [2, FLOOR as i32, 0];
const OFFHAND: i8 = 40;

fn anchor(mode: GameType, charges: u8, held: Option<&str>) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    let [x, y, z] = AT;
    game.run_console(
        &format!("setblock {x} {y} {z} respawn_anchor[charges={charges}]"),
        true,
    );
    if let Some(item) = held {
        give(&mut game, id, 0, item, 2, Vec::new());
    }
    packets(&mut game, id);
    (game, id)
}

fn charges(game: &Game) -> Option<u8> {
    let [x, y, z] = AT;
    let state = game.chunks.block_state(x, y, z).unwrap();
    state.get(properties::CHARGES)
}

fn held(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

#[test]
fn glowstone_of_either_hand_charges_it_up_to_four() {
    for (mode, left) in [(GameType::Survival, 1), (GameType::Creative, 2)] {
        let (mut game, id) = anchor(mode, 0, Some("minecraft:glowstone"));
        use_block(&mut game, id, AT, false);
        assert_eq!(charges(&game), Some(1));
        assert_eq!(held(&game, id, 0), left);
    }
    let (mut game, id) = anchor(GameType::Survival, 3, None);
    give(&mut game, id, OFFHAND, "minecraft:glowstone", 2, Vec::new());
    // The main hand passes: it does not blow up.
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), Some(3));
    use_block(&mut game, id, AT, true);
    assert_eq!(charges(&game), Some(4));
    assert_eq!(held(&game, id, OFFHAND as usize), 1);
}

#[test]
fn who_sneaks_or_watches_and_an_empty_anchor_change_nothing() {
    let (mut game, id) = anchor(GameType::Survival, 2, Some("minecraft:glowstone"));
    game.input(id, Input::Sneak(true)).unwrap();
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), Some(2));
    for (mode, charge) in [(GameType::Spectator, 2), (GameType::Survival, 0)] {
        let (mut game, id) = anchor(mode, charge, None);
        use_block(&mut game, id, AT, false);
        assert_eq!(charges(&game), Some(charge), "{mode:?}");
    }
}

#[test]
fn a_charged_one_blows_up_out_of_the_nether_and_leaves_fire() {
    let (mut game, id) = anchor(GameType::Creative, 1, None);
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), None);
    let [x, y, z] = AT;
    let around = (-4..=4).flat_map(|dx| (-4..=4).map(move |dz| (dx, dz)));
    let blocks: Vec<_> = around
        .flat_map(|(dx, dz)| (-3..=1).map(move |dy| [x + dx, y + dy, z + dz]))
        .map(|[x, y, z]| game.chunks.block_state(x, y, z).unwrap())
        .collect();
    assert!(blocks.iter().any(|state| state.block() == Block::FIRE));
    let sent = packets(&mut game, id);
    assert!(sent.iter().any(|p| matches!(p, Clientbound::Explode(_))));
}

#[test]
fn water_at_its_side_keeps_the_blocks() {
    for water in [[3, FLOOR as i32, 0], [2, FLOOR as i32 + 1, 0]] {
        let (mut game, id) = anchor(GameType::Creative, 4, None);
        let [x, y, z] = water;
        game.run_console(&format!("setblock {x} {y} {z} water"), true);
        use_block(&mut game, id, AT, false);
        let floor = game.chunks.block_state(1, FLOOR as i32 - 1, 0).unwrap();
        assert!(!floor.air(), "{water:?}");
        assert_eq!(charges(&game), None);
    }
}

#[test]
fn whom_it_kills_is_told_of_the_game_design() {
    let (mut game, id) = anchor(GameType::Survival, 1, None);
    game.players.get_mut(&id).unwrap().player.health = 1.0;
    use_block(&mut game, id, AT, false);
    let told = crate::game::death::tests::kill_messages(&packets(&mut game, id));
    assert_eq!(told, ["death.attack.badRespawnPoint.message"]);
}

#[test]
fn in_the_nether_it_keeps_the_respawn_point_once() {
    let (mut game, id) = anchor(GameType::Survival, 1, None);
    game.dimension = 1;
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), Some(1));
    let point = game.players[&id].player.respawn.clone().expect("a point");
    assert_eq!([point.position.x, point.position.z], [AT[0], AT[2]]);
    // Where a player comes back once the Nether is open.
    assert_eq!(point.dimension, game.players[&id].player.dimension);
    let set = i32::from(SoundEvent::BLOCK_RESPAWN_ANCHOR_SET_SPAWN.id());
    let heard = |game: &mut Game| {
        let sent = packets(game, id);
        sent.iter().any(
            |packet| matches!(packet, Clientbound::Sound(s) if s.sound.registered() == Some(set)),
        )
    };
    assert!(heard(&mut game));
    use_block(&mut game, id, AT, false);
    assert!(!heard(&mut game));
}

#[test]
fn a_full_one_takes_no_more_and_the_comparator_reads_each_charge() {
    let (mut game, id) = anchor(GameType::Survival, 0, Some("minecraft:glowstone"));
    give(&mut game, id, 0, "minecraft:glowstone", 6, Vec::new());
    let [x, y, z] = [AT[0] + 1, AT[1], AT[2]];
    game.run_console(
        &format!("setblock {x} {y} {z} comparator[facing=west]"),
        true,
    );
    for (charge, signal) in [(1, 3), (2, 7), (3, 11), (4, 15)] {
        use_block(&mut game, id, AT, false);
        assert_eq!(charges(&game), Some(charge));
        for _ in 0..4 {
            game.tick();
        }
        let entry = game.chunks.synced_block_entity([x, y, z]).unwrap();
        assert_eq!(
            entry.get("OutputSignal"),
            Some(&blazerod_nbt::Tag::Int(signal))
        );
    }
    assert_eq!(held(&game, id, 0), 2);
    // A fifth block of glowstone stays in the hand, which the anchor blows up.
    game.dimension = 1;
    use_block(&mut game, id, AT, false);
    assert_eq!(charges(&game), Some(4));
    assert_eq!(held(&game, id, 0), 2);
}

const NETHER: &str = "minecraft:the_nether";

/// A tick, with the chunks which the overworld and the nether ask for: stone up to -60 in
/// the one, netherrack up to 4 in the other.
fn step(game: &mut Game) {
    let biomes = blazerod_data::synced::WORLDGEN_BIOME.registry.entries.len() as u16;
    game.each_level(|level| {
        let (min_y, height, block) = match level.dimension {
            0 => (-64, 384, Block::STONE),
            _ => (0, 256, Block::NETHERRACK),
        };
        let layers = vec![Layer { height: 4, block }];
        let generator = FlatSettings { layers, biome: 0 }.generator(min_y, height, biomes);
        let light = Arc::new(generator.light(level.dimension == 0));
        for (pos, wanted) in level.take_chunk_requests() {
            if wanted {
                let loaded = LoadedChunk::new(generator.generate(pos), light.clone());
                level.chunk_loaded(pos, Ok(Arc::new(loaded)));
            }
        }
    });
    game.tick();
}

/// A player of the overworld whose point is an anchor of the nether at `THERE`, with
/// `charges`, and `walls` around it.
const THERE: [i32; 3] = [2, 4, 0];

fn pointed(charges: u8, walls: &[[i32; 3]]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.open_dimension(NETHER));
    game.in_level(1, |nether| {
        nether.tickets.set_forced(ChunkPos { x: 0, z: 0 }, true)
    });
    step(&mut game);
    game.in_level(1, |nether| {
        let anchor = Block::RESPAWN_ANCHOR.default_state();
        let anchor = anchor.set(properties::CHARGES, charges).unwrap();
        nether.chunks.change_block(THERE, anchor, UPDATE_ALL);
        for &wall in walls {
            let state = Block::NETHERRACK.default_state();
            nether.chunks.change_block(wall, state, UPDATE_ALL);
        }
    });
    let [x, y, z] = THERE;
    game.players.get_mut(&id).unwrap().player.respawn = Some(RespawnPoint {
        dimension: Identifier::parse(NETHER).unwrap(),
        position: BlockPos { x, y, z },
        yaw: 0.0,
        pitch: 0.0,
        forced: false,
    });
    (game, id)
}

/// Dies where they are and asks to come back; what they are told from then on.
fn die_and_return(game: &mut Game, id: i32) -> Vec<Clientbound<'static>> {
    let dimension = game.elsewhere(id).unwrap_or(0);
    game.in_level(dimension, |game| {
        game.players.get_mut(&id).unwrap().player.health = 0.0;
    });
    for _ in 0..25 {
        step(game);
    }
    packets(game, id);
    game.input(id, Input::ClientCommand(0)).unwrap();
    for _ in 0..4 {
        step(game);
    }
    packets(game, id)
}

fn whereabouts(game: &mut Game, id: i32) -> (usize, [f64; 3]) {
    let dimension = game.elsewhere(id).unwrap_or(0);
    let at = game.in_level(dimension, |game| {
        assert!(game.players[&id].player.health > 0.0);
        game.players[&id].player.position
    });
    (dimension, at.unwrap())
}

fn left(game: &mut Game) -> Option<u8> {
    let [x, y, z] = THERE;
    let state = game.in_level(1, |nether| nether.chunks.block_state(x, y, z));
    state.flatten().unwrap().get(properties::CHARGES)
}

#[test]
fn a_charged_anchor_brings_back_to_the_nether_and_loses_a_charge() {
    let (mut game, id) = pointed(2, &[]);
    let told = die_and_return(&mut game, id);
    // North of it first, looking at it.
    assert_eq!(whereabouts(&mut game, id), (1, [2.5, 4.0, -0.5]));
    assert_eq!(left(&mut game), Some(1));
    let deplete = i32::from(SoundEvent::BLOCK_RESPAWN_ANCHOR_DEPLETE.id());
    let [x, y, z] = THERE;
    assert!(told.iter().any(|p| matches!(p, Clientbound::Sound(s)
        if s.sound.registered() == Some(deplete) && [s.x, s.y, s.z] == [x * 8, y * 8, z * 8])));
    assert!(told.iter().any(|p| matches!(p, Clientbound::Respawn(r)
        if r.spawn.dimension.as_str() == NETHER)));
    // Dying there brings back there too.
    die_and_return(&mut game, id);
    assert_eq!(whereabouts(&mut game, id).0, 1);
    assert_eq!(left(&mut game), Some(0));
    // Empty, it brings back nobody: the world's spawn, and the point is gone.
    let told = die_and_return(&mut game, id);
    assert_eq!(whereabouts(&mut game, id).0, 0);
    let player = &game.players[&id].player;
    assert_eq!(player.respawn, None);
    assert_eq!(player.dimension.as_str(), "minecraft:overworld");
    let lost = |p: &Clientbound| {
        matches!(p, Clientbound::GameEvent(e)
        if e.event == GameEventKind::NoRespawnBlockAvailable)
    };
    assert_eq!(told.iter().filter(|p| lost(p)).count(), 1, "{told:?}");
    assert!(!told.iter().any(|p| matches!(p, Clientbound::Sound(s)
        if s.sound.registered() == Some(deplete))));
}

#[test]
fn one_boxed_in_on_a_side_is_left_from_the_next() {
    let [x, y, z] = THERE;
    let north = [[x, y, z - 1], [x, y + 1, z - 1]];
    let (mut game, id) = pointed(1, &north);
    die_and_return(&mut game, id);
    // The one above north comes after the four sides of its level: west.
    assert_eq!(whereabouts(&mut game, id), (1, [1.5, 4.0, 0.5]));
    assert_eq!(left(&mut game), Some(0));
}

/// `/setworldspawn` in the nether: who has no point comes back there, on the ground under the
/// spawn height and not on whatever is the highest of the column.
#[test]
fn a_world_spawn_of_the_nether_is_where_one_without_a_point_comes_back() {
    let (mut game, id) = pointed(1, &[]);
    game.players.get_mut(&id).unwrap().player.respawn = None;
    // A roof over the spawn height.
    game.in_level(1, |nether| {
        for x in -15..16 {
            for z in -15..16 {
                let roof = Block::NETHERRACK.default_state();
                nether.chunks.change_block([x, 100, z], roof, UPDATE_ALL);
            }
        }
    });
    game.run_console(
        "execute in minecraft:the_nether run setworldspawn 0 4 0",
        true,
    );
    die_and_return(&mut game, id);
    let (dimension, [x, y, z]) = whereabouts(&mut game, id);
    assert_eq!((dimension, y), (1, 4.0), "{x} {z}");
}

/// `/spawnpoint` in the nether: the point holds without an anchor.
#[test]
fn a_point_set_by_command_in_the_nether_brings_back_there() {
    let (mut game, id) = pointed(1, &[]);
    game.players.get_mut(&id).unwrap().player.respawn = None;
    game.run_console(
        "execute in minecraft:the_nether run spawnpoint p1 3 4 3",
        true,
    );
    die_and_return(&mut game, id);
    assert_eq!(whereabouts(&mut game, id), (1, [3.5, 4.1, 3.5]));
}

/// A nether which cannot be opened is tried once for each respawn, not at each tick.
#[test]
fn a_dimension_which_refuses_is_tried_once_for_each_respawn() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let tries = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&tries);
    let opener = Box::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
        None
    });
    game.set_openable(NETHER, None, opener);
    let [x, y, z] = THERE;
    game.players.get_mut(&id).unwrap().player.respawn = Some(RespawnPoint {
        dimension: Identifier::parse(NETHER).unwrap(),
        position: BlockPos { x, y, z },
        yaw: 0.0,
        pitch: 0.0,
        forced: false,
    });
    for death in 1..3 {
        game.players.get_mut(&id).unwrap().player.health = 0.0;
        for _ in 0..25 {
            step(&mut game);
        }
        assert_eq!(tries.load(Ordering::SeqCst), death - 1);
        game.input(id, Input::ClientCommand(0)).unwrap();
        // The spawn's chunks have yet to come: ticks with nothing to respawn in.
        for _ in 0..10 {
            game.tick();
        }
        for _ in 0..5 {
            step(&mut game);
        }
        assert!(game.players[&id].player.health > 0.0);
        assert_eq!(tries.load(Ordering::SeqCst), death);
    }
}
