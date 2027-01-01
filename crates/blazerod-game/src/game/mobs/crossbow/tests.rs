use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::LegacyRandom;

use crate::arrow::{Arrow, Pickup};
use crate::game::mobs::tests::run;
use crate::game::tests::{advance, game, join};
use crate::game::{Game, Input};
use crate::inventory::Stack;
use crate::mob::Mob;
use crate::mob::crossbow::News;

const PLAIN: &str = r#"{id:"minecraft:crossbow",count:1}"#;

/// A game with a loaded player in survival.
fn ready() -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, "gamemode survival @a");
    game.take_out(player);
    (game, player)
}

/// A piglin with `held` in its main hand, `away` blocks `[east, south]` of the player.
fn piglin(game: &mut Game, player: i32, [east, south]: [f64; 2], held: &str) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let line = format!(
        "summon piglin {} {y} {} {{IsImmuneToZombification:1b,equipment:{{mainhand:{held}}}}}",
        x + east,
        z + south
    );
    run(game, &line);
    game.entities.random = LegacyRandom::new(7);
    let id = game.mobs().iter().last().expect("no piglin").id;
    let tag = format!("{:?}", game.mobs().get(id).unwrap().tag("equipment"));
    assert!(
        game.mobs().get(id).unwrap().crossbow_held().is_some(),
        "{line} {tag}"
    );
    id
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

fn crossbow(game: &Game, id: i32) -> Stack {
    mob(game, id).crossbow_held().unwrap()
}

fn loaded(game: &Game, id: i32) -> usize {
    match crossbow(game, id).component("charged_projectiles") {
        Some(Tag::List(list)) => list.len(),
        _ => 0,
    }
}

fn arrows(game: &Game) -> Vec<Arrow> {
    game.arrows().iter().cloned().collect()
}

/// The ticks until `done`, 200 at most.
#[track_caller]
fn until(game: &mut Game, done: impl Fn(&Game) -> bool) -> u32 {
    for tick in 1..=200 {
        game.tick();
        if done(game) {
            return tick;
        }
    }
    panic!("never")
}

/// What is heard of `sound` among what the player was sent.
fn heard(sent: &[String], sound: SoundEvent) -> bool {
    let sound = format!("Registered({}),", i32::from(sound.id()));
    sent.iter().any(|one| one.contains(&sound))
}

#[test]
fn a_piglin_draws_loads_waits_and_shoots() {
    for away in [[6.0, 0.0], [-6.0, 0.0], [0.0, 6.0], [0.0, -6.0]] {
        let (mut game, player) = ready();
        // Where the aim is truest, so that the arrow does not miss.
        run(&mut game, "difficulty hard");
        let id = piglin(&mut game, player, away, PLAIN);
        let drawing = until(&mut game, |game| mob(game, id).crossbow.drawing.is_some());
        let data = format!("{:?}", crate::game::mobs::data(mob(&game, id)));
        // The arm is in use, and the piglin is charging its crossbow.
        assert!(data.contains("(8, Byte(1))"), "{data}");
        assert!(data.contains("(18, Boolean(true))"), "{data}");
        let load = until(&mut game, |game| loaded(game, id) == 1);
        // 25 ticks of draw, and the one which the release adds.
        assert_eq!(load, 25, "{drawing} {load}");
        let data = format!("{:?}", crate::game::mobs::data(mob(&game, id)));
        assert!(!data.contains("(18, Boolean(true))"), "{data}");
        let sent = crate::game::mobs::tests::received(&mut game, player);
        for sound in [
            SoundEvent::ITEM_CROSSBOW_LOADING_START,
            SoundEvent::ITEM_CROSSBOW_LOADING_MIDDLE,
            SoundEvent::ITEM_CROSSBOW_LOADING_END,
        ] {
            assert!(heard(&sent, sound), "{sound:?}");
        }
        let health = game.players[&player].player.health;
        let shot = until(&mut game, |game| !arrows(game).is_empty());
        // Between 20 and 39 ticks of waiting, and one to let go.
        assert!((21..=40).contains(&shot), "{shot}");
        let arrow = arrows(&game).remove(0);
        assert_eq!(arrow.owner, Some(mob(&game, id).uuid));
        assert!(arrow.pickup == Pickup::Disallowed && !arrow.critical);
        let [vx, _, vz] = arrow.velocity;
        let level = (vx * vx + vz * vz).sqrt();
        assert!(level > 1.0 && (vx * -away[0] + vz * -away[1]) / (level * 6.0) > 0.9);
        assert_eq!(loaded(&game, id), 0);
        assert_eq!(crossbow(&game, id).component("damage"), Some(&Tag::Int(1)));
        let sent = crate::game::mobs::tests::received(&mut game, player);
        assert!(heard(&sent, SoundEvent::ITEM_CROSSBOW_SHOOT));
        until(&mut game, |game| {
            game.players[&player].player.health < health
        });
    }
}

