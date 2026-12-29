use std::sync::Arc;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use super::{is_water, water};
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, world};
use crate::game::place::Click;
use crate::game::{Game, Input, Out};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
const AT: [i32; 3] = [2, Y, 0];

/// The stacks of the vectors, by their name there.
fn stack(kind: &str, count: i32) -> Stack {
    let text = |value: &str| Tag::String(value.into());
    let compound = |entries: &[(&str, Tag)]| {
        let mut all = Compound::new();
        for (key, value) in entries {
            all.insert(*key, value.clone());
        }
        Tag::Compound(all)
    };
    let (item, component) = match kind {
        "water_potion" | "awkward_potion" => {
            let potion = text(&format!("minecraft:{}", kind.trim_end_matches("_potion")));
            let contents = compound(&[("potion", potion)]);
            ("potion", Some(("potion_contents", contents)))
        }
        "dyed_boots" => ("leather_boots", Some(("dyed_color", Tag::Int(255)))),
        "banner1" | "banner2" => {
            let layer = compound(&[("pattern", text("minecraft:base")), ("color", text("red"))]);
            let layers = vec![layer; kind[6..].parse().unwrap()];
            ("blue_banner", Some(("banner_patterns", Tag::List(layers))))
        }
        _ => (kind, None),
    };
    let item = Item::from_name(&format!("minecraft:{item}")).expect(kind);
    let mut stack = Stack::plain(item, count);
    if let Some((name, value)) = component {
        stack = stack.with_component(name, Some(value));
    }
    stack
}

/// A stack as the vectors write it: item, count, banner layers, dyed, water.
fn describe(stack: &Stack) -> String {
    let layers = match stack.component("banner_patterns") {
        Some(Tag::List(layers)) => layers.len(),
        _ => 0,
    };
    let dyed = u8::from(matches!(stack.patch("dyed_color"), Some(Some(_))));
    let water = u8::from(is_water(stack));
    let name = stack.kind.item.name().trim_start_matches("minecraft:");
    format!("{name} {} {layers} {dyed} {water}", stack.count)
}

fn click(offhand: bool) -> Click {
    let [x, y, z] = AT;
    Click {
        pos: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand,
    }
}

fn state_at(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("chunk")
}

/// The ids of the sounds told.
fn sounds(game: &mut Game, id: i32) -> Vec<String> {
    let outs = game.take_out(id);
    let bodies = outs.iter().filter_map(|out| match out {
        Out::Packet(body) if i32::from(body[0]) == ids::SOUND => Some(&body[1..]),
        _ => None,
    });
    bodies
        .map(|body| {
            // A VarInt of the sound's id plus one.
            let end = body.iter().position(|byte| byte & 0x80 == 0).unwrap();
            let value = body[..=end].iter().rev();
            let value = value.fold(0, |all, byte| all << 7 | u32::from(byte & 0x7f));
            (value - 1).to_string()
        })
        .collect()
}

/// `vectors.txt`: what vanilla's `useItemOn` makes of each cauldron and stack, the water above and
/// the game mode: whether the click is taken, the block, the sound and the inventory.
#[test]
fn cauldrons_take_and_give_as_vanillas_do() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let above = [AT[0], AT[1] + 1, AT[2]];
    let mut cases = 0;
    for line in include_str!("vectors.txt").lines() {
        let mut parts = line.split(" | ");
        let words: Vec<_> = parts.next().unwrap().split(' ').collect();
        let [before, kind, count, creative, under, taken, after, sound] = words[..] else {
            panic!("{line}");
        };
        let state = |id: &str| BlockState::from_id(id.parse().unwrap()).unwrap();
        let water = match under {
            "1" => Block::WATER.default_state(),
            _ => Block::AIR.default_state(),
        };
        game.chunks.change_block(above, water, 0);
        game.chunks.change_block(AT, state(before), 0);
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.game_mode = match creative {
            "1" => GameType::Creative,
            _ => GameType::Survival,
        };
        let inventory = playing.player.inventory_mut();
        inventory
            .slots
            .iter_mut()
            .for_each(|slot| *slot = Slot::Empty);
        inventory.slots[0] = Slot::Stack(stack(kind, count.parse().unwrap()));
        game.take_out(id);

        assert_eq!(
            game.use_cauldron(id, click(false)),
            taken == "taken",
            "{line}"
        );
        assert_eq!(state_at(&game, AT), state(after), "{line}");
        let told = sounds(&mut game, id);
        let expected: &[&str] = if sound == "-" { &[] } else { &[sound] };
        assert_eq!(told, expected, "{line}");
        let slots = &game.players[&id].player.inventory().slots;
        let held: Vec<_> = slots
            .iter()
            .enumerate()
            .filter_map(|(at, slot)| match slot {
                Slot::Stack(stack) => Some(format!("{at} {}", describe(stack))),
                _ => None,
            })
            .collect();
        assert_eq!(held, parts.collect::<Vec<_>>(), "{line}");
        cases += 1;
    }
    assert!(cases > 400, "{cases}");
}

