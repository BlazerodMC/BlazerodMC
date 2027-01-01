//! The window of a stonecutter. In its menu: the input 0, the result 1, the storage from 2 and
//! the hotbar from 29.

use blazerod_data::{Block, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::UpdateRecipes;
use blazerod_protocol::play::serverbound::ContainerInput::{
    self, Pickup, PickupAll, QuickCraft, QuickMove, Swap, Throw,
};
use blazerod_protocol::{Encode, List, VarInt};
use blazerod_world::save::GameType;

use super::tests::{inventory, use_block, window};
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Slot, recipes_sent};
use crate::world_change::UPDATE_ALL;

const CUTTER: [i32; 3] = [2, FLOOR as i32, 0];
const INPUT: i16 = 0;
const RESULT: i16 = 1;
const STORAGE: i16 = 2;
const HOTBAR: i16 = 29;
/// The `Inventory` slot of the input.
const CELL: usize = 57;
/// Buttons of stone, in the order of the file names of the recipes.
const SLAB: i32 = 9;
const BRICKS: i32 = 8;
const STONE_RECIPES: i32 = 11;

/// A player with these stacks, the stonecutter open.
fn open(mode: GameType, stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(mode, &[(CUTTER, Block::STONECUTTER)]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = inventory(stacks);
    packets(&mut game, id);
    use_block(&mut game, id, CUTTER, false);
    (game, id)
}

fn survival(stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    open(GameType::Survival, stacks)
}

fn click(game: &mut Game, id: i32, slot: i16, button: i8, input: ContainerInput) {
    let container = window(game, id);
    let input = Input::Click {
        container,
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

fn left(game: &mut Game, id: i32, slot: i16) {
    click(game, id, slot, 0, Pickup);
}

fn shift(game: &mut Game, id: i32, slot: i16) {
    click(game, id, slot, 0, QuickMove);
}

fn press(game: &mut Game, id: i32, button: i32) {
    let container = window(game, id);
    game.input(id, Input::ContainerButton { container, button })
        .unwrap();
}

/// What menu slot `menu` shows.
fn at(game: &Game, id: i32, menu: i16) -> Option<(&'static str, i32)> {
    let inventory = game.players[&id].player.inventory();
    match &inventory.slots[inventory.slot_at(menu as usize).unwrap()] {
        Slot::Stack(stack) => Some(name(stack.kind.item, stack.count)),
        _ => None,
    }
}

fn name(item: Item, count: i32) -> (&'static str, i32) {
    (item.name().strip_prefix("minecraft:").unwrap(), count)
}

fn cursor(game: &Game, id: i32) -> Option<(&'static str, i32)> {
    let inventory = game.players[&id].player.inventory();
    let cursor = inventory.cursor.as_ref();
    cursor.map(|stack| name(stack.kind.item, stack.count))
}

fn held(game: &Game, id: i32, slot: usize) -> Option<(&'static str, i32)> {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => Some(name(stack.kind.item, stack.count)),
        _ => None,
    }
}

/// The values of the data slot the client is told, then the sounds it hears.
fn told(game: &mut Game, id: i32) -> (Vec<i16>, usize) {
    let (mut values, mut sounds) = (Vec::new(), 0);
    for packet in packets(game, id) {
        match packet {
            Clientbound::ContainerSetData(data) => {
                assert_eq!(data.id, 0);
                values.push(data.value);
            }
            Clientbound::Sound(_) => sounds += 1,
            _ => {}
        }
    }
    (values, sounds)
}

/// The count, length and FNV-1a of what vanilla encodes: its `RecipeManager` over its own
/// datapack, then `ClientboundUpdateRecipesPacket`'s codec of the stonecutter recipes.
#[test]
fn the_recipes_sent_are_the_bytes_vanilla_sends() {
    let packet = UpdateRecipes {
        item_sets: List(Vec::new()),
        stonecutter_recipes: recipes_sent(),
    };
    let mut bytes = Vec::new();
    packet.stonecutter_recipes.encode(&mut bytes).unwrap();
    assert_eq!(packet.stonecutter_recipes.0.len(), 382);
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    assert_eq!((bytes.len(), hash), (3169, 0x99c3_ce1c_522a_4ece));
}

#[test]
fn a_right_click_opens_the_stonecutter_and_says_nothing_is_chosen() {
    for mode in [GameType::Survival, GameType::Spectator] {
        let (mut game, id) = open(mode, &[]);
        game.tick();
        let sent = packets(&mut game, id);
        let opened = sent.iter().find_map(|packet| match packet {
            Clientbound::OpenScreen(open) => Some(open.menu),
            _ => None,
        });
        assert_eq!(opened, Some(VarInt(25)), "{mode:?}");
        let data: Vec<i16> = sent
            .iter()
            .filter_map(|packet| match packet {
                Clientbound::ContainerSetData(data) => Some(data.value),
                _ => None,
            })
            .collect();
        assert_eq!(data, [-1], "{mode:?}");
        assert_eq!(game.players[&id].player.inventory().menu_len(), 38);
    }
}

#[test]
fn a_button_gives_the_result_and_taking_it_uses_one_input() {
    let (mut game, id) = survival(&[(9, "minecraft:stone", 3)]);
    left(&mut game, id, STORAGE);
    left(&mut game, id, INPUT);
    assert_eq!(at(&game, id, RESULT), None);
    game.tick();
    told(&mut game, id);
    press(&mut game, id, SLAB);
    assert_eq!(at(&game, id, RESULT), Some(("stone_slab", 2)));
    game.tick();
    assert_eq!(told(&mut game, id), (vec![SLAB as i16], 0));
    left(&mut game, id, RESULT);
    assert_eq!(cursor(&game, id), Some(("stone_slab", 2)));
    assert_eq!(at(&game, id, INPUT), Some(("stone", 2)));
    assert_eq!(at(&game, id, RESULT), Some(("stone_slab", 2)));
    // A second one on the same stack, in the same tick: heard once.
    left(&mut game, id, RESULT);
    assert_eq!(cursor(&game, id), Some(("stone_slab", 4)));
    game.tick();
    assert_eq!(told(&mut game, id), (vec![], 1));
    left(&mut game, id, RESULT);
    game.tick();
    // The input is used up: the choice is lost with it.
    assert_eq!(told(&mut game, id), (vec![-1], 1));
    assert_eq!(cursor(&game, id), Some(("stone_slab", 6)));
    assert_eq!(at(&game, id, INPUT), None);
    assert_eq!(at(&game, id, RESULT), None);
}

#[test]
fn only_another_item_loses_the_choice() {
    let stacks = [(9, "minecraft:stone", 2), (10, "minecraft:andesite", 1)];
    let (mut game, id) = survival(&stacks);
    shift(&mut game, id, STORAGE);
    press(&mut game, id, SLAB);
    // Taken off and put back within separate clicks: forgotten.
    left(&mut game, id, INPUT);
    left(&mut game, id, INPUT);
    assert_eq!(at(&game, id, RESULT), None);
    press(&mut game, id, SLAB);
    // Half of it gone, the item stays.
    click(&mut game, id, INPUT, 1, Pickup);
    assert_eq!(at(&game, id, RESULT), Some(("stone_slab", 2)));
    left(&mut game, id, INPUT);
    // Swapped for andesite, which has its own recipes.
    left(&mut game, id, STORAGE + 1);
    left(&mut game, id, INPUT);
    assert_eq!(at(&game, id, INPUT), Some(("andesite", 1)));
    assert_eq!(at(&game, id, RESULT), None);
    assert_eq!(game.players[&id].player.inventory().data_slot(), Some(-1));
}

#[test]
fn a_button_without_a_recipe_or_a_window_changes_nothing() {
    let (mut game, id) = survival(&[(9, "minecraft:stone", 1), (10, "minecraft:dirt", 1)]);
    let buttons = [-1, STONE_RECIPES, 1000, i32::MIN, i32::MAX];
    shift(&mut game, id, STORAGE);
    press(&mut game, id, BRICKS);
    for button in buttons {
        press(&mut game, id, button);
        assert_eq!(at(&game, id, RESULT), Some(("stone_bricks", 1)), "{button}");
    }
    // Another window, the inventory's, or a spectator.
    for container in [0, 2, -1] {
        let button = SLAB;
        game.input(id, Input::ContainerButton { container, button })
            .unwrap();
    }
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    press(&mut game, id, SLAB);
    assert_eq!(at(&game, id, RESULT), Some(("stone_bricks", 1)));
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Survival;
    // No recipe takes dirt.
    shift(&mut game, id, INPUT);
    left(&mut game, id, STORAGE + 1);
    left(&mut game, id, INPUT);
    assert_eq!(at(&game, id, INPUT), Some(("dirt", 1)));
    press(&mut game, id, 0);
    assert_eq!(at(&game, id, RESULT), None);
}

#[test]
fn shift_on_the_result_cuts_everything() {
    let (mut game, id) = survival(&[(9, "minecraft:stone", 40)]);
    shift(&mut game, id, STORAGE);
    press(&mut game, id, SLAB);
    game.tick();
    told(&mut game, id);
    shift(&mut game, id, RESULT);
    // 80 slabs: the hotbar fills from its end.
    assert_eq!(at(&game, id, HOTBAR + 8), Some(("stone_slab", 64)));
    assert_eq!(at(&game, id, HOTBAR + 7), Some(("stone_slab", 16)));
    assert_eq!(at(&game, id, INPUT), None);
    game.tick();
    assert_eq!(told(&mut game, id), (vec![-1], 1));
}

#[test]
fn shift_sends_what_can_be_cut_to_the_input_and_the_rest_across() {
    let stacks = [
        (9, "minecraft:stone", 5),
        (10, "minecraft:andesite", 5),
        (11, "minecraft:dirt", 5),
        (0, "minecraft:stick", 5),
    ];
    let (mut game, id) = survival(&stacks);
    shift(&mut game, id, STORAGE);
    assert_eq!(at(&game, id, INPUT), Some(("stone", 5)));
    // The input taken by another item: it stays where it is.
    shift(&mut game, id, STORAGE + 1);
    assert_eq!(at(&game, id, STORAGE + 1), Some(("andesite", 5)));
    assert_eq!(at(&game, id, HOTBAR + 1), None);
    shift(&mut game, id, STORAGE + 2);
    assert_eq!(at(&game, id, HOTBAR + 1), Some(("dirt", 5)));
    shift(&mut game, id, HOTBAR);
    assert_eq!(at(&game, id, STORAGE), Some(("stick", 5)));
    // And back from the input, from the start of the storage.
    shift(&mut game, id, INPUT);
    assert_eq!(at(&game, id, STORAGE + 2), Some(("stone", 5)));
}

#[test]
fn the_other_gestures_on_the_result_pay_for_it() {
    let (mut game, id) = survival(&[(9, "minecraft:stone", 10)]);
    shift(&mut game, id, STORAGE);
    press(&mut game, id, SLAB);
    // The drop key: one result, then all of them.
    click(&mut game, id, RESULT, 0, Throw);
    assert_eq!(at(&game, id, INPUT), Some(("stone", 9)));
    click(&mut game, id, RESULT, 3, Swap);
    assert_eq!(at(&game, id, HOTBAR + 3), Some(("stone_slab", 2)));
    assert_eq!(at(&game, id, INPUT), Some(("stone", 8)));
    // A double click gathers from the inventory, not from the result.
    left(&mut game, id, HOTBAR + 3);
    click(&mut game, id, HOTBAR, 0, PickupAll);
    assert_eq!(cursor(&game, id), Some(("stone_slab", 2)));
    assert_eq!(at(&game, id, INPUT), Some(("stone", 8)));
    // Nothing is dragged into the result.
    for (slot, button) in [(-999, 0), (RESULT, 1), (HOTBAR, 1), (-999, 2)] {
        click(&mut game, id, slot, button, QuickCraft);
    }
    assert_eq!(at(&game, id, RESULT), Some(("stone_slab", 2)));
    assert_eq!(at(&game, id, HOTBAR), Some(("stone_slab", 2)));
    click(&mut game, id, RESULT, 1, Throw);
    assert_eq!(at(&game, id, INPUT), None);
}

#[test]
fn closing_gives_the_input_back_and_forgets_the_result() {
    for how in ["close", "broken", "leave"] {
        let (mut game, id) = survival(&[(9, "minecraft:stone", 6)]);
        shift(&mut game, id, STORAGE);
        press(&mut game, id, SLAB);
        match how {
            "close" => game.input(id, Input::CloseContainer).unwrap(),
            "broken" => {
                let air = Block::AIR.default_state();
                game.chunks.change_block(CUTTER, air, UPDATE_ALL);
                game.tick();
            }
            _ => {
                let (_, saved) = game.leave(id).unwrap();
                let slots = &saved.inventory().slots;
                assert!(slots.iter().all(|slot| *slot == Slot::Empty), "{how}");
                continue;
            }
        }
        assert_eq!(window(&game, id), 0, "{how}");
        assert_eq!(held(&game, id, 0), Some(("stone", 6)), "{how}");
        assert_eq!(held(&game, id, CELL), None, "{how}");
        assert_eq!(held(&game, id, CELL - 1), None, "{how}");
    }
}

#[test]
fn a_save_keeps_the_input() {
    let (mut game, id) = survival(&[(9, "minecraft:stone", 6)]);
    shift(&mut game, id, STORAGE);
    let (uuid, _, saved) = game.save_players().next().unwrap();
    let back = crate::inventory::Inventory::read(&saved.save(uuid));
    let stone = Item::from_name("minecraft:stone").unwrap();
    assert!(back.slots[..36].iter().any(|slot| matches!(
        slot,
        Slot::Stack(stack) if stack.kind.item == stone && stack.count == 6
    )));
}

#[test]
fn the_off_hand_places_its_block_against_a_stonecutter() {
    // The off hand is `Inventory` slot 40, which the list of the file does not hold.
    let (mut game, id) = world(GameType::Survival, &[(CUTTER, Block::STONECUTTER)]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = inventory(&[(0, "minecraft:stone", 1)]);
    player.inventory_mut().slots.swap(0, 40);
    use_block(&mut game, id, CUTTER, true);
    assert_eq!(window(&game, id), 0);
    let [x, y, z] = CUTTER;
    let above = game.chunks.block_state(x, y + 1, z);
    assert_eq!(above.map(|state| state.block()), Some(Block::STONE));
}

/// `handleContainerButtonClick` asks `stillValid`: the window is only closed by the next tick.
#[test]
fn a_button_of_a_window_no_longer_valid_is_ignored() {
    for broken in [true, false] {
        let (mut game, id) = survival(&[(9, "minecraft:stone", 1)]);
        shift(&mut game, id, STORAGE);
        if broken {
            let air = Block::AIR.default_state();
            game.chunks.change_block(CUTTER, air, UPDATE_ALL);
        } else {
            game.players.get_mut(&id).unwrap().player.position[0] += 20.0;
        }
        press(&mut game, id, BRICKS);
        assert_ne!(window(&game, id), 0, "{broken}");
        assert_eq!(at(&game, id, RESULT), None, "{broken}");
    }
}

/// How many of `item` the statistics say were made.
fn crafted(game: &Game, id: i32, item: Item) -> i32 {
    let stat = crate::stats::Stat::of(blazerod_data::StatType::CRAFTED, item.id());
    game.players[&id].player.statistics.get(stat)
}

#[test]
fn a_cut_taken_by_hand_counts_and_one_shift_clicked_whole_does_not() {
    let (mut game, id) = survival(&[(9, "minecraft:stone", 2)]);
    shift(&mut game, id, STORAGE);
    press(&mut game, id, SLAB);
    left(&mut game, id, RESULT);
    assert_eq!(crafted(&game, id, Item::STONE_SLAB), 2);
    // Vanilla counts what is left of the stack after the move: nothing.
    let (mut game, id) = survival(&[(9, "minecraft:stone", 2)]);
    shift(&mut game, id, STORAGE);
    press(&mut game, id, SLAB);
    shift(&mut game, id, RESULT);
    assert_eq!(at(&game, id, RESULT), None);
    assert_eq!(crafted(&game, id, Item::STONE_SLAB), 0);
}
