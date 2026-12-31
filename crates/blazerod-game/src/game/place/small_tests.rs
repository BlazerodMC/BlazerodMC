//! What `every_block` does not reach: clicks which follow one another, supports which go, and
//! the few surroundings which change what a block is placed as.

use blazerod_data::{Block, BlockState, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::GameType;

use super::tests::{block_at, builder, click, click_face, give, held};
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets};
use crate::game::{Game, Input, SHIFT};
use crate::inventory::Slot;
use crate::world_change::{UPDATE_ALL, UPDATE_KNOWN_SHAPE};

const Y: i32 = FLOOR as i32;
const UNDER: [i32; 3] = [2, Y - 1, 0];
const CELL: [i32; 3] = [2, Y, 0];
const ABOVE: [i32; 3] = [2, Y + 1, 0];

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn set(game: &mut Game, at: [i32; 3], block: BlockState) {
    game.chunks.change_block(at, block, UPDATE_ALL);
}

/// A builder with plenty of `item`.
fn holding(item: &str, edits: &[([i32; 3], Block)]) -> (Game, i32) {
    let (mut game, id) = builder(GameType::Survival, item, edits);
    give(&mut game, id, 0, item, 20, Vec::new());
    (game, id)
}

#[test]
fn what_counts_takes_one_more_up_to_its_most() {
    for (item, count, most) in [
        ("minecraft:candle", properties::CANDLES, 4),
        ("minecraft:turtle_egg", properties::EGGS, 4),
        ("minecraft:snow", properties::LAYERS, 8),
    ] {
        let (mut game, id) = holding(item, &[]);
        click(&mut game, id, UNDER, false);
        for expected in 2..=most {
            click(&mut game, id, CELL, false);
            assert_eq!(state(&game, CELL).get(count), Some(expected), "{item}");
        }
        assert_eq!(held(&game, id, 0), 20 - i32::from(most), "{item}");
        click(&mut game, id, CELL, false);
        assert_eq!(state(&game, CELL).get(count), Some(most), "{item}");
        // Full layers of snow are a floor for the next one.
        if item == "minecraft:snow" {
            assert_eq!(state(&game, ABOVE).get(count), Some(1));
        }
    }
}

#[test]
fn one_more_is_taken_from_the_side_and_not_when_sneaking() {
    let wall = [2, Y, 1];
    for (item, count) in [
        ("minecraft:candle", properties::CANDLES),
        ("minecraft:turtle_egg", properties::EGGS),
        ("minecraft:snow", properties::LAYERS),
    ] {
        let (mut game, id) = holding(item, &[(wall, Block::STONE)]);
        click(&mut game, id, UNDER, false);
        click_face(&mut game, id, wall, Direction::North);
        assert_eq!(state(&game, CELL).get(count), Some(2), "{item}");
    }
    for (item, count) in [
        ("minecraft:candle", properties::CANDLES),
        ("minecraft:turtle_egg", properties::EGGS),
    ] {
        let (mut game, id) = holding(item, &[]);
        click(&mut game, id, UNDER, false);
        game.players
            .get_mut(&id)
            .unwrap()
            .body
            .data
            .set_flag(SHIFT, true);
        click(&mut game, id, CELL, false);
        assert_eq!(state(&game, CELL).get(count), Some(1), "{item}");
    }
    // Snow goes onto more than one layer of another block's side only as snow: something else
    // is refused there.
    let (mut game, id) = holding("minecraft:snow", &[]);
    click(&mut game, id, UNDER, false);
    click(&mut game, id, CELL, false);
    give(&mut game, id, 0, "minecraft:stone", 3, Vec::new());
    click(&mut game, id, CELL, false);
    assert_eq!(block_at(&game, CELL), Block::SNOW);
    assert_eq!(block_at(&game, ABOVE), Block::STONE);
}

