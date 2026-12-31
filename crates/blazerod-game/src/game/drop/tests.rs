use blazerod_data::Item;
use blazerod_nbt::Compound;
use blazerod_nbt::Tag;
use blazerod_protocol::play::entity::Pose;
use blazerod_protocol::play::serverbound::PlayerActionKind;
use blazerod_protocol::{Decode, Encode};

use super::*;
use crate::game::Input;
use crate::game::Out;
use crate::game::tests::{advance, game, join};
use crate::inventory::{Creative, Slot};

fn item(name: &str, count: i32) -> Stack {
    let item = Item::from_name(name).unwrap();
    Stack::new(item, count, Compound::new())
}

fn stone(count: i32) -> Stack {
    item("minecraft:stone", count)
}

/// A survival player on the floor, at (0.5, -60, 0.5), ready to act.
fn survivor(game: &mut Game, uuid: u128) -> i32 {
    let id = join(game, uuid);
    advance(game);
    advance(game);
    let playing = game.players.get_mut(&id).unwrap();
    playing.loading = 0;
    playing.player.game_mode = GameType::Survival;
    playing.player.abilities.instabuild = false;
    game.take_out(id);
    id
}

fn put(game: &mut Game, id: i32, slot: usize, stack: Stack) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[slot] = Slot::Stack(stack);
    playing.body.equipment.touch();
}

fn counts(game: &mut Game, id: i32) -> Vec<(usize, i32)> {
    let inventory = game.players[&id].player.inventory();
    let stacks = inventory.slots.iter().enumerate();
    let mut counts: Vec<(usize, i32)> = stacks
        .filter_map(|(slot, held)| match held {
            Slot::Stack(stack) => Some((slot, stack.count)),
            _ => None,
        })
        .collect();
    counts.extend(inventory.cursor.iter().map(|stack| (99, stack.count)));
    counts
}

fn press(game: &mut Game, id: i32, action: PlayerActionKind) {
    let input = Input::Action {
        action,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, input).unwrap();
}

/// The names of the packets about items and slots that `id` received, in order.
fn received(game: &mut Game, id: i32) -> Vec<String> {
    let read = |out: Out| {
        let Out::Packet(body) = out else {
            return None;
        };
        Some(match Clientbound::decode(&body).ok()? {
            Clientbound::TakeItemEntity(take) => {
                format!("take {} by {}", take.amount.0, take.player_id.0)
            }
            Clientbound::ContainerSetSlot(set) => {
                format!("slot {} = {}", set.slot, set.item.count)
            }
            Clientbound::RemoveEntities(_) => "remove".to_owned(),
            Clientbound::AddEntity(_) => "add".to_owned(),
            _ => return None,
        })
    };
    game.take_out(id).into_iter().filter_map(read).collect()
}

fn bits(word: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(word, 16).unwrap())
}

fn angle(word: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(word, 16).unwrap())
}

#[test]
fn a_stack_is_thrown_as_by_vanilla() {
    let mut cases = 0;
    for line in include_str!("throw.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        if words[0] == "take" {
            continue;
        }
        let (yaw, pitch) = (angle(words[0]), angle(words[1]));
        let seed: i64 = words[2].parse().unwrap();
        let from = [3, 4, 5].map(|at| bits(words[at]));
        let start = [6, 7, 8].map(|at| bits(words[at]));
        let velocity = [9, 10, 11].map(|at| bits(words[at]));
        assert_eq!(hand(from, 1.62), start, "{line}");
        let thrown = throw_velocity(yaw, pitch, &mut LegacyRandom::new(seed));
        // The last bit of `Math.sin` and `Math.cos` differs between Java and the platform's libm.
        for (ours, theirs) in thrown.into_iter().zip(velocity) {
            assert!((ours - theirs).abs() <= 1.0e-16, "{line}");
        }
        assert_eq!(thrown[1], velocity[1], "{line}");
        assert_eq!(words[12], THROWN_DELAY.to_string());
        cases += 1;
    }
    assert_eq!(cases, 200);
}

