use blazerod_data::{Block, Item, properties};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::entity_data::SHIFT;
use crate::game::Game;
use crate::game::movement::tests::{packets, world};
use crate::game::place::Click;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61: the jukebox stands one above.
const Y: i32 = -59;
const AT: [i32; 3] = [1, Y, 0];
const LAMP: [i32; 3] = [2, Y, 0];

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

fn set(game: &mut Game, pos: [i32; 3], block: Block) {
    game.chunks
        .change_block(pos, block.default_state(), UPDATE_ALL);
}

fn give(game: &mut Game, id: i32, text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let Ok((tag @ Tag::Compound(_), _)) = snbt::parse_argument(&units, 0) else {
        panic!("not a stack: {text}");
    };
    let stack = crate::inventory::read_slot(&tag);
    let playing = game.players.get_mut(&id).unwrap();
    let slot = usize::from(playing.player.selected_slot);
    playing.player.inventory_mut().slots[slot] = stack;
}

fn held(game: &Game, id: i32) -> Option<(Item, i32)> {
    let playing = &game.players[&id];
    let slot = usize::from(playing.player.selected_slot);
    match &playing.player.inventory().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

fn jukebox(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    set(&mut game, AT, Block::JUKEBOX);
    set(&mut game, LAMP, Block::REDSTONE_LAMP);
    game.players.get_mut(&id).unwrap().player.position = [0.5, f64::from(Y), 2.5];
    packets(&mut game, id);
    (game, id)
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

/// A jukebox with the disc `13` in it.
fn playing_13() -> (Game, i32) {
    let (mut game, id) = jukebox(GameType::Survival);
    give(&mut game, id, "{id:\"minecraft:music_disc_13\",count:1}");
    click(&mut game, id, false);
    (game, id)
}

fn has_record(game: &Game) -> bool {
    let [x, y, z] = AT;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    state.get(properties::HAS_RECORD) == Some(true)
}

fn lit(game: &Game) -> bool {
    let [x, y, z] = LAMP;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    state.get(properties::LIT) == Some(true)
}

/// The music events sent to `id` since last asked, with their data.
fn music(game: &mut Game, id: i32) -> Vec<(i32, i32)> {
    let sent = packets(game, id).into_iter();
    let events = sent.filter_map(|packet| match packet {
        Clientbound::LevelEvent(event) => Some((event.event, event.data)),
        _ => None,
    });
    events
        .filter(|event| event.0 == 1010 || event.0 == 1011)
        .collect()
}

fn song_id(name: &str) -> i32 {
    let id = blazerod_data::synced::JUKEBOX_SONG.registry.id(name);
    id.expect("a song").into()
}

fn discs(game: &Game) -> usize {
    let items = game.items().iter();
    items
        .filter(|one| one.stack.kind.item == Item::MUSIC_DISC_13)
        .count()
}

#[test]
fn a_disc_put_in_plays_and_gives_its_signals() {
    let (mut game, id) = playing_13();
    assert!(has_record(&game) && lit(&game));
    assert_eq!(held(&game, id), None);
    assert_eq!(game.chunks.record_signal(AT), 1);
    run(&mut game, 1);
    let song = song_id("minecraft:13");
    assert_eq!(music(&mut game, id), [(1010, song)]);
    let entry = game.chunks.block_entity(AT).expect("an entry");
    assert!(entry.get("RecordItem").is_some());
    assert!(entry.get("ticks_since_song_started").is_some());
}

#[test]
fn a_song_stops_a_second_after_its_end_and_the_disc_stays() {
    let (mut game, id) = playing_13();
    run(&mut game, 1);
    music(&mut game, id);
    // 178 seconds.
    let end = 178 * 20 + 20;
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("ticks_since_song_started", Tag::Long(end - 1));
    });
    run(&mut game, 1);
    assert!(game.chunks.song_playing(AT) && lit(&game));
    run(&mut game, 6);
    assert!(!game.chunks.song_playing(AT) && !lit(&game));
    assert!(has_record(&game));
    assert_eq!(music(&mut game, id), [(1011, 0)]);
    assert_eq!(game.chunks.record_signal(AT), 1);
}

