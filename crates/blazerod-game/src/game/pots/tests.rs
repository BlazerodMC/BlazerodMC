use blazerod_data::{Block, Item, properties};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::entity_data::SHIFT;
use crate::game::Game;
use crate::game::broken_tests::lying;
use crate::game::movement::tests::{packets, world};
use crate::game::place::Click;
use crate::inventory::{OFFHAND, Slot};
use crate::world_change::UPDATE_ALL;

const Y: i32 = -59;
const AT: [i32; 3] = [1, Y, 0];

fn pot(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    let state = Block::DECORATED_POT.default_state();
    game.chunks.change_block(AT, state, UPDATE_ALL);
    game.players.get_mut(&id).unwrap().player.position = [0.5, f64::from(Y), 2.5];
    packets(&mut game, id);
    (game, id)
}

fn give(game: &mut Game, id: i32, item: &str, count: i32) {
    let text = format!("{{id:\"minecraft:{item}\",count:{count}}}");
    let units: Vec<u16> = text.encode_utf16().collect();
    let Ok((tag @ Tag::Compound(_), _)) = snbt::parse_argument(&units, 0) else {
        panic!("not a stack: {text}");
    };
    let playing = game.players.get_mut(&id).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    playing.player.inventory_mut().slots[slot] = crate::inventory::read_slot(&tag);
}

fn count(game: &Game, id: i32) -> i32 {
    let playing = &game.players[&id];
    match &playing.player.inventory().slots[usize::from(playing.player.selected_slot)] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn click(game: &mut Game, id: i32, offhand: bool) {
    let [x, y, z] = AT;
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand,
    };
    game.place(id, click);
}