#[test]
fn the_take_packet_is_vanillas() {
    let line = include_str!("throw.txt").lines().last().unwrap();
    let mut body = Vec::new();
    Clientbound::TakeItemEntity(TakeItemEntity {
        item_id: VarInt(300),
        player_id: VarInt(2),
        amount: VarInt(64),
    })
    .encode(&mut body)
    .unwrap();
    // The vector carries the fields; the packet ID comes first.
    let mut reader = blazerod_protocol::Reader::new(&body);
    VarInt::decode(&mut reader).unwrap();
    let id = body.len() - reader.remaining();
    let fields: String = body[id..].iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(line, format!("take take_item_entity {fields}"));
}

#[test]
fn a_thrown_stack_is_picked_up_after_forty_ticks() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    put(&mut game, alice, 0, stone(5));
    // Straight down: it lands at her feet.
    game.players.get_mut(&alice).unwrap().player.pitch = 90.0;
    press(&mut game, alice, PlayerActionKind::DropItem);
    let thrown = game.items().iter().next().unwrap();
    assert_eq!((thrown.pickup_delay, thrown.stack.count), (40, 1));
    assert_eq!(thrown.thrower, Some(1));
    assert_eq!(counts(&mut game, alice), [(0, 4)]);
    for _ in 0..39 {
        game.tick();
    }
    assert_eq!(game.items().len(), 1);
    received(&mut game, alice);
    game.tick();
    assert!(game.items().is_empty());
    assert_eq!(counts(&mut game, alice), [(0, 5)]);
    // As vanilla: the flight to the player, their slot, then the item goes away.
    let told = [
        format!("take 1 by {alice}"),
        "slot 36 = 5".into(),
        "remove".into(),
    ];
    assert_eq!(received(&mut game, alice), told);
}

#[test]
fn the_dead_spectators_and_others_than_the_target_pick_nothing_up() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    let id = game.spawn_item([0.5, -60.0, 0.5], stone(1));
    let playing = game.players.get_mut(&alice).unwrap();
    playing.player.health = 0.0;
    game.tick();
    let playing = game.players.get_mut(&alice).unwrap();
    playing.player.health = 20.0;
    playing.player.game_mode = GameType::Spectator;
    game.tick();
    game.players.get_mut(&alice).unwrap().player.game_mode = GameType::Survival;
    game.entities
        .store
        .get_mut::<ItemEntity>(id)
        .unwrap()
        .target = Some(2);
    game.tick();
    assert_eq!(game.items().len(), 1);
    game.entities
        .store
        .get_mut::<ItemEntity>(id)
        .unwrap()
        .target = Some(1);
    game.tick();
    assert!(game.items().is_empty());
}

#[test]
fn the_first_player_to_have_joined_takes_it() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    let bob = survivor(&mut game, 2);
    game.take_out(alice);
    game.spawn_item([0.5, -60.0, 0.5], stone(3));
    game.tick();
    assert_eq!(counts(&mut game, alice), [(0, 3)]);
    assert!(counts(&mut game, bob).is_empty());
    let taken = format!("take 3 by {alice}");
    assert_eq!(
        received(&mut game, bob),
        ["add".to_owned(), taken, "remove".to_owned()]
    );
}

#[test]
fn a_part_is_picked_up_when_that_is_all_there_is_room_for() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    for slot in 0..36 {
        put(&mut game, alice, slot, item("minecraft:dirt", 64));
    }
    put(&mut game, alice, 20, stone(62));
    game.tick();
    game.take_out(alice);
    let id = game.spawn_item([0.5, -60.0, 0.5], stone(5));
    game.tick();
    assert_eq!(game.items().get(id).unwrap().stack.count, 3);
    let told = ["add".to_owned(), "slot 20 = 64".into()];
    assert_eq!(received(&mut game, alice), told);
    game.tick();
    assert!(received(&mut game, alice).is_empty());
    // Vanilla keeps what it last sent for newcomers.
    let data = &game.entities.tracked(id).data;
    let blazerod_protocol::play::entity::EntityValue::ItemStack(stack) = &data[0].1 else {
        panic!("not a stack");
    };
    assert_eq!(stack.count, 5);
}

