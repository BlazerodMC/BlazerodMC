use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, Item, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::entity::Hand;
use blazerod_protocol::play::serverbound::Direction;

use super::*;
use crate::game::movement::tests::{FLOOR, arrive, packets, world, world_of};
use crate::game::{Input, Out};
use crate::inventory::{Inventory, Stack};
use crate::world_change::UPDATE_KNOWN_SHAPE;

const Y: i32 = FLOOR as i32;

fn compound(entries: Vec<(&str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

/// Puts `count` of `item` in the inventory slot `slot` of the player, with these components.
pub(in crate::game) fn give(
    game: &mut Game,
    id: i32,
    slot: i8,
    item: &str,
    count: i32,
    components: Vec<(&str, Tag)>,
) {
    let entry = compound(vec![
        ("Slot", Tag::Byte(0)),
        ("id", Tag::String(item.into())),
        ("count", Tag::Int(count)),
        ("components", Tag::Compound(compound(components))),
    ]);
    let file = compound(vec![("Inventory", Tag::List(vec![Tag::Compound(entry)]))]);
    let read = Inventory::read(&file).slots[0].clone();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot as usize] = read;
}

pub(super) fn held(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

/// A player with 3 of `item` in hand, in a flat world with these blocks.
pub(in crate::game) fn builder(
    mode: GameType,
    item: &str,
    edits: &[([i32; 3], Block)],
) -> (Game, i32) {
    let (mut game, id) = world(mode, edits);
    give(&mut game, id, 0, item, 3, Vec::new());
    (game, id)
}

pub(in crate::game) fn click(game: &mut Game, id: i32, [x, y, z]: [i32; 3], offhand: bool) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand,
    };
    game.input(id, input).unwrap();
}

pub(in crate::game) fn block_at(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).unwrap().block()
}

/// The floor under the cell the tests place in.
const UNDER: [i32; 3] = [2, Y - 1, 0];
const CELL: [i32; 3] = [2, Y, 0];

/// What `id` is told of blocks, sounds, slots and messages, in order.
fn told(game: &mut Game, id: i32) -> Vec<&'static str> {
    let name = |packet: Clientbound| match packet {
        Clientbound::BlockUpdate(_) => Some("block"),
        Clientbound::SectionBlocksUpdate(_) => Some("blocks"),
        Clientbound::BlockChangedAck(_) => Some("ack"),
        Clientbound::Sound(_) => Some("sound"),
        Clientbound::ContainerSetContent(_) | Clientbound::ContainerSetSlot(_) => Some("inventory"),
        Clientbound::SystemChat(chat) => chat.overlay.then_some("overlay"),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(name).collect()
}

#[test]
fn a_placed_block_is_counted_told_and_heard_by_the_others() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    game.take_out(id);
    game.take_out(other);
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::STONE);
    assert_eq!(held(&game, id, 0), 2);
    let heard = game.take_out(other);
    let sounds: Vec<_> = heard
        .iter()
        .filter_map(|out| match out {
            Out::Packet(body) | Out::Signed(body, _) => match Clientbound::decode(body) {
                Ok(Clientbound::Sound(sound)) => Some(sound),
                _ => None,
            },
            Out::Chunk(_) => None,
        })
        .collect();
    let stone = Block::STONE.place_sound().unwrap();
    let [sound] = &sounds[..] else {
        panic!("one sound, not {sounds:?}");
    };
    assert_eq!(sound.sound.registered(), Some(stone.event));
    assert_eq!(sound.source, VarInt(4));
    assert_eq!((sound.x, sound.y, sound.z), (20, Y * 8 + 4, 4));
    assert_eq!((sound.volume, sound.pitch), (1.0, 0.8));
    game.tick();
    // The change, the inventory since the client counted on its own, the two clicked positions,
    // then the acknowledgment.
    assert_eq!(
        told(&mut game, id),
        ["block", "inventory", "block", "block", "ack"]
    );
    assert_eq!(told(&mut game, other), ["block"]);
    let chunk = game
        .chunks
        .get(super::super::prediction::chunk_of(BlockPos {
            x: 2,
            y: Y,
            z: 0,
        }));
    assert!(chunk.unwrap().is_unsaved());
}

#[test]
fn creative_keeps_the_stack_and_the_last_item_empties_the_slot() {
    let (mut game, id) = builder(GameType::Creative, "minecraft:stone", &[]);
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::STONE);
    assert_eq!(held(&game, id, 0), 3);
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, 40, "minecraft:stone", 1, Vec::new());
    click(&mut game, id, UNDER, true);
    assert_eq!(block_at(&game, CELL), Block::STONE);
    assert_eq!(game.players[&id].player.inventory().slots[40], Slot::Empty);
}

/// Clicks `clicked` and checks that nothing is placed in `cell` nor taken from the hand.
fn refused(game: &mut Game, id: i32, clicked: [i32; 3], cell: [i32; 3]) {
    let before = block_at(game, cell);
    let count = held(game, id, 0);
    click(game, id, clicked, false);
    assert_eq!(block_at(game, cell), before);
    assert_eq!(held(game, id, 0), count);
    game.tick();
    let mut told = told(game, id);
    told.retain(|&name| name != "inventory" && name != "overlay");
    assert_eq!(told[..3], ["block", "block", "ack"], "{told:?}");
}

#[test]
fn what_vanilla_refuses_places_nothing_and_resends_the_blocks() {
    for mode in [GameType::Spectator, GameType::Adventure] {
        let (mut game, id) = builder(mode, "minecraft:stone", &[]);
        refused(&mut game, id, UNDER, CELL);
    }
    let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
    // In the player's own feet.
    refused(&mut game, id, [0, Y - 1, 0], [0, Y, 0]);
    // In another player's head, one cell up.
    let other = arrive(&mut game, GameType::Survival, 2);
    game.players
        .get_mut(&other)
        .unwrap()
        .place([2.5, FLOOR, 0.5]);
    refused(&mut game, id, UNDER, CELL);
    // A component that would change the block.
    let (mut game, id) = world(GameType::Survival, &[]);
    let data = vec![("minecraft:block_state", Tag::Compound(Compound::new()))];
    give(&mut game, id, 0, "minecraft:stone", 3, data);
    refused(&mut game, id, UNDER, CELL);
    // A block whose placement is not implemented.
    let (mut game, id) = builder(GameType::Survival, "minecraft:oak_sapling", &[]);
    refused(&mut game, id, UNDER, CELL);
}

#[test]
fn a_block_that_answers_a_click_is_built_on_only_by_sneaking() {
    let above = [2, Y + 1, 0];
    for table in [Block::CRAFTING_TABLE, Block::CARTOGRAPHY_TABLE] {
        let table = [(CELL, table)];
        let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &table);
        refused(&mut game, id, CELL, above);
        game.input(id, Input::Sneak(true)).unwrap();
        click(&mut game, id, CELL, false);
        assert_eq!(block_at(&game, above), Block::STONE);
    }
    // A fence has nothing to tie: the click goes on.
    let fence = [(CELL, Block::OAK_FENCE)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &fence);
    click(&mut game, id, CELL, false);
    assert_eq!(block_at(&game, above), Block::STONE);
}

/// The off hand opens nothing: its block is placed against the table.
#[test]
fn the_block_of_the_off_hand_is_placed_against_a_cartography_table() {
    let table = [(CELL, Block::CARTOGRAPHY_TABLE)];
    let (mut game, id) = world(GameType::Survival, &table);
    give(&mut game, id, 40, "minecraft:stone", 3, Vec::new());
    click(&mut game, id, CELL, true);
    assert_eq!(block_at(&game, [2, Y + 1, 0]), Block::STONE);
}

#[test]
fn operators_alone_build_around_the_spawn() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
    game.commands.operators.insert(99, 4);
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::AIR);
    game.tick();
    assert_eq!(told(&mut game, id)[0], "overlay");
    // On the edge of the radius, past it, then as an operator.
    game.rules.spawn_protection = 2;
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::AIR);
    game.rules.spawn_protection = 1;
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::STONE);
    game.rules.spawn_protection = 16;
    let uuid = game.players[&id].uuid;
    game.commands.operators.insert(uuid, 4);
    click(&mut game, id, CELL, false);
    assert_eq!(block_at(&game, [2, Y + 1, 0]), Block::STONE);
}

#[test]
fn a_door_is_written_whole() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:oak_door", &[]);
    click(&mut game, id, UNDER, false);
    for (dy, half) in [(0, properties::Half::Lower), (1, properties::Half::Upper)] {
        let state = game.chunks.block_state(2, Y + dy, 0).unwrap();
        assert_eq!(
            state.block(),
            Block::from_name("minecraft:oak_door").unwrap()
        );
        assert_eq!(state.get(properties::HALF), Some(half));
    }
    assert_eq!(held(&game, id, 0), 2);
}