#[test]
fn what_loses_its_support_goes() {
    let hung = [2, Y + 2, 0];
    for (item, against, face) in [
        ("minecraft:cake", UNDER, Direction::Up),
        ("minecraft:spore_blossom", hung, Direction::Down),
        ("minecraft:hanging_roots", hung, Direction::Down),
        ("minecraft:pale_hanging_moss", hung, Direction::Down),
    ] {
        let (mut game, id) = holding(item, &[(hung, Block::STONE)]);
        click_face(&mut game, id, against, face);
        let cell = if face == Direction::Up { CELL } else { ABOVE };
        assert!(!state(&game, cell).air(), "{item}");
        // What goes on beside it is nothing to it.
        set(&mut game, [1, cell[1], 0], Block::STONE.default_state());
        game.tick();
        assert!(!state(&game, cell).air(), "{item}");
        set(&mut game, against, Block::AIR.default_state());
        game.tick();
        game.tick();
        assert!(state(&game, cell).air(), "{item}");
    }
}

#[test]
fn a_campfire_smokes_over_hay_as_it_comes_and_goes() {
    let (mut game, id) = holding("minecraft:campfire", &[]);
    click(&mut game, id, UNDER, false);
    let signal = |game: &Game| state(game, CELL).get(properties::SIGNAL_FIRE);
    assert_eq!(signal(&game), Some(false));
    set(&mut game, UNDER, Block::HAY_BLOCK.default_state());
    assert_eq!(signal(&game), Some(true));
    set(&mut game, [1, Y, 0], Block::STONE.default_state());
    assert_eq!(signal(&game), Some(true));
    set(&mut game, UNDER, Block::STONE.default_state());
    assert_eq!(signal(&game), Some(false));
}

#[test]
fn a_huge_mushroom_closes_the_side_where_another_comes() {
    let centre = [2, Y + 2, 0];
    let (mut game, _) = holding("minecraft:brown_mushroom_block", &[]);
    let mushroom = Block::BROWN_MUSHROOM_BLOCK.default_state();
    set(&mut game, centre, mushroom);
    for (at, face) in [
        ([2, Y + 1, 0], properties::DOWN),
        ([2, Y + 3, 0], properties::UP),
        ([2, Y + 2, -1], properties::NORTH),
        ([2, Y + 2, 1], properties::SOUTH),
        ([1, Y + 2, 0], properties::WEST),
        ([3, Y + 2, 0], properties::EAST),
    ] {
        // Another mushroom block is not the same one.
        set(&mut game, at, Block::RED_MUSHROOM_BLOCK.default_state());
        assert_eq!(state(&game, centre).get(face), Some(true), "{at:?}");
        set(&mut game, at, mushroom);
        assert_eq!(state(&game, centre).get(face), Some(false), "{at:?}");
    }
}

#[test]
fn a_skull_turns_by_the_nearest_sixteenth() {
    for (yaw, rotation) in [(33.0, 1), (34.0, 2), (-33.0, 15), (-34.0, 14), (720.0, 0)] {
        let (mut game, id) = holding("minecraft:skeleton_skull", &[]);
        game.players.get_mut(&id).unwrap().player.yaw = yaw;
        click(&mut game, id, UNDER, false);
        let placed = state(&game, CELL).get(properties::ROTATION);
        assert_eq!(placed, Some(rotation), "{yaw}");
    }
}

#[test]
fn a_creaking_heart_between_two_logs_is_left_to_be_written() {
    let log = Block::PALE_OAK_LOG.default_state();
    for (logs, placed) in [(1, true), (2, false)] {
        let (mut game, id) = holding("minecraft:creaking_heart", &[]);
        set(&mut game, UNDER, log);
        if logs == 2 {
            game.chunks.change_block(ABOVE, log, UPDATE_KNOWN_SHAPE);
        }
        click(&mut game, id, UNDER, false);
        assert_eq!(!state(&game, CELL).air(), placed, "{logs}");
    }
}

#[test]
fn a_jukebox_takes_a_single_chest_above_and_not_half_of_one() {
    for (half, playlist) in [
        (properties::Type::Single, true),
        (properties::Type::Left, false),
        (properties::Type::Right, false),
    ] {
        let (mut game, id) = holding("minecraft:jukebox", &[]);
        let chest = Block::CHEST.default_state();
        let chest = chest.set(properties::TYPE, half).unwrap();
        game.chunks.change_block(ABOVE, chest, UPDATE_KNOWN_SHAPE);
        click(&mut game, id, UNDER, false);
        let mode = state(&game, CELL).get(properties::PLAYLIST_MODE);
        assert_eq!(mode, Some(playlist), "{half:?}");
    }
}

