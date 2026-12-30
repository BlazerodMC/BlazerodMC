use std::sync::Arc;

use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::Click;
use crate::game::{Game, Input, SHIFT};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::loaded_chunks::{LoadedChunk, chunk_of};
use crate::world_change::UPDATE_ALL;

const AT: [i32; 3] = [2, FLOOR as i32, 0];

fn set(game: &mut Game, state: BlockState) {
    assert!(game.chunks.change_block(AT, state, UPDATE_ALL));
}

/// A campfire at [`AT`], and a player with `count` of `item` in hand.
fn cooking(mode: GameType, block: Block, item: Item, count: i32) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    set(&mut game, block.default_state());
    hand(&mut game, id, 0, item, count);
    (game, id)
}

fn hand(game: &mut Game, id: i32, slot: usize, item: Item, count: i32) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, count));
}

fn held(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn click(face: Face, offhand: bool) -> Click {
    let [x, y, z] = AT;
    Click {
        pos: BlockPos { x, y, z },
        face,
        cursor: [0.5, 1.0, 0.5],
        offhand,
    }
}

fn use_it(game: &mut Game, id: i32) -> bool {
    game.use_campfire(id, click(Face::Up, false))
}

fn sneak(game: &mut Game, id: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
}

/// The names of what the entry says lies on the campfire.
fn on_it(entity: &Compound) -> Vec<String> {
    let Some(Tag::List(items)) = entity.get("Items") else {
        return Vec::new();
    };
    let name = |item: &Tag| match item {
        Tag::Compound(item) => match item.get("id") {
            Some(Tag::String(id)) => id.to_string_lossy().replace("minecraft:", ""),
            _ => String::new(),
        },
        _ => String::new(),
    };
    items.iter().map(name).collect()
}

fn entry(game: &Game) -> Vec<String> {
    on_it(game.chunks.block_entity(AT).unwrap())
}

/// What `id` is told lies on it, once per packet of block entity data.
fn told(game: &mut Game, id: i32) -> Vec<Vec<String>> {
    game.send_block_changes();
    let data = |packet| match packet {
        Clientbound::BlockEntityData(data) => match data.tag {
            Some(Tag::Compound(tag)) => Some(on_it(&tag)),
            _ => panic!("no tag"),
        },
        _ => None,
    };
    packets(game, id).into_iter().filter_map(data).collect()
}

fn lying(game: &Game) -> Vec<(Item, i32)> {
    let items = game.items().iter();
    items
        .map(|item| (item.stack.kind.item, item.stack.count))
        .collect()
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick_block_entities();
    }
}

#[test]
fn food_goes_on_the_fire_and_all_are_shown() {
    for block in [Block::CAMPFIRE, Block::SOUL_CAMPFIRE] {
        let (mut game, id) = cooking(GameType::Survival, block, Item::BEEF, 6);
        game.send_block_changes();
        game.take_out(id);
        assert!(use_it(&mut game, id));
        let swung = packets(&mut game, id)
            .iter()
            .any(|packet| matches!(packet, Clientbound::SwingAnimation(_)));
        assert!(swung);
        assert_eq!(held(&game, id, 0), 5);
        assert_eq!(entry(&game), ["beef"]);
        assert_eq!(told(&mut game, id), [["beef"]]);
        for _ in 0..3 {
            assert!(use_it(&mut game, id));
        }
        assert_eq!(held(&game, id, 0), 2);
        assert_eq!(entry(&game), ["beef"; 4]);
        game.send_block_changes();
        game.take_out(id);
        // No room: the click is taken all the same, and nothing changes.
        assert!(use_it(&mut game, id));
        assert_eq!(held(&game, id, 0), 2);
        assert!(told(&mut game, id).is_empty());
    }
}

#[test]
fn the_hand_which_clicks_and_the_game_mode_say_what_is_taken() {
    let (mut game, id) = cooking(GameType::Creative, Block::CAMPFIRE, Item::COD, 3);
    assert!(use_it(&mut game, id));
    assert_eq!((held(&game, id, 0), entry(&game).len()), (3, 1));

    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::DIRT, 3);
    hand(&mut game, id, OFFHAND, Item::SALMON, 2);
    assert!(game.use_campfire(id, click(Face::Up, true)));
    assert_eq!((held(&game, id, 0), held(&game, id, OFFHAND)), (3, 1));
    assert_eq!(entry(&game), ["salmon"]);
    // What it does not cook goes on to whatever it does itself, as does an empty hand.
    assert!(!use_it(&mut game, id));
    hand(&mut game, id, 0, Item::BEEF, 1);
    game.players.get_mut(&id).unwrap().player.selected_slot = 1;
    assert!(!use_it(&mut game, id));

    let (mut game, id) = cooking(GameType::Spectator, Block::CAMPFIRE, Item::BEEF, 3);
    assert!(!use_it(&mut game, id));
    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 3);
    sneak(&mut game, id);
    assert!(!use_it(&mut game, id));
    set(&mut game, Block::STONE.default_state());
    assert!(!use_it(&mut game, id));
}

