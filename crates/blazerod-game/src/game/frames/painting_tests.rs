use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::block::Direction;
use crate::game::movement::tests::{FLOOR, packets};
use crate::game::place::tests::{builder, click_face, give};
use crate::game::{Game, Input};
use crate::hanging::{Canvas, Frame};
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;

fn held(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn fill(game: &mut Game, x: i32, ys: [i32; 2], zs: [i32; 2], block: Block) {
    for y in ys[0]..=ys[1] {
        for z in zs[0]..=zs[1] {
            game.chunks
                .change_block([x, y, z], block.default_state(), UPDATE_ALL);
        }
    }
}

/// A player with 3 paintings before a wall of stone at x 3, from `Y` up `high` and `wide`
/// along z, where the widest painting hung by [`hang`] wants it: an even side reaches half a
/// block further to the south.
fn before(mode: GameType, wide: i32, high: i32) -> (Game, i32) {
    let (mut game, id) = builder(mode, "minecraft:painting", &[]);
    let from = if wide > 2 { 1 } else { 2 };
    let along = [from, from + wide - 1];
    fill(&mut game, 3, [Y, Y + high - 1], along, Block::STONE);
    packets(&mut game, id);
    (game, id)
}

fn hang(game: &mut Game, id: i32) {
    click_face(game, id, [3, Y, 2], Face::West);
}

fn paintings(game: &Game) -> Vec<Frame> {
    game.frames().iter().cloned().collect()
}

fn sides(game: &Game) -> (i32, i32) {
    let canvas = paintings(game)[0].painting.expect("a painting");
    (canvas.width, canvas.height)
}

#[test]
fn one_of_the_largest_which_fit_is_hung_and_announced() {
    for (wide, high) in [(1, 1), (2, 1), (1, 2), (2, 2), (4, 4)] {
        let (mut game, id) = before(GameType::Survival, wide, high);
        // Four high reach one below the cell clicked.
        let cell = if high > 2 { Y + 1 } else { Y };
        click_face(&mut game, id, [3, cell, 2], Face::West);
        assert_eq!(sides(&game), (wide, high));
        assert_eq!(held(&game, id, 0), 2);
        game.tick();
        let told = packets(&mut game, id);
        let add = told.iter().find_map(|packet| match packet {
            Clientbound::AddEntity(add) => Some(add),
            _ => None,
        });
        let add = add.expect("announced");
        assert_eq!(add.kind.0, EntityType::PAINTING);
        let at = [add.position.x, add.position.y, add.position.z];
        assert_eq!(at, [2.0, f64::from(cell), 2.0]);
        assert_eq!(add.data.0, 4);
        let data = told.iter().find_map(|packet| match packet {
            Clientbound::SetEntityData(data) => Some(data.values.clone()),
            _ => None,
        });
        let canvas = paintings(&game)[0].painting.unwrap();
        let picture = EntityValue::PaintingVariant(canvas.variant.into());
        assert_eq!(
            data.expect("data"),
            [(8, EntityValue::Direction(4)), (9, picture)]
        );
        let placed = i32::from(SoundEvent::ENTITY_PAINTING_PLACE.id());
        assert!(told.iter().any(|packet| matches!(packet,
            Clientbound::Sound(sound) if sound.sound.registered() == Some(placed))));
    }
}

#[test]
fn an_even_side_reaches_left_and_up() {
    // Looking west, left is south.
    let canvas = Canvas::named("pool").expect("2 by 1");
    let painting = Frame::painting(1, 1, [2, Y, 2], Direction::West, canvas);
    let bounds = painting.shape();
    assert_eq!(bounds.min, [2.9375, f64::from(Y), 2.0]);
    assert_eq!(bounds.max, [3.0, f64::from(Y) + 1.0, 4.0]);
    let canvas = Canvas::named("minecraft:wanderer").expect("1 by 2");
    let painting = Frame::painting(1, 1, [2, Y, 2], Direction::North, canvas);
    let bounds = painting.shape();
    assert_eq!(bounds.min, [2.0, f64::from(Y), 2.9375]);
    assert_eq!(bounds.max, [3.0, f64::from(Y) + 2.0, 3.0]);
}

#[test]
fn a_painting_hangs_on_walls_alone_and_wants_all_of_them_solid() {
    for face in [Face::Up, Face::Down] {
        let (mut game, id) = before(GameType::Survival, 1, 1);
        click_face(&mut game, id, [3, Y, 2], face);
        assert!(paintings(&game).is_empty());
        assert_eq!(held(&game, id, 0), 3);
    }
    let (mut game, id) = before(GameType::Survival, 2, 2);
    fill(&mut game, 3, [Y + 1, Y + 1], [3, 3], Block::AIR);
    hang(&mut game, id);
    let (wide, high) = sides(&game);
    assert_eq!(wide * high, 2);
    // Nothing behind at all: the click is used up, the painting is not.
    let (mut game, id) = before(GameType::Survival, 1, 1);
    fill(&mut game, 3, [Y, Y], [2, 2], Block::AIR);
    hang(&mut game, id);
    assert!(paintings(&game).is_empty());
    assert_eq!(held(&game, id, 0), 3);
}

#[test]
fn what_stands_in_its_way_or_past_the_border_leaves_a_smaller_one() {
    let (mut game, id) = before(GameType::Survival, 2, 1);
    fill(&mut game, 2, [Y, Y], [3, 3], Block::STONE);
    hang(&mut game, id);
    assert_eq!(sides(&game), (1, 1));

    // Four wide would end at z 5, past a border which ends at 4.
    for (size, fits) in [(64, (4, 2)), (8, (2, 2))] {
        let (mut game, id) = before(GameType::Survival, 4, 2);
        game.run_console(&format!("worldborder set {size}"), true);
        hang(&mut game, id);
        assert_eq!(sides(&game), fits, "{size}");
    }
}

#[test]
fn two_paintings_never_share_a_place_nor_one_with_a_frame_of_its_way() {
    let (mut game, id) = before(GameType::Survival, 1, 1);
    hang(&mut game, id);
    hang(&mut game, id);
    assert_eq!(paintings(&game).len(), 1);
    give(&mut game, id, 0, "minecraft:item_frame", 3, Vec::new());
    hang(&mut game, id);
    assert_eq!(game.frames().len(), 1);

    // The other way round.
    let (mut game, id) = before(GameType::Survival, 1, 1);
    give(&mut game, id, 0, "minecraft:item_frame", 3, Vec::new());
    hang(&mut game, id);
    give(&mut game, id, 0, "minecraft:painting", 3, Vec::new());
    hang(&mut game, id);
    assert_eq!(game.frames().len(), 1);

    // A painting against a painting which looks another way.
    let (mut game, id) = before(GameType::Survival, 1, 1);
    let canvas = Canvas::named("kebab").unwrap();
    let other = Frame::painting(900, 1, [2, Y, 2], Direction::South, canvas);
    fill(&mut game, 2, [Y, Y], [1, 1], Block::STONE);
    let mut bigger = other.clone();
    bigger.painting = Canvas::named("pool");
    bigger.block = [2, Y, 2];
    game.add_entity(bigger);
    hang(&mut game, id);
    assert_eq!(game.frames().len(), 1);
}

#[test]
fn a_painting_item_keeps_the_picture_it_names() {
    let (mut game, id) = before(GameType::Survival, 2, 2);
    // As a saved or a creative stack names it.
    let named = Tag::String("minecraft:kebab".into());
    let components = vec![("minecraft:painting/variant", named)];
    give(&mut game, id, 0, "minecraft:painting", 3, components);
    hang(&mut game, id);
    assert_eq!(paintings(&game)[0].painting, Canvas::named("kebab"));
}

#[test]
fn a_blow_takes_it_down_and_a_click_does_nothing() {
    for (mode, drops, fall, heard) in [
        (GameType::Survival, true, 1, true),
        (GameType::Creative, true, 0, true),
        (GameType::Survival, false, 0, false),
    ] {
        let (mut game, id) = before(mode, 1, 1);
        hang(&mut game, id);
        let target = paintings(&game)[0].id;
        game.game_rules.values.entity_drops = drops;
        let input = Input::Interact {
            target,
            offhand: false,
            location: [0.0; 3],
        };
        game.input(id, input).unwrap();
        assert_eq!(paintings(&game).len(), 1);
        packets(&mut game, id);
        game.input(id, Input::Attack(target)).unwrap();
        assert!(paintings(&game).is_empty());
        let items = game.items();
        let lying: Vec<_> = items.iter().map(|item| item.stack.kind.item).collect();
        assert_eq!(lying, vec![Item::PAINTING; fall], "{mode:?} {drops}");
        for item in items.iter() {
            assert!((item.position[0] - (2.96875 - 0.15)).abs() < 1.0e-6);
        }
        let broke = i32::from(SoundEvent::ENTITY_PAINTING_BREAK.id());
        let told = packets(&mut game, id);
        let broken = told.iter().any(|packet| {
            matches!(packet,
            Clientbound::Sound(sound) if sound.sound.registered() == Some(broke))
        });
        assert_eq!(broken, heard, "{mode:?} {drops}");
    }
}

#[test]
fn it_comes_down_when_any_of_its_wall_goes() {
    let (mut game, id) = before(GameType::Survival, 2, 2);
    hang(&mut game, id);
    fill(&mut game, 3, [Y + 1, Y + 1], [3, 3], Block::AIR);
    for _ in 0..101 {
        game.tick();
    }
    assert!(paintings(&game).is_empty());
}

#[test]
fn a_painting_is_read_back_as_it_was_written() {
    let canvas = Canvas::named("pool").unwrap();
    for (turn, facing) in [
        Direction::South,
        Direction::West,
        Direction::North,
        Direction::East,
    ]
    .into_iter()
    .enumerate()
    {
        let painting = Frame::painting(1, 7, [2, Y, 2], facing, canvas);
        let saved = painting.save();
        assert_eq!(saved.get("facing"), Some(&Tag::Byte(turn as i8)));
        assert!(saved.get("Facing").is_none() && saved.get("Item").is_none());
        let read = Frame::load(2, &saved, 1).expect("a painting");
        assert_eq!((read.facing, read.painting), (facing, Some(canvas)));
        assert_eq!((read.block, read.uuid), ([2, Y, 2], 7));
        assert_eq!(read.shape().min, painting.shape().min);
        assert_eq!(read.save(), saved);
    }
    let mut unknown = Frame::painting(1, 7, [2, Y, 2], Direction::South, canvas).save();
    unknown.insert("variant", Tag::String("example:mine".into()));
    assert!(Frame::load(2, &unknown, 1).is_none());
}

#[test]
fn a_teleported_painting_goes_whole() {
    let (mut game, id) = before(GameType::Survival, 2, 1);
    hang(&mut game, id);
    game.run_console("tp @e[type=painting] 5.5 -58.2 2.5", true);
    let moved = &paintings(&game)[0];
    assert_eq!(moved.block, [5, -59, 2]);
    // West of its wall, two wide to the south.
    assert_eq!(moved.position, [5.96875, f64::from(-59), 3.0]);
}