#[test]
fn falling_water_fills_a_conduit_and_not_a_barrier() {
    // The level of water which falls from the block above.
    let falling = Block::WATER
        .default_state()
        .set(properties::LEVEL, 8)
        .unwrap();
    for (item, wet) in [("minecraft:conduit", true), ("minecraft:barrier", false)] {
        let (mut game, id) = holding(item, &[]);
        game.chunks.change_block(CELL, falling, UPDATE_KNOWN_SHAPE);
        click(&mut game, id, UNDER, false);
        let logged = state(&game, CELL).get(properties::WATERLOGGED);
        assert_eq!(logged, Some(wet), "{item}");
    }
}

#[test]
fn a_dried_ghast_cries_as_it_is_placed_in_air_or_in_water() {
    for (water, event) in [
        (false, SoundEvent::BLOCK_DRIED_GHAST_PLACE),
        (true, SoundEvent::BLOCK_DRIED_GHAST_PLACE_IN_WATER),
    ] {
        let (mut game, id) = holding("minecraft:dried_ghast", &[]);
        if water {
            let source = Block::WATER.default_state();
            game.chunks.change_block(CELL, source, UPDATE_KNOWN_SHAPE);
        }
        packets(&mut game, id);
        click(&mut game, id, UNDER, false);
        let sounds: Vec<_> = packets(&mut game, id)
            .into_iter()
            .filter_map(|packet| match packet {
                Clientbound::Sound(sound) => {
                    Some((sound.sound.registered(), sound.volume, sound.pitch))
                }
                _ => None,
            })
            .collect();
        // The one placing hears its cry, and makes the sound of the block itself.
        assert_eq!(sounds, [(Some(i32::from(event.id())), 1.0, 1.0)], "{water}");
    }
}

#[test]
fn hanging_moss_holds_under_more_of_itself_and_under_leaves() {
    for above in [Block::PALE_HANGING_MOSS, Block::OAK_LEAVES] {
        let hung = [2, Y + 2, 0];
        let (mut game, id) = holding("minecraft:pale_hanging_moss", &[]);
        set(&mut game, [2, Y + 3, 0], Block::STONE.default_state());
        game.chunks
            .change_block(hung, above.default_state(), UPDATE_KNOWN_SHAPE);
        click_face(&mut game, id, hung, Direction::Down);
        assert_eq!(
            block_at(&game, ABOVE),
            Block::PALE_HANGING_MOSS,
            "{above:?}"
        );
    }
}

/// A layer of snow has a whole face below, and nothing to collide with.
#[test]
fn hanging_moss_holds_under_a_face_which_only_its_outline_has() {
    let wall = [2, Y + 1, 1];
    let (mut game, id) = holding("minecraft:pale_hanging_moss", &[(wall, Block::STONE)]);
    let snow = Block::SNOW.default_state();
    game.chunks
        .change_block([2, Y + 2, 0], snow, UPDATE_KNOWN_SHAPE);
    click_face(&mut game, id, wall, Direction::North);
    assert_eq!(block_at(&game, ABOVE), Block::PALE_HANGING_MOSS);
}

#[test]
fn a_spore_blossom_does_not_hang_in_water() {
    let hung = [2, Y + 1, 0];
    let (mut game, id) = holding("minecraft:spore_blossom", &[(hung, Block::STONE)]);
    let source = Block::WATER.default_state();
    game.chunks.change_block(CELL, source, UPDATE_KNOWN_SHAPE);
    click_face(&mut game, id, hung, Direction::Down);
    assert_eq!(block_at(&game, CELL), Block::WATER);
}

#[test]
fn snow_put_against_the_side_of_snow_goes_beside_it() {
    let (mut game, id) = holding("minecraft:snow", &[]);
    click(&mut game, id, UNDER, false);
    click_face(&mut game, id, CELL, Direction::North);
    assert_eq!(state(&game, CELL).get(properties::LAYERS), Some(1));
    assert_eq!(block_at(&game, [2, Y, -1]), Block::SNOW);
}

