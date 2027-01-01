use blazerod_data::{Block, BlockState, EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::block::Direction;
use crate::game::explosion::{Interaction, Source};
use crate::game::movement::tests::{FLOOR, packets};
use crate::game::place::tests::{builder, click_face, give};
use crate::game::{Game, Input, SHIFT};
use crate::hanging::Frame;
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
/// A block in the air beside the player, free on all its sides.
const WALL: [i32; 3] = [2, Y + 1, 2];
/// The cell west of it.
const BESIDE: [i32; 3] = [1, Y + 1, 2];

fn set(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, UPDATE_ALL);
}

/// A player with 3 of `item` beside a block of stone.
fn beside(mode: GameType, item: &str) -> (Game, i32) {
    let (mut game, id) = builder(mode, item, &[]);
    set(&mut game, WALL, Block::STONE.default_state());
    packets(&mut game, id);
    (game, id)
}

/// The only frame there is.
fn frame(game: &Game) -> &Frame {
    let frames = game.frames();
    assert_eq!(frames.len(), 1);
    frames.iter().next().unwrap()
}

/// Hung on the west of the stone, with the player then holding 3 of `item`.
fn hung(mode: GameType, item: &str) -> (Game, i32, i32) {
    let (mut game, id) = beside(mode, "minecraft:item_frame");
    click_face(&mut game, id, WALL, Face::West);
    let target = frame(&game).id;
    let slot = i8::try_from(game.players[&id].player.selected_slot).unwrap();
    give(&mut game, id, slot, item, 3, Vec::new());
    packets(&mut game, id);
    (game, id, target)
}