#[test]
fn a_click_on_a_cauldron_goes_on_when_the_cauldron_does_not_take_it() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let cauldron = Block::CAULDRON.default_state();
    let on_top = [AT[0], AT[1] + 1, AT[2]];
    assert!(game.chunks.change_block(AT, cauldron, UPDATE_ALL));
    let hold = |game: &mut Game, slot: usize, held: Option<Stack>| {
        let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
        inventory.slots[slot] = held.map_or(Slot::Empty, Slot::Stack);
    };
    let send = |game: &mut Game, offhand: bool| {
        let [x, y, z] = AT;
        let input = Input::UseItemOn {
            position: BlockPos { x, y, z },
            face: Face::Up,
            cursor: [0.5, 1.0, 0.5],
            sequence: 1,
            offhand,
        };
        game.input(id, input).unwrap();
    };

    // A block is placed against it.
    hold(&mut game, 0, Some(stack("stone", 2)));
    send(&mut game, false);
    assert_eq!(state_at(&game, on_top), Block::STONE.default_state());
    game.chunks
        .change_block(on_top, Block::AIR.default_state(), 0);

    // The off hand fills it too, and sneaking with something in a hand does not.
    hold(&mut game, 0, None);
    hold(&mut game, OFFHAND, Some(stack("water_bucket", 1)));
    let sneak = |game: &mut Game, on: bool| {
        let playing = game.players.get_mut(&id).unwrap();
        playing.body.data.set_flag(crate::entity_data::SHIFT, on);
    };
    sneak(&mut game, true);
    send(&mut game, true);
    assert_eq!(state_at(&game, AT), cauldron);
    sneak(&mut game, false);
    send(&mut game, true);
    assert_eq!(state_at(&game, AT).block(), Block::WATER_CAULDRON);

    // Adventure mode uses it, a spectator does not.
    for (mode, block) in [
        (GameType::Spectator, Block::WATER_CAULDRON),
        (GameType::Adventure, Block::CAULDRON),
    ] {
        game.players.get_mut(&id).unwrap().player.game_mode = mode;
        send(&mut game, true);
        assert_eq!(state_at(&game, AT).block(), block, "{mode:?}");
    }
}

/// What the vectors do not write: a washed item stacks with a new one, and a creative player gets
/// each cleaned banner though he holds one.
#[test]
fn a_washed_item_is_as_it_came() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let full = water(3);
    let mut wash = |mode: GameType, held: &str, times: i32| {
        assert!(game.chunks.change_block(AT, full, UPDATE_ALL));
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.game_mode = mode;
        let inventory = playing.player.inventory_mut();
        inventory
            .slots
            .iter_mut()
            .for_each(|slot| *slot = Slot::Empty);
        inventory.slots[0] = Slot::Stack(stack(held, 1));
        for _ in 0..times {
            assert!(game.use_cauldron(id, click(false)));
        }
        game.players[&id].player.inventory().slots.clone()
    };
    for (held, plain) in [("banner1", "blue_banner"), ("dyed_boots", "leather_boots")] {
        let slots = wash(GameType::Survival, held, 1);
        assert_eq!(slots[0], Slot::Stack(stack(plain, 1)), "{held}");
    }
    let slots = wash(GameType::Creative, "banner1", 2);
    assert_eq!(slots[1], Slot::Stack(stack("blue_banner", 2)));
}