/// The `system_chat` packets `id` receives: vanilla's bytes after the packet id.
fn messages(game: &mut Game, id: i32) -> Vec<Vec<u8>> {
    use blazerod_data::packets::play::clientbound::SYSTEM_CHAT;
    game.take_out(id)
        .into_iter()
        .filter_map(|out| match out {
            Out::Packet(body) | Out::Signed(body, _) if i32::from(body[0]) == SYSTEM_CHAT => {
                Some(body[1..].to_vec())
            }
            _ => None,
        })
        .collect()
}

/// What a `system_chat` says, whatever the order of the NBT fields.
fn said(body: &[u8]) -> (blazerod_nbt::Tag, u8) {
    let (overlay, nbt) = body.split_last().unwrap();
    let tag = blazerod_nbt::read_network(nbt, u64::MAX)
        .unwrap()
        .0
        .unwrap();
    (tag, *overlay)
}

fn hex(text: &str) -> Vec<u8> {
    let byte = |i| u8::from_str_radix(&text[i..i + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(byte).collect()
}

// `ClientboundSystemChatPacket` of vanilla 26.4.1, red and above the action bar.
const TOO_HIGH_319: &str = "0a0900047769746803000000010000013f080005636f6c6f7200037265640800097472616e736c617465000d6275696c642e746f6f486967680001";
const TOO_LOW_64: &str = "0a090004776974680300000001ffffffc0080005636f6c6f7200037265640800097472616e736c617465000c6275696c642e746f6f4c6f770001";

pub(in crate::game) fn click_face(game: &mut Game, id: i32, [x, y, z]: [i32; 3], face: Direction) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face,
        cursor: [0.5, 0.5, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
}

#[test]
fn building_past_a_limit_of_the_world_says_so() {
    for (at, feet, face, expected) in [
        (
            319,
            318.0,
            Direction::Up,
            [TOO_HIGH_319, TOO_HIGH_319].as_slice(),
        ),
        (-64, -63.0, Direction::Down, [TOO_LOW_64].as_slice()),
    ] {
        let (mut game, id) = builder(
            GameType::Survival,
            "minecraft:stone",
            &[([1, at, 0], Block::STONE)],
        );
        game.players.get_mut(&id).unwrap().place([0.5, feet, 0.5]);
        game.take_out(id);
        click_face(&mut game, id, [1, at, 0], face);
        game.tick();
        let got: Vec<_> = messages(&mut game, id).iter().map(|m| said(m)).collect();
        let want: Vec<_> = expected.iter().map(|m| said(&hex(m))).collect();
        assert_eq!(got, want, "{face:?}");
        assert_eq!(held(&game, id, 0), 3);
    }
}

#[test]
fn a_click_outside_the_world_says_the_limit_it_passed() {
    for (at, feet, expected) in [(320, 318.0, TOO_HIGH_319), (-65, -64.0, TOO_LOW_64)] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
        game.players.get_mut(&id).unwrap().place([0.5, feet, 0.5]);
        game.take_out(id);
        click(&mut game, id, [1, at, 0], false);
        let got: Vec<_> = messages(&mut game, id).iter().map(|m| said(m)).collect();
        assert_eq!(got, [said(&hex(expected))], "{at}");
    }
}

#[test]
fn a_stack_with_components_is_kept_from_a_block_entity() {
    let diamonds = Tag::Compound(compound(vec![
        ("slot", Tag::Int(0)),
        (
            "item",
            Tag::Compound(compound(vec![
                ("id", Tag::String("minecraft:diamond".into())),
                ("count", Tag::Int(64)),
            ])),
        ),
    ]));
    let container = vec![("minecraft:container", Tag::List(vec![diamonds]))];
    let name = vec![("minecraft:custom_name", Tag::String("Mine".into()))];
    let data = vec![("block_entity_data", Tag::Compound(Compound::new()))];
    for (mode, item, components) in [
        (GameType::Survival, "minecraft:shulker_box", &data),
        (GameType::Survival, "minecraft:barrel", &data),
    ] {
        let (mut game, id) = world(mode, &[]);
        give(&mut game, id, 0, item, 1, components.clone());
        let before = game.players[&id].player.inventory().slots[0].clone();
        refused(&mut game, id, UNDER, CELL);
        assert_eq!(game.players[&id].player.inventory().slots[0], before);
    }
    // A shulker box takes what its item holds, and its name.
    for (mode, components, key) in [
        (GameType::Survival, &container, "Items"),
        (GameType::Creative, &container, "Items"),
        (GameType::Survival, &name, "CustomName"),
    ] {
        let (mut game, id) = world(mode, &[]);
        give(
            &mut game,
            id,
            0,
            "minecraft:shulker_box",
            1,
            components.clone(),
        );
        click(&mut game, id, UNDER, false);
        let entity = game.chunks.block_entity(CELL);
        assert!(
            entity.is_some_and(|entity| entity.get(key).is_some()),
            "{key}"
        );
    }
    // Without components the box is placed; on a plain block they are lost in vanilla too.
    let (mut game, id) = builder(GameType::Survival, "minecraft:shulker_box", &[]);
    click(&mut game, id, UNDER, false);
    assert_eq!(
        block_at(&game, CELL),
        Block::from_name("minecraft:shulker_box").unwrap()
    );
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, 0, "minecraft:stone", 1, name);
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::STONE);
}

#[test]
fn a_pending_teleport_and_the_world_border_stop_a_placement() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
    game.border.absolute_max = 2;
    refused(&mut game, id, UNDER, CELL);
    click(&mut game, id, [-2, Y - 1, 0], false);
    assert_eq!(block_at(&game, [-2, Y, 0]), Block::STONE);
    game.border.absolute_max = 29_999_984;
    game.tick();
    game.take_out(id);
    // Too fast a move: the player is sent back and has not confirmed.
    crate::game::movement::tests::go(&mut game, id, [100.5, FLOOR, 0.5], true);
    refused(&mut game, id, UNDER, CELL);
}

#[test]
fn a_spectator_does_not_stand_in_the_way() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
    let other = arrive(&mut game, GameType::Spectator, 2);
    game.players
        .get_mut(&other)
        .unwrap()
        .place([2.5, FLOOR, 0.5]);
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::STONE);
}

#[test]
fn the_place_sound_carries_16_blocks() {
    // The other player stands 15 then 18 blocks from the cell.
    for (x, heard) in [(17.5, true), (20.5, false)] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
        let other = arrive(&mut game, GameType::Survival, 2);
        game.players.get_mut(&other).unwrap().place([x, FLOOR, 0.5]);
        game.take_out(other);
        click(&mut game, id, UNDER, false);
        assert_eq!(told(&mut game, other).contains(&"sound"), heard, "{x}");
    }
}

#[test]
fn the_others_see_the_hand_empty_once_the_last_block_is_placed() {
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, 0, "minecraft:stone", 1, Vec::new());
    game.players.get_mut(&id).unwrap().body.equipment.touch();
    let other = arrive(&mut game, GameType::Survival, 2);
    meet(&mut game, [id, other]);
    game.take_out(other);
    click(&mut game, id, UNDER, false);
    game.tick();
    let emptied = packets(&mut game, other).into_iter().any(|packet| {
        matches!(packet, Clientbound::SetEquipment(set)
            if set.slots.iter().any(|(_, stack)| stack.count == 0))
    });
    assert!(emptied);
}

#[test]
fn a_tall_plant_above_a_door_goes_without_its_own_break() {
    let grass = Block::from_name("minecraft:tall_grass")
        .unwrap()
        .default_state();
    let upper = grass
        .set(properties::HALF, properties::Half::Upper)
        .unwrap();
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, 0, "minecraft:oak_door", 1, Vec::new());
    // As a structure would leave them, over nothing.
    let flags = UPDATE_KNOWN_SHAPE;
    game.chunks.change_block([2, Y + 1, 0], grass, flags);
    game.chunks.change_block([2, Y + 2, 0], upper, flags);
    click(&mut game, id, UNDER, false);
    let destroyed: Vec<_> = game.chunks.destroyed.iter().map(|&(at, _)| at).collect();
    assert_eq!(destroyed, [[2, Y + 2, 0]]);
}

fn open(game: &Game, pos: [i32; 3]) -> bool {
    let [x, y, z] = pos;
    let state = game.chunks.block_state(x, y, z).unwrap();
    let flag = state.get(properties::OPEN);
    flag.or_else(|| state.get(properties::POWERED)).unwrap()
}

fn sounds(game: &mut Game, id: i32) -> usize {
    told(game, id)
        .iter()
        .filter(|&&told| told == "sound")
        .count()
}

fn empty_hand(game: &mut Game, id: i32) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[0] = Slot::Empty;
}