#[test]
fn a_click_on_a_full_one_throws_the_disc_out() {
    let (mut game, id) = playing_13();
    run(&mut game, 1);
    music(&mut game, id);
    click(&mut game, id, false);
    assert!(!has_record(&game) && !game.chunks.song_playing(AT));
    assert_eq!(discs(&game), 1);
    run(&mut game, 6);
    assert!(!lit(&game));
    assert_eq!(music(&mut game, id), [(1011, 0)]);
    assert_eq!(game.chunks.record_signal(AT), 0);
}

#[test]
fn creative_keeps_the_disc_and_the_other_hand_puts_one_in() {
    let (mut game, id) = jukebox(GameType::Creative);
    give(&mut game, id, "{id:\"minecraft:music_disc_13\",count:1}");
    click(&mut game, id, false);
    assert_eq!(held(&game, id), Some((Item::MUSIC_DISC_13, 1)));
    assert!(has_record(&game));
    let (mut game, id) = jukebox(GameType::Survival);
    let disc = crate::crafting::stack(Item::MUSIC_DISC_13, 1, None);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[OFFHAND] = Slot::Stack(disc);
    click(&mut game, id, true);
    assert!(has_record(&game));
}

#[test]
fn what_plays_is_what_the_component_says() {
    for (stack, takes) in [
        ("{id:\"minecraft:stick\",count:1}", false),
        (
            "{id:\"minecraft:stick\",count:1,components:{\"minecraft:jukebox_playable\":\"minecraft:cat\"}}",
            true,
        ),
        (
            "{id:\"minecraft:music_disc_13\",count:1,components:{\"!minecraft:jukebox_playable\":{}}}",
            false,
        ),
    ] {
        let (mut game, id) = jukebox(GameType::Survival);
        give(&mut game, id, stack);
        click(&mut game, id, false);
        assert_eq!(has_record(&game), takes, "{stack}");
    }
}

#[test]
fn notes_rise_every_second() {
    let (mut game, id) = playing_13();
    let mut notes = Vec::new();
    for tick in 1..=41 {
        run(&mut game, 1);
        let sent = packets(&mut game, id);
        if sent
            .iter()
            .any(|p| matches!(p, Clientbound::LevelParticles(_)))
        {
            notes.push(tick);
        }
    }
    assert_eq!(notes, [1, 21, 41]);
}

#[test]
fn a_jukebox_broken_lets_the_disc_go_and_the_music_stops() {
    let (mut game, id) = playing_13();
    run(&mut game, 1);
    music(&mut game, id);
    set(&mut game, AT, Block::AIR);
    run(&mut game, 6);
    assert_eq!(discs(&game), 1);
    assert!(!lit(&game));
    assert_eq!(music(&mut game, id), [(1011, 0)]);
}

/// The entry which `text` says, at `pos`.
fn entry_of(pos: [i32; 3], name: &str, text: &str) -> Compound {
    let [x, y, z] = pos;
    let text = format!("{{id:\"{name}\",x:{x},y:{y},z:{z},{text}}}");
    let units: Vec<u16> = text.encode_utf16().collect();
    let Ok((Tag::Compound(entry), _)) = snbt::parse_argument(&units, 0) else {
        panic!("not a compound: {text}");
    };
    entry
}

#[test]
fn a_saved_jukebox_goes_on_with_its_song() {
    let (mut game, _) = jukebox(GameType::Survival);
    let entry = entry_of(
        AT,
        "minecraft:jukebox",
        "RecordItem:{id:\"minecraft:music_disc_13\",count:1},ticks_since_song_started:5L",
    );
    game.chunks.restore_block_entity(AT, entry);
    assert!(game.chunks.song_playing(AT));
    run(&mut game, 3);
    let entry = game.chunks.block_entity(AT).expect("an entry");
    assert_eq!(entry.get("ticks_since_song_started"), Some(&Tag::Long(8)));
}

/// A hopper at `pos` with `disc` in it, or none.
fn hopper(game: &mut Game, pos: [i32; 3], disc: bool) {
    set(game, pos, Block::HOPPER);
    if disc {
        let stack = crate::crafting::stack(Item::MUSIC_DISC_13, 1, None);
        assert!(game.chunks.set_slot(pos, 0, Slot::Stack(stack)));
    }
}

