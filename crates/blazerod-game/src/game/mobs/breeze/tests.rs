//! The breeze: its slides, its charges, and what it turns back.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::SoundHolder;
use blazerod_protocol::play::entity::Pose;
use blazerod_worldgen::random::LegacyRandom;

use blazerod_text::Text;

use super::*;
use crate::arrow::Arrow;
use crate::bobber::Bobber;
use crate::collision::BlockView;
use crate::entities::Entity;
use crate::experience_orb::ExperienceOrb;
use crate::game::Input;
use crate::game::breaking::tests::hold;
use crate::game::damage::Placed;
use crate::game::explosion::Source;
use crate::game::tests::{advance, game, join};
use crate::item_entity::ItemEntity;
use crate::thrown::{Thrown, kind_of};
use crate::world_change::UPDATE_ALL;

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A game at night with a loaded player of the game mode `mode`, and the cell of their feet.
fn ready(mode: &str) -> (Game, i32, [i32; 3]) {
    let mut game = game();
    // Every draw of a test comes from one seed.
    game.entities.random = LegacyRandom::new(7);
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, "time set midnight");
    run(&mut game, &format!("gamemode {mode} @a"));
    let at = game.players[&player].player.position;
    (game, player, at.map(|c| c.floor() as i32))
}

fn breeze(game: &mut Game, [x, y, z]: [i32; 3], south: i32) -> i32 {
    run(game, &format!("summon breeze {x}.5 {y} {}.5", z + south));
    game.mobs().iter().last().unwrap().id
}

fn charges(game: &Game) -> Vec<WindCharge> {
    let charges = game.entities.store.of::<WindCharge>();
    charges.iter().cloned().collect()
}

/// What the player is sent in a tick: the sounds heard, and the poses told.
fn told(game: &mut Game, player: i32) -> (Vec<(i32, f32)>, usize) {
    let (mut sounds, mut bursts) = (Vec::new(), 0);
    for out in game.take_out(player) {
        let crate::game::Out::Packet(body) = out else {
            continue;
        };
        match Packet::decode(&body).unwrap() {
            Packet::Sound(sound) => {
                if let SoundHolder::Registered(id) = sound.sound {
                    sounds.push((id, sound.volume));
                }
            }
            Packet::Explode(explode) if explode.radius == 3.0 => bursts += 1,
            _ => {}
        }
    }
    (sounds, bursts)
}

fn id(sound: SoundEvent) -> i32 {
    i32::from(sound.id())
}

/// Stone four blocks over the ground around `feet`.
fn roof(game: &mut Game, [x, y, z]: [i32; 3]) {
    let stone = Block::STONE.default_state();
    for east in -30..=30 {
        for south in -30..=30 {
            let at = [x + east, y + 3, z + south];
            assert!(game.chunks.change_block(at, stone, UPDATE_ALL));
        }
    }
}

#[test]
fn it_inhales_leaps_lands_and_is_eager_to_shoot() {
    let (mut game, player, feet) = ready("survival");
    let one = breeze(&mut game, feet, 12);
    let (mut charged, mut jumped, mut landed, mut shot) = (None, None, None, None);
    let (mut from, mut flat) = (None, 0.0_f64);
    for tick in 0..300 {
        game.tick();
        let (sounds, _) = told(&mut game, player);
        let heard = |sound| sounds.iter().any(|s| s.0 == id(sound));
        let mob = game.mobs().get(one).unwrap();
        if charged.is_none() && heard(SoundEvent::ENTITY_BREEZE_CHARGE) {
            assert_eq!(mob.pose(), Pose::Inhaling);
            (charged, from) = (Some(tick), Some(mob.position));
        }
        if jumped.is_none() && heard(SoundEvent::ENTITY_BREEZE_JUMP) {
            assert_eq!(mob.pose(), Pose::LongJumping);
            jumped = Some(tick);
            flat = mob.velocity[0].hypot(mob.velocity[2]);
        }
        // Nothing slows it down in the air.
        if jumped.is_some_and(|at| tick == at + 3) {
            let now = mob.velocity[0].hypot(mob.velocity[2]);
            assert!(flat > 0.1 && (now - flat).abs() < 1.0e-9, "{flat} {now}");
        }
        if jumped.is_some() && landed.is_none() && heard(SoundEvent::ENTITY_BREEZE_LAND) {
            assert_eq!(mob.pose(), Pose::Standing);
            let from: [f64; 3] = from.unwrap();
            let moved = (mob.position[0] - from[0]).hypot(mob.position[2] - from[2]);
            assert!(moved > 2.0, "{moved}");
            assert_eq!(mob.health, 30.0);
            landed = Some(tick);
        }
        if landed.is_some() && heard(SoundEvent::ENTITY_BREEZE_SHOOT) {
            shot = Some(tick);
            break;
        }
    }
    assert_eq!(jumped.unwrap() - charged.unwrap(), 11);
    assert!(landed.unwrap() > jumped.unwrap() + 5);
    assert!(shot.is_some());
}