/// Until each sees the other.
fn meet(game: &mut Game, players: [i32; 2]) {
    for _ in 0..4 {
        for player in players {
            game.input(player, Input::ChunkBatch(64.0)).unwrap();
            // A step, so that who sees whom is examined again.
            let at = [0.5 + f64::from(player) / 100.0, FLOOR, 0.5];
            crate::game::movement::tests::go(game, player, at, true);
            game.update_view(player);
        }
        game.tick();
    }
}

/// A player with a door placed at `CELL` and nothing in hand, and another one close by.
fn doorway(door: &str) -> (Game, i32, i32) {
    let (mut game, id) = builder(GameType::Survival, door, &[]);
    click(&mut game, id, UNDER, false);
    empty_hand(&mut game, id);
    let other = arrive(&mut game, GameType::Survival, 2);
    meet(&mut game, [id, other]);
    game.take_out(id);
    game.take_out(other);
    (game, id, other)
}

#[test]
fn a_hand_opens_both_halves_of_a_door_and_the_others_hear_it() {
    let (mut game, id, other) = doorway("minecraft:oak_door");
    let above = [2, Y + 1, 0];
    for now in [true, false] {
        // Either half answers.
        click(&mut game, id, if now { CELL } else { above }, false);
        assert_eq!((open(&game, CELL), open(&game, above)), (now, now));
        game.tick();
        game.tick();
        assert_eq!(sounds(&mut game, id), 0);
        let got = packets(&mut game, other);
        let count = |wanted: fn(&Clientbound) -> bool| got.iter().filter(|p| wanted(p)).count();
        assert_eq!(count(|p| matches!(p, Clientbound::Sound(_))), 1);
        // The arm swings once; a second click comes too soon to start another swing.
        let swung = count(|p| matches!(p, Clientbound::SwingAnimation(_)));
        assert_eq!(swung, usize::from(now));
    }
}

#[test]
fn a_lever_is_heard_by_the_one_who_pulls_it() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:lever", &[]);
    click(&mut game, id, UNDER, false);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    game.take_out(id);
    game.take_out(other);
    click(&mut game, id, CELL, false);
    assert!(open(&game, CELL));
    game.tick();
    assert_eq!((sounds(&mut game, id), sounds(&mut game, other)), (1, 1));
}

#[test]
fn a_button_goes_down_for_its_time_then_comes_up_by_itself() {
    for (button, ticks) in [("minecraft:stone_button", 20), ("minecraft:oak_button", 30)] {
        let (mut game, id) = builder(GameType::Survival, button, &[]);
        click(&mut game, id, UNDER, false);
        let other = arrive(&mut game, GameType::Survival, 2);
        game.tick();
        game.take_out(id);
        game.take_out(other);
        click(&mut game, id, CELL, false);
        assert!(open(&game, CELL), "{button}");
        game.tick();
        // The clicker's client plays its own click.
        let heard = (sounds(&mut game, id), sounds(&mut game, other));
        assert_eq!(heard, (0, 1), "{button}");
        // Down already, it answers and nothing is placed against it.
        give(&mut game, id, 0, "minecraft:stone", 1, Vec::new());
        click(&mut game, id, CELL, false);
        game.tick();
        assert_eq!(block_at(&game, [2, Y + 1, 0]), Block::AIR, "{button}");
        assert_eq!(sounds(&mut game, other), 0, "{button}");
        // Two ticks have passed.
        for _ in 3..ticks {
            game.tick();
        }
        assert!(open(&game, CELL), "{button}");
        game.take_out(id);
        game.take_out(other);
        game.tick();
        assert!(!open(&game, CELL), "{button}");
        assert_eq!(sounds(&mut game, id), 1, "{button}");
        let released = Block::from_name(button).unwrap().opening().unwrap().close;
        let heard = packets(&mut game, other)
            .into_iter()
            .filter_map(|p| match p {
                Clientbound::Sound(sound) => Some(sound.sound.registered().unwrap() + 1),
                _ => None,
            });
        assert_eq!(heard.collect::<Vec<_>>(), [released + 1], "{button}");
        // The other hand never presses it, and places against it.
        give(&mut game, id, 0, "minecraft:stone", 1, Vec::new());
        let slots = &mut game
            .players
            .get_mut(&id)
            .unwrap()
            .player
            .inventory_mut()
            .slots;
        slots.swap(0, OFFHAND);
        click(&mut game, id, CELL, true);
        assert!(!open(&game, CELL), "{button}");
        assert_eq!(block_at(&game, [2, Y + 1, 0]), Block::STONE, "{button}");
    }
}

#[test]
fn who_a_door_answers() {
    let beside = [2, Y + 2, 0];
    // The hand, the mode, sneaking, what it holds, and whether the door opens.
    let cases = [
        (false, GameType::Survival, false, "minecraft:stone", true),
        (false, GameType::Adventure, false, "minecraft:stone", true),
        (false, GameType::Spectator, false, "minecraft:air", false),
        (false, GameType::Survival, true, "minecraft:air", true),
        (false, GameType::Survival, true, "minecraft:stone", false),
        (true, GameType::Survival, false, "minecraft:air", false),
    ];
    for (offhand, mode, sneaks, item, opens) in cases {
        let (mut game, id, _) = doorway("minecraft:oak_door");
        if item != "minecraft:air" {
            give(&mut game, id, 0, item, 1, Vec::new());
        }
        game.players.get_mut(&id).unwrap().player.game_mode = mode;
        game.input(id, Input::Sneak(sneaks)).unwrap();
        click(&mut game, id, [2, Y + 1, 0], offhand);
        let case = (offhand, mode, sneaks, item);
        assert_eq!(open(&game, CELL), opens, "{case:?}");
        // An item the door did not answer is used against it.
        let placed = !opens && item == "minecraft:stone";
        assert_eq!(block_at(&game, beside) == Block::STONE, placed, "{case:?}");
    }
}

#[test]
fn a_gate_opens_away_from_the_player() {
    let gate = Block::from_name("minecraft:oak_fence_gate").unwrap();
    // It faces north. Who looks north leaves it so; who looks south turns it.
    for (yaw, facing) in [
        (180.0, properties::Facing::North),
        (0.0, properties::Facing::South),
    ] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[(CELL, gate)]);
        empty_hand(&mut game, id);
        game.players.get_mut(&id).unwrap().player.yaw = yaw;
        click(&mut game, id, CELL, false);
        let [x, y, z] = CELL;
        let state = game.chunks.block_state(x, y, z).unwrap();
        assert!(open(&game, CELL), "{yaw}");
        assert_eq!(state.get(properties::FACING), Some(facing), "{yaw}");
    }
}

#[test]
fn a_door_answers_neither_in_a_protected_spawn_nor_past_the_border_or_a_teleport() {
    let (mut game, id, _) = doorway("minecraft:oak_door");
    game.commands.operators.insert(99, 4);
    game.rules.spawn_protection = 16;
    click(&mut game, id, CELL, false);
    assert!(!open(&game, CELL));
    game.rules.spawn_protection = 0;
    game.border.absolute_max = 2;
    click(&mut game, id, CELL, false);
    assert!(!open(&game, CELL));
    game.border.absolute_max = 29_999_984;
    // Too fast a move: the player is sent back and has not confirmed.
    crate::game::movement::tests::go(&mut game, id, [100.5, FLOOR, 0.5], true);
    click(&mut game, id, CELL, false);
    assert!(!open(&game, CELL));
}

#[test]
fn sneaking_with_the_off_hand_alone_full_leaves_a_door_shut() {
    let (mut game, id, _) = doorway("minecraft:oak_door");
    give(&mut game, id, 0, "minecraft:stone", 1, Vec::new());
    let slots = &mut game
        .players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots;
    slots.swap(0, OFFHAND);
    game.input(id, Input::Sneak(true)).unwrap();
    click(&mut game, id, CELL, false);
    assert!(!open(&game, CELL));
}

#[test]
fn a_door_sounds_at_a_pitch_drawn_below_1() {
    let (mut game, id, other) = doorway("minecraft:oak_door");
    let mut pitches = Vec::new();
    for _ in 0..4 {
        click(&mut game, id, CELL, false);
        game.tick();
        let heard = packets(&mut game, other)
            .into_iter()
            .filter_map(|p| match p {
                Clientbound::Sound(sound) => Some(sound.pitch),
                _ => None,
            });
        pitches.extend(heard);
    }
    assert_eq!(pitches.len(), 4);
    assert!(
        pitches.iter().all(|pitch| (0.9..1.0).contains(pitch)),
        "{pitches:?}"
    );
    assert!(
        pitches.windows(2).any(|two| two[0] != two[1]),
        "{pitches:?}"
    );
}

