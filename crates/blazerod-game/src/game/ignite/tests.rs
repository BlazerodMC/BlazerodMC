use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::crafting;
use crate::game::Game;
use crate::game::movement::tests::world_of;
use crate::game::place::Click;
use crate::inventory::Slot;

/// The first air above the stone of the flat world.
const Y: i32 = -60;
const AT: [i32; 3] = [8, Y, 8];
const ABOVE: [i32; 3] = [8, Y + 1, 8];

/// A survival player holding `item`, one flint and steel or two charges, and `state` at [`AT`].
fn holding(item: Item, state: BlockState) -> (Game, i32) {
    let (mut game, id) = world_of(GameType::Survival, &[(AT, state)]);
    let playing = game.players.get_mut(&id).expect("player");
    playing.player.position = [8.5, f64::from(Y), 5.5];
    let count = if item == Item::FLINT_AND_STEEL { 1 } else { 2 };
    let stack = crafting::stack(item, count, None);
    playing.player.inventory_mut().slots[0] = Slot::Stack(stack);
    playing.player.selected_slot = 0;
    (game, id)
}

/// A right click on the upper face of the block at `pos`.
fn click(game: &mut Game, id: i32, [x, y, z]: [i32; 3]) {
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: false,
    };
    game.place(id, click);
}

fn block(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("loaded")
}

fn held(game: &Game, id: i32) -> (i32, i32) {
    match &game.players[&id].player.inventory().slots[0] {
        Slot::Stack(stack) => (
            stack.count,
            stack.durability().map_or(0, |(damage, _)| damage),
        ),
        _ => (0, 0),
    }
}

#[test]
fn a_fire_is_lit_on_a_block_and_goes_on() {
    let stone = Block::STONE.default_state();
    for (item, after) in [(Item::FLINT_AND_STEEL, (1, 1)), (Item::FIRE_CHARGE, (1, 0))] {
        let (mut game, id) = holding(item, stone);
        click(&mut game, id, AT);
        assert_eq!(block(&game, ABOVE).block(), Block::FIRE, "{item:?}");
        assert_eq!(held(&game, id), after, "{item:?}");
        // It has its tick: on stone it dies.
        for _ in 0..2000 {
            game.tick();
        }
        assert_eq!(block(&game, ABOVE).block(), Block::AIR, "{item:?}");
    }
}

#[test]
fn soul_soil_gets_soul_fire_and_a_taken_face_lights_nothing() {
    let (mut game, id) = holding(Item::FLINT_AND_STEEL, Block::SOUL_SOIL.default_state());
    click(&mut game, id, AT);
    assert_eq!(block(&game, ABOVE).block(), Block::SOUL_FIRE);
    // Nothing more, and nothing is worn.
    click(&mut game, id, AT);
    assert_eq!(held(&game, id), (1, 1));
}

#[test]
fn candles_and_campfires_light_out_of_water() {
    for block_of in [Block::CANDLE, Block::CAMPFIRE, Block::CANDLE_CAKE] {
        let unlit = block_of.default_state().set(properties::LIT, false);
        let (mut game, id) = holding(Item::FIRE_CHARGE, unlit.expect("lit"));
        click(&mut game, id, AT);
        let lit = block(&game, AT).get(properties::LIT);
        assert_eq!(lit, Some(true), "{block_of:?}");
        assert_eq!(held(&game, id), (1, 0));
    }
    let wet = Block::CANDLE.default_state();
    let wet = wet.set(properties::WATERLOGGED, true).expect("wet");
    let (mut game, id) = holding(Item::FIRE_CHARGE, wet);
    click(&mut game, id, AT);
    assert_eq!(block(&game, AT), wet);
}

#[test]
fn a_creative_player_keeps_the_charge_and_what_is_lit_is_not_lit_again() {
    let unlit = Block::CANDLE.default_state().set(properties::LIT, false);
    let (mut game, id) = holding(Item::FIRE_CHARGE, unlit.expect("lit"));
    let player = &mut game.players.get_mut(&id).expect("player").player;
    player.abilities.instabuild = true;
    click(&mut game, id, AT);
    assert_eq!(block(&game, AT).get(properties::LIT), Some(true));
    assert_eq!(held(&game, id), (2, 0));
    // Nor is it lit again: above a candle no fire holds, so nothing is spent.
    let lit = block(&game, AT);
    let (mut game, id) = holding(Item::FIRE_CHARGE, lit);
    click(&mut game, id, AT);
    assert_eq!(held(&game, id), (2, 0));
    assert_eq!(block(&game, AT), lit);
    assert_eq!(block(&game, ABOVE).block(), Block::AIR);
}