#[test]
fn it_does_not_leap_at_one_close_by_or_without_room() {
    for (south, covered) in [(3, false), (12, true)] {
        let (mut game, player, feet) = ready("survival");
        if covered {
            roof(&mut game, feet);
        }
        breeze(&mut game, feet, south);
        // The first it does about a target close by may move it farther: only its first move.
        let mut first = None;
        for _ in 0..100 {
            game.tick();
            let (sounds, _) = told(&mut game, player);
            let moves = [
                SoundEvent::ENTITY_BREEZE_CHARGE,
                SoundEvent::ENTITY_BREEZE_SLIDE,
            ];
            first = moves
                .into_iter()
                .find(|&s| sounds.iter().any(|h| h.0 == id(s)));
            if first.is_some() {
                break;
            }
        }
        assert_eq!(first, Some(SoundEvent::ENTITY_BREEZE_SLIDE), "{south}");
    }
}

#[test]
fn a_summoned_breeze_is_as_vanillas() {
    let (mut game, _, feet) = ready("creative");
    let one = breeze(&mut game, feet, 6);
    let one = game.mobs().get(one).unwrap();
    assert_eq!(one.health, 30.0);
    assert_eq!(one.dimensions(), [0.6, 1.77, 1.3452]);
}

#[test]
fn it_slides_then_inhales_and_shoots_at_a_player() {
    let (mut game, player, feet) = ready("survival");
    // Under a roof it cannot leap.
    roof(&mut game, feet);
    let one = breeze(&mut game, feet, 8);
    let (mut slid, mut shot, mut inhaled) = (None, None, None);
    for tick in 0..300 {
        game.tick();
        let (sounds, _) = told(&mut game, player);
        let heard = |sound| sounds.iter().any(|s| s.0 == id(sound));
        let pose = game.mobs().get(one).map(Mob::pose);
        if slid.is_none() && heard(SoundEvent::ENTITY_BREEZE_SLIDE) {
            assert_eq!(pose, Some(Pose::Sliding));
            slid = Some(tick);
        }
        if inhaled.is_none() && heard(SoundEvent::ENTITY_BREEZE_INHALE) {
            assert_eq!(pose, Some(Pose::Shooting));
            inhaled = Some(tick);
        }
        if heard(SoundEvent::ENTITY_BREEZE_SHOOT) {
            assert!(sounds.contains(&(id(SoundEvent::ENTITY_BREEZE_SHOOT), 1.5)));
            shot = Some(tick);
            break;
        }
    }
    let (slid, inhaled, shot) = (slid.unwrap(), inhaled.unwrap(), shot.unwrap());
    assert!(slid < inhaled);
    assert_eq!(shot - inhaled, 16);
    let charge = &charges(&game)[0];
    assert!(charge.breeze);
    assert_eq!(charge.kind(), EntityType::BREEZE_WIND_CHARGE);
    assert_eq!(charge.owner_id, one);
}

#[test]
fn nobody_to_shoot_at_means_no_charge() {
    let (mut game, _, feet) = ready("creative");
    breeze(&mut game, feet, 8);
    for _ in 0..200 {
        game.tick();
        assert!(charges(&game).is_empty());
    }
}

#[test]
fn its_charge_bursts_wide() {
    let (mut game, player, feet) = ready("creative");
    let one = breeze(&mut game, feet, 8);
    game.take_out(player);
    game.breeze_shot(one, player);
    let mut bursts = 0;
    for _ in 0..40 {
        game.tick();
        let (sounds, found) = told(&mut game, player);
        bursts += found;
        let thrown = id(SoundEvent::ENTITY_WIND_CHARGE_WIND_BURST);
        assert!(sounds.iter().all(|s| s.0 != thrown));
    }
    assert_eq!(bursts, 1);
}

#[test]
fn without_mob_griefing_its_charge_opens_nothing() {
    for griefs in [true, false] {
        let (mut game, player, feet) = ready("creative");
        run(&mut game, &format!("gamerule mob_griefing {griefs}"));
        let one = breeze(&mut game, feet, 8);
        let [x, y, z] = feet;
        let at = [x + 1, y, z];
        let lever = Block::LEVER.default_state().with_property("face", "floor");
        assert!(game.chunks.change_block(at, lever.unwrap(), UPDATE_ALL));
        game.breeze_shot(one, player);
        for _ in 0..40 {
            game.tick();
        }
        let state = game.chunks.block_state(at[0], at[1], at[2]).unwrap();
        let pulled = state.properties().any(|p| p == ("powered", "true"));
        assert_eq!(pulled, griefs);
    }
}

