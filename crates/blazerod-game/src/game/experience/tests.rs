//! Taking orbs, mending and the points.

use blazerod_data::{Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::{GameType, Spawn};

use crate::experience_orb::ExperienceOrb;
use crate::game::Game;
use crate::game::movement::tests::{arrive, packets, world};
use crate::inventory::{Slot, Stack};
use crate::player::{JoinRules, Player};

/// A player of this mode, and where they stand.
fn player(mode: GameType) -> (Game, i32, [f64; 3]) {
    let (mut game, id) = world(mode, &[]);
    packets(&mut game, id);
    let at = game.players[&id].player.position;
    (game, id, at)
}

fn points(game: &Game, id: i32) -> (i32, i32, i32) {
    let player = &game.players[&id].player;
    (player.xp_total, player.xp_level, player.score)
}

fn tool(damage: i32, mending: bool) -> Stack {
    let item = Item::from_name("minecraft:diamond_pickaxe").unwrap();
    let mut components = Compound::new();
    components.insert("minecraft:damage", Tag::Int(damage));
    if mending {
        let mut enchantments = Compound::new();
        enchantments.insert("minecraft:mending", Tag::Int(1));
        components.insert("minecraft:enchantments", Tag::Compound(enchantments));
    }
    let mut raw = Compound::new();
    raw.insert("id", Tag::String("minecraft:diamond_pickaxe".into()));
    raw.insert("components", Tag::Compound(components));
    Stack::new(item, 1, raw)
}

fn hold(game: &mut Game, id: i32, slot: usize, stack: Stack) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[slot] = Slot::Stack(stack);
}

fn damage(game: &Game, id: i32, slot: usize) -> Option<i32> {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.durability().map(|(damage, _)| damage),
        _ => None,
    }
}

#[test]
fn an_orb_touched_gives_its_points_and_flies_to_the_player() {
    let (mut game, id, at) = player(GameType::Survival);
    game.award_experience(at, [0.0; 3], 7);
    let orb = game.orbs().iter().next().unwrap().id;
    packets(&mut game, id);
    game.tick();
    assert_eq!(points(&game, id), (7, 1, 7));
    assert!(game.orbs().is_empty());
    let sent = packets(&mut game, id);
    let taken = sent.iter().position(|packet| {
        matches!(packet, Clientbound::TakeItemEntity(take)
            if (take.item_id.0, take.player_id.0, take.amount.0) == (orb, id, 1))
    });
    let removed = sent
        .iter()
        .position(|packet| matches!(packet, Clientbound::RemoveEntities(_)));
    assert!(taken.is_some() && taken < removed, "{sent:?}");
    let experience = sent.iter().any(|packet| {
        matches!(packet, Clientbound::SetExperience(sent)
            if (sent.level.0, sent.total.0, sent.progress) == (1, 7, 0.0))
    });
    assert!(experience, "{sent:?}");
}

#[test]
fn an_orb_standing_for_several_is_taken_every_other_tick() {
    let (mut game, id, at) = player(GameType::Creative);
    game.award_experience(at, [0.0; 3], 3);
    // Without the throw, which is drawn at random and may take it out of reach.
    game.entities
        .store
        .all_mut::<ExperienceOrb>()
        .for_each(|orb| {
            (orb.count, orb.velocity) = (3, [0.0; 3]);
        });
    let taken: Vec<i32> = (0..6)
        .map(|_| {
            game.tick();
            points(&game, id).0
        })
        .collect();
    assert_eq!(taken, [3, 3, 6, 6, 9, 9]);
    assert!(game.orbs().is_empty());
}

#[test]
fn spectators_and_the_dead_take_nothing() {
    for (mode, health) in [(GameType::Spectator, 20.0), (GameType::Survival, 0.0)] {
        let (mut game, id, at) = player(mode);
        game.players.get_mut(&id).unwrap().player.health = health;
        game.award_experience(at, [0.0; 3], 3);
        game.tick();
        assert_eq!((points(&game, id).0, game.orbs().len()), (0, 1), "{mode:?}");
    }
}