#[test]
fn a_stack_on_the_cursor_drops_when_there_is_no_room() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    for slot in 0..36 {
        put(&mut game, alice, slot, item("minecraft:dirt", 64));
    }
    let playing = game.players.get_mut(&alice).unwrap();
    playing.player.inventory_mut().cursor = Some(stone(7));
    game.input(alice, Input::CloseContainer).unwrap();
    let thrown = game.items().iter().next().unwrap();
    assert_eq!((thrown.stack.count, thrown.thrower), (7, None));
    assert!(game.players[&alice].player.inventory().cursor.is_none());
}

#[test]
fn a_popped_stack_starts_inside_the_block() {
    let mut game = game();
    survivor(&mut game, 1);
    let block = BlockPos {
        x: 3,
        y: -59,
        z: -4,
    };
    assert_eq!(game.pop_resource(block, stone(0)), None);
    for _ in 0..50 {
        let id = game.pop_resource(block, stone(1)).unwrap();
        let item = game.items().get(id).unwrap();
        let [x, y, z] = item.position;
        assert!((3.25..3.75).contains(&x) && (-4.0 + 0.25..-4.0 + 0.75).contains(&z));
        assert!((-58.875..-58.375).contains(&y), "{y}");
        assert_eq!(item.pickup_delay, 10);
        assert!(item.velocity[1] == 0.2 && item.velocity[0].abs() <= 0.1);
    }
}

/// Drops, pickups, merges and departures in any order: the stones are always all there.
#[test]
fn nothing_is_lost_nor_duplicated() {
    let mut game = game();
    let mut players: Vec<i32> = (1..=3).map(|uuid| survivor(&mut game, uuid)).collect();
    for &id in &players {
        put(&mut game, id, 0, stone(64));
        put(&mut game, id, 1, stone(30));
    }
    // One of them has no room for more.
    for slot in 2..36 {
        put(&mut game, players[0], slot, item("minecraft:dirt", 64));
    }
    let mut left = Vec::new();
    let mut random = LegacyRandom::new(5);
    // The hops too, so that a run is the same every time; creatures would draw from the same.
    game.entities.random = LegacyRandom::new(7);
    game.game_rules.values.spawn_mobs = false;
    let total = 3 * 94;
    let mut picked = false;
    for step in 0..3000 {
        let id = players[random.next_int_bounded(players.len() as i32) as usize];
        match random.next_int_bounded(8) {
            0 => press(&mut game, id, PlayerActionKind::DropItem),
            1 => press(&mut game, id, PlayerActionKind::DropAllItems),
            2 => {
                let playing = game.players.get_mut(&id).unwrap();
                playing.player.yaw = random.next_float() * 360.0;
                playing.player.pitch = 60.0 + random.next_float() * 30.0;
            }
            3 | 4 => {
                let click = Input::Click {
                    container: 0,
                    slot: [-999, 36, 37, 9][random.next_int_bounded(4) as usize],
                    button: random.next_int_bounded(2) as i8,
                    input: blazerod_protocol::play::serverbound::ContainerInput::Pickup,
                    seen: Default::default(),
                };
                game.input(id, click).unwrap();
            }
            5 => game.input(id, Input::CloseContainer).unwrap(),
            6 if step % 900 > 800 && players.len() > 1 => {
                players.retain(|&other| other != id);
                left.push(game.leave(id).unwrap().1);
            }
            _ => game.tick(),
        }
        let stone = |stack: &&Stack| stack.kind.item.name() == "minecraft:stone";
        let lying = game.items().iter().map(|item| {
            assert!(!item.removed && item.stack.count > 0);
            &item.stack
        });
        let lying: i32 = lying.filter(stone).map(|stack| stack.count).sum();
        let held = |inventory: crate::inventory::Inventory| {
            let stacks = inventory.slots.into_iter().filter_map(|slot| match slot {
                Slot::Stack(stack) => Some(stack),
                _ => None,
            });
            let all: Vec<Stack> = stacks.chain(inventory.cursor).collect();
            all.iter()
                .filter(stone)
                .map(|stack| stack.count)
                .sum::<i32>()
        };
        let playing: i32 = game
            .players
            .values()
            .map(|p| held(p.player.inventory()))
            .sum();
        let gone: i32 = left.iter().map(|player| held(player.inventory())).sum();
        assert_eq!(lying + playing + gone, total, "step {step}");
        picked |= step > 500 && lying < total / 2;
    }
    assert!(picked && !left.is_empty());
}

