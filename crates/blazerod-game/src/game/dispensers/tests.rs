use std::time::Instant;

use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::{Block, BlockState, EntityType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::{BlockPos, Encode};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use crate::arrow::Pickup;
use crate::collision::BlockView;
use crate::game::movement::tests::{arrive, packets, world};
use crate::game::place::BLOCKS_SOURCE;
use crate::game::{Game, Out};
use crate::inventory::{Inventory, Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
pub(super) const Y: i32 = -60;
pub(in crate::game) const AT: [i32; 3] = [4, Y + 2, 4];
pub(super) const FACINGS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
const HEAD: usize = 39;

pub(super) fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

pub(super) fn facing(block: Block, towards: &str) -> BlockState {
    let state = block.default_state();
    state.with_property("facing", towards).expect("facing")
}

pub(super) fn beside([x, y, z]: [i32; 3], towards: &str) -> [i32; 3] {
    match towards {
        "down" => [x, y - 1, z],
        "up" => [x, y + 1, z],
        "north" => [x, y, z - 1],
        "south" => [x, y, z + 1],
        "west" => [x - 1, y, z],
        _ => [x + 1, y, z],
    }
}

pub(super) fn number(towards: &str) -> i32 {
    i32::try_from(FACINGS.iter().position(|&f| f == towards).unwrap()).unwrap()
}

pub(in crate::game) fn stack(text: &str) -> Stack {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(mut entry), _) = snbt::parse_argument(&units, 0).unwrap() else {
        panic!("{text}");
    };
    entry.insert("Slot", Tag::Byte(0));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    match Inventory::read(&file).slots[0].clone() {
        Slot::Stack(stack) => stack,
        other => panic!("{text}: {other:?}"),
    }
}

/// A dispenser facing `towards` with `held` in its slot 4, and the player who watches it.
pub(in crate::game) fn dispenser(towards: &str, held: Stack) -> (Game, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    set(&mut game, AT, facing(Block::DISPENSER, towards));
    let mut slots = game.chunks.container(AT).expect("container").to_vec();
    slots[4] = Slot::Stack(held);
    game.chunks.set_container(AT, &slots);
    game.take_out(id);
    (game, id)
}

pub(in crate::game) fn left(game: &mut Game, pos: [i32; 3]) -> i32 {
    let slots = game.chunks.container(pos).expect("container");
    let counts = slots.iter().map(|slot| match slot {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    });
    counts.sum()
}

pub(super) fn events(out: &[Out]) -> Vec<Vec<u8>> {
    let kind = u8::try_from(ids::LEVEL_EVENT).unwrap();
    let bodies = out.iter().filter_map(|out| match out {
        Out::Packet(packet) if packet[0] == kind => Some(packet[1..].to_vec()),
        _ => None,
    });
    bodies.collect()
}

pub(super) fn event(number: i32, [x, y, z]: [i32; 3], data: i32) -> Vec<u8> {
    let mut body = number.to_be_bytes().to_vec();
    BlockPos { x, y, z }.encode(&mut body).unwrap();
    body.extend_from_slice(&data.to_be_bytes());
    body.push(0);
    body
}

/// What a dispenser which acted, and one which did not, tell of their face.
pub(super) fn acted(towards: &str) -> [Vec<u8>; 2] {
    [event(2000, AT, number(towards)), event(1000, AT, 0)]
}

pub(super) fn failed(towards: &str) -> [Vec<u8>; 2] {
    [event(1001, AT, 0), event(2000, AT, number(towards))]
}

#[test]
fn a_signal_makes_a_dispenser_act_four_ticks_later() {
    let (mut game, _) = dispenser("east", Stack::plain(Item::STONE, 3));
    set(
        &mut game,
        [3, Y + 2, 4],
        Block::REDSTONE_BLOCK.default_state(),
    );
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(game.items().iter().count(), 0);
    game.tick();
    assert_eq!(game.items().iter().count(), 1);
    assert_eq!(left(&mut game, AT), 2);
}

#[test]
fn what_has_no_use_of_its_own_is_dropped_and_never_put_into_a_container() {
    let (mut game, id) = dispenser("east", Stack::plain(Item::STONE, 3));
    set(&mut game, beside(AT, "east"), Block::BARREL.default_state());
    game.take_out(id);
    game.tick_dropper(AT);
    assert_eq!(events(&game.take_out(id)), acted("east"));
    assert_eq!(game.items().iter().next().expect("item").stack.count, 1);
    assert_eq!(left(&mut game, AT), 2);
    assert_eq!(left(&mut game, beside(AT, "east")), 0);
}

fn vectors() -> impl Iterator<Item = (Vec<&'static str>, Vec<f64>)> {
    let lines = include_str!("vectors.txt").lines();
    let lines = lines.filter_map(|line| line.strip_prefix("shot "));
    lines.map(|line| {
        let (asked, told) = line.split_once(" = ").unwrap();
        let told = told.split(' ').map(|word| word.parse().unwrap());
        (asked.split(' ').collect(), told.collect())
    })
}

/// The sounds heard: which, where in eighths, of what source, how loud and how high.
pub(super) fn heard(game: &mut Game, id: i32) -> Vec<(i32, [i32; 3], i32, f32, f32)> {
    let sound = |p: &Clientbound| match p {
        Clientbound::Sound(sound) => Some((
            sound.sound.registered().unwrap(),
            [sound.x, sound.y, sound.z],
            sound.source.0,
            sound.volume,
            sound.pitch,
        )),
        _ => None,
    };
    packets(game, id).iter().filter_map(sound).collect()
}

#[test]
fn what_is_shot_leaves_each_face_as_vanillas_does() {
    let shot = [
        ("plain", "arrow", EntityType::ARROW),
        ("plain", "tipped_arrow", EntityType::ARROW),
        ("plain", "spectral_arrow", EntityType::SPECTRAL_ARROW),
        ("plain", "snowball", EntityType::SNOWBALL),
        ("plain", "egg", EntityType::EGG),
        ("plain", "brown_egg", EntityType::EGG),
        ("potion", "splash_potion", EntityType::SPLASH_POTION),
        ("potion", "lingering_potion", EntityType::LINGERING_POTION),
        ("potion", "experience_bottle", EntityType::EXPERIENCE_BOTTLE),
    ];
    let mut cases = 0;
    for (asked, told) in vectors() {
        let towards = asked[2];
        for (_, name, kind) in shot.iter().filter(|(list, ..)| *list == asked[0]) {
            let item = stack(&format!(r#"{{id:"minecraft:{name}",count:2}}"#));
            let (mut game, id) = dispenser(towards, item.clone());
            game.entities.random = LegacyRandom::new(asked[1].parse().unwrap());
            game.tick_dropper(AT);
            let out = game.take_out(id);
            assert_eq!(events(&out), [event(2000, AT, number(towards))], "{name}");
            let arrow = game.arrows().iter().next().map(|one| {
                assert_eq!(one.pickup, Pickup::Allowed);
                assert_eq!((one.owner, one.stack.count), (None, 1));
                (one.body.position, one.body.velocity)
            });
            let thrown = game.thrown().iter().next().map(|one| {
                assert_eq!(one.kind, *kind, "{name}");
                assert_eq!((one.owner, one.stack.count), (None, 1));
                (one.body.position, one.body.velocity)
            });
            let (position, velocity) = arrow.or(thrown).expect("shot");
            for a in 0..3 {
                let at = f64::from(AT[a]) + told[a];
                assert!((position[a] - at).abs() < 1e-12, "{name} {towards}");
                assert!(
                    (velocity[a] - told[3 + a]).abs() < 1e-12,
                    "{name} {towards}"
                );
            }
            assert_eq!(left(&mut game, AT), 1);
            cases += 1;
        }
    }
    assert_eq!(cases, 6 * 9);
}

#[test]
fn a_shot_is_heard_from_the_face_it_leaves() {
    for towards in FACINGS {
        let (mut game, id) = dispenser(towards, Stack::plain(Item::SNOWBALL, 1));
        game.tick_dropper(AT);
        let step = [0, 1, 2].map(|a| beside(AT, towards)[a] - AT[a]);
        let eighths = [0, 1, 2].map(|a| AT[a] * 8 + 4 + step[a] * 4);
        let launch = i32::from(SoundEvent::BLOCK_DISPENSER_LAUNCH.id());
        assert_eq!(
            heard(&mut game, id),
            [(launch, eighths, BLOCKS_SOURCE, 1.0, 1.2)],
            "{towards}"
        );
    }
}

/// What is not done yet, and what is never dropped, stays with a dry click.
#[test]
fn what_cannot_be_done_stays_in_the_dispenser() {
    let held = [
        Item::BONE_MEAL,
        Item::ICE_BALL,
        Item::CARVED_PUMPKIN,
        Item::WITHER_SKELETON_SKULL,
    ];
    for item in held {
        let (mut game, id) = dispenser("north", Stack::plain(item, 2));
        game.tick_dropper(AT);
        assert_eq!(
            events(&game.take_out(id)),
            failed("north"),
            "{}",
            item.name()
        );
        assert_eq!(left(&mut game, AT), 2);
        assert_eq!(
            game.items().iter().count() + game.arrows().iter().count(),
            0
        );
        assert_eq!(game.thrown().iter().count(), 0);
    }
}

/// A dispenser facing `towards` with `held`, and a player in the cell in front of it.
fn before(towards: &str, held: Stack) -> (Game, i32) {
    let (mut game, id) = dispenser(towards, held);
    let front = beside(AT, towards);
    stand(&mut game, id, [0.5, 0.0, 0.5], front);
    game.take_out(id);
    (game, id)
}

fn stand(game: &mut Game, id: i32, within: [f64; 3], cell: [i32; 3]) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [0, 1, 2].map(|a| f64::from(cell[a]) + within[a]);
}

fn worn(game: &mut Game, id: i32, slot: usize) -> Option<(Item, i32)> {
    let playing = game.players.get_mut(&id).unwrap();
    match &playing.player.inventory_mut().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

/// Pack animals are not there to be given it.
#[test]
fn a_chest_is_dropped() {
    let (mut game, _) = dispenser("east", Stack::plain(Item::CHEST, 1));
    game.tick_dropper(AT);
    assert_eq!(game.items().iter().count(), 1);
}

#[test]
fn a_player_in_front_is_dressed_from_every_side() {
    for towards in FACINGS {
        let (mut game, id) = before(towards, Stack::plain(Item::IRON_HELMET, 1));
        game.tick_dropper(AT);
        assert_eq!(
            worn(&mut game, id, HEAD),
            Some((Item::IRON_HELMET, 1)),
            "{towards}"
        );
        assert_eq!(events(&game.take_out(id)), acted(towards), "{towards}");
        assert_eq!(left(&mut game, AT), 0);
        assert_eq!(game.items().iter().count(), 0);
    }
}

#[test]
fn each_thing_goes_to_its_place() {
    let worn_at = [
        (Item::IRON_BOOTS, 36),
        (Item::IRON_LEGGINGS, 37),
        (Item::ELYTRA, 38),
        (Item::CARVED_PUMPKIN, HEAD),
        (Item::WITHER_SKELETON_SKULL, HEAD),
        (Item::SHIELD, 40),
    ];
    for (item, slot) in worn_at {
        let (mut game, id) = before("east", Stack::plain(item, 1));
        game.tick_dropper(AT);
        assert_eq!(
            worn(&mut game, id, slot),
            Some((item, 1)),
            "{}",
            item.name()
        );
        assert_eq!(left(&mut game, AT), 0);
    }
}

#[test]
fn putting_on_is_seen_and_heard() {
    let (mut game, id) = before("east", Stack::plain(Item::IRON_HELMET, 1));
    packets(&mut game, id);
    game.tick_dropper(AT);
    let found = packets(&mut game, id);
    // The head is slot 5 of the player's own window.
    let slot = found.iter().any(|packet| {
        matches!(packet, Clientbound::ContainerSetSlot(set) if set.slot == 5 && set.container_id.0 == 0)
    });
    assert!(slot, "{found:?}");
    let sound = SoundEvent::from_name("minecraft:item.armor.equip_iron").unwrap();
    let sounds = found.iter().any(|packet| {
        matches!(packet, Clientbound::Sound(one) if one.sound.registered() == Some(sound.id().into()))
    });
    assert!(sounds, "{found:?}");
}

/// Dropped instead: nobody may wear it here.
fn refused(game: &mut Game, id: i32) {
    game.tick_dropper(AT);
    assert_eq!(game.items().iter().count(), 1);
    assert_eq!(left(game, AT), 0);
    assert_ne!(worn(game, id, HEAD), Some((Item::IRON_HELMET, 1)));
}

#[test]
fn who_may_not_be_dressed_is_passed_by() {
    let helmet = || Stack::plain(Item::IRON_HELMET, 1);
    let (mut game, id) = before("east", helmet());
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    refused(&mut game, id);

    let (mut game, id) = before("east", helmet());
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    refused(&mut game, id);

    let (mut game, id) = before("east", helmet());
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[HEAD] = Slot::Stack(Stack::plain(Item::STONE, 1));
    refused(&mut game, id);
    assert_eq!(worn(&mut game, id, HEAD), Some((Item::STONE, 1)));

    for refusing in [
        r#"{slot:"head",dispensable:false}"#,
        r#"{slot:"head",allowed_entities:"minecraft:wolf"}"#,
        r#"{slot:"head",allowed_entities:["minecraft:wolf"]}"#,
    ] {
        let text = format!(
            r#"{{id:"minecraft:iron_helmet",count:1,components:{{"minecraft:equippable":{refusing}}}}}"#
        );
        let (mut game, id) = before("east", stack(&text));
        refused(&mut game, id);
        assert_eq!(worn(&mut game, id, HEAD), None, "{refusing}");
    }
}

#[test]
fn a_stack_which_names_the_player_is_worn() {
    for allowing in [
        r#""minecraft:player""#,
        r#"["minecraft:wolf","minecraft:player"]"#,
    ] {
        let text = format!(
            r#"{{id:"minecraft:iron_helmet",count:1,components:{{"minecraft:equippable":{{slot:"head",dispensable:true,allowed_entities:{allowing}}}}}}}"#
        );
        let (mut game, id) = before("east", stack(&text));
        game.tick_dropper(AT);
        assert_eq!(worn(&mut game, id, HEAD), Some((Item::IRON_HELMET, 1)));
    }
}

/// The box of the player must reach into the cell, on each of its sides.
#[test]
fn a_player_is_dressed_when_their_body_is_in_the_cell() {
    let cell = beside(AT, "east");
    // The body is 0.6 wide and 1.8 tall.
    let places = [
        ([-0.29, 0.0, 0.5], true),
        ([-0.31, 0.0, 0.5], false),
        ([1.29, 0.0, 0.5], true),
        ([1.31, 0.0, 0.5], false),
        ([0.5, 0.0, -0.29], true),
        ([0.5, 0.0, -0.31], false),
        ([0.5, 0.0, 1.29], true),
        ([0.5, 0.0, 1.31], false),
        ([0.5, -1.79, 0.5], true),
        ([0.5, -1.81, 0.5], false),
        // Touching is not reaching in.
        ([0.5, -f64::from(1.8_f32), 0.5], false),
        ([0.5, 0.99, 0.5], true),
        ([0.5, 1.0, 0.5], false),
    ];
    for (within, inside) in places {
        let (mut game, id) = dispenser("east", Stack::plain(Item::IRON_HELMET, 1));
        stand(&mut game, id, within, cell);
        game.tick_dropper(AT);
        assert_eq!(worn(&mut game, id, HEAD).is_some(), inside, "{within:?}");
    }
}

#[test]
fn one_of_two_players_is_dressed_with_one_of_two() {
    let (mut game, id) = before("east", Stack::plain(Item::IRON_HELMET, 2));
    let other = arrive(&mut game, GameType::Survival, 2);
    stand(&mut game, other, [0.5, 0.0, 0.5], beside(AT, "east"));
    game.tick_dropper(AT);
    assert!(worn(&mut game, id, HEAD).is_some());
    assert_eq!(worn(&mut game, other, HEAD), None);
    assert_eq!(left(&mut game, AT), 1);
    game.tick_dropper(AT);
    assert_eq!(worn(&mut game, other, HEAD), Some((Item::IRON_HELMET, 1)));
    assert_eq!(left(&mut game, AT), 0);
}

#[test]
fn a_dispenser_is_saved_as_a_container() {
    let (mut game, _) = dispenser("east", Stack::plain(Item::DIRT, 64));
    game.chunks.take_changed(Instant::now());
    let entity = game.chunks.block_entity(AT).expect("entry");
    assert_eq!(
        entity.get("id"),
        Some(&Tag::String("minecraft:dispenser".into()))
    );
    assert!(matches!(entity.get("Items"), Some(Tag::List(items)) if items.len() == 1));
}

#[test]
fn a_dispenser_waxes_what_is_in_front_and_drops_the_comb_otherwise() {
    for (before, after, waxed) in [
        (Block::COPPER_BLOCK, Block::WAXED_COPPER_BLOCK, true),
        (Block::STONE, Block::STONE, false),
    ] {
        let (mut game, id) = dispenser("east", Stack::plain(Item::HONEYCOMB, 2));
        let front = beside(AT, "east");
        set(&mut game, front, before.default_state());
        game.take_out(id);
        game.tick_dropper(AT);
        let now = game.chunks.block_state(front[0], front[1], front[2]);
        assert_eq!(now.map(|state| state.block()), Some(after));
        assert_eq!(left(&mut game, AT), 1);
        assert_eq!(game.items().iter().count(), usize::from(!waxed));
        let [success, _] = acted("east");
        assert!(events(&game.take_out(id)).contains(&success));
    }
}