#[test]
fn iron_keeps_shut_and_lets_the_click_through() {
    let (mut game, id, other) = doorway("minecraft:iron_door");
    give(&mut game, id, 0, "minecraft:stone", 1, Vec::new());
    click(&mut game, id, [2, Y + 1, 0], false);
    assert!(!open(&game, CELL));
    assert_eq!(block_at(&game, [2, Y + 2, 0]), Block::STONE);
    game.tick();
    // The placed stone alone.
    assert_eq!(sounds(&mut game, other), 1);
}

#[test]
fn a_removed_body_does_not_stand_in_the_way() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.players
        .get_mut(&other)
        .unwrap()
        .place([2.5, FLOOR, 0.5]);
    game.players.get_mut(&other).unwrap().loading = 0;
    assert!(game.hurt(other, "minecraft:generic_kill", 1000.0));
    // Still there while they fall over.
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::AIR);
    for _ in 0..25 {
        game.tick();
    }
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::STONE);
}

/// The chest at `at`: its facing and which half it is.
fn chest(game: &Game, [x, y, z]: [i32; 3]) -> (String, String) {
    let state = game.chunks.block_state(x, y, z).unwrap();
    let get = |name| {
        state
            .properties()
            .find(|p| p.0 == name)
            .unwrap()
            .1
            .to_owned()
    };
    (get("facing"), get("type"))
}

fn chest_is(game: &Game, at: [i32; 3], facing: &str, kind: &str) {
    assert_eq!(
        chest(game, at),
        (facing.to_owned(), kind.to_owned()),
        "{at:?}"
    );
}

/// Looking south, the player places chests which face north: east is their right.
#[test]
fn chests_side_by_side_make_a_double_one_unless_sneaking() {
    let beside = [3, Y, 0];
    for sneaking in [false, true] {
        let (mut game, id) = builder(GameType::Creative, "minecraft:chest", &[]);
        game.players
            .get_mut(&id)
            .unwrap()
            .body
            .data
            .set_flag(SHIFT, sneaking);
        click(&mut game, id, UNDER, false);
        click(&mut game, id, [3, Y - 1, 0], false);
        if sneaking {
            chest_is(&game, CELL, "north", "single");
            chest_is(&game, beside, "north", "single");
        } else {
            chest_is(&game, CELL, "north", "left");
            chest_is(&game, beside, "north", "right");
            // Without its other half, a chest is alone again.
            let air = Block::AIR.default_state();
            game.chunks.change_block(beside, air, UPDATE_ALL);
            chest_is(&game, CELL, "north", "single");
        }
    }
}

/// Sneaking, the clicked side of a chest says which half the new one is.
#[test]
fn a_chest_placed_against_the_side_of_one_joins_it_when_sneaking() {
    let (mut game, id) = builder(GameType::Creative, "minecraft:chest", &[]);
    click(&mut game, id, UNDER, false);
    game.players
        .get_mut(&id)
        .unwrap()
        .body
        .data
        .set_flag(SHIFT, true);
    let [x, y, z] = CELL;
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Direction::East,
        cursor: [1.0, 0.5, 0.5],
        sequence: 2,
        offhand: false,
    };
    game.input(id, input).unwrap();
    chest_is(&game, [3, Y, 0], "north", "right");
    chest_is(&game, CELL, "north", "left");
}

#[test]
fn a_placed_container_keeps_the_components_of_its_stack() {
    let holds = Tag::List(vec![Tag::Compound(compound(vec![
        ("slot", Tag::Int(4)),
        (
            "item",
            Tag::Compound(compound(vec![(
                "id",
                Tag::String("minecraft:diamond".into()),
            )])),
        ),
    ]))]);
    let name = Tag::String("Mine".into());
    for item in ["minecraft:barrel", "minecraft:chest"] {
        let (mut game, id) = world(GameType::Survival, &[]);
        let components = vec![
            ("minecraft:custom_name", name.clone()),
            ("minecraft:container", holds.clone()),
        ];
        give(&mut game, id, 0, item, 2, components);
        click(&mut game, id, UNDER, false);
        assert_eq!(held(&game, id, 0), 1);
        let entity = game.chunks.block_entity(CELL).unwrap();
        assert_eq!(entity.get("CustomName"), Some(&name));
        let slots = game.chunks.container(CELL).unwrap();
        assert!(matches!(&slots[4], Slot::Stack(stack) if stack.count == 1));
        // The next placement waits once these have cost enough.
        assert!(game.players[&id].player.inventory().built > 0);
    }
}

#[test]
fn a_heavy_container_holds_the_next_placement_back() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let data = Tag::Compound(compound(vec![(
        "a",
        Tag::IntArray(vec![0; crate::inventory::BUILD_BUDGET]),
    )]));
    give(
        &mut game,
        id,
        0,
        "minecraft:barrel",
        1,
        vec![("custom_data", data)],
    );
    let next = Input::UseItemOn {
        position: BlockPos {
            x: 2,
            y: Y - 1,
            z: 0,
        },
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 2,
        offhand: false,
    };
    assert!(!game.must_wait(id, &next));
    click(&mut game, id, UNDER, false);
    assert!(game.must_wait(id, &next));
    game.tick();
    assert!(!game.must_wait(id, &next));
}

#[test]
fn a_plant_is_planted_by_hand_and_breaks_with_its_support() {
    // The item, what it stands on, what stands beside that, and what it places.
    for (item, soil, beside, placed, drops) in [
        (
            "minecraft:cactus",
            Block::SAND,
            Block::AIR,
            Block::CACTUS,
            1,
        ),
        (
            "minecraft:sugar_cane",
            Block::SAND,
            Block::WATER,
            Block::SUGAR_CANE,
            1,
        ),
        (
            "minecraft:wheat_seeds",
            Block::FARMLAND,
            Block::AIR,
            Block::WHEAT,
            1,
        ),
        (
            "minecraft:dandelion",
            Block::GRASS_BLOCK,
            Block::AIR,
            Block::DANDELION,
            1,
        ),
        (
            "minecraft:oak_sapling",
            Block::DIRT,
            Block::AIR,
            Block::OAK_SAPLING,
            1,
        ),
        (
            "minecraft:sunflower",
            Block::DIRT,
            Block::AIR,
            Block::SUNFLOWER,
            1,
        ),
    ] {
        let edits = [(UNDER, soil), ([3, Y - 1, 0], beside)];
        let (mut game, id) = builder(GameType::Survival, item, &edits);
        click(&mut game, id, UNDER, false);
        assert_eq!(block_at(&game, CELL), placed, "{item}");
        assert_eq!(held(&game, id, 0), 2, "{item}");
        let two = placed == Block::SUNFLOWER;
        assert_eq!(block_at(&game, [2, Y + 1, 0]) == placed, two, "{item}");

        let stone = Block::STONE.default_state();
        let air = Block::AIR.default_state();
        // Farmland gone, stone does not hold any of them.
        let support = if placed == Block::DANDELION || two {
            air
        } else {
            stone
        };
        game.chunks.change_block(UNDER, support, UPDATE_ALL);
        // Cactus and cane wait for their tick.
        game.tick();
        game.tick();
        assert_eq!(block_at(&game, CELL), Block::AIR, "{item}");
        assert_eq!(block_at(&game, [2, Y + 1, 0]), Block::AIR, "{item}");
        assert_eq!(game.items().len(), drops, "{item}");
    }
}

#[test]
fn a_plant_is_refused_off_its_soil_and_petals_stack_unless_sneaking() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:wheat_seeds", &[]);
    refused(&mut game, id, UNDER, CELL);
    let edits = [(UNDER, Block::GRASS_BLOCK)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:pink_petals", &edits);
    let amount = |game: &Game| {
        let state = game.chunks.block_state(CELL[0], CELL[1], CELL[2]);
        state.unwrap().get(properties::FLOWER_AMOUNT)
    };
    click(&mut game, id, UNDER, false);
    click(&mut game, id, CELL, false);
    assert_eq!(amount(&game), Some(2));
    game.players
        .get_mut(&id)
        .unwrap()
        .body
        .data
        .set_flag(SHIFT, true);
    click(&mut game, id, CELL, false);
    assert_eq!(amount(&game), Some(2));
}

