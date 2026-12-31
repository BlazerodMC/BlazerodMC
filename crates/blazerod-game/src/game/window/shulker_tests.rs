//! Shulker boxes: what keeps their lid down, what may not go into one, and what they keep.

use blazerod_data::{Block, BlockState, Item};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::{ContainerInput, PlayerActionKind as Kind};
use blazerod_text::Text;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use super::container_tests::{AT, encoded, open, player, set, survival, title};
use super::opener_tests::{close, join, seen, ticks};
use super::tests::{left, told, use_block, window};
use crate::collision::BlockView;
use crate::game::breaking::tests::dig;
use crate::game::broken_tests::lying;
use crate::game::{Game, Input, Interaction};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

const BOX: &str = "minecraft:shulker_box";
const RED: &str = "minecraft:red_shulker_box";
const STONE: &str = "minecraft:stone";
/// The first menu slot of the hotbar under the 27 of the box.
const HOTBAR: i16 = 54;

fn facing(name: &str) -> BlockState {
    let state = Block::SHULKER_BOX.default_state();
    state.with_property("facing", name).unwrap()
}

fn opens(game: &mut Game, id: i32) -> bool {
    close(game, id);
    told(game, id);
    open(game, id, AT);
    told(game, id).iter().any(|line| line.starts_with("open"))
}

fn boxed(game: &mut Game) -> Vec<(Item, i32)> {
    let slots = game.chunks.container(AT).unwrap().iter();
    slots
        .filter_map(|slot| match slot {
            Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
            _ => None,
        })
        .collect()
}

