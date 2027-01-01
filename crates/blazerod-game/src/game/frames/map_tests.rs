use blazerod_data::Block;
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::MapItemData;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::game::movement::tests::{FLOOR, packets};
use crate::game::place::tests::{builder, click_face, give};
use crate::game::{Game, Input};
use crate::hanging::Frame;
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
const WALL: [i32; 3] = [2, Y + 1, 2];
/// The cell of the frame, west of the wall.
const BESIDE: [i32; 3] = [1, Y + 1, 2];
/// East of the wall, looking west into it.
const READS: [i32; 3] = [3, Y + 1, 2];

fn set(game: &mut Game, at: [i32; 3], block: Block) {
    game.chunks
        .change_block(at, block.default_state(), UPDATE_ALL);
}

fn frame_id(game: &Game) -> i32 {
    game.frames().iter().next().expect("a frame").id
}

/// An empty frame on the west of a block of stone, and a comparator which reads through it.
fn read() -> (Game, i32, i32) {
    let (mut game, id) = builder(GameType::Survival, "minecraft:item_frame", &[]);
    set(&mut game, WALL, Block::STONE);
    set(&mut game, [3, Y, 2], Block::STONE);
    let comparator = Block::COMPARATOR.default_state();
    let comparator = comparator.with_property("facing", "west").expect("a way");
    game.chunks.change_block(READS, comparator, UPDATE_ALL);
    click_face(&mut game, id, WALL, Face::West);
    let target = frame_id(&game);
    give(&mut game, id, 0, "minecraft:apple", 3, Vec::new());
    (game, id, target)
}

fn click(game: &mut Game, id: i32, target: i32) {
    let input = Input::Interact {
        target,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(id, input).unwrap();
}

fn gives(game: &mut Game) -> i32 {
    for _ in 0..5 {
        game.tick();
    }
    game.chunks.output_of(READS)
}

#[test]
fn a_comparator_reads_the_frame_behind_its_wall() {
    let (mut game, id, target) = read();
    assert_eq!(gives(&mut game), 0);
    click(&mut game, id, target);
    assert_eq!(gives(&mut game), 1);
    click(&mut game, id, target);
    assert_eq!(gives(&mut game), 2);
    for _ in 0..6 {
        click(&mut game, id, target);
    }
    assert_eq!(gives(&mut game), 8);
    click(&mut game, id, target);
    assert_eq!(gives(&mut game), 1);
    game.input(id, Input::Attack(target)).unwrap();
    assert_eq!(gives(&mut game), 0);
}

#[test]
fn a_frame_which_is_broken_or_taken_away_is_read_no_more() {
    let (mut game, id, target) = read();
    click(&mut game, id, target);
    assert_eq!(gives(&mut game), 1);
    game.run_console("tp @e[type=item_frame] 1.5 -40 2.5", true);
    set(&mut game, [3, Y + 1, 3], Block::STONE);
    assert_eq!(gives(&mut game), 0);

    let (mut game, id, target) = read();
    click(&mut game, id, target);
    assert_eq!(gives(&mut game), 1);
    let frame = game.entities.store.get_mut::<Frame>(target).unwrap();
    frame.rotation = 4;
    frame.item = None;
    // Taken down with nothing in it, the comparator still learns of it.
    game.break_frame(target, false);
    game.remove_entities(&[target]);
    assert_eq!(gives(&mut game), 0);
    assert_eq!(
        game.chunks
            .frame_signal(BESIDE, crate::block::Direction::West),
        None
    );
}

#[test]
fn a_frame_which_looks_another_way_is_not_read() {
    let (mut game, id, _) = read();
    game.run_console("kill @e[type=item_frame]", true);
    set(&mut game, [1, Y, 2], Block::STONE);
    give(&mut game, id, 0, "minecraft:item_frame", 3, Vec::new());
    click_face(&mut game, id, [1, Y, 2], Face::Up);
    let target = frame_id(&game);
    give(&mut game, id, 0, "minecraft:apple", 3, Vec::new());
    click(&mut game, id, target);
    set(&mut game, [3, Y + 1, 3], Block::STONE);
    assert_eq!(gives(&mut game), 0);
}

fn maps(packets: Vec<Clientbound<'static>>) -> Vec<MapItemData<'static>> {
    let map = |packet| match packet {
        Clientbound::MapItemData(data) => Some(data),
        _ => None,
    };
    packets.into_iter().filter_map(map).collect()
}

/// Ticks `count` times and returns the maps the player `id` was sent.
fn shown(game: &mut Game, id: i32, count: usize) -> Vec<MapItemData<'static>> {
    for _ in 0..count {
        game.tick();
    }
    maps(packets(game, id))
}

/// A frame holding a new map around the origin, which nobody carries.
fn framed() -> (Game, i32, i32, i32) {
    let (mut game, id, target) = read();
    let map = game.maps.create("minecraft:overworld", [0.5, 0.5]);
    let components = vec![("minecraft:map_id", Tag::Int(map))];
    give(&mut game, id, 0, "minecraft:filled_map", 1, components);
    packets(&mut game, id);
    click(&mut game, id, target);
    (game, id, target, map)
}

fn icons(data: &MapItemData) -> Vec<(i32, u8, u8, u8)> {
    let icons = data.icons.as_ref().expect("icons");
    let icon = |i: &blazerod_protocol::play::clientbound::MapIcon| (i.kind.0, i.x, i.y, i.turn);
    icons.0.iter().map(icon).collect()
}

fn marked(game: &Game, map: i32) -> Vec<([i32; 2], i32)> {
    game.maps.data(map).expect("the map").frames().collect()
}

#[test]
fn a_map_in_a_frame_is_sent_once_to_those_who_do_not_carry_it() {
    let (mut game, id, _, map) = framed();
    let sent = shown(&mut game, id, 10);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].map.0, map);
    assert!(sent[0].patch.is_some());
    // The frame at x 1, z 2, looking west.
    assert_eq!(icons(&sent[0]), [(1, 2, 4, 4)]);
    assert_eq!(marked(&game, map), [([1, 2], 90)]);
    assert!(shown(&mut game, id, 30).is_empty());
}