#[test]
fn a_field_is_tilled_sown_and_harvested() {
    let water = [3, Y - 1, 0];
    let edits = [(UNDER, Block::GRASS_BLOCK), (water, Block::WATER)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:stick", &edits);
    give(&mut game, id, 0, "minecraft:wooden_hoe", 1, Vec::new());
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, UNDER), Block::FARMLAND);
    let damage = |game: &Game| match &game.players[&id].player.inventory().slots[0] {
        Slot::Stack(stack) => stack.durability().map(|(damage, _)| damage),
        _ => None,
    };
    assert_eq!(damage(&game), Some(1));
    give(&mut game, id, 0, "minecraft:wheat_seeds", 1, Vec::new());
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::WHEAT);
    game.set_random_tick_speed(4096);
    for _ in 0..200 {
        game.tick();
    }
    let state = |game: &Game, [x, y, z]: [i32; 3]| game.chunks.block_state(x, y, z).unwrap();
    assert_eq!(state(&game, CELL).get(properties::AGE), Some(7));
    assert_eq!(state(&game, UNDER).get(properties::MOISTURE), Some(7));
    // Without its farmland, the ripe wheat gives itself and its seeds.
    game.set_random_tick_speed(0);
    let dirt = Block::DIRT.default_state();
    game.chunks.change_block(UNDER, dirt, UPDATE_ALL);
    game.tick();
    assert_eq!(block_at(&game, CELL), Block::AIR);
    assert!(game.items().len() >= 2, "wheat and its seeds");
    // Under a block, farmland turns back to dirt at its tick.
    let farmland = Block::FARMLAND.default_state();
    game.chunks.change_block(UNDER, farmland, UPDATE_ALL);
    let stone = Block::STONE.default_state();
    game.chunks.change_block(CELL, stone, UPDATE_ALL);
    assert_eq!(block_at(&game, UNDER), Block::FARMLAND);
    game.tick();
    game.tick();
    assert_eq!(block_at(&game, UNDER), Block::DIRT);
    // Covered without being told, it only hears of the block above, not of one beside it.
    game.chunks.change_block(UNDER, farmland, UPDATE_ALL);
    let beside = |game: &mut Game, block: Block| {
        let [x, y, z] = UNDER;
        let state = block.default_state();
        game.chunks.change_block([x, y, z + 1], state, UPDATE_ALL);
        game.tick();
        game.tick();
    };
    beside(&mut game, Block::GLASS);
    beside(&mut game, Block::STONE);
    assert_eq!(block_at(&game, UNDER), Block::FARMLAND);
}

#[test]
fn a_covered_dirt_path_turns_to_dirt() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let mut set = |[x, y, z]: [i32; 3], block: Block| {
        let state = block.default_state();
        game.chunks.change_block([x, y, z], state, UPDATE_ALL);
        game.tick();
        game.tick();
        block_at(&game, UNDER)
    };
    let [x, y, z] = UNDER;
    set(CELL, Block::AIR);
    assert_eq!(set(UNDER, Block::DIRT_PATH), Block::DIRT_PATH);
    // Fence gates are the solid blocks it bears.
    assert_eq!(set(CELL, Block::OAK_FENCE_GATE), Block::DIRT_PATH);
    assert_eq!(set(CELL, Block::GLASS), Block::DIRT);
    // Laid under a block, it only hears of the block above, not of one beside it.
    assert_eq!(set(UNDER, Block::DIRT_PATH), Block::DIRT_PATH);
    assert_eq!(set([x, y, z + 1], Block::GLASS), Block::DIRT_PATH);
    assert_eq!(set(CELL, Block::STONE), Block::DIRT);
}

#[test]
fn a_hoe_leaves_what_it_cannot_till() {
    for (soil, above, face, tilled) in [
        (Block::DIRT, Block::AIR, Direction::Down, Block::DIRT),
        (Block::DIRT, Block::STONE, Direction::North, Block::DIRT),
        (Block::STONE, Block::AIR, Direction::Up, Block::STONE),
        (Block::COARSE_DIRT, Block::AIR, Direction::Up, Block::DIRT),
        (
            Block::COARSE_DIRT,
            Block::STONE,
            Direction::North,
            Block::COARSE_DIRT,
        ),
        (
            Block::ROOTED_DIRT,
            Block::STONE,
            Direction::North,
            Block::DIRT,
        ),
        (Block::ROOTED_DIRT, Block::AIR, Direction::Down, Block::DIRT),
    ] {
        let edits = [(UNDER, soil), (CELL, above)];
        let (mut game, id) = builder(GameType::Creative, "minecraft:stick", &edits);
        give(&mut game, id, 0, "minecraft:iron_hoe", 1, Vec::new());
        click_face(&mut game, id, UNDER, face);
        assert_eq!(block_at(&game, UNDER), tilled, "{soil:?} {face:?}");
        let roots = usize::from(soil == Block::ROOTED_DIRT);
        assert_eq!(game.items().len(), roots, "{soil:?}");
    }
}

/// `Block.popResourceFromFace`: the roots lie against the clicked side and leave it.
#[test]
fn the_roots_of_tilled_dirt_leave_the_clicked_side() {
    for (face, axis, way) in [
        (Direction::Down, 1, -1.0),
        (Direction::Up, 1, 1.0),
        (Direction::North, 2, -1.0),
        (Direction::South, 2, 1.0),
        (Direction::West, 0, -1.0),
        (Direction::East, 0, 1.0),
    ] {
        let edits = [(UNDER, Block::ROOTED_DIRT)];
        let (mut game, id) = builder(GameType::Creative, "minecraft:stick", &edits);
        give(&mut game, id, 0, "minecraft:iron_hoe", 1, Vec::new());
        click_face(&mut game, id, UNDER, face);
        let item = game.items().iter().next().unwrap();
        // The middle of the item, from that of the block.
        let mut from = [0, 1, 2].map(|i| item.position[i] - f64::from(UNDER[i]) - 0.5);
        from[1] += 0.125;
        let lift = [0.0, 0.1, 0.0];
        for i in 0..3 {
            let speed = item.velocity[i];
            if i == axis {
                assert!((from[i] - way * 0.625).abs() < 1e-9, "{face:?} {from:?}");
                assert!((speed - way * 0.1 - lift[i]).abs() < 1e-9, "{face:?}");
            } else {
                assert!(from[i].abs() <= 0.25, "{face:?} {from:?}");
                let floor = if i == 1 { 0.0 } else { -0.1 };
                assert!((floor..=0.1).contains(&speed), "{face:?} {speed}");
            }
        }
        assert_eq!(item.pickup_delay, 10);

        let (mut game, id) = builder(GameType::Creative, "minecraft:stick", &edits);
        give(&mut game, id, 0, "minecraft:iron_hoe", 1, Vec::new());
        game.set_block_drops(false);
        click_face(&mut game, id, UNDER, face);
        assert_eq!(block_at(&game, UNDER), Block::DIRT);
        assert!(game.items().is_empty(), "{face:?}");
    }
}

/// The off hand tills too: its hoe wears, its owner is told, and its break is that of its hand.
#[test]
fn a_hoe_in_the_off_hand_wears_and_breaks() {
    let edits = [(UNDER, Block::GRASS_BLOCK)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:stick", &edits);
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[0] = Slot::Empty;
    let off = OFFHAND as i8;
    give(&mut game, id, off, "minecraft:wooden_hoe", 1, Vec::new());
    let till = |game: &mut Game| {
        let grass = Block::GRASS_BLOCK.default_state();
        game.chunks.change_block(UNDER, grass, UPDATE_ALL);
        game.tick();
        game.take_out(id);
        let [x, y, z] = UNDER;
        let input = Input::UseItemOn {
            position: BlockPos { x, y, z },
            face: Direction::Up,
            cursor: [0.5, 0.5, 0.5],
            sequence: 1,
            offhand: true,
        };
        game.input(id, input).unwrap();
        assert_eq!(block_at(game, UNDER), Block::FARMLAND);
        game.tick();
        packets(game, id)
    };
    let sent = till(&mut game);
    let told = |packet: &Clientbound<'_>| match packet {
        Clientbound::ContainerSetContent(p) => !p.items.0[45].added.is_empty(),
        _ => false,
    };
    assert!(sent.iter().any(told), "{sent:?}");
    assert_eq!(held(&game, id, OFFHAND), 1);
    let worn = vec![("minecraft:damage", Tag::Int(58))];
    give(&mut game, id, off, "minecraft:wooden_hoe", 1, worn);
    let sent = till(&mut game);
    assert_eq!(held(&game, id, OFFHAND), 0);
    let broke =
        |packet: &Clientbound<'_>| matches!(packet, Clientbound::EntityEvent(p) if p.event == 48);
    assert!(sent.iter().any(broke), "{sent:?}");
}