#[test]
fn quick_charge_draws_sooner() {
    let quick = r#"{id:"minecraft:crossbow",count:1,components:{"minecraft:enchantments":{"minecraft:quick_charge":3}}}"#;
    let (mut game, player) = ready();
    let id = piglin(&mut game, player, [0.0, 6.0], quick);
    until(&mut game, |game| mob(game, id).crossbow.drawing.is_some());
    assert_eq!(until(&mut game, |game| loaded(game, id) == 1), 10);
}

/// Loaded and told to shoot, without waiting for the piglin.
fn shoot(game: &mut Game, player: i32, id: i32) -> Vec<Arrow> {
    let before = arrows(game).len();
    game.crossbow_news(id, News::Draws(100));
    game.crossbow_news(id, News::Shoot(player));
    arrows(game).split_off(before)
}

#[test]
fn multishot_and_piercing_are_the_crossbows() {
    let both = r#"{id:"minecraft:crossbow",count:1,components:{"minecraft:enchantments":{"minecraft:multishot":1,"minecraft:piercing":2}}}"#;
    let (mut game, player) = ready();
    let id = piglin(&mut game, player, [0.0, 6.0], both);
    // Where the aim is truest, so that the sides tell apart.
    run(&mut game, "difficulty hard");
    let shot = shoot(&mut game, player, id);
    assert_eq!(shot.len(), 3);
    let tangible = shot.iter().filter(|a| a.pickup == Pickup::Disallowed);
    assert_eq!(tangible.count(), 1);
    assert!(shot.iter().all(|a| a.pierce == 2));
    // One to each side of the first, which flies north: ten degrees.
    let bearing = |a: &Arrow| a.velocity[0].atan2(-a.velocity[2]).to_degrees();
    let middle = bearing(&shot[0]);
    let mut sides: Vec<f64> = shot[1..].iter().map(|a| bearing(a) - middle).collect();
    sides.sort_by(f64::total_cmp);
    assert!(sides[0] < -6.0 && sides[1] > 6.0, "{sides:?}");
    assert_eq!(crossbow(&game, id).component("damage"), Some(&Tag::Int(3)));
}

#[test]
fn a_rocket_in_the_other_hand_is_shot_and_spent() {
    let (mut game, player) = ready();
    let id = piglin(&mut game, player, [0.0, 6.0], PLAIN);
    let rockets = Stack::plain(Item::FIREWORK_ROCKET, 2);
    let mob_mut = game.entities.store.get_mut::<Mob>(id).unwrap();
    mob_mut.set_offhand(Some(rockets.entry()));
    assert!(shoot(&mut game, player, id).is_empty());
    let shot = game.entities.store.of::<crate::rocket::Rocket>();
    assert_eq!(shot.iter().count(), 1);
    let Some(Tag::Compound(worn)) = mob(&game, id).tag("equipment") else {
        panic!("empty hands");
    };
    let Some(Tag::Compound(left)) = worn.get("offhand") else {
        panic!("no rocket left");
    };
    assert_eq!(left.get("count"), Some(&Tag::Int(1)));
    assert_eq!(crossbow(&game, id).component("damage"), Some(&Tag::Int(3)));
}

#[test]
fn a_worn_out_crossbow_breaks_with_its_shot() {
    let worn = r#"{id:"minecraft:crossbow",count:1,components:{"minecraft:damage":464}}"#;
    let (mut game, player) = ready();
    let id = piglin(&mut game, player, [0.0, 6.0], worn);
    crate::game::mobs::tests::received(&mut game, player);
    assert_eq!(shoot(&mut game, player, id).len(), 1);
    assert!(mob(&game, id).crossbow_held().is_none());
    let sent = crate::game::mobs::tests::received(&mut game, player);
    let broke = format!("EntityEvent {{ entity_id: {id}, event: 47 }}");
    assert!(sent.iter().any(|one| one.contains(&broke)), "{sent:?}");
}

#[test]
fn the_aim_is_truer_the_harder_the_difficulty() {
    let (mut game, player) = ready();
    let id = piglin(&mut game, player, [0.0, 10.0], PLAIN);
    let mut widest = [0.0_f64; 2];
    let mut rise = [0.0_f64; 2];
    for (at, difficulty) in ["easy", "hard"].into_iter().enumerate() {
        run(&mut game, &format!("difficulty {difficulty}"));
        game.entities.random = LegacyRandom::new(7);
        for _ in 0..100 {
            let hand = game.entities.store.get_mut::<Mob>(id).unwrap();
            hand.set_worn("mainhand", Some(Stack::plain(Item::CROSSBOW, 1).entry()));
            let [x, y, z] = shoot(&mut game, player, id)[0].velocity;
            rise[at] += y / z.abs() / 100.0;
            widest[at] = widest[at].max((x / z).abs());
        }
    }
    let [easy, hard] = widest;
    assert!(easy > 2.5 * hard && hard > 0.0, "{easy} {hard}");
    // From the eyes to a third of the height, and two blocks above that: slightly up.
    assert!((0.07..0.11).contains(&rise[1]), "{rise:?}");
}