fn use_it(game: &mut Game, id: i32, target: i32) {
    let input = Input::Interact {
        target,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(id, input).unwrap();
}

fn punch(game: &mut Game, id: i32, target: i32) {
    game.input(id, Input::Attack(target)).unwrap();
}

fn selected(game: &Game, id: i32) -> i32 {
    let player = &game.players[&id].player;
    match &player.inventory().slots[usize::from(player.selected_slot)] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn lying(game: &Game) -> Vec<(Item, i32)> {
    let items = game.items();
    items
        .iter()
        .map(|i| (i.stack.kind.item, i.stack.count))
        .collect()
}

fn heard(packets: &[Clientbound]) -> Vec<i32> {
    let sound = |packet: &Clientbound| match packet {
        Clientbound::Sound(sound) => sound.sound.registered(),
        _ => None,
    };
    packets.iter().filter_map(sound).collect()
}

fn sound(event: SoundEvent) -> i32 {
    event.id().into()
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

#[test]
fn a_frame_hangs_on_each_face_and_is_announced_by_its_cell() {
    for (face, facing, block) in [
        (Face::West, Direction::West, BESIDE),
        (Face::East, Direction::East, [3, Y + 1, 2]),
        (Face::North, Direction::North, [2, Y + 1, 1]),
        (Face::South, Direction::South, [2, Y + 1, 3]),
        (Face::Up, Direction::Up, [2, Y + 2, 2]),
        (Face::Down, Direction::Down, [2, Y, 2]),
    ] {
        let (mut game, id) = beside(GameType::Survival, "minecraft:item_frame");
        click_face(&mut game, id, WALL, face);
        let hung = frame(&game);
        assert_eq!((hung.block, hung.facing, hung.glow), (block, facing, false));
        assert_eq!(selected(&game, id), 2);
        game.tick();
        let told = packets(&mut game, id);
        assert!(heard(&told).contains(&sound(SoundEvent::ENTITY_ITEM_FRAME_PLACE)));
        let add = told.iter().find_map(|packet| match packet {
            Clientbound::AddEntity(add) => Some(add),
            _ => None,
        });
        let add = add.expect("announced");
        assert_eq!(add.kind.0, EntityType::ITEM_FRAME);
        let at = [add.position.x, add.position.y, add.position.z];
        assert_eq!(at, block.map(f64::from), "{face:?}");
        assert_eq!(add.data.0, facing as i32);
        let data = told.iter().find_map(|packet| match packet {
            Clientbound::SetEntityData(data) => Some(data.values.clone()),
            _ => None,
        });
        assert!(
            data.expect("data")
                .contains(&(8, EntityValue::Direction(facing as i32)))
        );
    }
}

#[test]
fn a_frame_wants_something_solid_behind_it_or_a_diode_beside_it() {
    for (behind, face, hangs) in [
        (Block::POPPY, Face::West, false),
        (Block::GLASS, Face::West, true),
        (Block::REPEATER, Face::West, true),
        (Block::COMPARATOR, Face::West, true),
        (Block::REPEATER, Face::Up, false),
    ] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:item_frame", &[]);
        set(&mut game, [2, Y, 2], Block::STONE.default_state());
        game.chunks.change_block(
            WALL,
            behind.default_state(),
            crate::world_change::UPDATE_KNOWN_SHAPE,
        );
        // A repeater or a comparator takes the click of who does not sneak.
        let playing = game.players.get_mut(&id).unwrap();
        playing.body.data.set_flag(SHIFT, true);
        click_face(&mut game, id, WALL, face);
        assert_eq!(
            game.frames().len(),
            usize::from(hangs),
            "{behind:?} {face:?}"
        );
        assert_eq!(selected(&game, id), 3 - i32::from(hangs));
    }
}

#[test]
fn a_frame_does_not_hang_in_a_block_nor_on_another_frame_of_its_way() {
    let (mut game, id) = beside(GameType::Survival, "minecraft:item_frame");
    set(&mut game, BESIDE, Block::STONE.default_state());
    click_face(&mut game, id, WALL, Face::West);
    assert_eq!(game.frames().len(), 0);
    set(&mut game, BESIDE, Block::AIR.default_state());
    click_face(&mut game, id, WALL, Face::West);
    click_face(&mut game, id, WALL, Face::West);
    assert_eq!(game.frames().len(), 1);
    assert_eq!(selected(&game, id), 2);
    // In the same cell, on the block under it: another way.
    set(&mut game, [1, Y, 2], Block::STONE.default_state());
    click_face(&mut game, id, [1, Y, 2], Face::Up);
    assert_eq!(game.frames().len(), 2);
}

#[test]
fn a_creative_player_keeps_the_frame_and_a_glow_one_is_its_own_kind() {
    let (mut game, id) = beside(GameType::Creative, "minecraft:glow_item_frame");
    click_face(&mut game, id, WALL, Face::West);
    assert!(frame(&game).glow);
    assert_eq!(frame(&game).kind(), EntityType::GLOW_ITEM_FRAME);
    assert_eq!(selected(&game, id), 3);
    let placed = sound(SoundEvent::ENTITY_GLOW_ITEM_FRAME_PLACE);
    assert!(heard(&packets(&mut game, id)).contains(&placed));
}

#[test]
fn an_item_goes_in_and_each_click_turns_it_an_eighth() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    let held = frame(&game).item.as_ref().expect("shown");
    assert_eq!((held.kind.item, held.count), (Item::APPLE, 1));
    assert_eq!(selected(&game, id), 2);
    let added = sound(SoundEvent::ENTITY_ITEM_FRAME_ADD_ITEM);
    assert!(heard(&packets(&mut game, id)).contains(&added));
    for turn in [1, 2, 3, 4, 5, 6, 7, 0, 1] {
        use_it(&mut game, id, target);
        assert_eq!(frame(&game).rotation, turn);
    }
    assert_eq!(selected(&game, id), 2);
    let turned = sound(SoundEvent::ENTITY_ITEM_FRAME_ROTATE_ITEM);
    assert!(heard(&packets(&mut game, id)).contains(&turned));
    game.tick();
    let told = packets(&mut game, id).into_iter().find_map(|p| match p {
        Clientbound::SetEntityData(data) if data.entity_id == target => Some(data.values),
        _ => None,
    });
    assert!(told.expect("told").contains(&(10, EntityValue::Int(1))));
}

#[test]
fn an_empty_hand_does_nothing_to_an_empty_frame_and_a_creative_one_keeps_its_item() {
    let (mut game, id, target) = hung(GameType::Creative, "minecraft:apple");
    use_it(&mut game, id, target);
    assert!(frame(&game).item.is_some());
    assert_eq!(selected(&game, id), 3);
    let (mut game, id) = beside(GameType::Survival, "minecraft:item_frame");
    click_face(&mut game, id, WALL, Face::West);
    let target = frame(&game).id;
    let mut inventory = game.players[&id].player.inventory();
    inventory.slots[usize::from(game.players[&id].player.selected_slot)] = Slot::Empty;
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = inventory;
    use_it(&mut game, id, target);
    assert!(frame(&game).item.is_none());
}

#[test]
fn a_blow_takes_out_the_item_and_the_next_the_frame() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    packets(&mut game, id);
    punch(&mut game, id, target);
    assert_eq!(lying(&game), [(Item::APPLE, 1)]);
    assert!(frame(&game).item.is_none());
    let removed = sound(SoundEvent::ENTITY_ITEM_FRAME_REMOVE_ITEM);
    assert!(heard(&packets(&mut game, id)).contains(&removed));
    // Out from the wall by 0.15 from the middle of the frame, to be taken in half a second.
    let out = game.items().iter().next().unwrap();
    assert_eq!(out.pickup_delay, 10);
    assert!(
        (out.position[0] - (1.96875 - 0.15)).abs() < 1.0e-6,
        "{:?}",
        out.position
    );
    punch(&mut game, id, target);
    assert_eq!(game.frames().len(), 0);
    assert_eq!(lying(&game), [(Item::APPLE, 1), (Item::ITEM_FRAME, 1)]);
    let broke = sound(SoundEvent::ENTITY_ITEM_FRAME_BREAK);
    assert!(heard(&packets(&mut game, id)).contains(&broke));
}