#[test]
fn a_breeze_is_not_hurt_by_a_breeze() {
    let (mut game, _, feet) = ready("creative");
    let (one, other) = (breeze(&mut game, feet, 6), breeze(&mut game, feet, 10));
    let kind = DAMAGE_TYPE.registry.id("minecraft:wind_charge").unwrap();
    let cause = |id| Placed {
        cause: Some((id, Text::literal("Breeze"))),
        ..Placed::default()
    };
    assert!(!game.hurt_mob_from(one, kind, 1.0, None, None, &cause(other)));
    assert_eq!(game.mobs().get(one).unwrap().health, 30.0);
    assert!(game.hurt_mob(one, kind, 1.0, None));
}

#[test]
fn arrows_and_tridents_come_back_off_a_breeze() {
    for kind in [EntityType::ARROW, EntityType::TRIDENT] {
        let (mut game, player, feet) = ready("creative");
        let one = breeze(&mut game, feet, 5);
        let at = game.mobs().get(one).unwrap().position;
        let from = [at[0], at[1] + 1.0, at[2] - 1.5];
        let ammunition = crate::crafting::stack(Item::ARROW, 1, None);
        let mut arrow = Arrow::new(10_000, 7, from, ammunition);
        arrow.velocity = [0.0, 0.0, 1.0];
        arrow.kind = kind;
        arrow.pierce = 2;
        game.add_entity(arrow);
        game.take_out(player);
        let mut heard = Vec::new();
        for _ in 0..3 {
            game.tick();
            heard.extend(told(&mut game, player).0);
        }
        let deflected = id(SoundEvent::ENTITY_BREEZE_DEFLECT);
        assert!(heard.iter().any(|s| s.0 == deflected));
        let arrow = game.entities.store.get::<Arrow>(10_000).unwrap();
        assert!(arrow.velocity[2] < 0.0);
        assert!(arrow.pierced.is_empty());
        assert_eq!(game.mobs().get(one).unwrap().health, 30.0);
    }
}

#[test]
fn a_saved_charge_of_a_breeze_stays_one() {
    let mut charge = WindCharge::new(5, 9, [1.0, 70.0, 2.0]);
    for breeze in [true, false] {
        charge.breeze = breeze;
        let read = WindCharge::load(6, &charge.save(), 11).unwrap();
        assert_eq!(read.breeze, breeze);
    }
}

#[test]
fn a_blast_of_a_breeze_pushes_less_than_a_thrown_charge_for_its_reach() {
    let pushed = |breeze: bool| {
        let (mut game, _, feet) = ready("creative");
        let [x, y, z] = feet;
        let cow = format!("summon cow {x}.5 {y} {}.5 {{NoAI:1b}}", z + 6);
        run(&mut game, &cow);
        let cow = game.mobs().iter().last().unwrap().id;
        let source = Source {
            wind: true,
            breeze,
            ..Source::default()
        };
        let centre = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 5.5];
        game.hurt_entities(centre, 1.2, false, &source);
        game.mobs().get(cow).unwrap().velocity[2]
    };
    let (thrown, breeze) = (pushed(false), pushed(true));
    assert!(breeze > 0.0);
    assert!((thrown / breeze - f64::from(1.22_f32)).abs() < 1.0e-6);
}

#[test]
fn its_charge_hurts_what_it_flies_into() {
    let (mut game, _, feet) = ready("creative");
    let [x, y, z] = feet;
    let one = breeze(&mut game, feet, 10);
    let at = game.mobs().get(one).unwrap().position;
    run(
        &mut game,
        &format!("summon cow {x}.5 {y} {}.5 {{NoAI:1b}}", z + 7),
    );
    let cow = game.mobs().iter().last().unwrap().id;
    let mut charge = WindCharge::new(10_000, 3, [at[0], at[1] + 0.5, at[2] - 1.5]);
    charge.breeze = true;
    charge.launch([0.0, 0.0, -1.0]);
    charge.owner_id = one;
    game.add_entity(charge);
    for _ in 0..5 {
        game.tick();
    }
    assert_eq!(game.mobs().get(cow).unwrap().health, 9.0);
    assert!(charges(&game).is_empty());
}