#[test]
fn a_piglin_comes_into_range_and_backs_off_when_one_is_close() {
    for away in [12.0, 3.0] {
        let (mut game, player) = ready();
        // A health which outlasts the arrows.
        run(&mut game, "attribute @p max_health base set 1000");
        game.players.get_mut(&player).unwrap().player.health = 1000.0;
        let id = piglin(&mut game, player, [0.0, away], PLAIN);
        let from = game.players[&player].player.position;
        let far = |game: &Game| {
            let [x, _, z] = mob(game, id).position;
            (x - from[0]).hypot(z - from[2])
        };
        // It notices within a second, and is there in a few.
        for _ in 0..200 {
            game.tick();
        }
        // Between the nearest it bears and the furthest it shoots from, knockback aside.
        let now = far(&game);
        assert!((4.4..7.6).contains(&now), "{away}: {now}");
    }
}

#[test]
fn what_is_loaded_stays_when_the_target_is_lost_and_is_shot_without_a_draw() {
    let (mut game, player) = ready();
    let id = piglin(&mut game, player, [0.0, 6.0], PLAIN);
    until(&mut game, |game| loaded(game, id) == 1);
    let name = game.players[&player].name.clone();
    run(&mut game, &format!("gamemode creative {name}"));
    for _ in 0..40 {
        game.tick();
    }
    assert_eq!(loaded(&game, id), 1);
    assert!(mob(&game, id).crossbow.drawing.is_none() && arrows(&game).is_empty());
    run(&mut game, &format!("gamemode survival {name}"));
    // The wait goes on where it was: no draw comes first.
    let shot = until(&mut game, |game| {
        assert!(mob(game, id).crossbow.drawing.is_none());
        !arrows(game).is_empty()
    });
    assert!(shot <= 70, "{shot}");
}

#[test]
fn a_brute_strikes_with_the_crossbow_it_holds() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    let line = format!(
        "summon piglin_brute {x} {y} {} {{IsImmuneToZombification:1b,equipment:{{mainhand:{PLAIN}}}}}",
        z + 4.0
    );
    run(&mut game, &line);
    let id = game.mobs().iter().last().unwrap().id;
    assert_eq!(mob(&game, id).species.kind, EntityType::PIGLIN_BRUTE);
    until(&mut game, |game| {
        assert!(mob(game, id).crossbow.drawing.is_none());
        game.players[&player].player.health < 20.0
    });
    assert!(arrows(&game).is_empty() && loaded(&game, id) == 0);
}

#[test]
fn a_piglin_stands_while_it_draws_from_between_the_two_distances() {
    let (mut game, player) = ready();
    let id = piglin(&mut game, player, [0.0, 6.0], PLAIN);
    until(&mut game, |game| mob(game, id).crossbow.drawing.is_some());
    // Six blocks off, whatever it strolled to before it noticed.
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("tp @e[type=piglin] {x} {y} {}", z + 6.0),
    );
    for _ in 0..5 {
        game.tick();
    }
    let from = mob(&game, id).position;
    for _ in 0..15 {
        game.tick();
    }
    let [x, _, z] = mob(&game, id).position;
    assert!((x - from[0]).hypot(z - from[2]) < 0.5, "{from:?} {x} {z}");
}

#[test]
fn an_id_without_its_namespace_is_the_same_item() {
    for id in ["crossbow", ":crossbow", "minecraft:crossbow"] {
        let (mut game, player) = ready();
        let held = format!("{{id:\"{id}\",count:1}}");
        let piglin = piglin(&mut game, player, [0.0, 6.0], &held);
        assert!(mob(&game, piglin).holds("mainhand", Item::CROSSBOW), "{id}");
        until(&mut game, |game| loaded(game, piglin) == 1);
    }
    let (mut game, player) = ready();
    let piglin = piglin(&mut game, player, [0.0, 6.0], PLAIN);
    let one = mob(&game, piglin);
    assert!(!one.holds("offhand", Item::CROSSBOW) && !one.holds("mainhand", Item::BOW));
}

#[test]
fn the_draw_stops_when_the_target_is_lost() {
    let (mut game, player) = ready();
    let id = piglin(&mut game, player, [0.0, 6.0], PLAIN);
    until(&mut game, |game| mob(game, id).crossbow.drawing.is_some());
    let name = game.players[&player].name.clone();
    run(&mut game, &format!("gamemode creative {name}"));
    for _ in 0..3 {
        game.tick();
    }
    assert!(mob(&game, id).crossbow.drawing.is_none() && loaded(&game, id) == 0);
    let data = format!("{:?}", crate::game::mobs::data(mob(&game, id)));
    assert!(!data.contains("(8, Byte(1))"), "{data}");
}