/// `handleUseItemOn` and `handleUseItem` swing the arm of the hand whose use took, for the others.
#[test]
fn the_arm_swings_for_the_others_after_a_use_which_took() {
    let edits = [
        ([3, Y, 0], Block::CRAFTING_TABLE),
        ([2, Y, 2], Block::CAULDRON),
        ([1, Y - 1, 2], Block::DIRT),
    ];
    let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &edits);
    let other = arrive(&mut game, GameType::Survival, 2);
    meet(&mut game, [id, other]);
    // What he holds, in which hand, what he clicks, and the hand seen to swing.
    for (item, offhand, clicked, hand) in [
        ("minecraft:stone", false, UNDER, Some(Hand::Main)),
        ("minecraft:stone", true, [2, Y - 1, 1], Some(Hand::Off)),
        ("minecraft:stick", false, UNDER, None),
        ("minecraft:iron_hoe", false, [1, Y - 1, 2], Some(Hand::Main)),
        ("minecraft:stick", false, [3, Y, 0], Some(Hand::Main)),
        ("minecraft:water_bucket", true, [2, Y, 2], Some(Hand::Off)),
    ] {
        let slot = if offhand { OFFHAND } else { 0 };
        empty_hand(&mut game, id);
        let item = Item::from_name(item).unwrap();
        let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
        inventory.slots[slot] = Slot::Stack(Stack::plain(item, 1));
        // Past the hold of the swing before.
        for _ in 0..10 {
            game.tick();
        }
        packets(&mut game, other);
        click(&mut game, id, clicked, offhand);
        assert_eq!(
            swung(&mut game, other),
            Vec::from_iter(hand),
            "{item:?} {clicked:?}"
        );
    }

    // A bucket is used, not placed: poured at his feet and taken back.
    for (item, offhand, hand) in [
        ("minecraft:water_bucket", false, Hand::Main),
        ("minecraft:bucket", true, Hand::Off),
    ] {
        empty_hand(&mut game, id);
        let item = Item::from_name(item).unwrap();
        let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
        inventory.slots[if offhand { OFFHAND } else { 0 }] = Slot::Stack(Stack::plain(item, 1));
        for _ in 0..10 {
            game.tick();
        }
        packets(&mut game, other);
        let used = Input::UseItem {
            offhand,
            sequence: 1,
            rotation: [0.0, 90.0],
        };
        game.input(id, used).unwrap();
        assert_eq!(swung(&mut game, other), [hand], "{item:?}");
    }
}

/// The hands `id` sees swing.
fn swung(game: &mut Game, id: i32) -> Vec<Hand> {
    let hand = |packet| match packet {
        Clientbound::SwingAnimation(swing) => Some(swing.hand),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(hand).collect()
}

/// Whether `id` was told of the green particles of bone meal, level event 1505.
fn told_of_growth(game: &mut Game, id: i32) -> bool {
    game.tick();
    let grew = |out: &Out| {
        matches!(out, Out::Packet(body)
            if i32::from(body[0]) == ids::LEVEL_EVENT && body[1..5] == 1505_i32.to_be_bytes())
    };
    game.take_out(id).iter().any(grew)
}

#[test]
fn bone_meal_grows_a_crop_and_is_spent() {
    let edits = [(UNDER, Block::FARMLAND), (CELL, Block::WHEAT)];
    for mode in [GameType::Survival, GameType::Creative] {
        let (mut game, id) = builder(mode, "minecraft:bone_meal", &edits);
        game.set_random_tick_speed(0);
        let age = |game: &Game| {
            let state = game.chunks.block_state(CELL[0], CELL[1], CELL[2]);
            state.and_then(|state| state.get(properties::AGE)).unwrap()
        };
        click(&mut game, id, CELL, false);
        assert!((2..=5).contains(&age(&game)), "{}", age(&game));
        assert!(told_of_growth(&mut game, id));
        let left = if mode == GameType::Survival { 2 } else { 3 };
        assert_eq!(held(&game, id, 0), left);
        for _ in 0..4 {
            click(&mut game, id, CELL, false);
        }
        assert_eq!(age(&game), 7);
        // Ripe, nothing is spent and nothing shows.
        game.take_out(id);
        let before = held(&game, id, 0);
        click(&mut game, id, CELL, false);
        assert_eq!(held(&game, id, 0), before);
        assert!(!told_of_growth(&mut game, id));
    }
}

/// A click with bone meal on a sapling, an azalea or a propagule: it is spent each time, and
/// grows something 45 times in 100.
#[test]
fn bone_meal_grows_a_tree_nearly_half_the_time_and_is_spent() {
    use blazerod_worldgen::random::LegacyRandom;
    let birch = Block::BIRCH_SAPLING.default_state();
    let ready = birch.set(properties::STAGE, 1).unwrap();
    let propagule = Block::MANGROVE_PROPAGULE.default_state();
    for plant in [birch, ready, Block::AZALEA.default_state(), propagule] {
        let mut grown = 0;
        let edits = [(UNDER, Block::DIRT)];
        let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &edits);
        game.set_random_tick_speed(0);
        for seed in 0..100 {
            game.chunks.change_block(CELL, plant, UPDATE_KNOWN_SHAPE);
            give(&mut game, id, 0, "minecraft:bone_meal", 3, Vec::new());
            game.loot.level = LegacyRandom::new(seed * 7919);
            click(&mut game, id, CELL, false);
            assert_eq!(held(&game, id, 0), 2, "{}", plant.block().name());
            let [x, y, z] = CELL;
            if game.chunks.block_state(x, y, z) != Some(plant) {
                grown += 1;
                // What a tree put around is in the way of the next one.
                if game.chunks.block_state(x, y, z).unwrap().block() != plant.block() {
                    break;
                }
            }
        }
        // One tree is enough; a stage goes on being counted.
        let expected = if plant == birch || plant == propagule {
            35..=55
        } else {
            1..=1
        };
        assert!(
            expected.contains(&grown),
            "{}: {grown}",
            plant.block().name()
        );
        assert!(told_of_growth(&mut game, id));
    }
}

/// A dark oak grows from four saplings only: bone meal is kept on one.
#[test]
fn bone_meal_is_kept_on_a_lone_dark_oak() {
    let edits = [(UNDER, Block::DIRT), (CELL, Block::DARK_OAK_SAPLING)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &edits);
    game.set_random_tick_speed(0);
    for _ in 0..20 {
        click(&mut game, id, CELL, false);
    }
    assert_eq!(held(&game, id, 0), 3);
    let [x, y, z] = CELL;
    let there = game.chunks.block_state(x, y, z);
    assert_eq!(there, Some(Block::DARK_OAK_SAPLING.default_state()));
    assert!(!told_of_growth(&mut game, id));
}

/// What needs a generator of trees or of features is left alone, and the bone meal kept.
#[test]
fn bone_meal_is_kept_on_what_cannot_be_grown_yet() {
    for block in [Block::GRASS_BLOCK, Block::MOSS_BLOCK, Block::STONE] {
        let edits = [(UNDER, Block::DIRT), (CELL, block)];
        let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &edits);
        click(&mut game, id, CELL, false);
        assert_eq!(block_at(&game, CELL), block);
        assert_eq!(held(&game, id, 0), 3);
        assert!(!told_of_growth(&mut game, id), "{}", block.name());
    }
}

#[test]
fn bone_meal_drops_a_tall_flower_and_turns_netherrack() {
    let edits = [(UNDER, Block::GRASS_BLOCK), (CELL, Block::ROSE_BUSH)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &edits);
    click(&mut game, id, CELL, false);
    assert_eq!(block_at(&game, CELL), Block::ROSE_BUSH);
    assert_eq!(game.items().len(), 1);
    assert_eq!(held(&game, id, 0), 2);

    // Each nylium around, then both.
    let beside = [UNDER[0] + 1, UNDER[1], UNDER[2]];
    let other = [UNDER[0] - 1, UNDER[1], UNDER[2]];
    for nylium in [Block::WARPED_NYLIUM, Block::CRIMSON_NYLIUM] {
        let edits = [(UNDER, Block::NETHERRACK), (beside, nylium)];
        let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &edits);
        click(&mut game, id, UNDER, false);
        assert_eq!(block_at(&game, UNDER), nylium);
    }
    let edits = [
        (UNDER, Block::NETHERRACK),
        (beside, Block::WARPED_NYLIUM),
        (other, Block::CRIMSON_NYLIUM),
    ];
    let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &edits);
    click(&mut game, id, UNDER, false);
    let turned = block_at(&game, UNDER);
    assert!([Block::WARPED_NYLIUM, Block::CRIMSON_NYLIUM].contains(&turned));
}

/// The strand grows below its tip, which is a tip no more.
#[test]
fn bone_meal_lengthens_hanging_moss() {
    let roof = [2, Y + 3, 0];
    let top = [2, Y + 2, 0];
    let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &[]);
    game.chunks
        .change_block(roof, Block::STONE.default_state(), UPDATE_ALL);
    game.chunks
        .change_block(top, Block::PALE_HANGING_MOSS.default_state(), UPDATE_ALL);
    click(&mut game, id, top, false);
    let tip = |game: &Game, [x, y, z]: [i32; 3]| {
        let state = game.chunks.block_state(x, y, z).unwrap();
        (state.block(), state.get(properties::TIP))
    };
    let moss = Block::PALE_HANGING_MOSS;
    assert_eq!(tip(&game, top), (moss, Some(false)));
    assert_eq!(tip(&game, [2, Y + 1, 0]), (moss, Some(true)));
}