#[test]
fn a_hopper_above_puts_a_disc_in() {
    let (mut game, _) = jukebox(GameType::Survival);
    let above = [AT[0], Y + 1, AT[2]];
    hopper(&mut game, above, true);
    run(&mut game, 10);
    assert!(has_record(&game) && game.chunks.song_playing(AT));
    let left = game.chunks.container(above).expect("a hopper");
    assert_eq!(left[0], Slot::Empty);
}

#[test]
fn a_hopper_below_is_locked_while_the_song_plays_and_then_takes_the_disc() {
    let (mut game, _) = jukebox(GameType::Survival);
    let below = [AT[0], Y - 1, AT[2]];
    hopper(&mut game, below, false);
    let disc = crate::crafting::stack(Item::MUSIC_DISC_13, 1, None);
    game.chunks.set_record(AT, Some(&disc));
    run(&mut game, 20);
    assert!(has_record(&game));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("ticks_since_song_started", Tag::Long(178 * 20 + 20));
    });
    run(&mut game, 20);
    assert!(!has_record(&game));
    let got = game.chunks.container(below).expect("a hopper");
    assert!(matches!(&got[0], Slot::Stack(s) if s.kind.item == Item::MUSIC_DISC_13));
}

#[test]
fn a_dropper_puts_a_disc_in() {
    let (mut game, _) = jukebox(GameType::Survival);
    let at = [0, Y, 0];
    let facing = Block::DROPPER.default_state();
    let facing = facing.set(properties::FACING, properties::Facing::East);
    game.chunks
        .change_block(at, facing.expect("a dropper"), UPDATE_ALL);
    let disc = crate::crafting::stack(Item::MUSIC_DISC_13, 1, None);
    assert!(game.chunks.set_slot(at, 0, Slot::Stack(disc)));
    set(&mut game, [0, Y + 1, 0], Block::REDSTONE_BLOCK);
    run(&mut game, 8);
    assert!(has_record(&game));
    let left = game.chunks.container(at).expect("a dropper");
    assert!(left.iter().all(|slot| *slot == Slot::Empty));
}

/// A stick which plays as a disc does, and stacks.
fn playing_sticks(count: i32) -> Stack {
    let text = format!(
        "{{id:\"minecraft:stick\",count:{count},components:{{\"minecraft:jukebox_playable\":\"minecraft:cat\"}}}}"
    );
    let units: Vec<u16> = text.encode_utf16().collect();
    let Ok((tag @ Tag::Compound(_), _)) = snbt::parse_argument(&units, 0) else {
        panic!("not a stack: {text}");
    };
    match crate::inventory::read_slot(&tag) {
        Slot::Stack(stack) => stack,
        _ => panic!("no stack"),
    }
}

fn disc_of(game: &Game) -> Option<Item> {
    game.chunks.record(AT).map(|stack| stack.kind.item)
}

#[test]
fn a_second_disc_clicked_stays_in_the_hand() {
    let (mut game, id) = playing_13();
    give(&mut game, id, "{id:\"minecraft:music_disc_cat\",count:1}");
    click(&mut game, id, false);
    assert!(!has_record(&game));
    assert_eq!(discs(&game), 1);
    assert_eq!(held(&game, id), Some((Item::MUSIC_DISC_CAT, 1)));
}

#[test]
fn a_full_one_takes_nothing_from_a_hopper_or_a_dropper() {
    let (mut game, _) = playing_13();
    // The song is over, so that the jukebox locks no hopper.
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("ticks_since_song_started", Tag::Long(178 * 20 + 20));
    });
    run(&mut game, 2);
    assert!(!game.chunks.song_playing(AT));
    let above = [AT[0], Y + 1, AT[2]];
    set(&mut game, above, Block::HOPPER);
    assert!(
        game.chunks
            .set_slot(above, 0, Slot::Stack(playing_sticks(2)))
    );
    run(&mut game, 20);
    let kept = |game: &mut Game, at| game.chunks.container(at).expect("held")[0].clone();
    assert_eq!(kept(&mut game, above), Slot::Stack(playing_sticks(2)));
    assert_eq!(disc_of(&game), Some(Item::MUSIC_DISC_13));
    set(&mut game, above, Block::AIR);
    let at = [0, Y, 0];
    let facing = Block::DROPPER.default_state();
    let facing = facing.set(properties::FACING, properties::Facing::East);
    game.chunks
        .change_block(at, facing.expect("a dropper"), UPDATE_ALL);
    assert!(game.chunks.set_slot(at, 0, Slot::Stack(playing_sticks(2))));
    set(&mut game, [0, Y + 1, 0], Block::REDSTONE_BLOCK);
    run(&mut game, 8);
    assert_eq!(kept(&mut game, at), Slot::Stack(playing_sticks(2)));
    assert_eq!(disc_of(&game), Some(Item::MUSIC_DISC_13));
}

