//! The window of an enchanting table. In its menu: the item 0, the lapis lazuli 1, the storage
//! from 2 and the hotbar from 29.

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput::{self, Pickup, QuickMove, Swap};
use blazerod_text::Text;
use blazerod_world::save::{GameType, Spawn};

use super::bookshelves;
use super::grindstone_tests::{entry, written};
use super::tests::{use_block, window};
use crate::collision::BlockView as _;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Inventory, Slot};
use crate::player::{JoinRules, Player};
use crate::world_change::UPDATE_CLIENTS;

const AT: [i32; 3] = [2, FLOOR as i32, 0];
const STORAGE: i16 = 2;
const SEED: i32 = 829;

fn set(game: &mut Game, [x, y, z]: [i32; 3], block: Block) {
    let at = [AT[0] + x, AT[1] + y, AT[2] + z];
    game.chunks
        .change_block(at, block.default_state(), UPDATE_CLIENTS);
}

/// The places of the bookshelves around the table.
fn places() -> Vec<[i32; 3]> {
    let mut all = Vec::new();
    for y in 0..=1 {
        for x in -2i32..=2 {
            for z in -2i32..=2 {
                if x.abs() == 2 || z.abs() == 2 {
                    all.push([x, y, z]);
                }
            }
        }
    }
    all
}

/// A player of level `level` with these stacks in their storage and `shelves` bookshelves
/// around the table, its window open.
fn open(mode: GameType, level: i32, shelves: usize, stacks: &[&str]) -> (Game, i32) {
    let (mut game, id) = world(mode, &[(AT, Block::ENCHANTING_TABLE)]);
    for place in places().into_iter().take(shelves) {
        set(&mut game, place, Block::BOOKSHELF);
    }
    let list = (9..).zip(stacks);
    let list = list.map(|(slot, text)| Tag::Compound(entry(slot, text)));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(list.collect()));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&file);
    player.xp_level = level;
    player.xp_seed = SEED;
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    (game, id)
}