#[test]
fn a_jukebox_listens_only_to_the_containers_of_its_tag() {
    for (above, playlist) in [(Block::TRAPPED_CHEST, true), (Block::FURNACE, false)] {
        let (mut game, id) = holding("minecraft:jukebox", &[]);
        game.chunks
            .change_block(ABOVE, above.default_state(), UPDATE_KNOWN_SHAPE);
        click(&mut game, id, UNDER, false);
        let mode = state(&game, CELL).get(properties::PLAYLIST_MODE);
        assert_eq!(mode, Some(playlist), "{above:?}");
    }
}

#[test]
fn a_skull_on_a_wall_needs_a_wall_and_knows_it_is_powered() {
    let wall = [2, Y, 1];
    let power = [1, Y, 0];
    for (powered, edits) in [
        (false, vec![(wall, Block::STONE)]),
        (
            true,
            vec![(wall, Block::STONE), (power, Block::REDSTONE_BLOCK)],
        ),
    ] {
        let (mut game, id) = holding("minecraft:skeleton_skull", &edits);
        click_face(&mut game, id, wall, Direction::North);
        let placed = state(&game, CELL);
        assert_eq!(placed.block(), Block::SKELETON_WALL_SKULL);
        assert_eq!(placed.get(properties::POWERED), Some(powered));
    }
}

/// A jukebox with its disc and a campfire before something it cooks keep the click.
#[test]
fn a_jukebox_and_a_campfire_keep_the_clicks_they_take() {
    let jukebox = Block::JUKEBOX.default_state();
    let full = jukebox.set(properties::HAS_RECORD, true).unwrap();
    let campfire = Block::CAMPFIRE.default_state();
    // What goes: what is laid on the campfire counts too, but nothing is placed against it.
    for (clicked, item, used, placed) in [
        (jukebox, "minecraft:stone", 1, true),
        (full, "minecraft:stone", 0, false),
        (campfire, "minecraft:stone", 1, true),
        (campfire, "minecraft:potato", 1, false),
        (campfire, "minecraft:kelp", 1, false),
    ] {
        let (mut game, id) = holding(item, &[]);
        game.chunks.change_block(CELL, clicked, UPDATE_KNOWN_SHAPE);
        click(&mut game, id, CELL, false);
        let case = format!("{item} on {:?}", clicked.block());
        assert_eq!(20 - held(&game, id, 0), used, "{case}");
        assert_eq!(!state(&game, ABOVE).air(), placed, "{case}");
    }
}

#[test]
fn an_end_rod_turns_only_away_from_a_rod_which_points_at_it() {
    let facing = |block: Block, towards: &str| {
        let state = block.default_state();
        state.with_property("facing", towards).unwrap()
    };
    for (behind, turned) in [
        (facing(Block::END_ROD, "up"), "down"),
        (facing(Block::END_ROD, "east"), "up"),
        (facing(Block::DISPENSER, "up"), "up"),
    ] {
        let (mut game, id) = holding("minecraft:end_rod", &[]);
        game.chunks.change_block(UNDER, behind, UPDATE_KNOWN_SHAPE);
        // Built on by sneaking, where the block behind answers a click.
        game.players
            .get_mut(&id)
            .unwrap()
            .body
            .data
            .set_flag(SHIFT, true);
        click(&mut game, id, UNDER, false);
        let placed = state(&game, CELL);
        assert_eq!(placed, facing(Block::END_ROD, turned), "{behind:?}");
    }
}

#[test]
fn a_skull_on_the_floor_knows_it_is_powered() {
    let power = ([1, Y, 0], Block::REDSTONE_BLOCK);
    for (powered, edits) in [(false, vec![]), (true, vec![power])] {
        let (mut game, id) = holding("minecraft:skeleton_skull", &edits);
        click(&mut game, id, UNDER, false);
        let placed = state(&game, CELL).get(properties::POWERED);
        assert_eq!(placed, Some(powered));
    }
}

/// What a campfire cooks stays with it: nothing is tried against it, so nothing is said even
/// where nothing can be built.
#[test]
fn a_campfire_keeps_what_it_cooks_under_the_limit_of_the_world() {
    let top = [1, 319, 0];
    for (item, told) in [
        ("minecraft:stone", true),
        ("minecraft:potato", false),
        ("minecraft:kelp", false),
    ] {
        let (mut game, id) = holding(item, &[(top, Block::CAMPFIRE)]);
        game.players.get_mut(&id).unwrap().place([0.5, 318.0, 0.5]);
        game.take_out(id);
        click(&mut game, id, top, false);
        let messages = packets(&mut game, id)
            .iter()
            .filter(|p| matches!(p, Clientbound::SystemChat(_)))
            .count();
        assert_eq!(messages > 0, told, "{item}");
    }
}