#[test]
fn a_creative_blow_gives_nothing_and_no_chance_gives_no_item() {
    let (mut game, id, target) = hung(GameType::Creative, "minecraft:apple");
    use_it(&mut game, id, target);
    punch(&mut game, id, target);
    punch(&mut game, id, target);
    assert_eq!(game.frames().len(), 0);
    assert!(lying(&game).is_empty());

    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    game.entities
        .store
        .get_mut::<Frame>(target)
        .unwrap()
        .drop_chance = 0.0;
    punch(&mut game, id, target);
    assert!(lying(&game).is_empty());
    assert!(frame(&game).item.is_none());
}

#[test]
fn the_rule_entity_drops_keeps_everything_back() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    game.game_rules.values.entity_drops = false;
    punch(&mut game, id, target);
    punch(&mut game, id, target);
    assert_eq!(game.frames().len(), 0);
    assert!(lying(&game).is_empty());
}

#[test]
fn a_frame_comes_down_with_what_holds_it_at_its_next_look() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    set(&mut game, WALL, Block::AIR.default_state());
    ticks(&mut game, 100);
    assert_eq!(game.frames().len(), 1);
    ticks(&mut game, 1);
    assert_eq!(game.frames().len(), 0);
    let mut fell = lying(&game);
    fell.sort_by_key(|stack| stack.0 == Item::ITEM_FRAME);
    assert_eq!(fell, [(Item::APPLE, 1), (Item::ITEM_FRAME, 1)]);
}