#[test]
fn the_mark_of_a_frame_goes_with_its_map_and_stays_with_an_unloaded_one() {
    let (mut game, id, target, map) = framed();
    shown(&mut game, id, 10);
    game.input(id, Input::Attack(target)).unwrap();
    assert!(marked(&game, map).is_empty());

    let (mut game, id, _, map) = framed();
    shown(&mut game, id, 10);
    game.run_console("kill @e[type=item_frame]", true);
    assert!(marked(&game, map).is_empty());

    let (mut game, id, target, map) = framed();
    shown(&mut game, id, 10);
    game.unload_entities(&[target]);
    assert_eq!(marked(&game, map), [([1, 2], 90)]);
    assert_eq!(
        game.chunks
            .frame_signal(BESIDE, crate::block::Direction::West),
        None
    );
}

#[test]
fn who_puts_the_map_away_leaves_no_marker_to_those_who_see_it_framed() {
    let (mut game, id, _, map) = framed();
    let components = vec![("minecraft:map_id", Tag::Int(map))];
    give(&mut game, id, 1, "minecraft:filled_map", 1, components);
    let sent = shown(&mut game, id, 11);
    let with_player = sent.iter().rev().find(|data| data.icons.is_some());
    assert_eq!(icons(with_player.expect("icons")).len(), 2);
    give(&mut game, id, 1, "minecraft:apple", 1, Vec::new());
    let sent = shown(&mut game, id, 60);
    let last = sent.iter().rev().find(|data| data.icons.is_some());
    assert_eq!(icons(last.expect("icons")), [(1, 2, 4, 4)]);
    assert!(sent.iter().all(|data| data.patch.is_none()));
    assert_eq!(marked(&game, map), [([1, 2], 90)]);
}

