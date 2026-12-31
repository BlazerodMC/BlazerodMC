use blazerod_data::SoundEvent;
use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound;

use super::*;
use crate::game::Input;
use crate::game::breaking::tests::hold;
use crate::game::movement::View;
use crate::game::movement::tests::{FLOOR, advance, arrive, packets, world};
use crate::inventory::{Slot, Stack};

/// A player with a rod in hand, looking south and down at `pitch`.
fn angler(pitch: f32) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    hold(&mut game, id, 0, "fishing_rod", None);
    let playing = game.players.get_mut(&id).unwrap();
    (playing.loading, playing.player.pitch) = (0, pitch);
    packets(&mut game, id);
    (game, id)
}

fn cast(game: &mut Game, id: i32) {
    let player = &game.players[&id].player;
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [player.yaw, player.pitch],
    };
    game.input(id, input).unwrap();
    advance(game, &[]);
}

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

fn bobber(game: &Game) -> Option<&Bobber> {
    game.entities.store.of::<Bobber>().iter().next()
}

/// Puts the hook just short of `at`, flying into it: the spread of a cast is not what is
/// tested.
fn aim(game: &mut Game, at: [f64; 3]) {
    let number = bobber(game).expect("cast").id;
    let hook = game.entities.store.get_mut::<Bobber>(number).unwrap();
    hook.position = [at[0], at[1], at[2] - 0.5];
    hook.velocity = [0.0, 0.0, 0.3];
}

fn wear(game: &Game, id: i32) -> i32 {
    match &game.players[&id].player.inventory().slots[0] {
        Slot::Stack(stack) => stack.durability().unwrap().0,
        _ => panic!("no rod"),
    }
}

#[test]
fn a_rod_casts_and_reels_in() {
    let (mut game, id) = angler(-30.0);
    cast(&mut game, id);
    let one = bobber(&game).expect("cast");
    let (number, z) = (one.id, one.position[2]);
    assert!(z > 0.5, "{z}");
    let added = packets(&mut game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::AddEntity(add) if add.entity_id.0 == number => Some(add.data.0),
            _ => None,
        });
    // The client draws the line to who is named here.
    assert_eq!(added, Some(id));
    cast(&mut game, id);
    assert!(bobber(&game).is_none());
    assert_eq!(wear(&game, id), 0);
}

#[test]
fn reeled_off_the_ground_the_rod_wears_by_two() {
    let (mut game, id) = angler(45.0);
    cast(&mut game, id);
    run(&mut game, 40);
    let one = bobber(&game).expect("lies there");
    assert!(
        one.on_ground && one.velocity == [0.0; 3],
        "{:?}",
        one.velocity
    );
    cast(&mut game, id);
    assert_eq!(wear(&game, id), 2);
}

#[test]
fn a_bobber_floats_on_water() {
    let (mut game, id) = angler(30.0);
    let (low, high) = (FLOOR as i32 - 3, FLOOR as i32 - 1);
    game.run_console(&format!("fill -4 {low} 1 4 {high} 12 water"), true);
    cast(&mut game, id);
    run(&mut game, 100);
    let one = bobber(&game).expect("out");
    assert!(one.floating);
    let y = one.position[1];
    assert!(y > FLOOR - 0.5 && y < FLOOR, "{y}");
}

