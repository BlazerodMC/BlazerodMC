//! The windows of barrels and chests.

use std::time::Instant;

use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput;
use blazerod_text::Text;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::tests::{alone, inventory, left, on_the_ground, told, use_block, window};
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, arrive, packets, world};
use crate::game::{Game, Input, SHIFT};
use crate::inventory::Slot;
use crate::loaded_chunks::LoadedChunk;
use crate::world_change::UPDATE_ALL;

pub(super) const AT: [i32; 3] = [2, FLOOR as i32, 0];
/// East of [`AT`]: the right half of a chest facing north whose left half is there.
pub(super) const EAST: [i32; 3] = [3, FLOOR as i32, 0];
const PLANKS: &str = "minecraft:oak_planks";
const STICK: &str = "minecraft:stick";
/// Where the storage and the hotbar start in the menu of a single and of a double chest.
pub(super) const SINGLE: [i16; 2] = [27, 54];
const DOUBLE: [i16; 2] = [54, 81];

pub(super) fn set(game: &mut Game, at: [i32; 3], state: BlockState) {
    assert!(game.chunks.change_block(at, state, UPDATE_ALL));
}

pub(super) fn half(kind: properties::Type) -> BlockState {
    let chest = Block::CHEST.default_state();
    chest.set(properties::TYPE, kind).unwrap()
}

/// A player with these stacks next to `block`.
pub(super) fn player(mode: GameType, block: Block, stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    if block != Block::AIR {
        set(&mut game, AT, block.default_state());
    }
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = inventory(stacks);
    packets(&mut game, id);
    (game, id)
}

pub(super) fn survival(block: Block, stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    player(GameType::Survival, block, stacks)
}

/// The same next to a double chest, its left half at [`AT`].
pub(super) fn double(stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = survival(Block::AIR, stacks);
    set(&mut game, AT, half(properties::Type::Left));
    set(&mut game, EAST, half(properties::Type::Right));
    packets(&mut game, id);
    (game, id)
}

pub(super) fn sneak(game: &mut Game, id: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
}

pub(super) fn open(game: &mut Game, id: i32, at: [i32; 3]) {
    use_block(game, id, at, false);
}