#[test]
fn food_comes_off_when_its_time_is_up() {
    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 2);
    assert!(use_it(&mut game, id));
    ticks(&mut game, 100);
    assert!(use_it(&mut game, id));
    ticks(&mut game, 499);
    assert!(lying(&game).is_empty());
    game.send_block_changes();
    game.take_out(id);
    ticks(&mut game, 1);
    assert_eq!(lying(&game), [(Item::COOKED_BEEF, 1)]);
    assert_eq!(told(&mut game, id), [["beef"]]);
    assert_eq!(entry(&game), ["beef"]);
    ticks(&mut game, 99);
    assert_eq!(lying(&game).len(), 1);
    ticks(&mut game, 1);
    assert_eq!(lying(&game), [(Item::COOKED_BEEF, 1); 2]);
    assert_eq!(told(&mut game, id), [Vec::<String>::new()]);
}

#[test]
fn an_unlit_campfire_takes_food_and_cooks_nothing() {
    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 1);
    let unlit = Block::CAMPFIRE.default_state();
    let unlit = unlit.set(properties::LIT, false).unwrap();
    assert!(use_it(&mut game, id));
    ticks(&mut game, 10);
    set(&mut game, unlit);
    ticks(&mut game, 3);
    let kept = game.chunks.block_entity(AT).cloned();
    assert_eq!(kept.map(|e| on_it(&e)), Some(vec!["beef".into()]));
    set(&mut game, Block::CAMPFIRE.default_state());
    // Ten ticks of cooking, less two for each of the three.
    ticks(&mut game, 595);
    assert!(lying(&game).is_empty());
    ticks(&mut game, 1);
    assert_eq!(lying(&game), [(Item::COOKED_BEEF, 1)]);
}

#[test]
fn what_has_counted_is_written_with_the_chunk() {
    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 1);
    assert!(use_it(&mut game, id));
    ticks(&mut game, 7);
    game.chunks
        .sync_containers(crate::loaded_chunks::chunk_of(AT));
    let kept = game.chunks.block_entity(AT).unwrap();
    assert_eq!(
        kept.get("CookingTimes"),
        Some(&Tag::IntArray(vec![7, 0, 0, 0]))
    );
    assert_eq!(
        kept.get("CookingTotalTimes"),
        Some(&Tag::IntArray(vec![600, 0, 0, 0]))
    );
}

/// The frame of the chunk which was kept for the next player is built again.
#[test]
fn the_chunk_is_sent_with_what_lies_on_it() {
    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 1);
    let at = crate::loaded_chunks::chunk_of(AT);
    let chunk = game.chunks.get(at).unwrap();
    chunk.frame.get_or_init(|| Box::from([1]));
    let chunk = Arc::as_ptr(chunk);
    assert!(use_it(&mut game, id));
    let now = game.chunks.get(at).unwrap();
    assert!(now.frame.get().is_none() || Arc::as_ptr(now) != chunk);
    assert!(now.is_unsaved());
}

#[test]
fn what_lies_on_it_drops_with_it() {
    for mode in [GameType::Survival, GameType::Creative] {
        let (mut game, id) = cooking(mode, Block::SOUL_CAMPFIRE, Item::BEEF, 1);
        hand(&mut game, id, 1, Item::COD, 1);
        assert!(use_it(&mut game, id));
        game.players.get_mut(&id).unwrap().player.selected_slot = 1;
        assert!(use_it(&mut game, id));
        set(&mut game, Block::AIR.default_state());
        game.send_block_changes();
        assert_eq!(lying(&game), [(Item::BEEF, 1), (Item::COD, 1)]);
        ticks(&mut game, 700);
        assert_eq!(lying(&game).len(), 2);
    }
}

