use blazerod_data::{Block, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::give;
use crate::game::window::tests::use_block;
use crate::inventory::Slot;
use crate::item_entity::ItemEntity;

const Y: i32 = FLOOR as i32;
const AT: [i32; 3] = [4, Y, 4];

/// A player with bone meal beside a floor of `ground`, the block at `AT` being `on`.
fn garden(mode: GameType, ground: &str, on: &str) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    let below = Y - 1;
    game.run_console(&format!("fill 0 {below} 0 8 {below} 8 {ground}"), true);
    game.run_console(&format!("setblock 4 {Y} 4 {on}"), true);
    give(&mut game, id, 0, "minecraft:bone_meal", 64, Vec::new());
    (game, id)
}

fn meal(game: &Game, id: i32) -> i32 {
    match &game.players[&id].player.inventory().slots[0] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

/// How many blocks of `wanted` stand in the box above the floor.
fn grown(game: &Game, wanted: &[Block]) -> usize {
    let cells =
        (-8..16).flat_map(|x| (Y..Y + 30).flat_map(move |y| (-8..16).map(move |z| [x, y, z])));
    cells
        .filter(|&[x, y, z]| {
            let state = game.chunks.block_state(x, y, z);
            state.is_some_and(|state| wanted.contains(&state.block()))
        })
        .count()
}

#[test]
fn bone_meal_on_nylium_grows_what_its_nylium_grows() {
    for (ground, own) in [
        ("crimson_nylium", Block::CRIMSON_ROOTS),
        ("warped_nylium", Block::WARPED_ROOTS),
    ] {
        let (mut game, id) = garden(GameType::Survival, ground, "air");
        use_block(&mut game, id, [4, Y - 1, 4], false);
        assert_eq!(meal(&game, id), 63, "{ground}");
        assert!(grown(&game, &[own]) > 3, "{ground}");
    }
    // Under a block, nylium takes none.
    let (mut game, id) = garden(GameType::Survival, "crimson_nylium", "stone");
    use_block(&mut game, id, [4, Y - 1, 4], false);
    assert_eq!(meal(&game, id), 64);
}

#[test]
fn bone_meal_grows_a_huge_fungus_on_its_own_nylium_alone() {
    for (fungus, ground, stem) in [
        ("crimson_fungus", "crimson_nylium", Block::CRIMSON_STEM),
        ("warped_fungus", "warped_nylium", Block::WARPED_STEM),
    ] {
        let (mut game, id) = garden(GameType::Survival, ground, fungus);
        // Two meals in five grow it.
        let mut spent = 0;
        while grown(&game, &[stem]) == 0 {
            use_block(&mut game, id, AT, false);
            spent += 1;
            assert_eq!(meal(&game, id), 64 - spent, "{fungus}");
            assert!(spent < 40, "{fungus} does not grow");
        }
        assert!(grown(&game, &[stem]) >= 4, "{fungus}");
    }
    for (fungus, ground) in [
        ("crimson_fungus", "warped_nylium"),
        ("warped_fungus", "netherrack"),
    ] {
        let (mut game, id) = garden(GameType::Survival, ground, fungus);
        use_block(&mut game, id, AT, false);
        assert_eq!(meal(&game, id), 64, "{fungus} on {ground}");
    }
}

#[test]
fn what_a_planted_fungus_grows_through_is_dropped() {
    let (mut game, id) = garden(GameType::Survival, "crimson_nylium", "crimson_fungus");
    // Roots which hang there with nothing under them, for the stem to grow through: put with no
    // shape looked at, or they would pop at once. The same as a player types.
    for y in Y + 1..Y + 5 {
        game.run_console(&format!("setblock 4 {y} 4 crimson_roots strict"), true);
    }
    packets(&mut game, id);
    let mut spent = 0;
    while grown(&game, &[Block::CRIMSON_STEM]) == 0 {
        use_block(&mut game, id, AT, false);
        spent += 1;
        assert!(spent < 40);
    }
    let items = game.entities.store.of::<ItemEntity>();
    let dropped = items
        .iter()
        .filter(|item| item.stack.kind.item == Item::CRIMSON_ROOTS)
        .count();
    assert_eq!(dropped, 4);
    // Each is seen to break (`destroyBlock`).
    let broken: Vec<i32> = packets(&mut game, id)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::LevelEvent(event) if event.event == 2001 => Some(event.position.y),
            _ => None,
        })
        .collect();
    for y in Y + 1..Y + 5 {
        assert!(broken.contains(&y), "{y} {broken:?}");
    }
}