/// Through the click: a bush which is not ripe and vines without berries pass bone meal on, with
/// either hand, and whoever clicks is told of the swing. The ripe ones are picked by the main
/// hand and keep the bone meal.
#[test]
fn a_click_grows_berry_bushes_and_cave_vines() {
    let age = |state: BlockState| state.get(properties::AGE);
    let berries = |state: BlockState| state.get(properties::BERRIES);
    let bush = Block::SWEET_BERRY_BUSH.default_state();
    let head = Block::CAVE_VINES.default_state();
    let body = Block::CAVE_VINES_PLANT.default_state();
    let ripe = bush.set(properties::AGE, 3).unwrap();
    let lit = head.set(properties::BERRIES, true).unwrap();
    for offhand in [false, true] {
        for (state, grows) in [
            (bush, true),
            (head, true),
            (body, true),
            (ripe, false),
            (lit, false),
        ] {
            let edits = [(UNDER, Block::GRASS_BLOCK)];
            let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &edits);
            if offhand {
                let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
                inventory.slots.swap(0, OFFHAND);
            }
            let slot = if offhand { OFFHAND } else { 0 };
            game.chunks.change_block(CELL, state, UPDATE_KNOWN_SHAPE);
            game.take_out(id);
            click(&mut game, id, CELL, offhand);
            let now = game.chunks.block_state(CELL[0], CELL[1], CELL[2]).unwrap();
            let grown = age(now) != age(state) || berries(now) != berries(state);
            let picked = !grows && !offhand;
            assert_eq!(grown, grows || picked, "{state:?} off hand {offhand}");
            assert_eq!(held(&game, id, slot), if grows { 2 } else { 3 });
            let swung = |packet: &Clientbound| matches!(packet, Clientbound::SwingAnimation(_));
            assert_eq!(packets(&mut game, id).iter().any(swung), grows);
            // Nothing was placed against it either.
            assert!(
                game.chunks
                    .block_state(CELL[0], CELL[1] + 1, CELL[2])
                    .unwrap()
                    .air()
            );
        }
    }
}

#[test]
fn bone_meal_drops_nothing_under_the_game_rule() {
    let edits = [(UNDER, Block::GRASS_BLOCK), (CELL, Block::ROSE_BUSH)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &edits);
    game.set_block_drops(false);
    click(&mut game, id, CELL, false);
    assert_eq!(held(&game, id, 0), 2);
    assert!(game.items().is_empty());
}

#[test]
fn a_player_turns_lone_dust_into_a_cross_and_back() {
    let dust = [(CELL, Block::REDSTONE_WIRE)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:stick", &dust);
    let arms = |game: &Game| {
        let state = game.chunks.block_state(CELL[0], CELL[1], CELL[2]);
        state.and_then(|state| state.get(properties::EAST_SIDE))
    };
    for arm in [properties::Side::Side, properties::Side::None] {
        click_face(&mut game, id, CELL, Direction::Up);
        game.tick();
        assert_eq!(arms(&game), Some(arm));
    }
}

#[test]
fn a_redstone_torch_placed_by_a_player_lights_a_lamp_through_the_block_above() {
    // A block above the cell, a lamp beside that block.
    let (block, lamp) = ([2, Y + 1, 0], [3, Y + 1, 0]);
    let edits = [(block, Block::STONE), (lamp, Block::REDSTONE_LAMP)];
    let (mut game, id) = builder(GameType::Survival, "minecraft:redstone_torch", &edits);
    click(&mut game, id, UNDER, false);
    game.tick();
    assert_eq!(block_at(&game, CELL), Block::REDSTONE_TORCH);
    let lit = game.chunks.block_state(lamp[0], lamp[1], lamp[2]);
    assert_eq!(lit.and_then(|state| state.get(properties::LIT)), Some(true));
}

#[test]
fn a_player_who_powers_a_door_hears_it_open() {
    let edits = [([3, Y, 0], Block::IRON_DOOR)];
    let (mut game, id) = builder(GameType::Creative, "minecraft:redstone_block", &edits);
    told(&mut game, id);
    click(&mut game, id, UNDER, false);
    game.tick();
    let door = game.chunks.block_state(3, Y, 0).expect("a chunk");
    assert_eq!(door.get(properties::OPEN), Some(true));
    // The sound of the placed block is for the others only: this one is the door's.
    let heard = told(&mut game, id);
    assert_eq!(heard.iter().filter(|&&what| what == "sound").count(), 1);
}

#[test]
fn a_repeater_placed_against_its_input_follows_a_tick_later() {
    let north = [2, Y, -1];
    let (mut game, id) = builder(
        GameType::Survival,
        "minecraft:repeater",
        &[(UNDER, Block::STONE), (north, Block::REDSTONE_BLOCK)],
    );
    let powered = |game: &Game| {
        let [x, y, z] = CELL;
        let state = game.chunks.block_state(x, y, z).unwrap();
        state.get(properties::POWERED)
    };
    click(&mut game, id, UNDER, false);
    assert_eq!(powered(&game), Some(false));
    game.tick();
    assert_eq!(powered(&game), Some(true));
}

#[test]
fn a_diode_looks_where_the_player_who_places_it_looks_back_from() {
    for (yaw, facing) in [
        (0.0, properties::Facing::North),
        (90.0, properties::Facing::East),
        (180.0, properties::Facing::South),
        (-90.0, properties::Facing::West),
    ] {
        for item in ["minecraft:repeater", "minecraft:comparator"] {
            let edits = [(UNDER, Block::STONE)];
            let (mut game, id) = builder(GameType::Survival, item, &edits);
            game.players.get_mut(&id).unwrap().player.yaw = yaw;
            click(&mut game, id, UNDER, false);
            let [x, y, z] = CELL;
            let state = game.chunks.block_state(x, y, z).unwrap();
            assert_eq!(state.get(properties::FACING), Some(facing), "{item} {yaw}");
        }
    }
}

#[test]
fn a_repeater_placed_beside_a_powered_one_is_locked_at_once() {
    let [x, y, z] = CELL;
    let side = Block::REPEATER.default_state();
    let side = side.with_property("facing", "west").unwrap();
    let side = side.with_property("powered", "true").unwrap();
    let stone = Block::STONE.default_state();
    let edits = [
        (UNDER, stone),
        ([x - 1, y - 1, z], stone),
        ([x - 1, y, z], side),
    ];
    let (mut game, id) = world_of(GameType::Survival, &edits);
    give(&mut game, id, 0, "minecraft:repeater", 3, Vec::new());
    click(&mut game, id, UNDER, false);
    let state = game.chunks.block_state(x, y, z).unwrap();
    assert_eq!(state.get(properties::LOCKED), Some(true));
}

#[test]
fn a_diode_is_not_placed_on_half_a_block() {
    for item in ["minecraft:repeater", "minecraft:comparator"] {
        let edits = [(UNDER, Block::OAK_SLAB)];
        let (mut game, id) = builder(GameType::Survival, item, &edits);
        click(&mut game, id, UNDER, false);
        assert_eq!(block_at(&game, CELL), Block::AIR, "{item}");
        assert_eq!(held(&game, id, 0), 3);
    }
}

#[test]
fn only_one_who_may_build_changes_the_mode_of_a_comparator() {
    let edits = [(UNDER, Block::STONE), (CELL, Block::COMPARATOR)];
    let (mut game, id) = world(GameType::Adventure, &edits);
    click_face(&mut game, id, CELL, Direction::Up);
    let [x, y, z] = CELL;
    let state = game.chunks.block_state(x, y, z).unwrap();
    assert_eq!(state.get(properties::MODE), Some(properties::Mode::Compare));
}

#[test]
fn only_one_who_may_build_turns_the_delay_of_a_repeater() {
    for (mode, delay) in [(GameType::Survival, 2), (GameType::Adventure, 1)] {
        let edits = [(UNDER, Block::STONE), (CELL, Block::REPEATER)];
        let (mut game, id) = world(mode, &edits);
        click_face(&mut game, id, CELL, Direction::Up);
        let [x, y, z] = CELL;
        let state = game.chunks.block_state(x, y, z).unwrap();
        assert_eq!(state.get(properties::DELAY), Some(delay), "{mode:?}");
    }
}

#[test]
fn a_click_on_a_comparator_changes_its_mode_and_the_others_hear_it() {
    let edits = [(UNDER, Block::STONE), (CELL, Block::COMPARATOR)];
    let (mut game, id) = world(GameType::Survival, &edits);
    let other = arrive(&mut game, GameType::Survival, 2);
    meet(&mut game, [id, other]);
    for mode in [properties::Mode::Subtract, properties::Mode::Compare] {
        click_face(&mut game, id, CELL, Direction::Up);
        let [x, y, z] = CELL;
        let state = game.chunks.block_state(x, y, z).unwrap();
        assert_eq!(state.get(properties::MODE), Some(mode));
        let pitch = if mode == properties::Mode::Subtract {
            0.55
        } else {
            0.5
        };
        game.tick();
        assert_eq!(clicks(&mut game, other), [(0.3, pitch)]);
        assert_eq!(clicks(&mut game, id), []);
    }
}

/// The volume and pitch of the sounds of a comparator `id` is told of.
fn clicks(game: &mut Game, id: i32) -> Vec<(f32, f32)> {
    let click = i32::from(blazerod_data::SoundEvent::BLOCK_COMPARATOR_CLICK.id()) + 1;
    let sound = |out: Out| match out {
        Out::Packet(body) => match Clientbound::decode(&body) {
            Ok(Clientbound::Sound(sound)) if sound.sound.registered() == Some(click - 1) => {
                Some((sound.volume, sound.pitch))
            }
            _ => None,
        },
        _ => None,
    };
    game.take_out(id).into_iter().filter_map(sound).collect()
}

#[test]
fn a_comparator_placed_against_its_input_follows_a_tick_later() {
    let north = [2, Y, -1];
    let (mut game, id) = builder(
        GameType::Survival,
        "minecraft:comparator",
        &[(UNDER, Block::STONE), (north, Block::REDSTONE_BLOCK)],
    );
    click(&mut game, id, UNDER, false);
    for _ in 0..2 {
        game.tick();
    }
    assert_eq!(game.chunks.output_of(CELL), 15);
}

#[test]
fn an_observer_watches_what_the_player_who_places_it_looks_at() {
    for (yaw, facing) in [
        (0.0, properties::Facing::South),
        (90.0, properties::Facing::West),
        (180.0, properties::Facing::North),
        (-90.0, properties::Facing::East),
    ] {
        let edits = [(UNDER, Block::STONE)];
        let (mut game, id) = builder(GameType::Survival, "minecraft:observer", &edits);
        game.players.get_mut(&id).unwrap().player.yaw = yaw;
        click(&mut game, id, UNDER, false);
        let [x, y, z] = CELL;
        let state = game.chunks.block_state(x, y, z).unwrap();
        assert_eq!(state.get(properties::FACING), Some(facing), "{yaw}");
    }
}

/// A grindstone goes on the floor, a wall or a ceiling, turned as a lever is, opens its window,
/// and stays when what it was placed against goes.
#[test]
fn a_cartography_table_is_placed_and_opens() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:cartography_table", &[]);
    click(&mut game, id, UNDER, false);
    assert_eq!(block_at(&game, CELL), Block::CARTOGRAPHY_TABLE);
    assert_eq!(held(&game, id, 0), 2);
    game.tick();
    packets(&mut game, id);
    click(&mut game, id, CELL, false);
    let opened = packets(&mut game, id)
        .iter()
        .any(|packet| matches!(packet, Clientbound::OpenScreen(open) if open.menu.0 == 24));
    assert!(opened);
}

