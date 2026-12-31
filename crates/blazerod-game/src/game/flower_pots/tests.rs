use blazerod_data::{Block, BlockState, Item};
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use super::{content, potted};
use crate::collision::BlockView;
use crate::game::movement::tests::FLOOR;
use crate::game::place::tests::{builder, click, click_face, give};
use crate::game::{Game, SHIFT};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
const AT: [i32; 3] = [2, Y, 2];

fn set(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, UPDATE_ALL);
}

fn pot(game: &Game) -> Block {
    game.chunks.block_state(2, Y, 2).unwrap().block()
}

/// A player with 3 of `item` beside the pot `block`.
fn beside(mode: GameType, item: &str, block: Block) -> (Game, i32) {
    let (mut game, id) = builder(mode, item, &[]);
    set(&mut game, AT, block.default_state());
    (game, id)
}

fn slot(game: &Game, id: i32, slot: usize) -> Option<(Item, i32)> {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

fn hand(game: &Game, id: i32) -> usize {
    game.players[&id].player.selected_slot.into()
}

fn sneak(game: &mut Game, id: i32) {
    game.players
        .get_mut(&id)
        .unwrap()
        .body
        .data
        .set_flag(SHIFT, true);
}

#[test]
fn every_potted_plant_has_its_item_and_goes_back_into_its_pot() {
    let potted_blocks: Vec<Block> = (0..)
        .map_while(Block::from_id)
        .filter(|block| block.name().starts_with("minecraft:potted_"))
        .collect();
    assert_eq!(potted_blocks.len(), 39);
    for block in potted_blocks {
        let item = content(block).unwrap_or_else(|| panic!("{}", block.name()));
        assert_eq!(potted(item), Some(block));
    }
    assert_eq!(content(Block::FLOWER_POT), None);
    assert_eq!(potted(Item::STONE), None);
}

#[test]
fn a_plant_goes_into_an_empty_pot_and_comes_back_to_the_hand() {
    let (mut game, id) = beside(GameType::Survival, "minecraft:poppy", Block::FLOWER_POT);
    let held = hand(&game, id);
    click(&mut game, id, AT, false);
    assert_eq!(pot(&game), Block::POTTED_POPPY);
    assert_eq!(slot(&game, id, held), Some((Item::POPPY, 2)));
    // A full one takes another plant for nothing.
    click(&mut game, id, AT, false);
    assert_eq!(slot(&game, id, held), Some((Item::POPPY, 2)));
    assert_eq!(pot(&game), Block::POTTED_POPPY);
    // With something which is not one, the plant comes out and joins the others.
    let more = Slot::Stack(Stack::plain(Item::POPPY, 2));
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[1] = more;
    give(&mut game, id, 0, "minecraft:stone", 1, Vec::new());
    click_face(&mut game, id, AT, Face::Up);
    assert_eq!(pot(&game), Block::FLOWER_POT);
    assert!(game.chunks.block_state(2, Y + 1, 2).unwrap().air());
    assert_eq!(slot(&game, id, held), Some((Item::STONE, 1)));
    assert_eq!(slot(&game, id, 1), Some((Item::POPPY, 3)));
    // An empty one keeps the click and places nothing.
    click_face(&mut game, id, AT, Face::Up);
    assert!(game.chunks.block_state(2, Y + 1, 2).unwrap().air());
    assert_eq!(slot(&game, id, held), Some((Item::STONE, 1)));
    // Sneaking, the block is placed.
    sneak(&mut game, id);
    click_face(&mut game, id, AT, Face::Up);
    let above = game.chunks.block_state(2, Y + 1, 2).unwrap().block();
    assert_eq!(above, Block::STONE);
}

#[test]
fn the_other_hand_pots_a_plant_but_takes_none() {
    let (mut game, id) = beside(GameType::Creative, "minecraft:stone", Block::FLOWER_POT);
    give(&mut game, id, 40, "minecraft:fern", 2, Vec::new());
    click(&mut game, id, AT, true);
    assert_eq!(pot(&game), Block::POTTED_FERN);
    // A creative player keeps the plant.
    assert_eq!(slot(&game, id, OFFHAND), Some((Item::FERN, 2)));
    give(&mut game, id, 40, "minecraft:stone", 1, Vec::new());
    click(&mut game, id, AT, true);
    assert_eq!(pot(&game), Block::POTTED_FERN);
}

#[test]
fn a_plant_with_no_room_is_thrown_down_and_a_spectator_takes_none() {
    let (mut game, id) = beside(GameType::Survival, "minecraft:stone", Block::POTTED_CACTUS);
    for slot in 0..36 {
        give(&mut game, id, slot, "minecraft:stone", 64, Vec::new());
    }
    click(&mut game, id, AT, false);
    assert_eq!(pot(&game), Block::FLOWER_POT);
    let items = game.items();
    let dropped: Vec<_> = items
        .iter()
        .map(|i| (i.stack.kind.item, i.stack.count))
        .collect();
    assert_eq!(dropped, [(Item::CACTUS, 1)]);

    let (mut game, id) = beside(GameType::Spectator, "minecraft:stone", Block::POTTED_CACTUS);
    click(&mut game, id, AT, false);
    assert_eq!(pot(&game), Block::POTTED_CACTUS);
}