#[test]
fn a_fixed_frame_yields_to_a_creative_blow_alone() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    game.entities.store.get_mut::<Frame>(target).unwrap().fixed = true;
    punch(&mut game, id, target);
    use_it(&mut game, id, target);
    set(&mut game, WALL, Block::AIR.default_state());
    ticks(&mut game, 110);
    game.explode([1.5, f64::from(Y) + 1.5, 2.5], 3.0, Interaction::None);
    assert_eq!(frame(&game).rotation, 0);
    assert!(frame(&game).item.is_some());
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .abilities
        .instabuild = true;
    punch(&mut game, id, target);
    assert_eq!(game.frames().len(), 0);
    assert!(lying(&game).is_empty());
}

#[test]
fn a_blast_takes_down_the_frame_with_its_item() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    game.explode([0.5, f64::from(Y) + 1.5, 2.5], 3.0, Interaction::None);
    assert_eq!(game.frames().len(), 0);
    let mut fell = lying(&game);
    fell.sort_by_key(|stack| stack.0 == Item::ITEM_FRAME);
    assert_eq!(fell, [(Item::APPLE, 1), (Item::ITEM_FRAME, 1)]);
}

#[test]
fn a_spectator_leaves_a_frame_alone() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    use_it(&mut game, id, target);
    punch(&mut game, id, target);
    assert!(frame(&game).item.is_none());
}

#[test]
fn a_frame_is_read_back_as_it_was_written() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    use_it(&mut game, id, target);
    let hung = game.entities.store.get_mut::<Frame>(target).unwrap();
    (hung.drop_chance, hung.invisible, hung.fixed) = (0.5, true, true);
    let saved = hung.save();
    let read = Frame::load(9, &saved, 1).expect("a frame");
    assert_eq!((read.block, read.facing), (BESIDE, Direction::West));
    assert_eq!((read.rotation, read.drop_chance), (1, 0.5));
    assert!(read.invisible && read.fixed && !read.glow);
    let told = crate::game::frames::data(&read);
    assert_eq!(told.first(), Some(&(0, EntityValue::Byte(0x20))));
    assert_eq!(read.uuid, hung.uuid);
    assert_eq!(read.item.as_ref().map(|s| s.kind.item), Some(Item::APPLE));
    assert_eq!(read.save(), saved);
    // Emptied, it is written without the item it was read with.
    let mut emptied = read;
    emptied.item = None;
    assert!(emptied.save().get("Item").is_none());

    // A cell sixteen blocks off is not believed: it hangs where it is.
    let mut far = saved.clone();
    for (said, cell) in [(17, 1), (16, 16)] {
        far.insert("block_pos", Tag::IntArray(vec![said, Y + 1, 2]));
        let read = Frame::load(9, &far, 1).expect("a frame");
        assert_eq!(read.block, [cell, Y + 1, 2], "{said}");
    }
    let mut turned = saved;
    turned.insert("ItemRotation", Tag::Byte(9));
    turned.insert("Facing", Tag::Byte(8));
    let read = Frame::load(9, &turned, 1).expect("a frame");
    assert_eq!((read.rotation, read.facing), (1, Direction::North));
}

#[test]
fn what_a_frame_shows_is_one_of_it() {
    let mut frame = Frame::new(50, 7, false, BESIDE, Direction::West);
    frame.item = Some(Stack::plain(Item::APPLE, 5));
    let read = Frame::load(1, &frame.save(), 1).expect("a frame");
    assert_eq!(read.item.map(|stack| stack.count), Some(1));
}

#[test]
fn a_blast_which_touches_no_block_spares_frames_without_mob_griefing() {
    for (griefing, interaction, left) in [
        (false, Interaction::Mob, 1),
        (false, Interaction::None, 1),
        (false, Interaction::Block, 0),
        (false, Interaction::Tnt, 0),
        (true, Interaction::None, 0),
    ] {
        let (mut game, _, _) = hung(GameType::Survival, "minecraft:stick");
        game.game_rules.values.mob_griefing = griefing;
        let at = [0.5, f64::from(Y) + 1.5, 2.5];
        game.explode(at, 3.0, interaction);
        assert_eq!(game.frames().len(), left, "{griefing} {interaction:?}");
    }
}

