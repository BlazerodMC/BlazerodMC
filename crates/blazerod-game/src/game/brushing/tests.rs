use blazerod_data::{Block, Item, properties};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{arrive, packets, world};
use crate::game::place::Click;
use crate::inventory::{OFFHAND, Slot};
use crate::loaded_chunks::Stroke;
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;
const AT: [i32; 3] = [0, Y, 0];
const DIAMONDS: &str = "item:{id:\"minecraft:diamond\",count:1}";

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

fn set(game: &mut Game, pos: [i32; 3], block: Block) {
    game.chunks
        .change_block(pos, block.default_state(), UPDATE_ALL);
}

/// Stands `id` on top of [`AT`], looking down, with a brush in hand.
fn over(game: &mut Game, id: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [0.5, f64::from(Y) + 1.0, 0.5];
    playing.player.yaw = 0.0;
    playing.player.pitch = 90.0;
    let slot = usize::from(playing.player.selected_slot);
    let brush = crate::crafting::stack(Item::BRUSH, 1, None);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(brush);
}

/// A player over a block to brush, which holds `data`.
fn site(block: Block, data: &str) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    set(&mut game, AT, block);
    hold(&mut game, AT, data);
    over(&mut game, id);
    (game, id)
}

fn hold(game: &mut Game, pos: [i32; 3], data: &str) {
    let units: Vec<u16> = format!("{{{data}}}").encode_utf16().collect();
    let Ok((Tag::Compound(data), _)) = snbt::parse_argument(&units, 0) else {
        panic!("not a compound: {data}");
    };
    game.chunks.write_brushable(pos, |entry| {
        for (key, value) in data.iter() {
            entry.insert(key.clone(), value.clone());
        }
    });
}

fn click(game: &mut Game, id: i32, [x, y, z]: [i32; 3], face: Face) {
    let click = Click {
        pos: BlockPos { x, y, z },
        face,
        cursor: [0.5, 1.0, 0.5],
        offhand: false,
    };
    game.place(id, click);
}

fn brush(game: &mut Game, id: i32) {
    click(game, id, AT, Face::Up);
}

fn block(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).expect("loaded").block()
}

fn dusted(game: &Game) -> u8 {
    let [x, y, z] = AT;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    state.get(properties::DUSTED).expect("brushable")
}

fn entry(game: &Game) -> &Compound {
    game.chunks.block_entity(AT).expect("an entry")
}

fn using(game: &Game, id: i32) -> bool {
    game.players[&id].used().is_some()
}

fn wear(game: &mut Game, id: i32) -> i32 {
    let playing = game.players.get_mut(&id).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    let Slot::Stack(stack) = &playing.player.inventory_mut().slots[slot] else {
        panic!("no brush");
    };
    stack.durability().map_or(0, |damage| damage.0)
}

fn dropped(game: &Game) -> Vec<(Item, i32, [f64; 3])> {
    let items = game.items().iter();
    items
        .map(|one| (one.stack.kind.item, one.stack.count, one.position))
        .collect()
}

/// A stroke in ten ticks, from the fifth: one, three and six change the dust, ten free
/// what is inside, which wears the brush once.
#[test]
fn ten_strokes_free_what_is_inside() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    brush(&mut game, id);
    for (ticks, dust) in [(4, 0), (1, 1), (19, 1), (1, 2), (29, 2), (1, 3), (39, 3)] {
        run(&mut game, ticks);
        assert_eq!(dusted(&game), dust);
    }
    assert_eq!((dropped(&game).len(), wear(&mut game, id)), (0, 0));
    packets(&mut game, id);
    run(&mut game, 1);
    assert_eq!(block(&game, AT), Block::SAND);
    assert_eq!(wear(&mut game, id), 1);
    let [(item, count, position)] = dropped(&game)[..] else {
        panic!("one item: {:?} {:?}", dropped(&game), block(&game, AT));
    };
    assert_eq!((item, count), (Item::DIAMOND, 1));
    // Above, by the face brushed: it has fallen a little since.
    assert_eq!([position[0], position[2]], [0.5, 0.5]);
    assert!(position[1] > f64::from(Y) + 1.0, "{position:?}");
    let told = packets(&mut game, id);
    let cleared = told
        .iter()
        .any(|packet| matches!(packet, Clientbound::LevelEvent(event) if event.event == 3008));
    assert!(cleared);
}