#[test]
fn it_is_worth_ten_and_falls_unharmed_but_heard() {
    let (mut game, player, feet) = ready("creative");
    let one = breeze(&mut game, feet, 5);
    let mob = game.entities.store.get_mut::<Mob>(one).unwrap();
    mob.harms.push(crate::mob::harm::Harm::Fall(
        20.0,
        Block::STONE.default_state(),
    ));
    game.take_out(player);
    game.tick();
    let (sounds, _) = told(&mut game, player);
    assert!(
        sounds
            .iter()
            .any(|s| s.0 == id(SoundEvent::ENTITY_BREEZE_LAND))
    );
    assert_eq!(game.mobs().get(one).unwrap().health, 30.0);
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(game.hurt_mob(one, kind, 100.0, Some(player)));
    let orbs = game.entities.store.of::<ExperienceOrb>();
    assert_eq!(
        orbs.iter().map(|orb| orb.value * orb.count).sum::<i32>(),
        10
    );
}

#[test]
fn it_is_quiet_on_the_ground_while_it_has_a_target_and_airy_off_it() {
    let mut mob = Mob::new(&crate::mob::BREEZE, 1, 2, [0.0; 3]);
    let heard = |mob: &mut Mob| {
        mob.noises.clear();
        mob.play_ambient();
        mob.noises.first().map(|noise| noise.sound)
    };
    mob.body.on_ground = true;
    assert_eq!(heard(&mut mob), Some(SoundEvent::ENTITY_BREEZE_IDLE_GROUND));
    mob.hunt.target = Some(3);
    assert_eq!(heard(&mut mob), None);
    mob.body.on_ground = false;
    assert_eq!(heard(&mut mob), Some(SoundEvent::ENTITY_BREEZE_IDLE_AIR));
}

/// A breeze shot dead by a player who holds `held`, and the rods which lie about.
fn rods(held: &str) -> i32 {
    let (mut game, player, feet) = ready("survival");
    run(&mut game, &format!("give @a {held}"));
    let one = breeze(&mut game, feet, 8);
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(game.hurt_mob(one, kind, 100.0, Some(player)));
    let items = game.entities.store.of::<ItemEntity>();
    let found = items
        .iter()
        .filter(|one| one.stack.kind.item == Item::BREEZE_ROD);
    found.map(|one| one.stack.count).sum()
}

#[test]
fn one_killed_by_a_player_leaves_rods_and_more_with_looting() {
    assert!((1..=2).contains(&rods("iron_sword")));
    let more = rods("iron_sword[enchantments={\"minecraft:looting\":3}]");
    assert!((4..=8).contains(&more), "{more}");
}

#[test]
fn a_snowball_comes_back_off_a_breeze_whole() {
    let (mut game, player, feet) = ready("creative");
    let one = breeze(&mut game, feet, 5);
    let at = game.mobs().get(one).unwrap().position;
    let [x, y, z] = [at[0], at[1] + 1.0, at[2] - 1.5];
    let summon = format!("summon snowball {x} {y} {z} {{Motion:[0.0d,0.0d,1.0d]}}");
    game.take_out(player);
    run(&mut game, &summon);
    let mut heard = Vec::new();
    for _ in 0..3 {
        game.tick();
        heard.extend(told(&mut game, player).0);
    }
    let deflected = id(SoundEvent::ENTITY_BREEZE_DEFLECT);
    assert!(heard.iter().any(|s| s.0 == deflected));
    let balls = game.entities.store.of::<Thrown>();
    let back: Vec<_> = balls.iter().map(|ball| ball.velocity[2] < 0.0).collect();
    assert_eq!(back, [true]);
}

#[test]
fn a_hook_comes_back_off_a_breeze_and_takes_no_hold() {
    let (mut game, player, feet) = ready("survival");
    hold(&mut game, player, 0, "fishing_rod", None);
    let one = breeze(&mut game, feet, 5);
    let at = game.mobs().get(one).unwrap().position;
    game.input(player, use_item(&game, player)).unwrap();
    game.tick();
    let hook = game.entities.store.of::<Bobber>().iter().next().unwrap().id;
    let bobber = game.entities.store.get_mut::<Bobber>(hook).unwrap();
    bobber.position = [at[0], at[1] + 1.0, at[2] - 0.8];
    bobber.velocity = [0.0, 0.0, 0.6];
    game.take_out(player);
    let mut heard = Vec::new();
    for _ in 0..6 {
        game.tick();
        heard.extend(told(&mut game, player).0);
        let bobber = game.entities.store.get::<Bobber>(hook).unwrap();
        assert_eq!(bobber.hooked, None);
    }
    let deflected = id(SoundEvent::ENTITY_BREEZE_DEFLECT);
    assert_eq!(heard.iter().filter(|s| s.0 == deflected).count(), 1);
    let bobber = game.entities.store.get::<Bobber>(hook).unwrap();
    assert!(bobber.velocity[2] < 0.0);
}