#[test]
fn the_box_reaches_half_a_block_below_the_feet_and_above_the_head() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    // Her feet are at -60 and she is 1.8 high; an item is 0.25 high.
    for (y, taken) in [(-60.8, 0), (-60.7, 1), (-57.65, 1), (-57.75, 2)] {
        let id = game.spawn_item([0.5, -60.0, 0.5], stone(1));
        game.entities.store.teleport(id, [0.5, y, 0.5]);
        game.pick_up_items();
        let held = counts(&mut game, alice).first().map_or(0, |held| held.1);
        assert_eq!(held, taken, "{y}");
    }
}

#[test]
fn a_full_creative_inventory_consumes_the_item() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    for slot in 0..36 {
        put(&mut game, alice, slot, item("minecraft:dirt", 64));
    }
    let abilities = &mut game.players.get_mut(&alice).unwrap().player.abilities;
    abilities.instabuild = true;
    game.spawn_item([0.5, -60.0, 0.5], stone(5));
    game.tick();
    assert!(game.items().is_empty());
    assert!(counts(&mut game, alice).iter().all(|held| held.1 == 64));
}

#[test]
fn a_sneaking_player_throws_from_lower_and_is_resent_nothing() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    put(&mut game, alice, 0, stone(5));
    game.tick();
    received(&mut game, alice);
    game.players.get_mut(&alice).unwrap().body.pose = Pose::Crouching;
    press(&mut game, alice, PlayerActionKind::DropItem);
    // Thrown from 0.3 below the eyes of a sneaking player.
    let y = game.items().iter().next().unwrap().position[1];
    assert_eq!(y, -60.0 + f64::from(1.27_f32) - f64::from(0.3_f32));
    // Another slot to resend: the one the client predicted does not go with it.
    game.input(alice, Input::HeldSlot(1)).unwrap();
    press(&mut game, alice, PlayerActionKind::DropItem);
    game.tick();
    let told = received(&mut game, alice);
    let slots: Vec<_> = told
        .iter()
        .filter(|name| name.starts_with("slot"))
        .collect();
    assert_eq!(slots, ["slot 37 = 0"]);
}

#[test]
fn a_stack_dropped_from_the_menu_records_its_thrower() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    let playing = game.players.get_mut(&alice).unwrap();
    playing.player.inventory_mut().cursor = Some(stone(7));
    let click = Input::Click {
        container: 0,
        slot: -999,
        button: 0,
        input: blazerod_protocol::play::serverbound::ContainerInput::Pickup,
        seen: Default::default(),
    };
    game.input(alice, click).unwrap();
    let thrown = game.items().iter().next().unwrap();
    assert_eq!((thrown.stack.count, thrown.thrower), (7, Some(1)));
}

/// Not run: `cargo test --release -p blazerod-game --lib pick_up_cost -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn pick_up_cost() {
    // The last: one stack of something else is not full.
    for (held, last) in [
        ("minecraft:dirt", 64),
        ("minecraft:stone", 64),
        ("minecraft:dirt", 1),
    ] {
        let mut game = game();
        let players: Vec<i32> = (1..=100).map(|uuid| survivor(&mut game, uuid)).collect();
        for &id in &players {
            for slot in (0..36).chain([40]) {
                put(&mut game, id, slot, item(held, 64));
            }
            put(&mut game, id, 20, item(held, last));
        }
        for _ in 0..1000 {
            let id = game.spawn_item([0.5, -60.0, 0.5], stone(1));
            game.entities.store.teleport(id, [0.5, -60.0, 0.5]);
        }
        let mut times: Vec<_> = (0..51)
            .map(|_| {
                let start = std::time::Instant::now();
                game.pick_up_items();
                start.elapsed()
            })
            .collect();
        times.sort();
        println!("{held} {last}: median {:?}, max {:?}", times[25], times[50]);
    }
}