#[test]
fn one_of_a_stack_goes_in_from_a_hopper() {
    let (mut game, _) = jukebox(GameType::Survival);
    let above = [AT[0], Y + 1, AT[2]];
    set(&mut game, above, Block::HOPPER);
    assert!(
        game.chunks
            .set_slot(above, 0, Slot::Stack(playing_sticks(2)))
    );
    run(&mut game, 20);
    let left = game.chunks.container(above).expect("a hopper");
    assert_eq!(left[0], Slot::Stack(playing_sticks(1)));
}

#[test]
fn a_full_hopper_under_it_leaves_the_disc() {
    let (mut game, _) = jukebox(GameType::Survival);
    let below = [AT[0], Y - 1, AT[2]];
    set(&mut game, below, Block::HOPPER);
    // Stacks of one: the hopper is not full, and only the lack of an empty slot keeps it off.
    let stone = Slot::Stack(crate::crafting::stack(Item::STONE, 1, None));
    for slot in 0..5 {
        assert!(game.chunks.set_slot(below, slot, stone.clone()));
    }
    let disc = crate::crafting::stack(Item::MUSIC_DISC_13, 1, None);
    game.chunks.set_record(AT, Some(&disc));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("ticks_since_song_started", Tag::Long(178 * 20 + 20));
    });
    run(&mut game, 20);
    assert!(has_record(&game));
    let held = game.chunks.container(below).expect("a hopper");
    assert!(held.iter().all(|slot| *slot == stone));
}

#[test]
fn a_spectator_and_who_sneaks_with_something_touch_nothing() {
    let (mut game, id) = jukebox(GameType::Spectator);
    give(&mut game, id, "{id:\"minecraft:music_disc_13\",count:1}");
    click(&mut game, id, false);
    assert!(!has_record(&game));
    let disc = crate::crafting::stack(Item::MUSIC_DISC_13, 1, None);
    game.chunks.set_record(AT, Some(&disc));
    click(&mut game, id, false);
    assert!(has_record(&game));
    let (mut game, id) = playing_13();
    give(&mut game, id, "{id:\"minecraft:stick\",count:1}");
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
    click(&mut game, id, false);
    assert!(has_record(&game));
}

#[test]
fn a_comparator_reads_the_disc_and_wire_beside_it_gets_fifteen() {
    let (mut game, id) = jukebox(GameType::Survival);
    let comparator = [AT[0], Y, AT[2] + 1];
    let wire = [AT[0], Y, AT[2] - 1];
    for [x, y, z] in [comparator, wire] {
        set(&mut game, [x, y - 1, z], Block::STONE);
    }
    let state = Block::COMPARATOR.default_state();
    let state = state.set(properties::FACING, properties::Facing::North);
    game.chunks
        .change_block(comparator, state.expect("a comparator"), UPDATE_ALL);
    set(&mut game, wire, Block::REDSTONE_WIRE);
    give(&mut game, id, "{id:\"minecraft:music_disc_cat\",count:1}");
    click(&mut game, id, false);
    run(&mut game, 4);
    let power = |game: &Game| {
        let [x, y, z] = wire;
        let state = game.chunks.block_state(x, y, z).expect("loaded");
        state.get(properties::POWER)
    };
    assert_eq!(game.chunks.comparator_output(comparator), 2);
    assert_eq!(power(&game), Some(15));
    click(&mut game, id, false);
    run(&mut game, 4);
    assert_eq!(game.chunks.comparator_output(comparator), 0);
    assert_eq!(power(&game), Some(0));
}

#[test]
fn who_sneaks_with_a_disc_puts_none_in() {
    let (mut game, id) = jukebox(GameType::Survival);
    give(&mut game, id, "{id:\"minecraft:music_disc_13\",count:1}");
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
    click(&mut game, id, false);
    assert!(!has_record(&game));
}
