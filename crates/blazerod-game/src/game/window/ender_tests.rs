//! The ender chest: what each player keeps in it, its lid and what it is heard as.

use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::save::GameType;

use super::container_tests::{AT, EAST, open, player, set, survival};
use super::opener_tests::{close, join, seen, ticks};
use super::tests::{left, told, window};
use crate::collision::BlockView;
use crate::game::breaking::tests::dig;
use crate::game::movement::tests::packets;
use crate::game::{Game, Input};
use crate::inventory::{Inventory, Slot, Stack};

const DIAMOND: &str = "minecraft:diamond";
/// The first menu slot of the hotbar under the 27 of the chest.
const HOTBAR: i16 = 54;

fn entry(slot: i8, item: &str, count: i32) -> Tag {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(slot));
    entry.insert("id", Tag::String(item.into()));
    entry.insert("count", Tag::Int(count));
    Tag::Compound(entry)
}

/// The slot, item and count of what the player keeps, as their file says it.
fn saved(game: &Game, id: i32) -> Vec<(i32, String, i32)> {
    let mut file = Compound::new();
    game.players[&id].player.inventory().write(&mut file);
    listed(&file)
}

fn listed(file: &Compound) -> Vec<(i32, String, i32)> {
    let Some(Tag::List(list)) = file.get("EnderItems") else {
        return Vec::new();
    };
    let of = |tag: &Tag| {
        let Tag::Compound(entry) = tag else {
            return None;
        };
        let slot = match entry.get("Slot")? {
            Tag::Byte(slot) => i32::from(*slot),
            _ => return None,
        };
        let Some(Tag::String(item)) = entry.get("id") else {
            return None;
        };
        let count = match entry.get("count") {
            Some(Tag::Int(count)) => *count,
            _ => 1,
        };
        Some((slot, item.to_string_lossy(), count))
    };
    list.iter().filter_map(of).collect()
}

fn keeps(game: &mut Game, id: i32, entries: Vec<Tag>) {
    let mut file = Compound::new();
    file.insert("EnderItems", Tag::List(entries));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&file);
}

/// The counts the menu slot shows, from the cursor after it is picked up.
fn taken(game: &mut Game, id: i32, slot: i16) -> i32 {
    left(game, id, slot);
    let cursor = game.players[&id].player.inventory().cursor.clone();
    left(game, id, slot);
    cursor.map_or(0, |stack| stack.count)
}

#[test]
fn it_opens_as_three_rows_with_its_lid_and_its_sounds() {
    let (mut game, id) = survival(Block::ENDER_CHEST, &[]);
    seen(&mut game, id);
    open(&mut game, id, AT);
    game.tick();
    assert_eq!(
        seen(&mut game, id),
        [
            "ender_chest.open 4 4 4",
            "event 0 minecraft:ender_chest 1 1"
        ]
    );
    close(&mut game, id);
    game.tick();
    assert_eq!(
        seen(&mut game, id),
        [
            "ender_chest.close 4 4 4",
            "event 0 minecraft:ender_chest 1 0"
        ]
    );
    open(&mut game, id, AT);
    let title = packets(&mut game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::OpenScreen(open) => Some((open.menu.0, open.title.0.to_vec())),
            _ => None,
        });
    let mut expected = Vec::new();
    let text = blazerod_text::Text::translatable("container.enderchest");
    blazerod_nbt::write_network(Some(&text.to_nbt()), &mut expected).unwrap();
    assert_eq!(title, Some((2, expected)));
}

#[test]
fn the_others_see_the_arm_of_who_opens_it() {
    let (mut game, first) = survival(Block::ENDER_CHEST, &[]);
    let second = join(&mut game, first);
    // Both move, so that who sees whom is examined again.
    for _ in 0..4 {
        for (player, x) in [(first, 0.5), (second, 1.5)] {
            game.input(player, Input::ChunkBatch(64.0)).unwrap();
            let at = [x, f64::from(AT[1]), 0.5];
            crate::game::movement::tests::go(&mut game, player, at, true);
            game.update_view(player);
        }
        game.tick();
    }
    packets(&mut game, second);
    open(&mut game, first, AT);
    game.tick();
    let arm = |packet: &Clientbound| matches!(packet, Clientbound::SwingAnimation(_));
    assert!(packets(&mut game, second).iter().any(arm));
}