fn click(game: &mut Game, id: i32, slot: i16, button: i8, input: ContainerInput) {
    let input = Input::Click {
        container: window(game, id),
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

#[test]
fn it_opens_as_three_rows_and_its_lid_is_seen_and_heard() {
    let (mut game, first) = survival(Block::SHULKER_BOX, &[]);
    let second = join(&mut game, first);
    seen(&mut game, second);
    told(&mut game, first);
    open(&mut game, first, AT);
    assert_eq!(told(&mut game, first)[0], "open 1 21");
    ticks(&mut game, 1);
    let heard = seen(&mut game, second);
    let name = "minecraft:shulker_box";
    assert!(heard.contains(&format!("event 0 {name} 1 1")), "{heard:?}");
    assert!(
        heard.contains(&"shulker_box.open 4 4 4".to_owned()),
        "{heard:?}"
    );
    open(&mut game, second, AT);
    ticks(&mut game, 30);
    // Counted by who opens and closes, and heard at the first and the last alone.
    let heard = seen(&mut game, second);
    assert_eq!(heard, [format!("event 0 {name} 1 2")]);
    close(&mut game, first);
    ticks(&mut game, 1);
    assert_eq!(seen(&mut game, second), [format!("event 0 {name} 1 1")]);
    close(&mut game, second);
    ticks(&mut game, 1);
    let heard = seen(&mut game, second);
    assert!(heard.contains(&format!("event 0 {name} 1 0")), "{heard:?}");
    assert!(
        heard.contains(&"shulker_box.close 4 4 4".to_owned()),
        "{heard:?}"
    );
}

/// Puts `state` at `at`, whatever is there.
fn put(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, UPDATE_ALL);
}

/// The half of a block which the lid comes out to has to be clear, whichever way it faces.
#[test]
fn a_block_where_the_lid_comes_out_keeps_it_shut() {
    let sides = [
        ("up", [0, 1, 0]),
        ("down", [0, -1, 0]),
        ("north", [0, 0, -1]),
        ("south", [0, 0, 1]),
        ("west", [-1, 0, 0]),
        ("east", [1, 0, 0]),
    ];
    for (name, step) in sides {
        let beside = [0, 1, 2].map(|a| AT[a] + step[a]);
        let other = [0, 1, 2].map(|a| AT[a] - step[a]);
        let (mut game, id) = survival(Block::AIR, &[]);
        put(&mut game, AT, facing(name));
        put(&mut game, beside, Block::AIR.default_state());
        put(&mut game, other, Block::STONE.default_state());
        assert!(opens(&mut game, id), "{name}: clear");
        close(&mut game, id);
        ticks(&mut game, 1);
        put(&mut game, beside, Block::STONE.default_state());
        assert!(!opens(&mut game, id), "{name}: stone");
    }
}

#[test]
fn a_slab_keeps_it_shut_from_its_own_half_alone() {
    for (name, dy, near, far) in [("up", 1, "bottom", "top"), ("down", -1, "top", "bottom")] {
        let beside = [AT[0], AT[1] + dy, AT[2]];
        for (kind, shut) in [(near, true), (far, false)] {
            let (mut game, id) = survival(Block::AIR, &[]);
            put(&mut game, AT, facing(name));
            let state = Block::STONE_SLAB.default_state();
            put(
                &mut game,
                beside,
                state.with_property("type", kind).unwrap(),
            );
            assert_eq!(opens(&mut game, id), !shut, "{name} {kind}");
        }
    }
}

#[test]
fn an_open_lid_lets_another_look_in() {
    let (mut game, first) = survival(Block::SHULKER_BOX, &[]);
    let second = join(&mut game, first);
    open(&mut game, first, AT);
    set(
        &mut game,
        [AT[0], AT[1] + 1, AT[2]],
        Block::STONE.default_state(),
    );
    assert!(opens(&mut game, second));
}

#[test]
fn a_spectator_looks_into_one() {
    let (mut game, id) = player(GameType::Spectator, Block::SHULKER_BOX, &[]);
    assert!(opens(&mut game, id));
}

#[test]
fn no_shulker_box_goes_into_a_shulker_box() {
    let stacks = [(0, BOX, 1), (1, RED, 1), (2, STONE, 5), (40, RED, 1)];
    let (mut game, id) = survival(Block::SHULKER_BOX, &stacks);
    open(&mut game, id, AT);
    // Shift, a click which carries it, the number of its place and the off hand.
    for slot in [HOTBAR, HOTBAR + 1] {
        click(&mut game, id, slot, 0, ContainerInput::QuickMove);
    }
    left(&mut game, id, HOTBAR);
    left(&mut game, id, 0);
    click(&mut game, id, 26, 1, ContainerInput::Pickup);
    // A drag over two of its slots.
    for (slot, button) in [(-999, 0), (3, 1), (4, 1), (-999, 2)] {
        click(&mut game, id, slot, button, ContainerInput::QuickCraft);
    }
    left(&mut game, id, HOTBAR);
    for button in [0, 1, 40] {
        click(&mut game, id, 5, button, ContainerInput::Swap);
    }
    assert_eq!(boxed(&mut game), []);
    // What is not one goes in.
    click(&mut game, id, HOTBAR + 2, 0, ContainerInput::QuickMove);
    assert_eq!(boxed(&mut game), [(Item::STONE, 5)]);
}

#[test]
fn it_is_titled_as_a_shulker_box() {
    let (mut game, id) = survival(Block::SHULKER_BOX, &[]);
    open(&mut game, id, AT);
    let expected = encoded(&Text::translatable("container.shulkerBox"));
    assert_eq!(title(&mut game, id), expected);
}

#[test]
fn a_hopper_puts_what_is_no_shulker_box_into_one() {
    for (held, into) in [(Item::SHULKER_BOX, 0), (Item::STONE, 1)] {
        let (mut game, _) = survival(Block::SHULKER_BOX, &[]);
        let above = [AT[0], AT[1] + 1, AT[2]];
        set(&mut game, above, Block::HOPPER.default_state());
        let mut slots = game.chunks.container(above).unwrap().to_vec();
        slots[0] = Slot::Stack(Stack::plain(held, 1));
        game.chunks.set_container(above, &slots);
        ticks(&mut game, 12);
        assert_eq!(boxed(&mut game).len(), into, "{held:?}");
    }
}

#[test]
fn a_shulker_box_goes_into_a_chest() {
    let (mut game, id) = survival(Block::CHEST, &[(0, BOX, 1)]);
    open(&mut game, id, AT);
    click(&mut game, id, HOTBAR, 0, ContainerInput::QuickMove);
    assert_eq!(boxed(&mut game), [(Item::SHULKER_BOX, 1)]);
}

/// Broken, it is an item with what it held, and placed again it holds it.
#[test]
fn it_keeps_what_it_holds_as_an_item() {
    let (mut game, id) = survival(Block::SHULKER_BOX, &[(0, STONE, 5)]);
    open(&mut game, id, AT);
    click(&mut game, id, HOTBAR, 0, ContainerInput::QuickMove);
    close(&mut game, id);
    game.players.get_mut(&id).unwrap().player.on_ground = true;
    let [x, y, z] = AT;
    let at = BlockPos { x, y, z };
    dig(&mut game, id, Kind::StartDestroyBlock, at, 1);
    ticks(&mut game, 80);
    dig(&mut game, id, Kind::StopDestroyBlock, at, 2);
    assert!(game.chunks.block_state(x, y, z).unwrap().air());
    let dropped: Vec<_> = game.items().iter().map(|item| item.stack.clone()).collect();
    let [stack] = dropped.as_slice() else {
        panic!("{dropped:?}");
    };
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[0] = Slot::Stack(stack.clone());
    // On the floor where it stood.
    use_block(&mut game, id, [x, y - 1, z], false);
    assert_eq!(boxed(&mut game), [(Item::STONE, 5)]);
}

/// How many diamonds lie on the ground loose, and with those inside the boxes there.
fn diamonds(game: &Game) -> (i32, i32) {
    let items = game.items();
    let loose = items
        .iter()
        .filter(|one| one.stack.kind.item == Item::DIAMOND);
    let loose = loose.map(|one| one.stack.count).sum();
    (loose, lying(game, Item::DIAMOND))
}

/// A blast drops what a container which somebody looks into holds, once.
#[test]
fn a_blast_on_an_open_chest_drops_what_it_holds_once() {
    let (mut game, id) = survival(Block::CHEST, &[]);
    open(&mut game, id, AT);
    let mut slots = game.chunks.container(AT).unwrap().to_vec();
    slots[0] = Slot::Stack(Stack::plain(Item::DIAMOND, 3));
    assert!(game.chunks.set_container(AT, &slots));
    let [x, y, z] = AT.map(f64::from);
    game.explode([x - 0.5, y + 0.5, z + 0.5], 4.0, Interaction::Tnt);
    assert_eq!(diamonds(&game), (3, 3));
    ticks(&mut game, 1);
    assert_eq!(window(&game, id), 0);
}

/// Full, looked into, and next to TNT which the blast sets off: the box drops once, with what
/// it holds, which stays in it or is let out by the blast which follows, never lost or doubled.
#[test]
fn a_blast_and_the_one_which_follows_drop_an_open_box_once() {
    // With the first of these seeds the box outlives the second blast, with the second it
    // does not.
    for seed in [6, 0] {
        a_box_blown_twice(seed);
    }
}

fn a_box_blown_twice(seed: i64) {
    let (mut game, id) = survival(Block::SHULKER_BOX, &[]);
    game.loot.level = LegacyRandom::new(seed);
    game.entities.random = LegacyRandom::new(seed + 1000);
    let beside = [AT[0] - 1, AT[1], AT[2] + 1];
    set(&mut game, beside, Block::TNT.default_state());
    open(&mut game, id, AT);
    let mut slots = game.chunks.container(AT).unwrap().to_vec();
    slots[0] = Slot::Stack(Stack::plain(Item::DIAMOND, 3));
    assert!(game.chunks.set_container(AT, &slots));
    let [x, y, z] = AT.map(f64::from);
    game.explode([x - 0.5, y + 0.5, z + 0.5], 4.0, Interaction::Tnt);
    assert_eq!(diamonds(&game), (0, 3));
    // Out of the way of what would be picked up.
    game.players.get_mut(&id).unwrap().player.position[2] += 12.0;
    ticks(&mut game, 40);
    assert_ne!(
        game.chunks
            .block_state(beside[0], beside[1], beside[2])
            .map(|state| state.block()),
        Some(Block::TNT)
    );
    // All three, once: loose if the second blast destroyed the box, else still in it.
    let items = game.items();
    let boxes = items
        .iter()
        .filter(|one| one.stack.kind.item == Item::SHULKER_BOX);
    let boxes = boxes.count();
    let expected = if seed == 6 { ((0, 3), 1) } else { ((3, 3), 0) };
    assert_eq!((diamonds(&game), boxes), expected, "{seed}");
}