fn use_item(game: &Game, player: i32) -> Input {
    let player = &game.players[&player].player;
    Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [player.yaw, player.pitch],
    }
}

/// Whether the kind of `entity` flies at things. Every kind is named, so that a new one has to
/// be answered for here, and in [`everything_thrown_or_shot_comes_back_off_a_breeze`] if it
/// does.
fn flies(entity: &Entity) -> bool {
    match entity {
        Entity::Arrow(_) | Entity::Thrown(_) | Entity::Rocket(_) | Entity::Bobber(_) => true,
        // A wind charge goes through the deflection (`Breeze.deflection`).
        Entity::WindCharge(_) | Entity::Fireball(_) => true,
        Entity::Item(_)
        | Entity::Orb(_)
        | Entity::Mob(_)
        | Entity::Cloud(_)
        | Entity::Falling(_)
        | Entity::Tnt(_)
        | Entity::Boat(_)
        | Entity::Minecart(_)
        | Entity::Bolt(_)
        | Entity::OminousItem(_)
        | Entity::Frame(_)
        | Entity::ArmorStand(_)
        | Entity::EndCrystal(_) => false,
    }
}

#[test]
fn everything_thrown_or_shot_comes_back_off_a_breeze() {
    // Every item which is thrown, each kind of entity once; the arrows; a rocket.
    let mut thrown: Vec<(EntityType, Item)> = Vec::new();
    for item in (0..).map_while(Item::from_id) {
        if let Some(kind) = kind_of(item)
            && thrown.iter().all(|one| one.0 != kind)
        {
            thrown.push((kind, item));
        }
    }
    assert!(thrown.len() >= 6);
    let arrows = [
        EntityType::ARROW,
        EntityType::SPECTRAL_ARROW,
        EntityType::TRIDENT,
    ];
    let shot = arrows.map(|kind| (kind, Item::ARROW));
    let rocket = [(EntityType::FIREWORK_ROCKET, Item::FIREWORK_ROCKET)];
    let fireball = [(EntityType::SMALL_FIREBALL, Item::FIRE_CHARGE)];
    for (kind, item) in thrown.into_iter().chain(shot).chain(rocket).chain(fireball) {
        let (mut game, player, feet) = ready("creative");
        let one = breeze(&mut game, feet, 5);
        let at = game.mobs().get(one).unwrap().position;
        let from = [at[0], at[1] + 1.0, at[2] - 1.2];
        let flung = 10_000;
        let stack = crate::crafting::stack(item, 1, None);
        if kind == EntityType::FIREWORK_ROCKET {
            let [x, y, z] = from;
            let motion = "{Motion:[0.0d,0.0d,0.6d],LifeTime:200}";
            run(
                &mut game,
                &format!("summon firework_rocket {x} {y} {z} {motion}"),
            );
        } else if kind == EntityType::SMALL_FIREBALL {
            let mut one = crate::fireball::Fireball::new(flung, 7, kind, from);
            one.launch([0.0, 0.0, 1.0]);
            one.velocity = [0.0, 0.0, 0.6];
            game.add_entity(one);
        } else if arrows.contains(&kind) {
            let mut arrow = Arrow::new(flung, 7, from, stack);
            (arrow.velocity, arrow.kind) = ([0.0, 0.0, 0.6], kind);
            game.add_entity(arrow);
        } else {
            let mut one = Thrown::new(flung, 7, kind, from, stack);
            one.velocity = [0.0, 0.1, 0.6];
            game.add_entity(one);
        }
        game.take_out(player);
        let mut heard = Vec::new();
        for _ in 0..6 {
            game.tick();
            heard.extend(told(&mut game, player).0);
        }
        let deflected = id(SoundEvent::ENTITY_BREEZE_DEFLECT);
        let times = heard.iter().filter(|s| s.0 == deflected).count();
        assert_eq!(times, 1, "{}", kind.name());
        let mut going: Vec<f64> = Vec::new();
        for entry in game.entities.store.live_mut() {
            let moving = match &entry.entity {
                Entity::Arrow(one) => one.velocity[2],
                Entity::Thrown(one) => one.velocity[2],
                Entity::Rocket(one) => one.velocity[2],
                Entity::Fireball(one) => one.velocity[2],
                _ => continue,
            };
            assert!(flies(&entry.entity));
            going.push(moving);
        }
        assert!(
            matches!(going[..], [back] if back < 0.0),
            "{} {going:?}",
            kind.name()
        );
    }
}