#[test]
fn a_grindstone_is_placed_on_every_face_and_needs_no_support() {
    use properties::{Face, Facing};
    let support = [2, Y + 2, 0];
    let mut cases = Vec::new();
    for (yaw, facing) in [
        (0.0, Facing::South),
        (90.0, Facing::West),
        (180.0, Facing::North),
        (-90.0, Facing::East),
    ] {
        cases.push((UNDER, Direction::Up, yaw, CELL, Face::Floor, facing));
        let below = [2, Y + 1, 0];
        cases.push((support, Direction::Down, yaw, below, Face::Ceiling, facing));
    }
    for (face, cell, facing) in [
        (Direction::North, [2, Y + 2, -1], Facing::North),
        (Direction::South, [2, Y + 2, 1], Facing::South),
        (Direction::West, [1, Y + 2, 0], Facing::West),
        (Direction::East, [3, Y + 2, 0], Facing::East),
    ] {
        cases.push((support, face, 0.0, cell, Face::Wall, facing));
    }
    for (against, clicked, yaw, cell, face, facing) in cases {
        let case = format!("{face:?} {facing:?}");
        let edits = [(support, Block::STONE)];
        let (mut game, id) = builder(GameType::Survival, "minecraft:grindstone", &edits);
        game.players.get_mut(&id).unwrap().player.yaw = yaw;
        click_face(&mut game, id, against, clicked);
        let [x, y, z] = cell;
        let placed = game.chunks.block_state(x, y, z).unwrap();
        assert_eq!(placed.block(), Block::GRINDSTONE, "{case}");
        assert_eq!(placed.get(properties::FACE), Some(face), "{case}");
        assert_eq!(placed.get(properties::FACING), Some(facing), "{case}");
        assert_eq!(held(&game, id, 0), 2, "{case}");

        game.tick();
        packets(&mut game, id);
        click(&mut game, id, cell, false);
        let opened = packets(&mut game, id)
            .iter()
            .any(|packet| matches!(packet, Clientbound::OpenScreen(open) if open.menu.0 == 16));
        assert!(opened, "{case}: no window");

        let air = Block::AIR.default_state();
        game.chunks.change_block(against, air, UPDATE_ALL);
        game.tick();
        assert_eq!(block_at(&game, against), Block::AIR, "{case}");
        assert_eq!(game.chunks.block_state(x, y, z), Some(placed), "{case}");
    }
}

/// Whether a click on the floor builds `item` in the cell at `[2, Y, 0]`, where `summoned`
/// entities stand at `at`.
fn builds_among(item: &str, summoned: &str, at: [f64; 3]) -> bool {
    let (mut game, id) = builder(GameType::Survival, item, &[]);
    let [x, y, z] = at;
    game.run_console(&format!("summon {summoned} {x} {y} {z}"), true);
    assert!(game.entities.store.entities().count() > 0, "{summoned}");
    click(&mut game, id, [2, Y - 1, 0], false);
    let built = block_at(&game, [2, Y, 0]) != Block::AIR;
    assert_eq!(held(&game, id, 0), 3 - i32::from(built), "{summoned}");
    built
}

#[test]
fn creatures_falling_blocks_and_lit_tnt_stand_in_the_way_and_nothing_else() {
    let middle = [2.5, FLOOR, 0.5];
    for (kind, stops) in [
        ("cow", true),
        ("pig", true),
        ("zombie", true),
        ("falling_block", true),
        ("tnt", true),
        (r#"item {Item:{id:"minecraft:stick",count:1}}"#, false),
        ("experience_orb", false),
        ("arrow", false),
        ("snowball", false),
        ("area_effect_cloud", false),
        ("lightning_bolt", false),
    ] {
        // The data follows the position.
        let (name, data) = kind.split_once(' ').unwrap_or((kind, ""));
        let [x, y, z] = middle;
        let (mut game, id) = builder(GameType::Survival, "minecraft:stone", &[]);
        let command = format!("summon {name} {x} {y} {z} {data}");
        game.run_console(command.trim_end(), true);
        assert_eq!(game.entities.store.entities().count(), 1, "{name}");
        click(&mut game, id, [2, Y - 1, 0], false);
        let built = block_at(&game, [2, Y, 0]) != Block::AIR;
        assert_eq!(built, !stops, "{name}");
        assert_eq!(held(&game, id, 0), 3 - i32::from(built), "{name}");
    }
}

#[test]
fn an_entity_is_in_the_way_of_the_shape_of_a_block_and_of_no_more() {
    // A torch has no shape to run into; a carpet is a sixteenth of one.
    assert!(builds_among("minecraft:torch", "cow", [2.5, FLOOR, 0.5]));
    assert!(!builds_among(
        "minecraft:white_carpet",
        "cow",
        [2.5, FLOOR, 0.5]
    ));
    assert!(builds_among(
        "minecraft:white_carpet",
        "cow",
        [2.5, FLOOR + 0.0625, 0.5]
    ));
    // A cow is 0.9 wide: it reaches into the cell from 0.45 off and no further, on each side,
    // across the border of the sections at z = 0 too.
    for [dx, dz] in [[-0.44, 0.5], [1.44, 0.5], [0.5, -0.44], [0.5, 1.44]] {
        let at = [2.0 + dx, FLOOR, dz];
        assert!(!builds_among("minecraft:stone", "cow", at), "{at:?}");
    }
    for [dx, dz] in [[-0.46, 0.5], [1.46, 0.5], [0.5, -0.46], [0.5, 1.46]] {
        let at = [2.0 + dx, FLOOR, dz];
        assert!(builds_among("minecraft:stone", "cow", at), "{at:?}");
    }
    // 1.4 high: its head is in the cell from below.
    assert!(!builds_among(
        "minecraft:stone",
        "cow",
        [2.5, FLOOR - 1.3, 0.5]
    ));
}