#[test]
fn a_full_inventory_still_fills_the_off_hand() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    for slot in 0..36 {
        put(&mut game, alice, slot, item("minecraft:dirt", 64));
    }
    put(&mut game, alice, 40, stone(60));
    game.spawn_item([0.5, -60.0, 0.5], stone(4));
    game.tick();
    assert!(game.items().is_empty());
    assert!(counts(&mut game, alice).contains(&(40, 64)));
}

/// The client has to be told again what it holds: it has let go of what the server did not take.
#[test]
fn a_creative_drop_over_the_budget_is_refused_and_the_inventory_sent_again() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    let mut data = Compound::new();
    data.insert("bytes", Tag::ByteArray(vec![0; 33 << 20]));
    let mut components = Compound::new();
    components.insert("minecraft:custom_data", Tag::Compound(data));
    let mut raw = Compound::new();
    raw.insert("components", Tag::Compound(components));
    let heavy = Stack::new(Item::from_name("minecraft:stone").unwrap(), 1, raw);
    put(&mut game, alice, 0, heavy);
    let abilities = &mut game.players.get_mut(&alice).unwrap().player.abilities;
    abilities.instabuild = true;
    let contents = |game: &mut Game| {
        for _ in 0..3 {
            game.tick();
        }
        let is_content = |out: &Out| {
            let Out::Packet(body) = out else {
                return false;
            };
            matches!(
                Clientbound::decode(body),
                Ok(Clientbound::ContainerSetContent(_))
            )
        };
        game.take_out(alice)
            .iter()
            .filter(|out| is_content(out))
            .count()
    };
    contents(&mut game);
    assert_eq!(contents(&mut game), 0);
    // Not a stone: an empty stone is what the client sees of the heavy one, which is thrown whole.
    let input = Input::CreativeSlot(-1, Creative::Set(Some(item("minecraft:dirt", 1))));
    game.input(alice, input).unwrap();
    assert!(game.items().is_empty());
    assert_eq!(contents(&mut game), 1);
}

#[test]
fn a_creative_drop_is_thrown_and_limited() {
    let mut game = game();
    let alice = survivor(&mut game, 1);
    let drop = |game: &mut Game, stack: Option<Stack>| {
        let input = Input::CreativeSlot(-1, Creative::Set(stack));
        game.input(alice, input).unwrap();
    };
    // Outside creative mode, nothing.
    drop(&mut game, Some(stone(1)));
    assert!(game.items().is_empty());
    let abilities = &mut game.players.get_mut(&alice).unwrap().player.abilities;
    abilities.instabuild = true;
    drop(&mut game, Some(stone(5)));
    let thrown = game.items().iter().next().unwrap();
    assert_eq!((thrown.stack.count, thrown.thrower), (5, Some(1)));
    assert_eq!(thrown.pickup_delay, 40);
    // `TickThrottler(20, 1480)`: 74 at once, the empty ones counted.
    drop(&mut game, None);
    for _ in 0..100 {
        drop(&mut game, Some(stone(1)));
    }
    assert_eq!(game.items().len(), 73);
    for _ in 0..19 {
        game.tick();
    }
    let before = game.players[&alice].drop_spam;
    assert_eq!(before, 1480 - 19);
    drop(&mut game, Some(stone(1)));
    assert_eq!(game.players[&alice].drop_spam, before + 20);
    drop(&mut game, Some(stone(1)));
    assert_eq!(game.players[&alice].drop_spam, before + 20);
}