#[test]
fn what_is_put_in_follows_the_player_from_chest_to_chest() {
    let (mut game, first) = survival(Block::ENDER_CHEST, &[]);
    keeps(&mut game, first, vec![entry(26, DIAMOND, 7)]);
    set(&mut game, EAST, Block::ENDER_CHEST.default_state());
    let second = join(&mut game, first);
    open(&mut game, first, AT);
    assert_eq!(taken(&mut game, first, 26), 7);
    // From the last slot to the first.
    left(&mut game, first, 26);
    left(&mut game, first, 0);
    close(&mut game, first);
    assert_eq!(saved(&game, first), [(0, DIAMOND.to_owned(), 7)]);
    open(&mut game, first, EAST);
    assert_eq!(taken(&mut game, first, 0), 7);
    // Another player has their own, at the same chest.
    open(&mut game, second, EAST);
    assert_eq!(taken(&mut game, second, 0), 0);
    assert_eq!(saved(&game, second), []);
}

#[test]
fn a_block_which_conducts_redstone_above_keeps_it_shut() {
    for (over, opens) in [(Block::STONE, false), (Block::GLASS, true)] {
        let (mut game, id) = survival(Block::ENDER_CHEST, &[]);
        set(&mut game, [AT[0], AT[1] + 1, AT[2]], over.default_state());
        seen(&mut game, id);
        open(&mut game, id, AT);
        assert_eq!(window(&game, id) != 0, opens, "{over:?}");
        assert_eq!(seen(&mut game, id).is_empty(), !opens, "{over:?}");
    }
}

#[test]
fn a_spectator_opens_nothing() {
    let (mut game, id) = player(GameType::Spectator, Block::ENDER_CHEST, &[]);
    open(&mut game, id, AT);
    assert_eq!(window(&game, id), 0);
}

#[test]
fn a_broken_chest_shuts_the_window_and_the_player_keeps_everything() {
    let (mut game, id) = survival(Block::ENDER_CHEST, &[(0, DIAMOND, 5)]);
    open(&mut game, id, AT);
    left(&mut game, id, HOTBAR);
    left(&mut game, id, 3);
    set(&mut game, AT, Block::AIR.default_state());
    // A click before the next tick takes nothing.
    left(&mut game, id, 3);
    game.tick();
    assert_eq!(window(&game, id), 0);
    assert!(
        told(&mut game, id)
            .iter()
            .any(|seen| seen.starts_with("close"))
    );
    assert_eq!(saved(&game, id), [(3, DIAMOND.to_owned(), 5)]);
    let inventory = game.players[&id].player.inventory();
    assert!(
        inventory.slots[..36]
            .iter()
            .all(|slot| *slot == Slot::Empty)
    );
    // A new one starts with its lid down, however the old one was left.
    set(&mut game, AT, Block::ENDER_CHEST.default_state());
    seen(&mut game, id);
    open(&mut game, id, AT);
    game.tick();
    assert_eq!(
        seen(&mut game, id),
        [
            "ender_chest.open 4 4 4",
            "event 0 minecraft:ender_chest 1 1"
        ]
    );
}

#[test]
fn the_count_is_checked_again_while_someone_looks() {
    let (mut game, first) = survival(Block::ENDER_CHEST, &[]);
    let second = join(&mut game, first);
    open(&mut game, first, AT);
    open(&mut game, second, AT);
    ticks(&mut game, 12);
    seen(&mut game, second);
    // Twice: the check comes again after itself.
    ticks(&mut game, 5);
    assert_eq!(
        seen(&mut game, second),
        ["event 0 minecraft:ender_chest 1 2"]
    );
    close(&mut game, first);
    game.tick();
    assert_eq!(
        seen(&mut game, second),
        ["event 0 minecraft:ender_chest 1 1"]
    );
}