#[test]
fn gravel_is_left_and_only_part_of_a_heap_comes_out() {
    let (mut game, id) = site(
        Block::SUSPICIOUS_GRAVEL,
        "item:{id:\"minecraft:stick\",count:64}",
    );
    brush(&mut game, id);
    run(&mut game, 95);
    assert_eq!(block(&game, AT), Block::GRAVEL);
    let [(_, count, _)] = dropped(&game)[..] else {
        panic!("one item: {:?} {:?}", dropped(&game), block(&game, AT));
    };
    assert!((10..=30).contains(&count), "{count}");
}

#[test]
fn what_is_inside_comes_out_by_the_face_first_brushed() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    // Looking south at its north face.
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [0.5, f64::from(Y) - 1.12, -1.5];
    playing.player.pitch = 0.0;
    click(&mut game, id, AT, Face::North);
    run(&mut game, 95);
    assert_eq!(block(&game, AT), Block::SAND);
    let [(_, _, position)] = dropped(&game)[..] else {
        panic!("one item: {:?} {:?}", dropped(&game), block(&game, AT));
    };
    assert_eq!([position[0], position[2]], [0.5, -0.5]);
}

#[test]
fn the_first_stroke_draws_from_the_table() {
    let table = "LootTable:\"minecraft:archaeology/desert_pyramid\",LootTableSeed:7L";
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, table);
    brush(&mut game, id);
    run(&mut game, 5);
    let held = entry(&game);
    assert!(held.get("LootTable").is_none() && held.get("LootTableSeed").is_none());
    assert!(held.get("item").is_some());
    assert_eq!(held.get("hit_direction"), Some(&Tag::Byte(1)));
}

/// `checkReset`: two strokes are lost forty ticks after the last, then every four.
#[test]
fn the_dust_comes_back_over_what_is_left() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    brush(&mut game, id);
    // Four strokes, the last at tick 35.
    run(&mut game, 35);
    game.players.get_mut(&id).unwrap().stop_using();
    run(&mut game, 39);
    assert_eq!(dusted(&game), 2);
    run(&mut game, 2);
    assert_eq!(dusted(&game), 1);
    // Four ticks to the next step, not one.
    run(&mut game, 2);
    assert_eq!(dusted(&game), 1);
    run(&mut game, 6);
    assert_eq!(dusted(&game), 0);
    assert!(entry(&game).get("hit_direction").is_none());
    assert!(entry(&game).get("item").is_some());
}

#[test]
fn two_who_brush_one_block_count_as_one() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.take_out(other);
    over(&mut game, other);
    // Side by side, or each would stand before the other.
    game.players.get_mut(&id).unwrap().player.position[0] = 0.1;
    game.players.get_mut(&other).unwrap().player.position[0] = 0.9;
    brush(&mut game, id);
    run(&mut game, 2);
    brush(&mut game, other);
    run(&mut game, 23);
    // Three strokes of the first, those of the second come too soon.
    assert_eq!(dusted(&game), 2);
    run(&mut game, 29);
    assert_eq!(dusted(&game), 2);
}

#[test]
fn a_stroke_too_soon_only_holds_the_dust_back() {
    let (mut game, _) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    let face = crate::block::Direction::Up;
    assert_eq!(game.chunks.brush_stroke(AT, face), Stroke::Counted);
    assert_eq!(game.chunks.brush_stroke(AT, face), Stroke::TooSoon);
}

#[test]
fn the_brush_is_lowered_when_the_block_is_no_longer_looked_at() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    brush(&mut game, id);
    run(&mut game, 1);
    assert!(using(&game, id));
    game.players.get_mut(&id).unwrap().player.pitch = -90.0;
    run(&mut game, 1);
    assert!(!using(&game, id));
}

#[test]
fn a_brush_is_lowered_after_two_hundred_ticks() {
    let (mut game, id) = site(Block::STONE, "");
    brush(&mut game, id);
    run(&mut game, 199);
    assert!(using(&game, id));
    run(&mut game, 1);
    assert!(!using(&game, id));
    assert_eq!((block(&game, AT), wear(&mut game, id)), (Block::STONE, 0));
}