#[test]
fn a_shovel_puts_it_out_and_wears() {
    let lit = |game: &Game| {
        let [x, y, z] = AT;
        let state = game.chunks.block_state(x, y, z).unwrap();
        state.get(properties::LIT) == Some(true)
    };
    for offhand in [false, true] {
        let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 1);
        assert!(use_it(&mut game, id));
        let slot = if offhand { OFFHAND } else { 0 };
        hand(&mut game, id, slot, Item::IRON_SHOVEL, 1);
        game.send_block_changes();
        game.take_out(id);
        assert!(game.use_campfire(id, click(Face::North, offhand)));
        assert!(!lit(&game));
        let Slot::Stack(shovel) = &game.players[&id].player.inventory().slots[slot] else {
            panic!("no shovel");
        };
        assert_eq!(shovel.patch("damage"), Some(Some(&Tag::Int(1))));
        let events: Vec<_> = packets(&mut game, id)
            .into_iter()
            .filter_map(|packet| match packet {
                Clientbound::LevelEvent(event) => Some(event.event),
                _ => None,
            })
            .collect();
        assert_eq!(events, [1009]);
        assert_eq!(entry(&game), ["beef"]);
        // Out already: the click goes on.
        assert!(!game.use_campfire(id, click(Face::North, offhand)));
    }
    // Sneaking, the block is left alone, and a shovel does nothing of its own to it.
    for (mode, sneaks, face, puts_out) in [
        (GameType::Survival, false, Face::Down, true),
        (GameType::Survival, true, Face::Up, false),
        (GameType::Survival, true, Face::North, false),
        (GameType::Adventure, false, Face::Up, true),
        (GameType::Adventure, true, Face::Up, false),
        (GameType::Spectator, false, Face::Up, false),
    ] {
        let (mut game, id) = cooking(mode, Block::CAMPFIRE, Item::WOODEN_SHOVEL, 1);
        if sneaks {
            sneak(&mut game, id);
        }
        assert_eq!(game.use_campfire(id, click(face, false)), puts_out);
        assert_eq!(lit(&game), !puts_out);
    }
}

#[test]
fn no_menu_hopper_or_command_looks_into_it() {
    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 1);
    assert!(use_it(&mut game, id));
    assert!(game.chunks.container(AT).is_none());
    let slots = vec![Slot::Empty; 4];
    assert!(!game.chunks.set_container(AT, &slots));
    assert!(!game.chunks.set_slot(AT, 0, Slot::Empty));
    assert_eq!(entry(&game), ["beef"]);
}

/// Unloaded and read back from what it would be saved as, it cooks on from where it was.
#[test]
fn a_campfire_of_a_chunk_read_back_cooks_on() {
    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 1);
    assert!(use_it(&mut game, id));
    ticks(&mut game, 400);
    let at = chunk_of(AT);
    game.chunks.sync_containers(at);
    let chunk = game.chunks.get(at).unwrap();
    let (saved, light) = (chunk.saved().unwrap().clone(), chunk.light.clone());
    game.chunks.want(at, false);
    game.chunks.want(at, true);
    let chunk = LoadedChunk::stored(saved, light);
    game.chunk_loaded(at, Ok(Arc::new(chunk)));
    assert_eq!(game.chunks.held_containers(), 1);
    ticks(&mut game, 199);
    assert!(lying(&game).is_empty());
    ticks(&mut game, 1);
    assert_eq!(lying(&game), [(Item::COOKED_BEEF, 1)]);
}

/// Placed from a stack with the `container` component, it starts with that on it, and keeps the
/// name among its components.
#[test]
fn a_campfire_item_brings_what_it_holds() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let text = |value: &str| Tag::String(value.into());
    let mut item = Compound::new();
    item.insert("id", text("minecraft:beef"));
    item.insert("count", Tag::Int(1));
    let mut slot = Compound::new();
    slot.insert("slot", Tag::Int(2));
    slot.insert("item", Tag::Compound(item));
    let stack = Stack::plain(Item::CAMPFIRE, 1)
        .with_component("container", Some(Tag::List(vec![Tag::Compound(slot)])))
        .with_component("custom_name", Some(text("Hearth")));
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[0] = Slot::Stack(stack);
    let [x, y, z] = AT;
    let input = Input::UseItemOn {
        position: BlockPos { x, y: y - 1, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
    let kept = game.chunks.block_entity(AT).unwrap();
    assert_eq!(on_it(kept), ["beef"]);
    assert_eq!(kept.get("CustomName"), None);
    let Some(Tag::Compound(components)) = kept.get("components") else {
        panic!("no components");
    };
    assert_eq!(
        components.get("minecraft:custom_name"),
        Some(&text("Hearth"))
    );
}

/// A campfire has no loot: a `LootTable` in its entry does not stop it.
#[test]
fn a_loot_table_means_nothing_to_a_campfire() {
    let (mut game, id) = cooking(GameType::Survival, Block::CAMPFIRE, Item::BEEF, 1);
    let mut fields = Compound::new();
    fields.insert(
        "LootTable",
        Tag::String("minecraft:chests/igloo_chest".into()),
    );
    game.chunks.fill_container(AT, fields);
    assert!(use_it(&mut game, id));
    assert_eq!(entry(&game), ["beef"]);
}