/// Washing takes off the dye, a layer or the colour of the box, and nothing else.
#[test]
fn washing_keeps_the_rest_of_an_item() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let named = |stack: Stack| {
        let name = Tag::String("Mine".into());
        stack.with_component("custom_name", Some(name))
    };
    let damaged = |held: &str| named(stack(held, 1)).damaged(7);
    let filled = |held: &str| {
        let mut item = Compound::new();
        item.insert("id", Tag::String("minecraft:stone".into()));
        let mut entry = Compound::new();
        entry.insert("slot", Tag::Int(0));
        entry.insert("item", Tag::Compound(item));
        let entries = Tag::List(vec![Tag::Compound(entry)]);
        named(stack(held, 1)).with_component("container", Some(entries))
    };
    let cases = [
        (damaged("dyed_boots"), damaged("leather_boots")),
        (named(stack("banner1", 1)), named(stack("blue_banner", 1))),
        (filled("blue_shulker_box"), filled("shulker_box")),
    ];
    for (held, washed) in cases {
        assert!(game.chunks.change_block(AT, water(3), UPDATE_ALL));
        let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
        inventory.slots[0] = Slot::Stack(held);
        inventory.slots[1] = Slot::Stack(washed.clone());
        assert!(game.use_cauldron(id, click(false)));
        let slots = &game.players[&id].player.inventory().slots;
        let (Slot::Stack(first), Slot::Stack(second)) = (&slots[0], &slots[1]) else {
            panic!("{washed:?}");
        };
        assert_eq!(first, &washed);
        // They combine, where the item stacks.
        assert!(Arc::ptr_eq(&first.kind, &second.kind), "{washed:?}");
    }
}

/// A potion with effects of its own is not water; what does not fit is thrown, or lost to a
/// creative player; the client is told of its slots.
#[test]
fn what_a_cauldron_gives_and_refuses() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let mut effect = Compound::new();
    effect.insert("id", Tag::String("minecraft:speed".into()));
    let mut contents = Compound::new();
    contents.insert("potion", Tag::String("minecraft:water".into()));
    contents.insert("custom_effects", Tag::List(vec![Tag::Compound(effect)]));
    let brewed =
        stack("water_potion", 1).with_component("potion_contents", Some(Tag::Compound(contents)));
    let cauldron = Block::CAULDRON.default_state();
    assert!(game.chunks.change_block(AT, cauldron, UPDATE_ALL));
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[0] = Slot::Stack(brewed);
    assert!(!game.use_cauldron(id, click(false)));
    assert_eq!(state_at(&game, AT), cauldron);

    for (mode, thrown) in [
        (GameType::Survival, &["minecraft:potion"][..]),
        (GameType::Creative, &[]),
    ] {
        assert!(game.chunks.change_block(AT, water(3), UPDATE_ALL));
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.game_mode = mode;
        let inventory = playing.player.inventory_mut();
        for slot in (0..36).chain([OFFHAND]) {
            inventory.slots[slot] = Slot::Stack(stack("stone", 64));
        }
        inventory.slots[0] = Slot::Stack(stack("glass_bottle", 3));
        game.take_out(id);
        let before = game.items().iter().count();
        assert!(game.use_cauldron(id, click(false)));
        let new: Vec<_> = game.items().iter().skip(before).collect();
        let names: Vec<_> = new.iter().map(|item| item.stack.kind.item.name()).collect();
        assert_eq!(names, thrown, "{mode:?}");
        let slot = |out: &Out| matches!(out, Out::Packet(body) if i32::from(body[0]) == ids::CONTAINER_SET_SLOT);
        assert!(game.take_out(id).iter().any(slot), "{mode:?}");
    }

    // A cleaned banner which finds no room is lost to a creative player, not thrown.
    assert!(game.chunks.change_block(AT, water(3), UPDATE_ALL));
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.slots[0] = Slot::Stack(stack("banner1", 1));
    let before = game.items().iter().count();
    assert!(game.use_cauldron(id, click(false)));
    assert_eq!(game.items().iter().count(), before);
}