#[test]
fn nothing_is_brushed_through_what_can_be_picked() {
    for (kind, data) in [
        ("cow", "NoAI:1b,NoGravity:1b"),
        ("tnt", "fuse:200,NoGravity:1b"),
        (
            "falling_block",
            "NoGravity:1b,BlockState:{id:\"minecraft:sand\"}",
        ),
    ] {
        let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
        game.players.get_mut(&id).unwrap().player.position[1] += 2.0;
        brush(&mut game, id);
        assert!(using(&game, id));
        // Above the block, not on it, where a falling block would be set down.
        let line = format!("summon {kind} 0.5 {}.5 0.5 {{{data}}}", Y + 1);
        game.run_console(&line, true);
        run(&mut game, 1);
        assert!(!using(&game, id), "{kind}");
    }
}

#[test]
fn nothing_is_brushed_through_another_player() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    game.players.get_mut(&id).unwrap().player.position[1] += 2.0;
    brush(&mut game, id);
    assert!(using(&game, id));
    let other = arrive(&mut game, GameType::Survival, 2);
    over(&mut game, other);
    run(&mut game, 1);
    assert!(!using(&game, id));
}

#[test]
fn a_brush_in_the_off_hand_wears_itself() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    let playing = game.players.get_mut(&id).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    let inventory = playing.player.inventory_mut();
    inventory.slots.swap(slot, OFFHAND);
    inventory.slots[slot] = Slot::Stack(crate::crafting::stack(Item::BRUSH, 1, None));
    let click = Click {
        pos: BlockPos { x: 0, y: Y, z: 0 },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: true,
    };
    game.place(id, click);
    run(&mut game, 95);
    assert_eq!(block(&game, AT), Block::SAND);
    let playing = game.players.get_mut(&id).unwrap();
    let inventory = playing.player.inventory_mut();
    let worn = [slot, OFFHAND].map(|at| match &inventory.slots[at] {
        Slot::Stack(stack) => stack.durability().map_or(0, |damage| damage.0),
        _ => panic!("no brush"),
    });
    assert_eq!(worn, [0, 1]);
}

/// Vanilla saves none of the strokes.
#[test]
fn the_strokes_go_with_the_chunk() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    brush(&mut game, id);
    run(&mut game, 5);
    assert!(game.chunks.is_brushed(AT));
    game.chunks
        .want(blazerod_world::ChunkPos { x: 0, z: 0 }, false);
    assert!(!game.chunks.is_brushed(AT));
}

/// The client draws what comes out from the data of the block, sent after its change.
#[test]
fn the_client_is_told_what_shows_in_the_dust() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    brush(&mut game, id);
    run(&mut game, 4);
    packets(&mut game, id);
    // The changes of a tick are sent at its end, or at the next.
    run(&mut game, 2);
    let told = packets(&mut game, id);
    let at = |packet: &Clientbound| matches!(packet, Clientbound::BlockUpdate(_));
    let changed = told.iter().position(at).expect("the state");
    let data = told.iter().position(|packet| {
        let Clientbound::BlockEntityData(data) = packet else {
            return false;
        };
        let Some(Tag::Compound(tag)) = &data.tag else {
            return false;
        };
        tag.get("item").is_some() && tag.get("hit_direction") == Some(&Tag::Byte(1))
    });
    assert!(data.expect("the data") > changed, "{told:?}");
}

/// The block loses its place: what it was brushed goes with it.
#[test]
fn a_block_which_falls_forgets_its_strokes() {
    let (mut game, id) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    brush(&mut game, id);
    run(&mut game, 25);
    assert_eq!(dusted(&game), 2);
    set(&mut game, AT, Block::AIR);
    set(&mut game, AT, Block::SUSPICIOUS_SAND);
    let face = crate::block::Direction::Up;
    for _ in 0..9 {
        assert_eq!(game.chunks.brush_stroke(AT, face), Stroke::Counted);
        game.chunks.time += 10;
    }
}

#[test]
fn the_face_first_brushed_is_kept() {
    let (mut game, _) = site(Block::SUSPICIOUS_SAND, DIAMONDS);
    game.chunks.brush_stroke(AT, crate::block::Direction::Up);
    game.chunks.time += 10;
    let north = crate::block::Direction::North;
    assert_eq!(game.chunks.brush_stroke(AT, north), Stroke::Counted);
    assert_eq!(entry(&game).get("hit_direction"), Some(&Tag::Byte(1)));
}