/// Powder is concrete already when water is where it goes, or beside; it stays powder on water.
#[test]
fn powder_placed_in_or_beside_water_is_concrete() {
    let item = "white_concrete_powder";
    let north = [CELL[0], CELL[1], CELL[2] - 1];
    for (water, placed) in [
        (CELL, Block::WHITE_CONCRETE),
        (north, Block::WHITE_CONCRETE),
        (ABOVE, Block::WHITE_CONCRETE),
    ] {
        let (mut game, id) = holding(item, &[(water, Block::WATER)]);
        click(&mut game, id, UNDER, false);
        assert_eq!(block_at(&game, CELL), placed, "water at {water:?}");
    }
    // On water, against the block beside: powder still.
    let beside = [CELL[0] + 1, CELL[1], CELL[2]];
    let edits = [(UNDER, Block::WATER), (beside, Block::STONE)];
    let (mut game, id) = holding(item, &edits);
    click_face(&mut game, id, beside, Direction::West);
    assert_eq!(block_at(&game, CELL), Block::WHITE_CONCRETE_POWDER);
}

/// A player with nothing in hand.
fn empty_handed(mode: GameType) -> (Game, i32) {
    let (mut game, id) = builder(mode, "minecraft:stick", &[]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[0] = Slot::Empty;
    (game, id)
}

/// Clicks `at` on its side, `height` blocks above its floor.
fn touch(game: &mut Game, id: i32, [x, y, z]: [i32; 3], height: f32, offhand: bool) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Direction::West,
        cursor: [0.0, height, 0.5],
        sequence: 1,
        offhand,
    };
    game.input(id, input).unwrap();
}

fn lit_block(block: Block) -> BlockState {
    block.default_state().set(properties::LIT, true).unwrap()
}

#[test]
fn an_empty_hand_puts_a_candle_out() {
    let sound = i32::from(SoundEvent::BLOCK_CANDLE_EXTINGUISH.id());
    for (block, height, offhand, out) in [
        (Block::CANDLE, 0.1, false, true),
        (Block::RED_CANDLE, 0.1, true, true),
        (Block::CANDLE_CAKE, 0.6, false, true),
        // The cake's half.
        (Block::CANDLE_CAKE, 0.5, false, false),
    ] {
        // The off hand is asked once the main one has passed, a stick in it here.
        let (mut game, id) = match offhand {
            true => builder(GameType::Survival, "minecraft:stick", &[]),
            false => empty_handed(GameType::Survival),
        };
        set(&mut game, CELL, lit_block(block));
        packets(&mut game, id);
        touch(&mut game, id, CELL, height, offhand);
        let lit = state(&game, CELL).get(properties::LIT);
        assert_eq!(lit, Some(!out), "{block:?} {height}");
        let heard = packets(&mut game, id)
            .into_iter()
            .any(|packet| match packet {
                Clientbound::Sound(said) => said.sound.registered() == Some(sound),
                _ => false,
            });
        assert_eq!(heard, out, "{block:?} {height}");
    }
}

#[test]
fn a_full_hand_an_adventurer_a_spectator_and_a_sneaker_leave_a_candle_lit() {
    for (mode, item, sneaking, lit) in [
        (GameType::Survival, "minecraft:stick", false, true),
        (GameType::Adventure, "", false, true),
        (GameType::Spectator, "", false, true),
        // Sneaking with nothing in either hand still clicks the block.
        (GameType::Survival, "", true, false),
    ] {
        let (mut game, id) = match item {
            "" => empty_handed(mode),
            _ => builder(mode, item, &[]),
        };
        set(&mut game, CELL, lit_block(Block::CANDLE));
        if sneaking {
            let playing = game.players.get_mut(&id).unwrap();
            playing.body.data.set_flag(SHIFT, true);
        }
        touch(&mut game, id, CELL, 0.1, false);
        let now = state(&game, CELL).get(properties::LIT);
        assert_eq!(now, Some(lit), "{mode:?} {item} {sneaking}");
    }
}