/// The same with the stacks shift-clicked into the table.
fn loaded(level: i32, shelves: usize, stacks: &[&str]) -> (Game, i32) {
    let (mut game, id) = open(GameType::Survival, level, shelves, stacks);
    for slot in (STORAGE..).take(stacks.len()) {
        click(&mut game, id, slot, 0, QuickMove);
    }
    (game, id)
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

fn press(game: &mut Game, id: i32, button: i32) {
    let container = window(game, id);
    game.input(id, Input::ContainerButton { container, button })
        .unwrap();
}

fn at(game: &Game, id: i32, menu: i16) -> Option<String> {
    let inventory = game.players[&id].player.inventory();
    let slot = inventory.slot_at(menu as usize).unwrap();
    match &inventory.slots[slot] {
        Slot::Stack(stack) => Some(written(stack)),
        _ => None,
    }
}

fn data(game: &Game, id: i32) -> [i16; 10] {
    game.players[&id].player.inventory().offer_data().unwrap()
}

/// The values the client was told, by ID, and the pitches of the sounds of the table.
fn told(game: &mut Game, id: i32) -> (Vec<(i16, i16)>, Vec<f32>) {
    let sent = packets(game, id);
    let values = sent.iter().filter_map(|packet| match packet {
        Clientbound::ContainerSetData(data) => Some((data.id, data.value)),
        _ => None,
    });
    let used = super::openers::sound("minecraft:block.enchantment_table.use").unwrap();
    let pitches = sent.iter().filter_map(|packet| match packet {
        Clientbound::Sound(sound) => {
            assert_eq!(sound.sound.registered(), Some(used));
            assert_eq!((sound.source, sound.volume), (VarInt(4), 1.0));
            Some(sound.pitch)
        }
        _ => None,
    });
    (values.collect(), pitches.collect())
}

#[test]
fn a_right_click_opens_the_table_and_tells_its_ten_values() {
    let (mut game, id) = open(GameType::Survival, 0, 0, &[]);
    game.tick();
    let sent = packets(&mut game, id);
    let opened = sent.iter().find_map(|packet| match packet {
        Clientbound::OpenScreen(open) => Some(open.menu),
        _ => None,
    });
    assert_eq!(opened, Some(VarInt(14)));
    let values: Vec<(i16, i16)> = sent
        .iter()
        .filter_map(|packet| match packet {
            Clientbound::ContainerSetData(data) => Some((data.id, data.value)),
            _ => None,
        })
        .collect();
    let none = [0, 0, 0, SEED as i16, -1, -1, -1, -1, -1, -1];
    assert_eq!(values, (0..).zip(none).collect::<Vec<_>>());
    assert_eq!(game.players[&id].player.inventory().menu_len(), 38);
}

/// The new window has nothing of the one before: its values are all sent again.
#[test]
fn a_table_opened_again_is_told_its_values_again() {
    let (mut game, id) = open(GameType::Survival, 0, 0, &[]);
    game.tick();
    assert_eq!(told(&mut game, id).0.len(), 10);
    game.input(id, Input::CloseContainer).unwrap();
    use_block(&mut game, id, AT, false);
    game.tick();
    assert_eq!(told(&mut game, id).0.len(), 10);
}

#[test]
fn a_named_table_gives_its_name_to_the_window() {
    let (mut game, id) = open(GameType::Survival, 0, 0, &[]);
    game.input(id, Input::CloseContainer).unwrap();
    let title = |game: &mut Game| {
        use_block(game, id, AT, false);
        let title = packets(game, id)
            .into_iter()
            .find_map(|packet| match packet {
                Clientbound::OpenScreen(open) => Some(open.title.0.to_vec()),
                _ => None,
            });
        game.input(id, Input::CloseContainer).unwrap();
        title.expect("a window")
    };
    let encoded = |text: Text| {
        let mut bytes = Vec::new();
        blazerod_nbt::write_network(Some(&text.to_nbt()), &mut bytes).unwrap();
        bytes
    };
    let generic = encoded(Text::translatable("container.enchant"));
    assert_eq!(title(&mut game), generic);
    let mut entity = Compound::new();
    entity.insert("id", Tag::String("minecraft:enchanting_table".into()));
    for (key, value) in ["x", "y", "z"].into_iter().zip(AT) {
        entity.insert(key, Tag::Int(value));
    }
    entity.insert("CustomName", Tag::String("Runes".into()));
    game.chunks.keep_block_entity(AT, entity);
    assert_eq!(title(&mut game), encoded(Text::literal("Runes")));
}

/// `EnchantingTableBlock` has no `useItemOn`: the off hand's block is placed on it, and the
/// main hand's click opens it whatever it holds.
#[test]
fn a_block_in_hand_opens_the_table_or_is_placed_from_the_off_hand() {
    let (mut game, id) = open(GameType::Survival, 0, 0, &["stone 2"]);
    click(&mut game, id, STORAGE, 40, Swap);
    game.input(id, Input::CloseContainer).unwrap();
    use_block(&mut game, id, AT, true);
    assert_eq!(window(&game, id), 0);
    let above = game.chunks.block_state(AT[0], AT[1] + 1, AT[2]).unwrap();
    assert_eq!(above.block(), Block::STONE);

    let (mut game, id) = open(GameType::Survival, 0, 0, &["stone 2"]);
    click(&mut game, id, STORAGE, 0, Swap);
    game.input(id, Input::CloseContainer).unwrap();
    use_block(&mut game, id, AT, false);
    assert_ne!(window(&game, id), 0);
}

#[test]
fn bookshelves_two_blocks_away_count_unless_something_is_between() {
    let (mut game, _) = open(GameType::Survival, 0, 0, &[]);
    let count = |game: &Game| {
        let [x, y, z] = AT;
        bookshelves(&game.chunks, blazerod_protocol::BlockPos { x, y, z })
    };
    assert_eq!((places().len(), count(&game)), (32, 0));
    for (found, place) in (1..).zip(places()) {
        set(&mut game, place, Block::BOOKSHELF);
        assert_eq!(count(&game), found, "{place:?}");
    }
    // What a block replaces lets through, anything else does not. Halfway is rounded towards
    // the table, at the height of the shelf.
    for (between, lost) in [
        ([1, 0, 0], 3),
        ([-1, 1, 0], 3),
        ([0, 0, -1], 3),
        ([0, 1, 1], 3),
        // Halfway to a corner only that corner.
        ([1, 0, 1], 1),
        ([-1, 1, -1], 1),
    ] {
        set(&mut game, between, Block::SHORT_GRASS);
        assert_eq!(count(&game), 32, "{between:?}");
        set(&mut game, between, Block::STONE);
        assert_eq!(32 - count(&game), lost, "{between:?}");
        set(&mut game, between, Block::AIR);
    }
    // Neither one block further nor one lower or higher.
    let (mut game, _) = open(GameType::Survival, 0, 0, &[]);
    for place in [[3, 0, 0], [2, 2, 0], [2, -1, 0], [1, 0, 0]] {
        set(&mut game, place, Block::BOOKSHELF);
    }
    assert_eq!(count(&game), 0);
}

#[test]
fn the_offers_come_with_an_enchantable_item_and_go_with_it() {
    let (mut game, id) = loaded(30, 15, &["diamond_sword 1"]);
    game.tick();
    let offered = data(&game, id);
    assert!(offered[..3].iter().all(|&cost| cost > 0), "{offered:?}");
    assert!(offered[4..].iter().all(|&clue| clue >= 0), "{offered:?}");
    assert_eq!(offered[2], 30);
    let (values, _) = told(&mut game, id);
    assert!(values.contains(&(2, 30)), "{values:?}");
    // The same item gives the same offers again, none once it is out.
    click(&mut game, id, 0, 0, QuickMove);
    assert_eq!(data(&game, id)[..3], [0, 0, 0]);
    let (again, id2) = loaded(30, 15, &["diamond_sword 1"]);
    assert_eq!(data(&again, id2), offered);
    let (game, id) = loaded(30, 15, &["diamond_sword 1 sharpness=1"]);
    assert_eq!(data(&game, id)[..3], [0, 0, 0]);
    let (game, id) = loaded(30, 15, &["stone 1"]);
    assert_eq!(data(&game, id)[..3], [0, 0, 0]);
}

#[test]
fn an_offer_costs_its_place_and_needs_the_levels_shown() {
    for button in 0..3 {
        let price = button + 1;
        let (mut game, id) = loaded(40, 15, &["diamond_sword 1", "lapis_lazuli 5"]);
        // The two were shift-clicked: the lapis lazuli to its slot.
        assert_eq!(at(&game, id, 1), Some("lapis_lazuli 5".to_owned()));
        told(&mut game, id);
        press(&mut game, id, button);
        game.tick();
        let enchanted = at(&game, id, 0).unwrap();
        assert!(enchanted.starts_with("diamond_sword 1 "), "{enchanted}");
        assert_eq!(
            at(&game, id, 1),
            Some(format!("lapis_lazuli {}", 5 - price))
        );
        let player = &game.players[&id].player;
        assert_eq!(player.xp_level, 40 - price);
        assert_ne!(player.xp_seed, SEED);
        let seed = player.xp_seed as i16;
        let (values, pitches) = told(&mut game, id);
        assert!(
            values.contains(&(3, seed)) && values.contains(&(0, 0)),
            "{values:?}"
        );
        assert_eq!(pitches.len(), 1);
        assert!((0.9..1.0).contains(&pitches[0]), "{pitches:?}");
    }
}

#[test]
fn a_book_becomes_an_enchanted_book() {
    let (mut game, id) = loaded(30, 15, &["book 3", "lapis_lazuli 3"]);
    // One item only goes in.
    assert_eq!(at(&game, id, 0), Some("book 1".to_owned()));
    press(&mut game, id, 2);
    let made = at(&game, id, 0).unwrap();
    assert!(made.starts_with("enchanted_book 1 "), "{made}");
    assert_eq!(at(&game, id, 1), None);
}

#[test]
fn a_choice_which_is_not_paid_changes_nothing() {
    let stacks = ["diamond_sword 1", "lapis_lazuli 3"];
    let unchanged = |game: &Game, id, level: i32, lapis: &str| {
        assert_eq!(at(game, id, 0), Some("diamond_sword 1".to_owned()));
        assert_eq!(at(game, id, 1), Some(lapis.to_owned()));
        assert_eq!(game.players[&id].player.xp_level, level);
        assert_eq!(game.players[&id].player.xp_seed, SEED);
    };
    let (mut game, id) = loaded(40, 15, &stacks);
    for button in [-1, 3, i32::MAX, i32::MIN, 256] {
        press(&mut game, id, button);
    }
    unchanged(&game, id, 40, "lapis_lazuli 3");
    // The third offer needs 30 levels, and three lapis lazuli.
    let (mut game, id) = loaded(29, 15, &stacks);
    press(&mut game, id, 2);
    unchanged(&game, id, 29, "lapis_lazuli 3");
    let (mut game, id) = loaded(40, 15, &["diamond_sword 1", "lapis_lazuli 2"]);
    press(&mut game, id, 2);
    unchanged(&game, id, 40, "lapis_lazuli 2");
    // The level an offer shows is enough, one less is not.
    let (mut game, id) = loaded(30, 0, &["diamond_sword 1", "lapis_lazuli 1"]);
    let need = i32::from(data(&game, id)[0]);
    game.players.get_mut(&id).unwrap().player.xp_level = need - 1;
    press(&mut game, id, 0);
    assert_eq!(at(&game, id, 1), Some("lapis_lazuli 1".to_owned()));
    game.players.get_mut(&id).unwrap().player.xp_level = need;
    press(&mut game, id, 0);
    assert_eq!(at(&game, id, 1), None);
    assert_eq!(game.players[&id].player.xp_level, need - 1);
}

#[test]
fn creative_needs_no_lapis_and_no_levels_but_loses_what_it_has() {
    let stacks = ["diamond_sword 1", "lapis_lazuli 4"];
    let (mut game, id) = open(GameType::Creative, 1, 15, &stacks);
    click(&mut game, id, STORAGE, 0, QuickMove);
    click(&mut game, id, STORAGE + 1, 0, QuickMove);
    press(&mut game, id, 2);
    assert_eq!(at(&game, id, 1), Some("lapis_lazuli 4".to_owned()));
    let made = at(&game, id, 0).unwrap();
    assert!(made.starts_with("diamond_sword 1 "), "{made}");
    assert_eq!(game.players[&id].player.xp_level, 0);
}

#[test]
fn the_slots_take_one_item_and_lapis_lazuli_and_give_them_back() {
    let stacks = ["book 5", "lapis_lazuli 9", "stone 2"];
    let (mut game, id) = open(GameType::Survival, 0, 0, &stacks);
    // Stone has no place in the slot of the lapis lazuli.
    click(&mut game, id, STORAGE + 2, 0, Pickup);
    click(&mut game, id, 1, 0, Pickup);
    assert_eq!(at(&game, id, 1), None);
    click(&mut game, id, 0, 0, Pickup);
    assert_eq!(at(&game, id, 0), Some("stone 1".to_owned()));
    click(&mut game, id, STORAGE + 2, 0, Pickup);
    click(&mut game, id, STORAGE + 1, 0, QuickMove);
    assert_eq!(at(&game, id, 1), Some("lapis_lazuli 9".to_owned()));
    // With the input taken, a shift click moves nothing from the storage.
    click(&mut game, id, STORAGE, 0, QuickMove);
    assert_eq!(at(&game, id, STORAGE), Some("book 5".to_owned()));
    // Back from the table to the end of the hotbar.
    click(&mut game, id, 1, 0, QuickMove);
    assert_eq!(at(&game, id, 37), Some("lapis_lazuli 9".to_owned()));
    click(&mut game, id, 0, 0, QuickMove);
    // It joins the stone left in the storage.
    assert_eq!(at(&game, id, STORAGE + 2), Some("stone 2".to_owned()));
}

#[test]
fn closing_gives_back_both_inputs() {
    let (mut game, id) = loaded(0, 0, &["diamond_sword 1", "lapis_lazuli 2"]);
    game.input(id, Input::CloseContainer).unwrap();
    let inventory = game.players[&id].player.inventory();
    let held: Vec<String> = inventory
        .slots
        .iter()
        .filter_map(|slot| match slot {
            Slot::Stack(stack) => Some(written(stack)),
            _ => None,
        })
        .collect();
    assert_eq!(held.len(), 2, "{held:?}");
}

#[test]
fn the_seed_is_kept_in_the_file_and_drawn_for_a_file_without_one() {
    let (mut game, id) = open(GameType::Survival, 0, 0, &[]);
    game.input(id, Input::CloseContainer).unwrap();
    let spawn = Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    let mut file = game.players[&id].player.save(1);
    assert_eq!(file.get("XpSeed"), Some(&Tag::Int(SEED)));
    let position = [0.5, FLOOR, 0.5];
    let read = Player::join(Some(file.clone()), &rules, |_, _| position).unwrap();
    assert_eq!(read.xp_seed, SEED);
    // A file without a seed gets one at the table, a new player keeps none.
    file.insert("XpSeed", Tag::Int(0));
    for (data, drawn) in [(Some(file), true), (None, false)] {
        let read = Player::join(data, &rules, |_, _| position).unwrap();
        *game.players.get_mut(&id).unwrap().player = read;
        use_block(&mut game, id, AT, false);
        assert_eq!(game.players[&id].player.xp_seed != 0, drawn);
    }
}

#[test]
fn the_window_closes_without_its_table() {
    let (mut game, id) = open(GameType::Survival, 0, 0, &[]);
    assert_ne!(window(&game, id), 0);
    set(&mut game, [0, 0, 0], Block::STONE);
    game.tick();
    assert_eq!(window(&game, id), 0);
}