fn shift(game: &mut Game, id: i32, slot: i16) {
    let input = Input::Click {
        container: window(game, id),
        slot,
        button: 0,
        input: ContainerInput::QuickMove,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

/// The occupied slots of the container at `at`.
fn holds(game: &mut Game, at: [i32; 3]) -> Vec<(usize, &'static str, i32)> {
    let slots = game.chunks.container(at).unwrap().iter().enumerate();
    slots
        .filter_map(|(at, slot)| match slot {
            Slot::Stack(stack) => Some((at, stack.kind.item.name(), stack.count)),
            _ => None,
        })
        .collect()
}

/// The title of the next window opened among what the client was told.
pub(super) fn title(game: &mut Game, id: i32) -> Vec<u8> {
    let found = packets(game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::OpenScreen(open) => Some(open.title.0.to_vec()),
            _ => None,
        });
    found.expect("a window")
}

pub(super) fn encoded(text: &Text) -> Vec<u8> {
    let mut bytes = Vec::new();
    blazerod_nbt::write_network(Some(&text.to_nbt()), &mut bytes).unwrap();
    bytes
}

/// Gives the container at `at` a field of its block entity.
pub(super) fn field(game: &mut Game, at: [i32; 3], name: &str, value: Tag) {
    let mut entity = game.chunks.block_entity(at).unwrap().clone();
    entity.insert(name, value);
    game.chunks.fill_container(at, entity);
}

#[test]
fn a_barrel_and_a_chest_open_and_keep_what_is_moved_in() {
    for (block, name) in [
        (Block::BARREL, "container.barrel"),
        (Block::CHEST, "container.chest"),
        (Block::TRAPPED_CHEST, "container.chest"),
    ] {
        let (mut game, id) = survival(block, &[(9, PLANKS, 5), (0, STICK, 3)]);
        open(&mut game, id, AT);
        assert_eq!(title(&mut game, id), encoded(&Text::translatable(name)));
        assert_eq!(window(&game, id), 1);
        shift(&mut game, id, SINGLE[0]);
        shift(&mut game, id, SINGLE[1]);
        assert_eq!(holds(&mut game, AT), [(0, PLANKS, 5), (1, STICK, 3)]);
        // And to the chunk, for its file.
        game.chunks.take_changed(Instant::now());
        let entity = game.chunks.block_entity(AT).unwrap();
        assert!(matches!(entity.get("Items"), Some(Tag::List(items)) if items.len() == 2));
        game.input(id, Input::CloseContainer).unwrap();
        assert_eq!(game.players[&id].player.inventory().container_len(), 0);
        open(&mut game, id, AT);
        // Back to the end of the hotbar first.
        shift(&mut game, id, 0);
        assert_eq!(holds(&mut game, AT), [(1, STICK, 3)]);
        let kept = &game.players[&id].player.inventory().slots[8];
        assert!(matches!(kept, Slot::Stack(stack) if stack.count == 5));
    }
}

#[test]
fn a_double_chest_shows_its_right_half_first() {
    for clicked in [AT, EAST] {
        let (mut game, id) = double(&[(9, PLANKS, 5)]);
        open(&mut game, id, clicked);
        assert_eq!(told(&mut game, id), ["open 1 5"]);
        // The last slot of the first half, then the first of the second.
        left(&mut game, id, DOUBLE[0]);
        left(&mut game, id, 26);
        assert_eq!(holds(&mut game, EAST), [(26, PLANKS, 5)]);
        left(&mut game, id, 26);
        left(&mut game, id, 27);
        assert_eq!(holds(&mut game, AT), [(0, PLANKS, 5)]);
        assert_eq!(holds(&mut game, EAST), []);
    }
}

#[test]
fn a_chest_takes_the_custom_name_of_either_half() {
    let (mut game, id) = double(&[]);
    open(&mut game, id, AT);
    let generic = Text::translatable("container.chestDouble");
    assert_eq!(title(&mut game, id), encoded(&generic));
    for (at, name) in [(AT, "left"), (EAST, "right")] {
        field(&mut game, at, "CustomName", Tag::String(name.into()));
        open(&mut game, id, AT);
        assert_eq!(title(&mut game, id), encoded(&Text::literal(name)));
    }
}

#[test]
fn a_full_block_above_shuts_a_chest_and_not_a_barrel() {
    let above = |at: [i32; 3]| [at[0], at[1] + 1, at[2]];
    for (block, over, opens) in [
        (Block::CHEST, Block::STONE, false),
        (Block::CHEST, Block::GLASS, true),
        (Block::BARREL, Block::STONE, true),
    ] {
        let (mut game, id) = survival(block, &[]);
        set(&mut game, above(AT), over.default_state());
        open(&mut game, id, AT);
        assert_eq!(window(&game, id), i32::from(opens), "{over:?}");
    }
    // Above either half.
    for blocked in [AT, EAST] {
        for clicked in [AT, EAST] {
            let (mut game, id) = double(&[]);
            set(&mut game, above(blocked), Block::STONE.default_state());
            open(&mut game, id, clicked);
            assert_eq!(window(&game, id), 0);
        }
    }
}

#[test]
fn sneaking_with_an_item_places_and_a_spectator_only_looks() {
    let (mut game, id) = survival(Block::BARREL, &[(0, STICK, 1)]);
    sneak(&mut game, id);
    open(&mut game, id, AT);
    assert_eq!(window(&game, id), 0);
    // With nothing in either hand, sneaking changes nothing.
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = inventory(&[]);
    open(&mut game, id, AT);
    assert_eq!(window(&game, id), 1);

    let (mut game, id) = player(GameType::Spectator, Block::BARREL, &[(9, PLANKS, 5)]);
    let dirt = {
        let held = game.players[&id].player.inventory().slots[9].clone();
        let mut slots = game.chunks.container(AT).unwrap().to_vec();
        slots[0] = held;
        slots
    };
    game.chunks.set_container(AT, &dirt);
    sneak(&mut game, id);
    open(&mut game, id, AT);
    assert_eq!(window(&game, id), 1);
    assert_eq!(told(&mut game, id), ["open 1 2"]);
    shift(&mut game, id, 0);
    left(&mut game, id, 0);
    assert_eq!(holds(&mut game, AT), [(0, PLANKS, 5)]);
    assert!(game.players[&id].player.inventory().cursor.is_none());
}

#[test]
fn those_who_look_in_the_same_chest_see_each_others_changes() {
    let (mut game, first) = double(&[(9, PLANKS, 5)]);
    let second = arrive(&mut game, GameType::Survival, 2);
    let position = game.players[&first].player.position;
    game.players.get_mut(&second).unwrap().player.position = position;
    open(&mut game, first, AT);
    open(&mut game, second, EAST);
    game.tick();
    packets(&mut game, second);
    shift(&mut game, first, DOUBLE[0]);
    game.tick();
    assert_eq!(alone(&packets(&mut game, second)), [(1, 0, 5)]);
    let seen = game.players[&second].player.inventory().menu();
    assert_eq!(seen[0].count, 5);
    // Both take the same stack: the second one finds nothing.
    left(&mut game, second, 0);
    left(&mut game, first, 0);
    assert!(game.players[&first].player.inventory().cursor.is_none());
    assert!(game.players[&second].player.inventory().cursor.is_some());
    assert_eq!(holds(&mut game, EAST), []);
}

#[test]
fn a_chest_broken_or_left_behind_closes_and_nothing_is_doubled() {
    for broken in [Some(AT), Some(EAST), None] {
        let (mut game, id) = double(&[(9, PLANKS, 5), (10, STICK, 3)]);
        open(&mut game, id, AT);
        shift(&mut game, id, DOUBLE[0]);
        left(&mut game, id, DOUBLE[0] + 1);
        told(&mut game, id);
        match broken {
            Some(at) => set(&mut game, at, Block::AIR.default_state()),
            None => game.players.get_mut(&id).unwrap().player.position[0] -= 20.0,
        }
        // A click before the next tick takes nothing.
        left(&mut game, id, 0);
        game.tick();
        assert_eq!(window(&game, id), 0, "{broken:?}");
        let told = told(&mut game, id);
        assert!(told.contains(&"close 1".to_owned()), "{told:?}");
        let inventory = game.players[&id].player.inventory();
        assert_eq!(inventory.container_len(), 0);
        assert!(inventory.cursor.is_none());
        // The cursor went back.
        assert!(matches!(&inventory.slots[0], Slot::Stack(stack) if stack.count == 3));
        if broken != Some(EAST) {
            assert_eq!(holds(&mut game, EAST), [(0, PLANKS, 5)]);
        }
    }
}

#[test]
fn leaving_or_dying_drops_the_cursor_and_the_chest_keeps_its_items() {
    for dies in [false, true] {
        let (mut game, id) = survival(Block::CHEST, &[(9, PLANKS, 5), (10, STICK, 3)]);
        open(&mut game, id, AT);
        shift(&mut game, id, SINGLE[0]);
        left(&mut game, id, SINGLE[0] + 1);
        if dies {
            assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
            for _ in 0..20 {
                game.tick();
            }
            assert_eq!(window(&game, id), 0);
            assert_eq!(game.players[&id].player.inventory().container_len(), 0);
        } else {
            let (_, saved) = game.leave(id).unwrap();
            let inventory = saved.inventory();
            assert!(inventory.is_put_away() && inventory.container_len() == 0);
        }
        assert_eq!(on_the_ground(&game), [(STICK, 3)]);
        assert_eq!(holds(&mut game, AT), [(0, PLANKS, 5)]);
    }
}

#[test]
fn a_loot_table_and_a_lock_keep_a_container_shut() {
    let mut lock = Compound::new();
    lock.insert("items", Tag::String("minecraft:stick".into()));
    for (name, value) in [
        ("LootTable", Tag::String("minecraft:chests/x".into())),
        ("lock", Tag::Compound(lock)),
    ] {
        let (mut game, id) = survival(Block::CHEST, &[]);
        let mut entity = game.chunks.block_entity(AT).unwrap().clone();
        entity.insert(name, value.clone());
        game.chunks.keep_block_entity(AT, entity);
        open(&mut game, id, AT);
        assert_eq!(window(&game, id), 0, "{name}");
        let kept = game.chunks.block_entity(AT).unwrap();
        assert_eq!(kept.get(name), Some(&value));
    }
}

/// A slot past the window's is not one of the player's.
#[test]
fn a_slot_past_the_window_is_ignored() {
    let (mut game, id) = survival(Block::CHEST, &[(9, PLANKS, 5)]);
    open(&mut game, id, AT);
    for slot in [63, 90, i16::MAX] {
        left(&mut game, id, slot);
        shift(&mut game, id, slot);
    }
    assert!(game.players[&id].player.inventory().cursor.is_none());
    assert_eq!(holds(&mut game, AT), []);
}

/// Broken and put back before the click: the window stays, over the new, empty chest.
#[test]
fn a_click_sees_what_the_container_holds_now() {
    let (mut game, id) = survival(Block::CHEST, &[(9, PLANKS, 5)]);
    open(&mut game, id, AT);
    shift(&mut game, id, SINGLE[0]);
    set(&mut game, AT, Block::AIR.default_state());
    set(&mut game, AT, Block::CHEST.default_state());
    left(&mut game, id, 0);
    assert!(game.players[&id].player.inventory().cursor.is_none());
    assert_eq!(holds(&mut game, AT), []);
}

/// The writer marks as saved the chunk it was given: a click made meanwhile goes to a copy.
#[test]
fn a_click_during_a_write_is_written_again() {
    let (mut game, id) = survival(Block::BARREL, &[(9, PLANKS, 5)]);
    open(&mut game, id, AT);
    game.chunks.take_written();
    game.chunks.applied(u64::MAX);
    let handed_over = |game: &mut Game| {
        let chunk = ChunkPos { x: 0, z: 0 };
        let written = game.chunks.take_changed(Instant::now()).into_iter();
        let mut ours = written.filter(|written| written.chunk.pos() == chunk);
        ours.next().expect("to be written")
    };
    let items = |written: &LoadedChunk| {
        let saved = written.saved().unwrap();
        let entity = saved.block_entity(AT[0], AT[1], AT[2]).unwrap();
        match entity.get("Items") {
            Some(Tag::List(items)) => items.len(),
            _ => 0,
        }
    };
    let mut writing = handed_over(&mut game);
    // In, then out again.
    for (slot, held) in [(SINGLE[0], 1), (0, 0)] {
        shift(&mut game, id, slot);
        writing.mark_saved();
        writing = handed_over(&mut game);
        assert_eq!(items(&writing), held);
    }
}

/// The items of the player, on the ground, and in those of these containers which give them.
fn count(game: &mut Game, id: i32, containers: &[[i32; 3]]) -> i32 {
    let one = |slot: &Slot| match slot {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    };
    let inventory = game.players[&id].player.inventory();
    let own: i32 = inventory.slots[..41].iter().map(one).sum();
    let carried = inventory.cursor.as_ref().map_or(0, |stack| stack.count);
    let ground: i32 = on_the_ground(game).iter().map(|&(_, count)| count).sum();
    let mut held = 0;
    for &at in containers {
        let slots = game.chunks.container(at).unwrap_or_default();
        held += slots.iter().map(one).sum::<i32>();
    }
    own + carried + ground + held
}

/// A container replaced by one whose loot table is not rolled has no slots to show: the window
/// closes, without which a click moves items between the wrong slots, or to none.
#[test]
fn a_container_replaced_by_an_unrolled_one_closes_the_window() {
    for (block, replaced) in [
        (None, EAST),
        (None, AT),
        (Some(Block::CHEST), AT),
        (Some(Block::BARREL), AT),
    ] {
        let stacks = [(9, PLANKS, 5), (0, STICK, 3)];
        let (mut game, id, containers, storage) = match block {
            Some(block) => {
                let (game, id) = survival(block, &stacks);
                (game, id, vec![AT], SINGLE)
            }
            None => {
                let (game, id) = double(&stacks);
                (game, id, vec![AT, EAST], DOUBLE)
            }
        };
        open(&mut game, id, AT);
        // Into the first half, then into the other.
        shift(&mut game, id, storage[0]);
        if block.is_none() {
            left(&mut game, id, storage[1]);
            left(&mut game, id, 27);
        }
        let was = game
            .chunks
            .block_state(replaced[0], replaced[1], replaced[2]);
        set(&mut game, replaced, Block::AIR.default_state());
        set(&mut game, replaced, was.unwrap());
        // What the old one let out as it went is not counted here.
        game.chunks.removed_entities.clear();
        let mut entity = game.chunks.block_entity(replaced).unwrap().clone();
        entity.insert("LootTable", Tag::String("minecraft:chests/x".into()));
        game.chunks.keep_block_entity(replaced, entity);
        let before = count(&mut game, id, &containers);
        // Out of the window, onto the cursor and back, and into it.
        left(&mut game, id, 0);
        left(&mut game, id, 27);
        for slot in [storage[0], storage[1]] {
            shift(&mut game, id, slot);
        }
        game.tick();
        let after = count(&mut game, id, &containers);
        assert_eq!(after, before, "{block:?} {replaced:?}");
        assert_eq!(window(&game, id), 0, "{block:?} {replaced:?}");
    }
}

#[test]
fn a_hopper_opens_as_a_menu_of_five_slots() {
    let (mut game, id) = survival(Block::HOPPER, &[]);
    open(&mut game, id, AT);
    game.tick();
    let found = packets(&mut game, id);
    let screen = found.iter().find_map(|packet| match packet {
        Clientbound::OpenScreen(open) => Some((open.menu, open.title.0.to_vec())),
        _ => None,
    });
    let title = encoded(&Text::translatable("container.hopper"));
    assert_eq!(screen, Some((blazerod_protocol::VarInt(17), title)));
    let slots = found.iter().find_map(|packet| match packet {
        Clientbound::ContainerSetContent(content) => Some(content.items.0.len()),
        _ => None,
    });
    assert_eq!(slots, Some(5 + 36));
}

#[test]
fn who_looks_into_a_barrel_sees_what_a_hopper_puts_in() {
    let (mut game, id) = survival(Block::BARREL, &[]);
    open(&mut game, id, AT);
    game.tick();
    packets(&mut game, id);
    let above = [AT[0], AT[1] + 1, AT[2]];
    set(&mut game, above, Block::HOPPER.default_state());
    let mut slots = game.chunks.container(above).unwrap().to_vec();
    slots[0] = Slot::Stack(crate::inventory::Stack::plain(
        blazerod_data::Item::STONE,
        1,
    ));
    game.chunks.set_container(above, &slots);
    game.tick();
    assert!(packets(&mut game, id).iter().any(|packet| matches!(
        packet,
        Clientbound::ContainerSetSlot(_) | Clientbound::ContainerSetContent(_)
    )));
}

#[test]
fn droppers_and_dispensers_open_as_a_square_and_schedule_no_tick_for_it() {
    let kinds = [
        (Block::DROPPER, "container.dropper"),
        (Block::DISPENSER, "container.dispenser"),
    ];
    for (block, name) in kinds {
        let (mut game, id) = survival(block, &[]);
        set(
            &mut game,
            [AT[0], AT[1] + 1, AT[2]],
            Block::STONE.default_state(),
        );
        open(&mut game, id, AT);
        game.tick();
        let found = packets(&mut game, id);
        let screen = found.iter().find_map(|packet| match packet {
            Clientbound::OpenScreen(open) => Some((open.menu, open.title.0.to_vec())),
            _ => None,
        });
        let title = encoded(&Text::translatable(name));
        assert_eq!(screen, Some((blazerod_protocol::VarInt(6), title)));
        assert!(game.chunks.openers(AT).is_none());
    }
}

/// Nothing is made or lost by any click on the window of a dropper, a double click and a
/// close included.
#[test]
fn no_click_on_a_dropper_makes_or_loses_an_item() {
    let stacks = [
        (9, PLANKS, 40),
        (10, PLANKS, 40),
        (0, STICK, 3),
        (1, PLANKS, 64),
    ];
    let (mut game, id) = survival(Block::DROPPER, &stacks);
    let all = count(&mut game, id, &[AT]);
    let mut seed = 7_u32;
    let mut next = |bound: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % bound
    };
    let kinds = [
        ContainerInput::Pickup,
        ContainerInput::QuickMove,
        ContainerInput::Swap,
        ContainerInput::PickupAll,
        ContainerInput::Throw,
        ContainerInput::Clone,
    ];
    for round in 0..3000 {
        if window(&game, id) == 0 {
            open(&mut game, id, AT);
        }
        if next(40) == 0 {
            game.input(id, Input::CloseContainer).unwrap();
        } else {
            let input = Input::Click {
                container: window(&game, id),
                // Nine of the dropper and 36 of the player.
                slot: next(45) as i16,
                button: next(2) as i8,
                input: kinds[next(6) as usize],
                seen: Default::default(),
            };
            game.input(id, input).unwrap();
        }
        assert_eq!(count(&mut game, id, &[AT]), all, "{round}");
    }
}
