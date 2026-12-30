use std::time::Instant;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::properties::{self, Facing};
use blazerod_data::{Block, BlockEntityType, BlockState, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_protocol::{BlockPos, Encode};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;
use blazerod_world::saved_chunk::{self, Dimension};

use super::faces_front;
use crate::collision::BlockView;
use crate::entity_data::SHIFT;
use crate::game::movement::tests::{FLOOR, arrive, world, world_of};
use crate::game::{Game, Input, Out};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::sign::{self, LINES, Sign, SignText};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
/// Where the sign of these tests stands, two blocks east of the player.
const AT: [i32; 3] = [2, Y, 0];
const POS: BlockPos = BlockPos { x: 2, y: Y, z: 0 };

#[test]
fn who_reads_the_front_is_who_vanilla_says() {
    let mut cases = 0;
    let lines = include_str!("vectors.txt").lines();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let words: Vec<_> = line.split(' ').collect();
        let [state, x, z, front] = words[..] else {
            panic!("{line}");
        };
        let state = BlockState::from_id(state.parse().unwrap()).unwrap();
        let at = BlockPos { x: -3, y: 70, z: 5 };
        let position = [
            -3.0 + x.parse::<f64>().unwrap(),
            0.0,
            5.0 + z.parse::<f64>().unwrap(),
        ];
        assert_eq!(faces_front(state, at, position), front == "1", "{line}");
        cases += 1;
    }
    assert_eq!(cases, 480);
}

/// A player, and a standing sign at `AT` which faces them.
fn signed(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    let sign = Block::OAK_SIGN.default_state();
    let sign = sign.set(properties::ROTATION, 4).unwrap();
    assert!(game.chunks.change_block(AT, sign, UPDATE_ALL));
    game.tick();
    game.take_out(id);
    (game, id)
}

fn entry(game: &Game) -> Sign {
    Sign::read(game.chunks.block_entity(AT).expect("entry"))
}

/// The lines of a side, as plain text.
fn lines(game: &Game, front: bool) -> [String; LINES] {
    let mut held = entry(game);
    let written = held.side(front).write();
    let Tag::Compound(side) = written else {
        panic!("{written:?}");
    };
    let Some(Tag::List(messages)) = side.get("messages") else {
        panic!("{side:?}");
    };
    std::array::from_fn(|at| match &messages[at] {
        Tag::String(text) => text.to_string_lossy().to_owned(),
        other => format!("{other:?}"),
    })
}

fn typed(game: &mut Game, id: i32, front: bool, lines: [&str; LINES]) {
    let lines = Box::new(lines.map(str::to_owned));
    let input = Input::SignUpdate {
        position: POS,
        lines,
        front,
    };
    game.input(id, input).unwrap();
}

fn hold(game: &mut Game, id: i32, slot: usize, held: Option<(Item, i32)>) {
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[slot] = held.map_or(Slot::Empty, |(item, count)| {
        Slot::Stack(Stack::plain(item, count))
    });
}