#[test]
fn a_map_makes_the_frame_as_wide_as_its_block() {
    let (game, _, target, _) = framed();
    let frame = game.entities.store.get::<Frame>(target).unwrap();
    let bounds = frame.shape();
    assert_eq!(bounds.min, [1.9375, f64::from(Y) + 1.0, 2.0]);
    assert_eq!(bounds.max, [2.0, f64::from(Y) + 2.0, 3.0]);
    // What has to be free for it stays as it was.
    assert_eq!(frame.pop_box().min[2], 2.125);
}

#[test]
fn a_map_marks_one_frame_for_each_cell() {
    let mut map = crate::map::MapData::new("minecraft:overworld", [0.0; 2], 0);
    assert!(map.mark_frame([1, 2, 3], 90, 7));
    assert!(!map.mark_frame([1, 2, 3], 90, 7));
    assert!(map.mark_frame([1, 2, 3], 90, 8));
    assert!(map.mark_frame([1, 3, 3], 180, 9));
    let marks: Vec<_> = map.frames().collect();
    assert_eq!(marks, [([1, 3], 90), ([1, 3], 180)]);
    assert!(map.unmark_frame([1, 2, 3]));
    assert!(!map.unmark_frame([1, 2, 3]));
    assert_eq!(map.frames().count(), 1);
}

#[test]
fn a_map_with_too_many_marks_goes_into_no_frame() {
    for (marks, taken) in [(256, true), (257, false)] {
        let (mut game, id, target) = read();
        let map = game.maps.create("minecraft:overworld", [0.5, 0.5]);
        for x in 0..marks {
            assert!(game.maps.mark(map, [x, 0, 0]));
        }
        let components = vec![("minecraft:map_id", Tag::Int(map))];
        give(&mut game, id, 0, "minecraft:filled_map", 1, components);
        click(&mut game, id, target);
        let frame = game.entities.store.get::<Frame>(target).unwrap();
        assert_eq!(frame.item.is_some(), taken, "{marks}");
    }
}

#[test]
fn two_frames_of_one_way_in_a_cell_are_not_read() {
    let (mut game, id, target) = read();
    click(&mut game, id, target);
    assert_eq!(gives(&mut game), 1);
    // As a command may summon them, before either looks at what holds it.
    let other = Frame::new(900, 900, false, BESIDE, crate::block::Direction::West);
    game.add_entity(other);
    set(&mut game, [3, Y + 1, 3], Block::STONE);
    assert_eq!(gives(&mut game), 0);
}

#[test]
fn a_painting_is_not_read() {
    let (mut game, _, _) = read();
    game.run_console("kill @e[type=item_frame]", true);
    let canvas = crate::hanging::Canvas::named("kebab").expect("one by one");
    let west = crate::block::Direction::West;
    game.add_entity(Frame::painting(901, 901, BESIDE, west, canvas));
    assert_eq!(game.chunks.frame_signal(BESIDE, west), None);
}

#[test]
fn a_frame_shows_its_map_every_tenth_tick() {
    let (mut game, _, target, _) = framed();
    let frame = game.entities.store.get_mut::<Frame>(target).unwrap();
    let mut shows = 0;
    for _ in 0..30 {
        frame.tick();
        shows += u32::from(frame.map_due);
    }
    assert_eq!(shows, 3);
}

/// A map of the Nether in a frame, which nobody carries: its mark turns with the time, and
/// who sees it is sent the new turn.
#[test]
fn the_mark_of_a_framed_map_of_the_nether_turns() {
    let (mut game, id, target) = read();
    let map = game.maps.create("minecraft:the_nether", [0.5, 0.5]);
    let components = vec![("minecraft:map_id", Tag::Int(map))];
    give(&mut game, id, 0, "minecraft:filled_map", 1, components);
    packets(&mut game, id);
    click(&mut game, id, target);
    let sent = shown(&mut game, id, 200);
    let turns: std::collections::BTreeSet<u8> = sent
        .iter()
        .filter(|data| data.icons.is_some())
        .map(|data| icons(data)[0].3)
        .collect();
    assert!(turns.len() > 2, "{turns:?}");
}