/// Neither a click nor a blow does a thing to the frame.
fn left_alone(game: &mut Game, id: i32, target: i32) {
    use_it(game, id, target);
    assert!(frame(game).item.is_none());
    punch(game, id, target);
    assert_eq!(game.frames().len(), 1);
}

#[test]
fn a_frame_out_of_reach_is_left_alone() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    game.players.get_mut(&id).unwrap().player.position[0] -= 9.0;
    left_alone(&mut game, id, target);
}

#[test]
fn nothing_is_hung_or_touched_past_the_world_border() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    game.run_console("worldborder set 2", true);
    left_alone(&mut game, id, target);

    let (mut game, id) = beside(GameType::Survival, "minecraft:item_frame");
    game.run_console("worldborder set 2", true);
    click_face(&mut game, id, WALL, Face::West);
    assert_eq!(game.frames().len(), 0);
    assert_eq!(selected(&game, id), 3);
}

#[test]
fn the_eighth_turn_brings_it_back_upright() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    for _ in 0..8 {
        use_it(&mut game, id, target);
    }
    assert_eq!(frame(&game).rotation, 7);
    use_it(&mut game, id, target);
    assert_eq!(frame(&game).rotation, 0);
}

#[test]
fn an_invulnerable_frame_stays_through_a_blast() {
    let (mut game, _, target) = hung(GameType::Survival, "minecraft:apple");
    let mut saved = frame(&game).save();
    saved.insert("Invulnerable", Tag::Byte(1));
    let read = Frame::load(target, &saved, 1).expect("a frame");
    *game.entities.store.get_mut::<Frame>(target).unwrap() = read;
    game.explode([0.5, f64::from(Y) + 1.5, 2.5], 3.0, Interaction::Block);
    assert_eq!(game.frames().len(), 1);
}

#[test]
fn what_falls_from_under_a_block_starts_lower() {
    let (mut game, id) = beside(GameType::Survival, "minecraft:item_frame");
    click_face(&mut game, id, WALL, Face::Down);
    let target = frame(&game).id;
    punch(&mut game, id, target);
    let out = game.items().iter().next().expect("the frame").position;
    assert!(
        (out[1] - (f64::from(Y) + 0.71875)).abs() < 1.0e-6,
        "{out:?}"
    );
}

#[test]
fn a_piston_which_moves_a_block_into_a_frame_takes_it_down() {
    let (mut game, _, _) = hung(GameType::Survival, "minecraft:apple");
    let piston = Block::PISTON.default_state();
    let piston = piston.with_property("facing", "west").expect("a facing");
    set(&mut game, [3, Y + 1, 2], piston);
    set(
        &mut game,
        [3, Y + 2, 2],
        Block::REDSTONE_BLOCK.default_state(),
    );
    ticks(&mut game, 5);
    assert_eq!(game.frames().len(), 0);
    assert_eq!(lying(&game), [(Item::ITEM_FRAME, 1)]);
}

#[test]
fn a_frame_is_not_hung_past_the_border_from_a_block_inside_it() {
    let (mut game, id) = beside(GameType::Survival, "minecraft:item_frame");
    set(&mut game, [1, Y + 1, 1], Block::STONE.default_state());
    game.run_console("worldborder set 4", true);
    click_face(&mut game, id, [1, Y + 1, 1], Face::East);
    assert_eq!(game.frames().len(), 0);
    assert_eq!(selected(&game, id), 3);
}

#[test]
fn a_frame_is_not_hung_under_the_world() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:item_frame", &[]);
    set(&mut game, [1, -64, 0], Block::STONE.default_state());
    game.players.get_mut(&id).unwrap().player.position = [0.5, -65.0, 0.5];
    click_face(&mut game, id, [1, -64, 0], Face::Down);
    assert_eq!(game.frames().len(), 0);
    assert_eq!(selected(&game, id), 3);
}