fn inside(game: &mut Game) -> Option<(Item, i32)> {
    match &game.chunks.container(AT)?[0] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

/// The wobbles told since the last call.
fn wobbles(game: &mut Game, id: i32) -> Vec<u8> {
    game.tick();
    let told = packets(game, id).into_iter();
    told.filter_map(|packet| match packet {
        Clientbound::BlockEvent(event) => Some(event.parameter),
        _ => None,
    })
    .collect()
}

#[test]
fn it_takes_one_of_one_kind_at_a_time() {
    let (mut game, id) = pot(GameType::Survival);
    give(&mut game, id, "apple", 3);
    click(&mut game, id, false);
    assert_eq!(wobbles(&mut game, id), [0]);
    click(&mut game, id, false);
    assert_eq!(inside(&mut game), Some((Item::APPLE, 2)));
    assert_eq!(count(&game, id), 1);
    assert_eq!(wobbles(&mut game, id), [0]);
    give(&mut game, id, "stick", 3);
    click(&mut game, id, false);
    assert_eq!(inside(&mut game), Some((Item::APPLE, 2)));
    assert_eq!(count(&game, id), 3);
    assert_eq!(wobbles(&mut game, id), [1]);
}

#[test]
fn a_full_one_and_an_empty_hand_only_shake_it() {
    let (mut game, id) = pot(GameType::Survival);
    give(&mut game, id, "ender_pearl", 16);
    for _ in 0..16 {
        click(&mut game, id, false);
    }
    wobbles(&mut game, id);
    give(&mut game, id, "ender_pearl", 1);
    click(&mut game, id, false);
    assert_eq!(count(&game, id), 1);
    assert_eq!(wobbles(&mut game, id), [1]);
    let slot = usize::from(game.players[&id].player.selected_slot);
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[slot] = Slot::Empty;
    click(&mut game, id, false);
    assert_eq!(inside(&mut game), Some((Item::ENDER_PEARL, 16)));
    assert_eq!(wobbles(&mut game, id), [1]);
    // The off hand does not shake it.
    click(&mut game, id, true);
    assert_eq!(wobbles(&mut game, id), [0_u8; 0]);
}

#[test]
fn who_sneaks_with_something_or_watches_touches_nothing() {
    let (mut game, id) = pot(GameType::Survival);
    give(&mut game, id, "apple", 3);
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
    click(&mut game, id, false);
    assert_eq!(inside(&mut game), None);
    let (mut game, id) = pot(GameType::Spectator);
    give(&mut game, id, "apple", 3);
    click(&mut game, id, false);
    assert_eq!(inside(&mut game), None);
}

#[test]
fn creative_keeps_what_it_puts_in_and_the_off_hand_can_put() {
    let (mut game, id) = pot(GameType::Creative);
    give(&mut game, id, "apple", 3);
    click(&mut game, id, false);
    assert_eq!(count(&game, id), 3);
    let (mut game, id) = pot(GameType::Survival);
    give(&mut game, id, "apple", 3);
    let playing = game.players.get_mut(&id).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    let inventory = playing.player.inventory_mut();
    inventory.slots[OFFHAND] = std::mem::replace(&mut inventory.slots[slot], Slot::Empty);
    click(&mut game, id, true);
    assert_eq!(inside(&mut game), Some((Item::APPLE, 1)));
}

/// What the entry of the pot keeps once the chunk is written.
fn saved(game: &mut Game) -> Compound {
    game.chunks.synced_block_entity(AT).unwrap().clone()
}

#[test]
fn its_stack_is_saved_as_item_and_leaves_with_the_last() {
    let (mut game, id) = pot(GameType::Survival);
    give(&mut game, id, "apple", 3);
    click(&mut game, id, false);
    let entry = saved(&mut game);
    assert!(entry.get("item").is_some() && entry.get("Items").is_none());
    game.chunks.set_slot(AT, 0, Slot::Empty);
    assert!(saved(&mut game).get("item").is_none());
}

#[test]
fn a_comparator_reads_how_full_it_is() {
    let (mut game, id) = pot(GameType::Survival);
    give(&mut game, id, "ender_pearl", 16);
    for _ in 0..8 {
        click(&mut game, id, false);
    }
    let comparator = [AT[0], Y, AT[2] + 1];
    let below = Block::STONE.default_state();
    game.chunks
        .change_block([comparator[0], Y - 1, comparator[2]], below, UPDATE_ALL);
    let state = Block::COMPARATOR.default_state();
    let state = state.set(properties::FACING, properties::Facing::North);
    game.chunks
        .change_block(comparator, state.expect("a comparator"), UPDATE_ALL);
    click(&mut game, id, false);
    for _ in 0..4 {
        game.tick();
    }
    // Nine of the sixteen a pot can hold.
    assert_eq!(game.chunks.comparator_output(comparator), 8);
}

#[test]
fn a_hopper_fills_it_and_one_under_it_takes_from_it() {
    let (mut game, _) = pot(GameType::Survival);
    let above = [AT[0], Y + 1, AT[2]];
    let hopper = Block::HOPPER.default_state();
    game.chunks.change_block(above, hopper, UPDATE_ALL);
    let apples = crate::crafting::stack(Item::APPLE, 2, None);
    game.chunks.set_slot(above, 0, Slot::Stack(apples));
    for _ in 0..20 {
        game.tick();
    }
    assert_eq!(inside(&mut game), Some((Item::APPLE, 2)));
    let below = [AT[0], Y - 1, AT[2]];
    game.chunks.change_block(below, hopper, UPDATE_ALL);
    for _ in 0..20 {
        game.tick();
    }
    assert_eq!(inside(&mut game), None);
}

fn there(game: &Game) -> bool {
    let [x, y, z] = AT;
    let state = game.chunks.block_state(x, y, z).unwrap();
    state.block() == Block::DECORATED_POT
}

#[test]
fn a_projectile_breaks_it_unless_the_rule_or_its_shooter_says_no() {
    let (mut game, id) = pot(GameType::Survival);
    let uuid = Some(game.players[&id].uuid);
    game.game_rules.values.projectiles_can_break_blocks = false;
    game.shatter_pot(AT, uuid);
    assert!(there(&game));
    game.game_rules.values.projectiles_can_break_blocks = true;
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Adventure;
    game.shatter_pot(AT, uuid);
    assert!(there(&game));
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Survival;
    let mut sherds = Compound::new();
    for side in ["back", "left", "right", "front"] {
        let mut brick = Compound::new();
        brick.insert("id", Tag::String("minecraft:brick".into()));
        sherds.insert(side, Tag::Compound(brick));
    }
    let mut fields = Compound::new();
    fields.insert("sherds", Tag::Compound(sherds));
    game.chunks.fill_container(AT, fields);
    game.shatter_pot(AT, uuid);
    assert!(!there(&game));
    game.tick();
    // Cracked, it gives its four bricks apart.
    assert_eq!(lying(&game, Item::BRICK), 4);
}

#[test]
fn a_placed_item_brings_its_stack_and_its_sherds() {
    let (mut game, id) = pot(GameType::Survival);
    let playing = game.players.get_mut(&id).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    let text = "{id:\"minecraft:decorated_pot\",count:1,components:{\
        \"minecraft:container\":[{slot:0,item:{id:\"minecraft:apple\",count:4}}],\
        \"minecraft:pot_decorations\":{front:{id:\"minecraft:skull_pottery_sherd\"}}}}";
    let units: Vec<u16> = text.encode_utf16().collect();
    let (tag, _) = snbt::parse_argument(&units, 0).unwrap();
    playing.player.inventory_mut().slots[slot] = crate::inventory::read_slot(&tag);
    playing.body.data.set_flag(SHIFT, true);
    let [x, y, z] = AT;
    let click = Click {
        pos: BlockPos { x, y, z },
        face: Face::East,
        cursor: [1.0, 0.5, 0.5],
        offhand: false,
    };
    game.place(id, click);
    let placed = [x + 1, y, z];
    let entry = game.chunks.synced_block_entity(placed).unwrap().clone();
    assert!(entry.get("Items").is_none());
    let Some(Tag::Compound(sherds)) = entry.get("sherds") else {
        panic!("no sherds: {entry:?}");
    };
    assert!(sherds.get("front").is_some() && sherds.get("back").is_none());
    let held = game.chunks.container(placed).unwrap()[0].clone();
    assert!(matches!(held, Slot::Stack(stack) if stack.count == 4));
}

/// Summons `what` beside the pot, flying into it.
fn fly_into(game: &mut Game, what: &str) {
    let [x, y, z] = AT;
    // From the block west of it, half way up.
    let at = format!("{}.2 {} {z}.5", x - 1, f64::from(y) + 0.5);
    game.run_console(
        &format!("summon {what} {at} {{Motion:[1.0,0.0,0.0]}}"),
        true,
    );
    for _ in 0..5 {
        game.tick();
    }
}

#[test]
fn a_flying_arrow_and_a_snowball_break_it() {
    for what in ["arrow", "snowball", "egg"] {
        let (mut game, _) = pot(GameType::Survival);
        fly_into(&mut game, what);
        assert!(!there(&game), "{what}");
    }
}

#[test]
fn the_arrow_of_a_creature_waits_for_mob_griefing() {
    let (mut game, _) = pot(GameType::Survival);
    game.run_console("summon cow 5 -59 5", true);
    game.tick();
    let mut stored = game.entities.store.entities();
    let cow = stored.next().map(|entity| entity.uuid()).expect("a cow");
    drop(stored);
    game.game_rules.values.mob_griefing = false;
    game.shatter_pot(AT, Some(cow));
    assert!(there(&game));
    game.game_rules.values.mob_griefing = true;
    game.shatter_pot(AT, Some(cow));
    assert!(!there(&game));
}

#[test]
fn setblock_takes_its_stack_or_its_loot_with_the_whole_seed() {
    let (mut game, _) = pot(GameType::Survival);
    let entry = |game: &mut Game, x, data: &str| {
        let [_, y, z] = AT;
        let block = format!("setblock {x} {y} {z} decorated_pot{data}");
        game.run_console(&block, true);
        game.chunks.synced_block_entity([x, y, z]).unwrap().clone()
    };
    let held = entry(&mut game, 3, "{item:{id:\"minecraft:apple\",count:3}}");
    assert!(held.get("item").is_some());
    let data = "{LootTable:\"minecraft:chests/x\",LootTableSeed:1234567890123456789L}";
    let drawn = entry(&mut game, 4, data);
    let seed = Tag::Long(1_234_567_890_123_456_789);
    assert_eq!(drawn.get("LootTableSeed"), Some(&seed));
}