#[test]
fn mending_takes_the_points_before_the_player() {
    let (mut game, id, at) = player(GameType::Survival);
    // Held, worn without mending, and in the bag.
    hold(&mut game, id, 0, tool(4, true));
    hold(&mut game, id, 39, tool(4, false));
    hold(&mut game, id, 10, tool(4, true));
    game.award_experience(at, [0.0; 3], 7);
    game.tick();
    // Two points of damage for each: 4 damage cost 2 of the 7.
    assert_eq!(damage(&game, id, 0), Some(0));
    assert_eq!(damage(&game, id, 39), Some(4));
    assert_eq!(damage(&game, id, 10), Some(4));
    assert_eq!(points(&game, id).0, 5);
}

#[test]
fn mending_shares_the_points_left_among_the_damaged() {
    let (mut game, id, at) = player(GameType::Survival);
    hold(&mut game, id, 0, tool(100, true));
    hold(&mut game, id, 40, tool(100, true));
    game.award_experience(at, [0.0; 3], 3);
    game.tick();
    // One stack drawn takes all of them.
    let both = [0, 40].map(|slot| damage(&game, id, slot).unwrap());
    assert_eq!(both[0] + both[1], 194, "{both:?}");
    assert_eq!(points(&game, id).0, 0);
}

#[test]
fn levels_cost_more_and_more_and_every_fifth_is_heard() {
    let (mut game, id, _) = player(GameType::Survival);
    let level_up = i32::from(SoundEvent::ENTITY_PLAYER_LEVELUP.id());
    let heard = |game: &mut Game| {
        packets(game, id)
            .iter()
            .filter_map(|packet| match packet {
                Clientbound::Sound(sound) if sound.sound.registered().unwrap() == level_up => {
                    Some(sound.volume)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for _ in 0..101 {
        game.tick();
    }
    // 7 + 9 + 11 + 13 + 15 points to level 5.
    game.give_experience(id, 54);
    assert_eq!(game.players[&id].player.xp_level, 4);
    assert_eq!(heard(&mut game), Vec::<f32>::new());
    game.give_experience(id, 1);
    assert_eq!(game.players[&id].player.xp_level, 5);
    assert_eq!(heard(&mut game), [5.0 / 30.0 * 0.75]);
    // Not twice within five seconds.
    game.give_experience(id, 1395 - 55);
    assert_eq!(game.players[&id].player.xp_level, 30);
    assert_eq!(heard(&mut game), Vec::<f32>::new());
    // From level 30, 112 points and then 9 more each.
    game.give_experience(id, 112 + 121 + 7);
    let player = &game.players[&id].player;
    assert_eq!((player.xp_level, player.xp_total), (32, 1635));
    assert!(
        (player.xp_progress - 7.0 / 130.0).abs() < 1.0e-4,
        "{}",
        player.xp_progress
    );
}

/// Read from a file, then given the largest amount: the tick goes on and the client is told
/// once.
#[test]
fn what_a_file_holds_is_put_right_and_sent_once() {
    let (mut game, id, _) = player(GameType::Survival);
    for (progress, level, total) in [
        (f32::NAN, -5, -1),
        (f32::INFINITY, i32::MAX, i32::MAX),
        (f32::NEG_INFINITY, i32::MIN, i32::MIN),
        (1.0e30, 0, 0),
        (-3.0, 3, 3),
    ] {
        let playing = game.players.get_mut(&id).unwrap();
        let mut file = playing.player.save(1);
        file.insert("XpP", Tag::Float(progress));
        file.insert("XpLevel", Tag::Int(level));
        file.insert("XpTotal", Tag::Int(total));
        let spawn = Spawn::default();
        let rules = JoinRules {
            default_game_mode: GameType::Survival,
            forced_game_mode: None,
            dimensions: &[],
            spawn: &spawn,
            random_yaw: 0.0,
        };
        let read = Player::join(Some(file), &rules, |_, _| [0.5, -60.0, 0.5]).unwrap();
        *playing.player = read;
        let player = &playing.player;
        assert!((0.0..=1.0).contains(&player.xp_progress), "{progress}");
        assert!(player.xp_level >= 0 && player.xp_total >= 0);
        packets(&mut game, id);
        for _ in 0..5 {
            game.tick();
        }
        let sent = packets(&mut game, id);
        let told = |packet: &&Clientbound| matches!(packet, Clientbound::SetExperience(_));
        assert!(
            sent.iter().filter(told).count() <= 1,
            "{progress}: {sent:?}"
        );
        game.give_experience(id, i32::MAX);
    }
}

/// An orb whose last one is taken is gone for the players who come after in the same tick.
#[test]
fn two_players_do_not_share_the_last_of_an_orb() {
    let (mut game, first, at) = player(GameType::Survival);
    let second = arrive(&mut game, GameType::Survival, 2);
    game.players.get_mut(&second).unwrap().player.position = at;
    game.award_experience(at, [0.0; 3], 3);
    packets(&mut game, first);
    game.pick_up_orbs();
    assert_eq!(points(&game, first).0 + points(&game, second).0, 3);
    assert!(game.orbs().is_empty() && game.entities.store.live().next().is_none());
}

/// The owner is told of the mended stack, under its number in their own menu.
#[test]
fn mended_armor_and_off_hand_are_sent_to_their_owner() {
    for (slot, menu) in [(39, 5), (36, 8), (40, 45)] {
        let (mut game, id, at) = player(GameType::Survival);
        hold(&mut game, id, slot, tool(2, true));
        game.tick();
        packets(&mut game, id);
        game.award_experience(at, [0.0; 3], 1);
        game.tick();
        assert_eq!(damage(&game, id, slot), Some(0));
        let sent = packets(&mut game, id);
        let told = sent.iter().any(
            |packet| matches!(packet, Clientbound::ContainerSetSlot(sent) if sent.slot == menu),
        );
        assert!(told, "slot {slot}: {sent:?}");
    }
}

/// `pick_up_orbs` for 100 players, printed with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn pickup_of_100_players_among_40000_orbs() {
    // Orbs, the distance between two spots, orbs at one spot, what each orb stands for.
    for (name, orbs, apart, together, count) in [
        ("no orbs", 0, 8, 1, 1),
        ("spread out", 40_000, 8, 1, 1_000_000),
        ("one spot", 40_000, 8, 40_000, 1_000_000),
        ("the last of an orb", 40_000, 8, 1, 1),
        ("the last of one of a pile", 40_000, 8, 40_000, 1),
    ] {
        let (mut game, first, at) = player(GameType::Creative);
        let mut players = vec![first];
        players.extend((2..=100).map(|uuid| arrive(&mut game, GameType::Creative, uuid)));
        let spot = |n: i32| {
            let n = n / together;
            [
                at[0] + f64::from(n % 200 * apart),
                at[1],
                at[2] + f64::from(n / 200 * apart),
            ]
        };
        for n in 0..orbs {
            game.last_entity_id += 1;
            let mut orb = ExperienceOrb::new(game.last_entity_id, n as u128, spot(n), 1);
            orb.count = count;
            game.add_entity(orb);
        }
        let mut times = Vec::new();
        for round in 0..30 {
            for (n, id) in (0..).zip(&players) {
                let playing = game.players.get_mut(id).unwrap();
                playing.take_xp_delay = 0;
                // Each at a spot of their own, a new one each round when their orbs go.
                let next = if count == 1 { round * 100 } else { 0 };
                // All on the only spot, or each on one of their own.
                let own = if together == 1 {
                    next + n * 397 % 100
                } else {
                    0
                };
                playing.player.position = spot(own);
                playing.out.clear();
            }
            let start = std::time::Instant::now();
            game.pick_up_orbs();
            times.push(start.elapsed());
        }
        times.sort();
        let left = game.orbs().len();
        println!(
            "{name}: p50 {:?}, p99 {:?}, {left} orbs left",
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
}