#[test]
fn an_invulnerable_frame_yields_to_a_creative_blow_alone() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    use_it(&mut game, id, target);
    let mut saved = frame(&game).save();
    saved.insert("Invulnerable", Tag::Byte(1));
    let read = Frame::load(target, &saved, 1).expect("a frame");
    *game.entities.store.get_mut::<Frame>(target).unwrap() = read;
    punch(&mut game, id, target);
    assert!(frame(&game).item.is_some());
    assert!(lying(&game).is_empty());
    let abilities = &mut game.players.get_mut(&id).unwrap().player.abilities;
    abilities.instabuild = true;
    punch(&mut game, id, target);
    punch(&mut game, id, target);
    assert_eq!(game.frames().len(), 0);
}

#[test]
fn a_teleported_frame_goes_whole_and_falls_where_nothing_holds_it() {
    let (mut game, id, target) = hung(GameType::Survival, "minecraft:apple");
    game.tick();
    packets(&mut game, id);
    // Within the section: those near are told of the new cell.
    game.run_console("tp @e[type=item_frame] 3.5 -58.2 5.5", true);
    game.tick();
    let told = packets(&mut game, id);
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::SetEntityData(data) if data.entity_id == target)));
    let moved = frame(&game);
    assert_eq!((moved.block, moved.facing), ([3, -59, 5], Direction::West));
    assert_eq!(moved.position, [3.96875, -58.875, 5.5]);
    ticks(&mut game, 101);
    assert_eq!(game.frames().len(), 0);
}

#[test]
fn a_creature_s_blast_spares_frames_without_mob_griefing() {
    for (griefing, left) in [(false, 1), (true, 0)] {
        let (mut game, _, _) = hung(GameType::Survival, "minecraft:apple");
        game.game_rules.values.mob_griefing = griefing;
        let source = Source {
            creature: true,
            ..Source::default()
        };
        let at = [0.5, f64::from(Y) + 1.5, 2.5];
        game.explode_from(at, 3.0, Interaction::Tnt, &source);
        assert_eq!(game.frames().len(), left, "{griefing}");
    }
}

#[test]
fn the_blast_of_a_creative_player_goes_through_and_gives_nothing() {
    let (mut game, id, target) = hung(GameType::Creative, "minecraft:apple");
    use_it(&mut game, id, target);
    let mut saved = frame(&game).save();
    saved.insert("Invulnerable", Tag::Byte(1));
    let read = Frame::load(target, &saved, 1).expect("a frame");
    *game.entities.store.get_mut::<Frame>(target).unwrap() = read;
    let source = Source {
        owner: Some(id),
        ..Source::default()
    };
    let at = [0.5, f64::from(Y) + 1.5, 2.5];
    game.explode_from(at, 3.0, Interaction::Tnt, &source);
    assert_eq!(game.frames().len(), 0);
    // The stone falls all the same.
    let of_the_frame = |fell: &(Item, i32)| [Item::APPLE, Item::ITEM_FRAME].contains(&fell.0);
    assert!(!lying(&game).iter().any(of_the_frame));

    let (mut game, _, target) = hung(GameType::Creative, "minecraft:apple");
    game.entities.store.get_mut::<Frame>(target).unwrap().fixed = true;
    game.explode_from(at, 3.0, Interaction::Tnt, &source);
    assert_eq!(game.frames().len(), 0);
}

#[test]
fn a_frame_is_summoned_where_the_command_says() {
    let (mut game, _) = beside(GameType::Survival, "minecraft:stick");
    let line = "summon item_frame 1.5 -58 2.5 {Facing:4b,Fixed:1b}";
    game.run_console(line, true);
    let summoned = frame(&game);
    assert_eq!(summoned.facing, Direction::West);
    assert!(summoned.fixed);
    assert_eq!(summoned.block, [1, -58, 2]);
}