#[test]
fn a_hooked_creature_and_item_are_pulled_to_the_angler() {
    let (mut game, id) = angler(20.0);
    game.run_console(&format!("summon cow 0.5 {FLOOR} 3.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    cast(&mut game, id);
    aim(&mut game, [0.5, FLOOR + 0.7, 3.5]);
    run(&mut game, 5);
    let one = bobber(&game).expect("out");
    assert_eq!(one.hooked, Some(cow));
    let on = game.mobs().get(cow).unwrap().position;
    assert!(one.position[1] > on[1] + 0.5, "{:?}", one.position);
    cast(&mut game, id);
    let pulled = game.mobs().get(cow).unwrap().velocity[2];
    assert!(pulled < -0.2, "{pulled}");
    assert_eq!(wear(&game, id), 5);

    let (mut game, id) = angler(27.0);
    let stack = Stack::new(Item::STICK, 1, Compound::new());
    game.last_entity_id += 1;
    let dropped = game.last_entity_id;
    let mut item = ItemEntity::new(dropped, 1, [0.5, FLOOR, 3.0], [0.0; 3], stack);
    item.pickup_delay = 32767;
    game.add_entity(item);
    cast(&mut game, id);
    aim(&mut game, [0.5, FLOOR + 0.1, 3.0]);
    run(&mut game, 5);
    assert_eq!(bobber(&game).expect("out").hooked, Some(dropped));
    cast(&mut game, id);
    let item = game.entities.store.get::<ItemEntity>(dropped).unwrap();
    assert!(item.velocity[2] < -0.1, "{:?}", item.velocity);
    assert_eq!(wear(&game, id), 3);
}

#[test]
fn a_bobber_goes_without_its_rod_its_angler_or_its_line() {
    let (mut game, id) = angler(-30.0);
    cast(&mut game, id);
    hold(&mut game, id, 0, "stick", None);
    run(&mut game, 1);
    assert!(bobber(&game).is_none());

    let (mut game, id) = angler(45.0);
    cast(&mut game, id);
    run(&mut game, 20);
    game.players.get_mut(&id).unwrap().player.position[0] += 40.0;
    game.tend_bobbers();
    assert!(bobber(&game).is_none());

    let (mut game, id) = angler(-30.0);
    cast(&mut game, id);
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    game.tend_bobbers();
    assert!(bobber(&game).is_none());
}

#[test]
fn running_water_carries_a_bobber() {
    let (mut game, id) = angler(0.0);
    let y = FLOOR as i32;
    // A gutter of stone with a source at its head.
    game.run_console(&format!("fill -1 {y} 1 -1 {y} 11 stone"), true);
    game.run_console(&format!("fill 1 {y} 1 1 {y} 11 stone"), true);
    game.run_console(&format!("setblock 0 {y} 1 stone"), true);
    game.run_console(&format!("setblock 0 {y} 2 water"), true);
    run(&mut game, 80);
    cast(&mut game, id);
    let number = bobber(&game).expect("cast").id;
    let hook = game.entities.store.get_mut::<Bobber>(number).unwrap();
    hook.position = [0.5, FLOOR + 0.3, 3.5];
    hook.velocity = [0.0; 3];
    run(&mut game, 40);
    let z = bobber(&game).expect("out").position[2];
    assert!(z > 3.8, "{z}");
}

#[test]
fn a_hooked_player_who_turns_spectator_is_let_go() {
    let (mut game, id) = angler(0.0);
    let friend = arrive(&mut game, GameType::Survival, 2);
    advance(&mut game, &[]);
    game.players.get_mut(&friend).unwrap().player.position = [0.5, FLOOR, 3.5];
    cast(&mut game, id);
    aim(&mut game, [0.5, FLOOR + 1.0, 3.2]);
    run(&mut game, 5);
    assert_eq!(bobber(&game).expect("out").hooked, Some(friend));
    let them = game.players.get_mut(&friend).unwrap();
    them.player.game_mode = GameType::Spectator;
    run(&mut game, 1);
    assert_eq!(bobber(&game).expect("out").hooked, None);
    cast(&mut game, id);
    assert!(wear(&game, id) < 5);
}

/// A pool of water as wide as the line is long, and a bobber which floats on it.
fn on_water(game: &mut Game, id: i32) {
    let (low, high) = (FLOOR as i32 - 3, FLOOR as i32 - 1);
    game.run_console(&format!("fill -8 {low} 1 8 {high} 16 water"), true);
    cast(game, id);
    run(game, 60);
}

fn held_items(game: &Game) -> Vec<(Item, [f64; 3])> {
    let items = game.entities.store.of::<ItemEntity>();
    items
        .iter()
        .map(|one| (one.stack.kind.item, one.velocity))
        .collect()
}

#[test]
fn a_fish_bites_and_is_landed() {
    let (mut game, id) = angler(30.0);
    on_water(&mut game, id);
    let number = bobber(&game).expect("out").id;
    packets(&mut game, id);
    let (mut waited, mut seen) = (60, Vec::new());
    while !bobber(&game).unwrap().biting {
        run(&mut game, 1);
        seen.extend(packets(&mut game, id));
        waited += 1;
        assert!(waited < 2000, "nothing bites");
    }
    // At least 100 ticks to lure it, 20 to hook it.
    assert!(waited >= 120, "{waited}");
    run(&mut game, 1);
    seen.extend(packets(&mut game, id));
    let splash = i32::from(SoundEvent::ENTITY_FISHING_BOBBER_SPLASH.id());
    assert!(
        seen.iter()
            .any(|packet| matches!(packet, Clientbound::Sound(sound)
        if format!("{sound:?}").contains(&splash.to_string())))
    );
    assert!(
        seen.iter()
            .any(|packet| matches!(packet, Clientbound::LevelParticles(_)))
    );
    assert!(
        seen.iter()
            .any(|packet| matches!(packet, Clientbound::SetEntityData(data)
        if data.entity_id == number))
    );
    cast(&mut game, id);
    assert_eq!(wear(&game, id), 1);
    let caught = held_items(&game);
    assert_eq!(caught.len(), 1, "{caught:?}");
    // Back towards the angler, and upwards.
    assert!(caught[0].1[1] > 0.15 && caught[0].1[2] < 0.0, "{caught:?}");
    // The experience appears at the angler, who takes it.
    run(&mut game, 20);
    let points = game.players[&id].player.xp_total;
    assert!((1..=6).contains(&points), "{points}");
}

#[test]
fn a_fish_gets_away_when_it_is_not_reeled_in_time() {
    let (mut game, id) = angler(30.0);
    on_water(&mut game, id);
    for _ in 0..2000 {
        run(&mut game, 1);
        if bobber(&game).unwrap().biting {
            break;
        }
    }
    // At most 40 ticks in the water, some of which the bite pulls it out of.
    run(&mut game, 80);
    assert!(!bobber(&game).unwrap().biting);
    cast(&mut game, id);
    assert!(held_items(&game).is_empty());
    assert_eq!(wear(&game, id), 0);
}

#[test]
fn lure_and_luck_of_the_sea_are_read_from_the_rod() {
    let (mut game, id) = angler(-30.0);
    game.run_console("clear @a", true);
    game.run_console(
        "give @a fishing_rod[enchantments={lure:3,luck_of_the_sea:2}]",
        true,
    );
    cast(&mut game, id);
    let one = bobber(&game).expect("cast");
    assert_eq!((one.lure, one.luck), (300, 2));
}

#[test]
fn treasure_needs_open_water_and_bamboo_a_jungle() {
    let (mut game, _) = angler(0.0);
    let mut caught = |open_water, biome| {
        let context = Context {
            open_water,
            biome: Some(biome),
            this_entity: true,
            ..Context::default()
        };
        let mut all = std::collections::BTreeSet::new();
        for _ in 0..3000 {
            let stacks = game.roll_entity_loot(CATCH, None, &context);
            assert_eq!(stacks.len(), 1);
            all.insert(stacks[0].kind.item.name());
        }
        all
    };
    let shut = caught(false, "minecraft:plains");
    let open = caught(true, "minecraft:jungle");
    for (name, in_shut, in_open) in [
        ("minecraft:cod", true, true),
        ("minecraft:name_tag", false, true),
        ("minecraft:bamboo", false, true),
    ] {
        assert_eq!(
            (shut.contains(name), open.contains(name)),
            (in_shut, in_open),
            "{name}"
        );
    }
}

#[test]
fn open_water_is_five_by_five_of_water_under_air() {
    let (mut game, _) = angler(0.0);
    let top = FLOOR as i32 - 1;
    let low = top - 2;
    game.run_console(&format!("fill -4 {low} 1 4 {top} 9 water"), true);
    let open = |game: &Game| Bobber::open_water_at(&View::new(&game.chunks), [0, top, 5]);
    assert!(open(&game));
    game.run_console(&format!("setblock 2 {top} 7 stone"), true);
    assert!(!open(&game));
    game.run_console(&format!("setblock 2 {top} 7 water"), true);
    // A whole layer of water over a whole layer of air.
    let high = top + 2;
    game.run_console(&format!("fill -2 {high} 3 2 {high} 7 water"), true);
    assert!(!open(&game), "water over air");
    game.run_console(&format!("fill -2 {high} 3 2 {high} 7 air"), true);
    assert!(open(&game));
    // Falling water is water, but no source.
    game.run_console(&format!("setblock 2 {top} 7 water[level=8]"), true);
    assert!(!open(&game), "a waterfall");
}