#[test]
fn only_the_27_slots_of_the_file_are_read_and_the_rest_is_kept() {
    let (mut game, id) = survival(Block::ENDER_CHEST, &[]);
    let unknown = entry(1, "minecraft:not_an_item", 2);
    keeps(
        &mut game,
        id,
        vec![
            entry(2, DIAMOND, 1),
            unknown.clone(),
            entry(27, DIAMOND, 3),
            entry(2, DIAMOND, 9),
            entry(6, DIAMOND, 5),
            entry(7, DIAMOND, 4),
            entry(7, "minecraft:not_an_item", 8),
        ],
    );
    open(&mut game, id, AT);
    // The last entry of a slot wins, unless it cannot be read and another can; what cannot
    // be read holds its place.
    assert_eq!(taken(&mut game, id, 7), 4);
    assert_eq!(taken(&mut game, id, 2), 9);
    left(&mut game, id, 2);
    left(&mut game, id, 1);
    let cursor = game.players[&id].player.inventory().cursor.clone();
    assert_eq!(cursor.map(|stack| stack.count), Some(9));
    left(&mut game, id, 4);
    close(&mut game, id);
    let mut file = Compound::new();
    file.insert(
        "EnderItems",
        Tag::List(vec![
            entry(2, DIAMOND, 1),
            unknown.clone(),
            entry(27, DIAMOND, 3),
            entry(2, DIAMOND, 9),
            entry(6, DIAMOND, 5),
            entry(7, DIAMOND, 4),
            entry(7, "minecraft:not_an_item", 8),
        ]),
    );
    game.players[&id].player.inventory().write(&mut file);
    let expected = [
        (1, "minecraft:not_an_item".to_owned(), 2),
        (27, DIAMOND.to_owned(), 3),
        (6, DIAMOND.to_owned(), 5),
        (7, DIAMOND.to_owned(), 4),
        (7, "minecraft:not_an_item".to_owned(), 8),
        (4, DIAMOND.to_owned(), 9),
    ];
    assert_eq!(listed(&file), expected);
}

#[test]
fn what_is_no_list_is_left_as_it_is() {
    let mut file = Compound::new();
    file.insert("EnderItems", Tag::Int(4));
    let inventory = Inventory::read(&file);
    assert!(
        inventory
            .ender
            .iter()
            .all(|slot| matches!(slot, Slot::Unreadable(_)))
    );
    let before = file.clone();
    inventory.write(&mut file);
    assert_eq!(file, before);
}

/// What the ender chest holds is not on the player: a death drops none of it.
#[test]
fn a_death_drops_nothing_of_the_ender_chest() {
    let (mut game, id) = survival(Block::AIR, &[]);
    keeps(&mut game, id, vec![entry(3, DIAMOND, 7)]);
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    game.tick();
    assert_eq!(game.items().iter().count(), 0);
    assert_eq!(saved(&game, id), [(3, DIAMOND.to_owned(), 7)]);
}

/// Mined with a pickaxe it is eight obsidian, with silk touch itself.
#[test]
fn a_mined_one_drops_obsidian_or_itself() {
    for (silk, expected) in [(false, (Item::OBSIDIAN, 8)), (true, (Item::ENDER_CHEST, 1))] {
        let (mut game, id) = survival(Block::ENDER_CHEST, &[]);
        let mut raw = Compound::new();
        raw.insert("id", Tag::String("minecraft:netherite_pickaxe".into()));
        if silk {
            let mut levels = Compound::new();
            levels.insert("minecraft:silk_touch", Tag::Int(1));
            let mut components = Compound::new();
            components.insert("minecraft:enchantments", Tag::Compound(levels));
            raw.insert("components", Tag::Compound(components));
        }
        let pickaxe = Stack::new(Item::NETHERITE_PICKAXE, 1, raw);
        let player = &mut game.players.get_mut(&id).unwrap().player;
        player.on_ground = true;
        player.inventory_mut().slots[0] = Slot::Stack(pickaxe);
        let [x, y, z] = AT;
        let at = BlockPos { x, y, z };
        dig(&mut game, id, Kind::StartDestroyBlock, at, 1);
        ticks(&mut game, 80);
        dig(&mut game, id, Kind::StopDestroyBlock, at, 2);
        assert!(game.chunks.block_state(x, y, z).unwrap().air());
        let dropped = game.items().iter();
        let dropped: Vec<_> = dropped
            .map(|one| (one.stack.kind.item, one.stack.count))
            .collect();
        assert_eq!(dropped, [expected], "silk touch: {silk}");
    }
}