fn count(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

/// The player uses what they hold on the face `face` of the block at `position`.
fn use_on(game: &mut Game, id: i32, position: BlockPos, face: Face, offhand: bool) {
    let input = Input::UseItemOn {
        position,
        face,
        cursor: [0.5, 0.5, 0.5],
        sequence: 1,
        offhand,
    };
    game.input(id, input).unwrap();
}

/// A click on the west face of the sign.
fn click(game: &mut Game, id: i32, offhand: bool) {
    use_on(game, id, POS, Face::West, offhand);
}

/// The block on the west of the sign, where an item which the sign lets through goes.
fn beside(game: &Game) -> Block {
    let [x, y, z] = AT;
    game.chunks.block_state(x - 1, y, z).unwrap().block()
}

fn bodies(out: &[Out]) -> Vec<&[u8]> {
    let packets = out.iter().filter_map(|out| match out {
        Out::Packet(packet) => Some(&packet[..]),
        _ => None,
    });
    packets.collect()
}

/// The bodies of the packets of id `kind`, without the id.
fn of(out: &[Out], kind: i32) -> Vec<Vec<u8>> {
    let kind = u8::try_from(kind).unwrap();
    let packets = bodies(out).into_iter().filter(|body| body[0] == kind);
    packets.map(|body| body[1..].to_vec()).collect()
}

fn var_int(body: &[u8]) -> u32 {
    let end = body.iter().position(|byte| byte & 0x80 == 0).unwrap();
    let value = body[..=end].iter().rev();
    value.fold(0, |all, byte| all << 7 | u32::from(byte & 0x7f))
}

/// The sounds told, by their id.
fn sounds(out: &[Out]) -> Vec<u32> {
    let told = of(out, ids::SOUND);
    told.iter().map(|body| var_int(body) - 1).collect()
}

fn sound(event: SoundEvent) -> u32 {
    u32::from(event.id())
}

fn encoded(position: BlockPos, rest: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    position.encode(&mut body).unwrap();
    body.extend_from_slice(rest);
    body
}

#[test]
fn a_hanging_sign_has_its_own_block_entity() {
    for (block, kind) in [
        (Block::OAK_SIGN, "minecraft:sign"),
        (Block::OAK_WALL_SIGN, "minecraft:sign"),
        (Block::OAK_HANGING_SIGN, "minecraft:hanging_sign"),
        (Block::OAK_WALL_HANGING_SIGN, "minecraft:hanging_sign"),
    ] {
        assert_eq!(sign::kind(block), BlockEntityType::from_name(kind));
    }
    assert_eq!(sign::kind(Block::STONE), None);
}

#[test]
fn placing_a_sign_opens_the_editor_of_its_front() {
    let (mut game, id) = world(GameType::Survival, &[]);
    hold(&mut game, id, 0, Some((Item::OAK_SIGN, 2)));
    let floor = BlockPos {
        x: 2,
        y: Y - 1,
        z: 0,
    };
    use_on(&mut game, id, floor, Face::Up, false);
    assert_eq!(game.chunks.sign_editors.get(&AT), Some(&id));
    assert_eq!(entry(&game), Sign::default());
    let out = game.take_out(id);
    assert_eq!(of(&out, ids::OPEN_SIGN_EDITOR), [encoded(POS, &[1])]);
    // The block first: the client opens the editor of a sign it has.
    let kinds: Vec<_> = bodies(&out).iter().map(|body| i32::from(body[0])).collect();
    let at = |kind| kinds.iter().position(|&k| k == kind).expect("sent");
    assert!(at(ids::BLOCK_UPDATE) < at(ids::OPEN_SIGN_EDITOR));
    game.tick();
    let out = game.take_out(id);
    assert_eq!(of(&out, ids::BLOCK_ENTITY_DATA).len(), 1);
    assert_eq!(count(&game, id, 0), 1);
}

#[test]
fn what_is_typed_is_kept_and_shown_to_all() {
    let (mut game, id) = signed(GameType::Survival);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    click(&mut game, id, false);
    assert_eq!(of(&game.take_out(id), ids::OPEN_SIGN_EDITOR).len(), 1);
    // Only one writes at a time.
    game.take_out(other);
    click(&mut game, other, false);
    assert_eq!(of(&game.take_out(other), ids::OPEN_SIGN_EDITOR).len(), 0);
    assert_eq!(game.chunks.sign_editors.get(&AT), Some(&id));

    typed(&mut game, other, true, ["no", "", "", ""]);
    assert_eq!(lines(&game, true), ["", "", "", ""]);
    game.chunks
        .get(ChunkPos { x: 0, z: 0 })
        .unwrap()
        .mark_saved();
    typed(
        &mut game,
        id,
        true,
        [
            "\u{a7}cred",
            "two \u{a7}L\u{a7}r",
            "\u{a7}g\u{a7}o\u{a7}j\u{a7}k\u{a7}p",
            "\u{a7}",
        ],
    );
    let kept = ["red", "two ", "\u{a7}g\u{a7}j\u{a7}p", "\u{a7}"];
    assert_eq!(lines(&game, true), kept);
    assert_eq!(lines(&game, false), ["", "", "", ""]);
    assert!(
        game.chunks
            .get(ChunkPos { x: 0, z: 0 })
            .unwrap()
            .is_unsaved()
    );
    assert!(game.chunks.sign_editors.is_empty());

    game.take_out(id);
    game.take_out(other);
    game.tick();
    for player in [id, other] {
        let told = of(&game.take_out(player), ids::BLOCK_ENTITY_DATA);
        assert_eq!(told.len(), 1);
        assert!(told[0].windows(3).any(|text| text == b"red"));
    }
    // The editor closed with the first answer.
    typed(&mut game, id, true, ["again", "", "", ""]);
    assert_eq!(lines(&game, true)[0], "red");
}

#[test]
fn a_text_nobody_may_write_is_ignored() {
    let (mut game, id) = signed(GameType::Survival);
    // Never opened.
    typed(&mut game, id, true, ["x", "", "", ""]);
    assert_eq!(lines(&game, true)[0], "");
    // Waxed after it was opened.
    game.open_sign(id, AT, true);
    let mut held = entry(&game);
    held.waxed = true;
    game.chunks.write_sign(AT, &held);
    typed(&mut game, id, true, ["x", "", "", ""]);
    assert_eq!(lines(&game, true)[0], "");
    // Far away, not loaded, not a sign.
    for position in [
        BlockPos {
            x: 30_000,
            y: Y,
            z: 0,
        },
        BlockPos {
            x: 2,
            y: 5000,
            z: 0,
        },
        BlockPos { x: 0, y: Y, z: 0 },
    ] {
        let input = Input::SignUpdate {
            position,
            lines: Box::default(),
            front: true,
        };
        game.input(id, input).unwrap();
    }
    assert!(game.chunks.block_entity([0, Y, 0]).is_none());
}

#[test]
fn an_editor_closes_on_who_goes_and_on_a_block_which_changes() {
    let (mut game, id) = signed(GameType::Survival);
    let open = |game: &mut Game| {
        game.open_sign(id, AT, true);
        game.tick();
    };
    let at = |game: &mut Game, x: f64| {
        game.players.get_mut(&id).unwrap().player.position = [x, FLOOR, 0.5];
        game.tick();
        game.chunks.sign_editors.contains_key(&AT)
    };
    open(&mut game);
    // Four blocks beyond the reach of 4.5 from the eyes.
    assert!(at(&mut game, -6.4));
    assert!(!at(&mut game, -6.6));
    at(&mut game, 0.5);

    // The same block in water is the same sign.
    open(&mut game);
    let wet = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    let wet = wet.set(properties::WATERLOGGED, true).unwrap();
    game.chunks.change_block(AT, wet, 0);
    assert!(game.chunks.sign_editors.contains_key(&AT));

    let mut held = entry(&game);
    held.front = held.front.typed(&["old", "", "", ""].map(str::to_owned));
    game.chunks.write_sign(AT, &held);
    game.chunks
        .change_block(AT, Block::BIRCH_SIGN.default_state(), 0);
    assert!(game.chunks.sign_editors.is_empty());
    assert_eq!(entry(&game), Sign::default());
    typed(&mut game, id, true, ["x", "", "", ""]);
    assert_eq!(lines(&game, true)[0], "");

    open(&mut game);
    game.chunks.change_block(AT, Block::AIR.default_state(), 0);
    typed(&mut game, id, true, ["x", "", "", ""]);
    assert!(game.chunks.block_entity(AT).is_none());
}

#[test]
fn the_side_one_stands_on_is_the_side_one_writes() {
    let (mut game, id) = signed(GameType::Survival);
    let other = game.players.get_mut(&id).unwrap();
    other.player.position = [4.5, FLOOR, 0.5];
    game.take_out(id);
    click(&mut game, id, false);
    let told = of(&game.take_out(id), ids::OPEN_SIGN_EDITOR);
    assert_eq!(told, [encoded(POS, &[0])]);
    typed(&mut game, id, false, ["behind", "", "", ""]);
    assert_eq!(lines(&game, false)[0], "behind");
    assert_eq!(lines(&game, true)[0], "");
}

#[test]
fn dyes_ink_and_wax_change_a_sign_and_are_used_up() {
    let (mut game, id) = signed(GameType::Survival);
    let mut held = entry(&game);
    held.front = held.front.typed(&["hi", "", "", ""].map(str::to_owned));
    game.chunks.write_sign(AT, &held);
    game.tick();

    let apply = |game: &mut Game, item: Item, event: SoundEvent| {
        hold(game, id, 0, Some((item, 3)));
        game.take_out(id);
        click(game, id, false);
        let out = game.take_out(id);
        assert_eq!(sounds(&out), [sound(event)], "{}", item.name());
        assert_eq!(count(game, id, 0), 2, "{}", item.name());
        assert_eq!(of(&out, ids::OPEN_SIGN_EDITOR).len(), 0);
        out
    };
    apply(&mut game, Item::RED_DYE, SoundEvent::ITEM_DYE_USE);
    assert_eq!(entry(&game).front.color, "red");
    assert_eq!(entry(&game).back.color, "black");
    // Whoever has the editor of the sign may still use things on it.
    game.chunks.sign_editors.insert(AT, id);
    apply(
        &mut game,
        Item::GLOW_INK_SAC,
        SoundEvent::ITEM_GLOW_INK_SAC_USE,
    );
    assert!(entry(&game).front.glowing);
    apply(&mut game, Item::INK_SAC, SoundEvent::ITEM_INK_SAC_USE);
    assert!(!entry(&game).front.glowing);

    // What changes nothing opens the editor, and uses nothing.
    for item in [Item::RED_DYE, Item::INK_SAC] {
        hold(&mut game, id, 0, Some((item, 3)));
        game.chunks.sign_editors.clear();
        click(&mut game, id, false);
        assert_eq!(count(&game, id, 0), 3);
        assert_eq!(of(&game.take_out(id), ids::OPEN_SIGN_EDITOR).len(), 1);
    }
    game.chunks.sign_editors.clear();

    let out = apply(
        &mut game,
        Item::HONEYCOMB,
        SoundEvent::ITEM_HONEYCOMB_WAX_ON,
    );
    assert!(entry(&game).waxed);
    let mut event = 3003_i32.to_be_bytes().to_vec();
    POS.encode(&mut event).unwrap();
    event.extend_from_slice(&[0, 0, 0, 0, 0]);
    assert_eq!(of(&out, ids::LEVEL_EVENT), [event]);

    // A waxed sign takes nothing and opens nothing.
    for item in [Item::HONEYCOMB, Item::BLUE_DYE] {
        hold(&mut game, id, 0, Some((item, 3)));
        game.take_out(id);
        click(&mut game, id, false);
        let out = game.take_out(id);
        assert_eq!(
            sounds(&out),
            [sound(SoundEvent::BLOCK_SIGN_WAXED_INTERACT_FAIL)]
        );
        assert_eq!(of(&out, ids::OPEN_SIGN_EDITOR).len(), 0);
        assert_eq!(count(&game, id, 0), 3);
    }
    assert_eq!(entry(&game).front.color, "red");
}

#[test]
fn who_may_use_what_on_a_sign() {
    // An empty side takes wax, not dye.
    let (mut game, id) = signed(GameType::Creative);
    hold(&mut game, id, 0, Some((Item::RED_DYE, 1)));
    click(&mut game, id, false);
    assert_eq!(entry(&game).front.color, "black");
    assert_eq!(game.chunks.sign_editors.get(&AT), Some(&id));
    game.chunks.sign_editors.clear();
    // The other hand, and creative uses nothing up.
    hold(&mut game, id, 0, None);
    hold(&mut game, id, OFFHAND, Some((Item::HONEYCOMB, 1)));
    click(&mut game, id, true);
    assert!(entry(&game).waxed);
    assert_eq!(count(&game, id, OFFHAND), 1);

    // The other hand does not open the editor, and places its block.
    let (mut game, id) = signed(GameType::Survival);
    hold(&mut game, id, OFFHAND, Some((Item::STONE, 2)));
    click(&mut game, id, true);
    assert!(game.chunks.sign_editors.is_empty());
    assert_eq!(beside(&game), Block::STONE);

    // A sign which answers keeps the block in the hand.
    let (mut game, id) = signed(GameType::Survival);
    hold(&mut game, id, 0, Some((Item::STONE, 2)));
    click(&mut game, id, false);
    assert_eq!(game.chunks.sign_editors.get(&AT), Some(&id));
    assert_eq!(beside(&game), Block::AIR);

    // A spectator is not even told that a sign is waxed.
    let (mut game, id) = signed(GameType::Spectator);
    let mut held = entry(&game);
    held.waxed = true;
    game.chunks.write_sign(AT, &held);
    click(&mut game, id, false);
    assert_eq!(sounds(&game.take_out(id)), [0_u32; 0]);

    // Sneaking with something in either hand uses the item, not the sign.
    for slot in [0, OFFHAND] {
        let (mut game, id) = signed(GameType::Survival);
        hold(&mut game, id, slot, Some((Item::STONE, 2)));
        let playing = game.players.get_mut(&id).unwrap();
        playing.body.data.set_flag(SHIFT, true);
        click(&mut game, id, slot == OFFHAND);
        assert_eq!(beside(&game), Block::STONE, "{slot}");
        assert!(game.chunks.sign_editors.is_empty(), "{slot}");
        // A click with the empty main hand does not open it either.
        click(&mut game, id, false);
        assert_eq!(game.chunks.sign_editors.get(&AT), None, "{slot}: main hand");
        // With nothing in them, the sign.
        hold(&mut game, id, slot, None);
        click(&mut game, id, false);
        assert_eq!(game.chunks.sign_editors.get(&AT), Some(&id), "{slot}");
    }

    for mode in [GameType::Spectator, GameType::Adventure] {
        let (mut game, id) = signed(mode);
        hold(&mut game, id, 0, Some((Item::HONEYCOMB, 1)));
        click(&mut game, id, false);
        assert!(!entry(&game).waxed, "{mode:?}");
        assert!(game.chunks.sign_editors.is_empty(), "{mode:?}");
        assert_eq!(count(&game, id, 0), 1);
    }
}

#[test]
fn a_hanging_sign_goes_under_another_and_beside_its_plank() {
    // Above the ground, so that there is room under it.
    let at = [AT[0], AT[1] + 1, AT[2]];
    let position = BlockPos {
        x: at[0],
        y: at[1],
        z: at[2],
    };
    let ceiling = Block::OAK_HANGING_SIGN.default_state();
    let wall = Block::OAK_WALL_HANGING_SIGN.default_state();
    let east = wall.set(properties::FACING, Facing::East).unwrap();
    for (state, face, passes) in [
        (ceiling, Face::Down, true),
        (ceiling, Face::West, false),
        // It faces north: its sides are east and west.
        (wall, Face::West, true),
        (wall, Face::Down, true),
        (wall, Face::North, false),
        (east, Face::North, true),
        (east, Face::West, false),
        (Block::OAK_SIGN.default_state(), Face::Down, false),
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        hold(&mut game, id, 0, Some((Item::OAK_HANGING_SIGN, 2)));
        assert!(game.chunks.change_block(at, state, 0));
        use_on(&mut game, id, position, face, false);
        let answered = game.chunks.sign_editors.contains_key(&at);
        assert_eq!(answered, !passes, "{state:?} {face:?}");
    }
}

/// The entry of the sign with a click on its front, run by `command`.
fn clickable(game: &mut Game, action: &str, command: &str, op: bool, waxed: bool) {
    let text = |value: &str| Tag::String(value.into());
    let mut click = Compound::new();
    click.insert("action", text(action));
    click.insert("command", text(command));
    let mut line = Compound::new();
    line.insert("text", text("go"));
    line.insert("click_event", Tag::Compound(click));
    let empty = || {
        let mut line = Compound::new();
        line.insert("text", text(""));
        Tag::Compound(line)
    };
    let mut side = Compound::new();
    let messages = vec![Tag::Compound(line), empty(), empty(), empty()];
    side.insert("messages", Tag::List(messages));
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    entity.insert("front_text", Tag::Compound(side));
    entity.insert("allow_op_features", Tag::Byte(op.into()));
    entity.insert("is_waxed", Tag::Byte(waxed.into()));
    game.chunks.keep_block_entity(AT, entity);
}

#[test]
fn a_click_runs_the_commands_only_of_a_sign_which_may() {
    let target = [0, Y, 3];
    let command = format!("setblock 0 {Y} 3 minecraft:stone");
    let placed = |game: &Game| game.chunks.block_state(0, Y, 3).unwrap();
    let disabled = |out: &[Out]| {
        let key = b"sign.click_actions_disabled";
        let chat = of(out, ids::SYSTEM_CHAT);
        chat.iter()
            .any(|body| body.windows(key.len()).any(|w| w == key))
    };

    let (mut game, id) = signed(GameType::Survival);
    clickable(&mut game, "run_command", &command, false, false);
    click(&mut game, id, false);
    assert_eq!(placed(&game).block(), Block::AIR);
    let out = game.take_out(id);
    assert!(disabled(&out));
    // It counts as a click: no editor.
    assert!(game.chunks.sign_editors.is_empty());

    clickable(
        &mut game,
        "run_command",
        &format!("/{command}"),
        true,
        false,
    );
    click(&mut game, id, false);
    assert_eq!(placed(&game).block(), Block::STONE);
    let out = game.take_out(id);
    assert!(of(&out, ids::SYSTEM_CHAT).is_empty(), "it says nothing");
    assert!(game.chunks.sign_editors.is_empty());

    // Waxed, it runs and does not fail aloud.
    game.chunks
        .change_block(target, Block::AIR.default_state(), 0);
    clickable(&mut game, "run_command", &command, true, true);
    click(&mut game, id, false);
    assert_eq!(placed(&game).block(), Block::STONE);

    // Above the level of a game master.
    clickable(&mut game, "run_command", "kick @s", true, true);
    click(&mut game, id, false);
    assert!(game.dismissed.is_empty());

    // A dye which takes runs them too.
    game.chunks
        .change_block(target, Block::AIR.default_state(), 0);
    clickable(&mut game, "run_command", &command, true, false);
    hold(&mut game, id, 0, Some((Item::RED_DYE, 1)));
    click(&mut game, id, false);
    assert_eq!(entry(&game).front.color, "red");
    assert_eq!(placed(&game).block(), Block::STONE);
}

/// The front of the sign, one line of which has a style and a click.
fn styled(game: &mut Game, color: &str, action: &str, op: bool) {
    let text = |value: &str| Tag::String(value.into());
    let mut click = Compound::new();
    click.insert("action", text(action));
    let mut line = Compound::new();
    line.insert("text", text("old"));
    line.insert("color", text(color));
    line.insert("click_event", Tag::Compound(click));
    let empty = || text("");
    let mut side = Compound::new();
    let messages = vec![empty(), Tag::Compound(line), empty(), empty()];
    side.insert("messages", Tag::List(messages));
    side.insert("color", text("lime"));
    side.insert("has_glowing_text", Tag::Byte(1));
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    entity.insert("front_text", Tag::Compound(side));
    entity.insert("allow_op_features", Tag::Byte(op.into()));
    game.chunks.keep_block_entity(AT, entity);
}

#[test]
fn what_is_typed_takes_the_style_of_the_line_it_replaces() {
    let (mut game, id) = signed(GameType::Survival);
    styled(&mut game, "red", "custom", false);
    game.open_sign(id, AT, true);
    typed(&mut game, id, true, ["a", "b", "c", "d"]);
    let held = entry(&game);
    assert_eq!(held.front.color, "lime");
    assert!(held.front.glowing);
    let text = |value: &str| Tag::String(value.into());
    let mut click = Compound::new();
    click.insert("action", text("custom"));
    let mut styled = Compound::new();
    styled.insert("color", text("red"));
    styled.insert("click_event", Tag::Compound(click));
    styled.insert("text", text("b"));
    let Tag::Compound(written) = held.front.write() else {
        panic!("not a side");
    };
    let lines = vec![text("a"), Tag::Compound(styled), text("c"), text("d")];
    assert_eq!(written.get("messages"), Some(&Tag::List(lines)));
}

#[test]
fn a_click_of_any_kind_is_one_and_hides_the_editor() {
    for action in ["show_dialog", "custom", "run_command", "open_url"] {
        let (mut game, id) = signed(GameType::Survival);
        styled(&mut game, "red", action, false);
        click(&mut game, id, false);
        // A `run_command` without its command is none, nor is what a sign does not do.
        let is_one = matches!(action, "show_dialog" | "custom");
        assert_eq!(game.chunks.sign_editors.is_empty(), is_one, "{action}");
        let key = b"sign.click_actions_disabled";
        let chat = of(&game.take_out(id), ids::SYSTEM_CHAT);
        let told = chat
            .iter()
            .any(|body| body.windows(key.len()).any(|w| w == key));
        assert_eq!(told, is_one, "{action}");
    }
}

#[test]
fn a_run_command_without_its_command_is_no_click() {
    let mut click = Compound::new();
    click.insert("action", Tag::String("run_command".into()));
    let mut line = Compound::new();
    line.insert("text", Tag::String("go".into()));
    line.insert("click_event", Tag::Compound(click));
    let mut side = SignText::default();
    side.messages[0] = Tag::Compound(line);
    assert_eq!(side.clicks(), (false, Vec::new()));
}

#[test]
fn a_text_which_is_not_plain_is_not_edited() {
    let (mut game, id) = signed(GameType::Survival);
    let mut line = Compound::new();
    line.insert("translate", Tag::String("block.minecraft.stone".into()));
    let empty = || Tag::String("".into());
    let mut side = Compound::new();
    let messages = vec![Tag::Compound(line), empty(), empty(), empty()];
    side.insert("messages", Tag::List(messages));
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    entity.insert("front_text", Tag::Compound(side));
    game.chunks.keep_block_entity(AT, entity);
    click(&mut game, id, false);
    assert!(game.chunks.sign_editors.is_empty());
    // It has a message, so a dye takes.
    hold(&mut game, id, 0, Some((Item::RED_DYE, 1)));
    click(&mut game, id, false);
    assert_eq!(entry(&game).front.color, "red");
}

#[test]
fn nobody_dyes_a_sign_somebody_else_writes_on() {
    let (mut game, id) = signed(GameType::Survival);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    click(&mut game, id, false);
    hold(&mut game, other, 0, Some((Item::HONEYCOMB, 1)));
    click(&mut game, other, false);
    assert!(!entry(&game).waxed);
    assert_eq!(count(&game, other, 0), 1);
    // Who has left writes no more.
    game.leave(id);
    game.tick();
    assert!(game.chunks.sign_editors.is_empty());
}

#[test]
fn the_others_see_the_arm_swing() {
    let (mut game, watcher) = signed(GameType::Survival);
    // The one who joins second: the first one sees them.
    let id = arrive(&mut game, GameType::Survival, 2);
    for _ in 0..5 {
        game.tick();
    }
    let swings = |game: &mut Game| {
        game.take_out(id);
        game.take_out(watcher);
        click(game, id, false);
        game.tick();
        let of_self = of(&game.take_out(id), ids::SWING_ANIMATION).len();
        let of_other = of(&game.take_out(watcher), ids::SWING_ANIMATION).len();
        (of_self, of_other)
    };
    // The editor is the server's to open: the client is told to swing too.
    assert_eq!(swings(&mut game), (1, 1));
    game.chunks.sign_editors.clear();
    hold(&mut game, id, 0, Some((Item::HONEYCOMB, 1)));
    for _ in 0..10 {
        game.tick();
    }
    // A comb the client applies itself: it has its own swing.
    assert_eq!(swings(&mut game), (0, 1));
}

#[test]
fn a_dye_is_the_colour_of_its_component() {
    let blue = Tag::String("blue".into());
    for (component, color) in [(Some(blue), "blue"), (Some(Tag::Int(1)), "black")] {
        let (mut game, id) = signed(GameType::Survival);
        styled(&mut game, "red", "custom", false);
        let mut held = entry(&game);
        held.front.color = "black";
        game.chunks.write_sign(AT, &held);
        let dye = Stack::plain(Item::RED_DYE, 1).with_component("dye", component.clone());
        let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
        inventory.slots[0] = Slot::Stack(dye);
        click(&mut game, id, false);
        assert_eq!(entry(&game).front.color, color, "{component:?}");
    }
}

#[test]
fn a_waxed_sign_with_a_command_keeps_a_hanging_sign_off_its_chains() {
    let at = [AT[0], AT[1] + 1, AT[2]];
    let (mut game, id) = world(GameType::Survival, &[]);
    let ceiling = Block::OAK_HANGING_SIGN.default_state();
    assert!(game.chunks.change_block(at, ceiling, UPDATE_ALL));
    let mut click = Compound::new();
    click.insert("action", Tag::String("run_command".into()));
    click.insert("command", Tag::String("say hi".into()));
    let mut line = Compound::new();
    line.insert("text", Tag::String("go".into()));
    line.insert("click_event", Tag::Compound(click));
    let empty = || Tag::String("".into());
    let mut side = Compound::new();
    let messages = vec![Tag::Compound(line), empty(), empty(), empty()];
    side.insert("messages", Tag::List(messages));
    let mut entity = game.chunks.block_entity(at).unwrap().clone();
    // On both sides, whichever is faced.
    entity.insert("front_text", Tag::Compound(side.clone()));
    entity.insert("back_text", Tag::Compound(side));
    entity.insert("is_waxed", Tag::Byte(1));
    game.chunks.keep_block_entity(at, entity);
    hold(&mut game, id, 0, Some((Item::OAK_HANGING_SIGN, 1)));
    let position = BlockPos {
        x: at[0],
        y: at[1],
        z: at[2],
    };
    use_on(&mut game, id, position, Face::Down, false);
    let out = game.take_out(id);
    let failed = sound(SoundEvent::BLOCK_SIGN_WAXED_INTERACT_FAIL);
    assert!(sounds(&out).contains(&failed));
}

#[test]
fn a_command_of_a_sign_runs_from_the_sign() {
    let (mut game, id) = signed(GameType::Survival);
    clickable(
        &mut game,
        "run_command",
        "setblock ~ ~ ~1 stone",
        true,
        true,
    );
    click(&mut game, id, false);
    let placed = game.chunks.block_state(AT[0], AT[1], AT[2] + 1).unwrap();
    assert_eq!(placed.block(), Block::STONE);
    // Nobody is within a block of the sign, though the player is within one of themself.
    let health = game.players[&id].player.health;
    clickable(
        &mut game,
        "run_command",
        "damage @p[distance=..1] 1",
        true,
        true,
    );
    click(&mut game, id, false);
    assert_eq!(game.players[&id].player.health, health);
}

/// Everything a command does at a place, it does at the sign, not where the player is.
#[test]
fn every_command_of_a_sign_is_at_the_sign() {
    let (mut game, id) = signed(GameType::Survival);
    let [x, y, z] = AT;
    let middle = [x, y, z].map(|c| f64::from(c) + 0.5);
    let bytes: Vec<u8> = middle.iter().flat_map(|c| c.to_be_bytes()).collect();
    let run = |game: &mut Game, command: &str| {
        // Not waxed: a waxed one makes a sound of its own at the sign.
        clickable(game, "run_command", command, true, false);
        game.take_out(id);
        click(game, id, false);
        game.take_out(id)
    };
    let holds = |packets: Vec<Vec<u8>>, part: &[u8]| {
        let found = |body: &Vec<u8>| body.windows(part.len()).any(|w| w == part);
        packets.iter().any(found)
    };

    let out = run(&mut game, "particle minecraft:flame");
    assert!(holds(of(&out, ids::LEVEL_PARTICLES), &bytes), "particle");
    let out = run(
        &mut game,
        "playsound minecraft:block.note_block.harp master @s",
    );
    let eighths = middle.map(|c| (c * 8.0) as i32);
    let eighths: Vec<u8> = eighths.iter().flat_map(|c| c.to_be_bytes()).collect();
    assert!(holds(of(&out, ids::SOUND), &eighths), "playsound");
    let out = run(&mut game, "damage @s 1 minecraft:generic at ~ ~ ~");
    assert!(holds(of(&out, ids::DAMAGE_EVENT), &bytes), "damage");
    run(&mut game, "worldborder center ~ ~");
    assert_eq!(game.border.center, [middle[0], middle[2]]);
    run(&mut game, "summon minecraft:cow");
    let cows: Vec<_> = game.mobs().iter().map(|mob| mob.position).collect();
    assert_eq!(cows, [middle]);
}

/// What a restart finds: the chunk as written to its file and read back.
#[test]
fn a_changed_sign_is_saved_and_read_back() {
    // Loaded with its sign: nothing else makes the column one to write.
    let sign = Block::OAK_SIGN.default_state();
    let sign = sign.set(properties::ROTATION, 4).unwrap();
    let (mut game, id) = world_of(GameType::Survival, &[(AT, sign)]);
    let column = ChunkPos { x: 0, z: 0 };
    game.take_changed_chunks(Instant::now());
    game.chunks.get(column).unwrap().mark_saved();
    game.open_sign(id, AT, true);
    typed(&mut game, id, true, ["kept", "", "", ""]);
    let (changed, _) = game.take_changed_chunks(Instant::now());
    let loaded = changed.iter().find(|c| c.chunk.pos() == column);
    let loaded = loaded.expect("to save");
    assert!(loaded.is_unsaved());
    let chunk = &loaded.chunk;
    let dimension = Dimension {
        min_y: chunk.min_y(),
        height: u16::try_from(chunk.sections().len()).unwrap() * 16,
        sky_light: true,
        biomes: &blazerod_data::synced::WORLDGEN_BIOME.registry,
    };
    let file = loaded.saved().unwrap().write(&dimension);
    let read = saved_chunk::read(&file, column, &dimension).unwrap();
    let entity = read.block_entity(AT[0], AT[1], AT[2]).unwrap();
    assert_eq!(
        entity.get("id"),
        Some(&Tag::String("minecraft:sign".into()))
    );
    assert_eq!(Sign::read(entity), entry(&game));
    for (key, at) in [("x", AT[0]), ("y", AT[1]), ("z", AT[2])] {
        assert_eq!(entity.get(key), Some(&Tag::Int(at)), "{key}");
    }
}
