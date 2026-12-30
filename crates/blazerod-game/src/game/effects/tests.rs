use blazerod_data::{Block, MobEffect, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_protocol::play::particle::Particle;
use blazerod_protocol::{Encode, VarInt};
use blazerod_world::save::{GameType, Spawn};

use super::*;
use crate::effect::INFINITE;
use crate::entity_data::{
    ABSORPTION, EFFECT_AMBIENT, EFFECT_PARTICLES, FLAGS, GLOWING, HEALTH, INVISIBLE,
};
use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive, entered, go, packets, world};
use crate::game::{Arrival, Input};
use crate::player::JoinRules;
use blazerod_protocol::play::entity::AttributeSnapshot;

/// Effect, duration, amplifier, [ambient, particles, icon], blend; then what vanilla writes for
/// an entity 300: `update_mob_effect`, `remove_mob_effect` and the particle list.
type Case = (
    MobEffect,
    i32,
    u8,
    [bool; 3],
    bool,
    &'static str,
    &'static str,
    &'static str,
);

const VANILLA: &[Case] = &[
    (
        MobEffect::SPEED,
        600,
        0,
        [false, true, true],
        true,
        "ac020000d8040e",
        "ac0200",
        "011cff33ebff",
    ),
    (
        MobEffect::POISON,
        -1,
        255,
        [true, true, false],
        false,
        "ac0212ff01ffffffff0f03",
        "ac0212",
        "011c2687a363",
    ),
    (
        MobEffect::TRIAL_OMEN,
        0,
        1,
        [false, false, true],
        false,
        "ac0221010004",
        "ac0221",
        "017c",
    ),
    (
        MobEffect::RAID_OMEN,
        200000,
        4,
        [true, false, false],
        true,
        "ac022204c09a0c09",
        "ac0222",
        "017b",
    ),
    (
        MobEffect::INFESTED,
        1,
        127,
        [true, true, true],
        false,
        "ac02267f0107",
        "ac0226",
        "0129",
    ),
    (
        MobEffect::WEAVING,
        20,
        2,
        [false, true, true],
        false,
        "ac0224021406",
        "ac0224",
        "0140",
    ),
];

/// The bytes after the packet or serializer number, a `VarInt`.
fn body(value: &impl Encode) -> String {
    let mut bytes = Vec::new();
    value.encode(&mut bytes).unwrap();
    let number = 1 + bytes.iter().take_while(|b| **b >= 0x80).count();
    bytes[number..].iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn packets_and_particles_are_vanillas_bytes() {
    for &(effect, duration, amplifier, [ambient, visible, show_icon], blend, sent, gone, shown) in
        VANILLA
    {
        let instance = Instance {
            ambient,
            visible,
            show_icon,
            ..Instance::new(duration, amplifier)
        };
        assert_eq!(body(&update(300, effect, &instance, blend)), sent);
        assert_eq!(body(&removal(300, effect)), gone);
        let particles = EntityValue::Particles(vec![particle(effect, &instance)]);
        assert_eq!(body(&particles), shown, "{}", effect.name());
    }
}

/// The effect packets among those waiting: `(effect, duration, flags)`, without flags for a
/// removal.
fn told(game: &mut Game, id: i32) -> Vec<(MobEffect, i32, Option<u8>)> {
    let effect = |number: VarInt| MobEffect::from_id(number.0 as u16).unwrap();
    let of = |packet| match packet {
        Clientbound::UpdateMobEffect(p) => {
            assert_eq!(p.entity_id.0, id);
            Some((effect(p.effect), p.duration.0, Some(p.flags)))
        }
        Clientbound::RemoveMobEffect(p) => Some((effect(p.effect), 0, None)),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(of).collect()
}

/// The values of the field `index` sent to `viewer` about `target`.
fn seen(game: &mut Game, viewer: i32, target: i32, index: u8) -> Vec<EntityValue<'static>> {
    let mut values = Vec::new();
    for packet in packets(game, viewer) {
        if let Clientbound::SetEntityData(data) = packet
            && data.entity_id == target
        {
            values.extend(
                data.values
                    .into_iter()
                    .filter(|v| v.0 == index)
                    .map(|v| v.1),
            );
        }
    }
    values
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        advance(game, &[]);
    }
}

fn coloured(alpha: u32, effect: MobEffect) -> Particle {
    Particle::of(
        blazerod_data::ParticleType::ENTITY_EFFECT,
        Some((alpha << 24 | effect.data().color) as i32),
    )
}

#[test]
fn an_effect_is_told_when_given_and_when_it_ends() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let speed = MobEffect::SPEED;
    assert!(game.add_effect(id, speed, Instance::new(3, 1)));
    // New: the client fades it in.
    assert_eq!(told(&mut game, id), [(speed, 3, Some(2 | 4 | 8))]);
    // Nothing more than what is there: nothing is said.
    assert!(!game.add_effect(id, speed, Instance::new(2, 1)));
    assert_eq!(told(&mut game, id), []);
    assert!(game.add_effect(id, speed, Instance::new(4, 1)));
    assert_eq!(told(&mut game, id), [(speed, 4, Some(2 | 4))]);
    ticks(&mut game, 3);
    assert_eq!(told(&mut game, id), []);
    ticks(&mut game, 1);
    assert_eq!(told(&mut game, id), [(speed, 0, None)]);
    assert!(game.players[&id].player.effects.is_empty());
}

#[test]
fn a_hidden_effect_is_told_when_it_comes_back_and_a_long_one_every_600_ticks() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let (speed, haste) = (MobEffect::SPEED, MobEffect::HASTE);
    game.add_effect(id, speed, Instance::new(100, 0));
    game.add_effect(id, speed, Instance::new(1, 1));
    game.add_effect(id, haste, Instance::new(602, 0));
    told(&mut game, id);
    ticks(&mut game, 1);
    assert_eq!(told(&mut game, id), [(speed, 99, Some(2 | 4))]);
    ticks(&mut game, 1);
    assert_eq!(told(&mut game, id), [(haste, 600, Some(2 | 4))]);
}

#[test]
fn what_is_removed_is_told() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let (speed, haste) = (MobEffect::SPEED, MobEffect::HASTE);
    game.add_effect(id, haste, Instance::new(100, 0));
    game.add_effect(id, speed, Instance::new(100, 0));
    told(&mut game, id);
    assert!(game.remove_effect(id, haste));
    assert!(!game.remove_effect(id, haste));
    assert_eq!(told(&mut game, id), [(haste, 0, None)]);
    assert!(game.clear_effects(id));
    assert!(!game.clear_effects(id));
    assert_eq!(told(&mut game, id), [(speed, 0, None)]);
}

#[test]
fn others_see_particles_invisibility_and_glowing_but_no_effect() {
    let (mut game, viewer) = world(GameType::Survival, &[]);
    let id = arrive(&mut game, GameType::Survival, 2);
    ticks(&mut game, 3);
    game.take_out(viewer);
    let glowing = Instance {
        ambient: true,
        ..Instance::new(100, 0)
    };
    game.add_effect(id, MobEffect::GLOWING, glowing);
    ticks(&mut game, 2);
    let particles = EntityValue::Particles(vec![coloured(38, MobEffect::GLOWING)]);
    assert_eq!(game.players[&viewer].player.effects, Default::default());
    let out = packets(&mut game, viewer);
    assert!(
        !out.iter()
            .any(|p| matches!(p, Clientbound::UpdateMobEffect(_)))
    );
    let values: Vec<_> = out
        .into_iter()
        .filter_map(|p| match p {
            Clientbound::SetEntityData(data) if data.entity_id == id => Some(data.values),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(
        values,
        [
            (FLAGS, EntityValue::Byte(GLOWING as i8)),
            (EFFECT_PARTICLES, particles),
            (EFFECT_AMBIENT, EntityValue::Boolean(true)),
        ]
    );

    // One which is not ambient, and hides: the particles of both, in registry order.
    game.add_effect(id, MobEffect::INVISIBILITY, Instance::new(100, 0));
    ticks(&mut game, 2);
    let flags = seen(&mut game, viewer, id, FLAGS);
    assert_eq!(flags, [EntityValue::Byte((GLOWING | INVISIBLE) as i8)]);
    game.clear_effects(id);
    ticks(&mut game, 2);
    let particles = seen(&mut game, viewer, id, EFFECT_PARTICLES);
    assert_eq!(particles, [EntityValue::Particles(Vec::new())]);
    // Without effects, ambient stays as it was: not ambient since the invisibility.
    assert!(!game.players[&id].body.data.flag(GLOWING));
}

#[test]
fn an_entry_tells_the_effects_of_the_file_to_the_player_and_to_who_sees_them() {
    let (mut game, viewer) = world(GameType::Survival, &[]);
    let mut speed = Compound::new();
    speed.insert("id", Tag::String("minecraft:speed".into()));
    speed.insert("duration", Tag::Int(400));
    let mut hidden = Compound::new();
    hidden.insert("id", Tag::String("minecraft:glowing".into()));
    hidden.insert("duration", Tag::Int(400));
    hidden.insert("show_particles", Tag::Byte(0));
    let mut file = Compound::new();
    let held = vec![Tag::Compound(speed), Tag::Compound(hidden)];
    file.insert("active_effects", Tag::List(held));
    let mut boost = Compound::new();
    boost.insert("id", Tag::String("minecraft:effect.health_boost".into()));
    boost.insert("amount", Tag::Double(4.0));
    boost.insert("operation", Tag::String("add_value".into()));
    let mut maximum = Compound::new();
    maximum.insert("id", Tag::String("minecraft:max_health".into()));
    maximum.insert("base", Tag::Double(20.0));
    maximum.insert("modifiers", Tag::List(vec![Tag::Compound(boost)]));
    file.insert("attributes", Tag::List(vec![Tag::Compound(maximum)]));
    file.insert("AbsorptionAmount", Tag::Float(2.0));
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &Spawn::default(),
        random_yaw: 0.0,
    };
    let position = game.players[&viewer].player.position;
    let mut player = Player::join(Some(file), &rules, |_, _| position).unwrap();
    player.position = position;
    let client = game.players[&viewer].client.clone();
    let arrival = Arrival {
        player: Box::new(player),
        uuid: 9,
        name: "p9".to_owned(),
        properties: Default::default(),
        client,
        latency: 0,
        transferred: false,
    };
    let id = game.join(arrival).unwrap();
    // Those there see it with its effects, before it has lived a tick.
    let sent = packets(&mut game, viewer);
    let maximum = sent.iter().find_map(|p| match p {
        Clientbound::UpdateAttributes(update) if update.entity_id.0 == id => update
            .attributes
            .0
            .iter()
            .find(|a| a.attribute.0.name() == "minecraft:max_health")
            .map(|a| a.modifiers.0.len()),
        _ => None,
    });
    assert_eq!(maximum, Some(1));
    let hearts = sent.iter().any(|p| {
        matches!(p, Clientbound::SetEntityData(data)
        if data.entity_id == id && data.values.contains(&(ABSORPTION, EntityValue::Float(2.0))))
    });
    assert!(hearts);
    let shown: Vec<_> = sent
        .into_iter()
        .filter_map(|p| match p {
            Clientbound::SetEntityData(data) if data.entity_id == id => Some(data.values),
            _ => None,
        })
        .flatten()
        .filter(|v| v.0 == FLAGS || v.0 == EFFECT_PARTICLES)
        .collect();
    // No particle for the one which shows none.
    let speed = coloured(255, MobEffect::SPEED);
    assert_eq!(
        shown,
        [
            (FLAGS, EntityValue::Byte(GLOWING as i8)),
            (EFFECT_PARTICLES, EntityValue::Particles(vec![speed])),
        ]
    );
    // Not new for the client: no fading in.
    assert_eq!(
        told(&mut game, id),
        [
            (MobEffect::SPEED, 400, Some(2 | 4)),
            // Without particles, the icon is hidden too unless the file says otherwise.
            (MobEffect::GLOWING, 400, Some(0)),
        ]
    );
    let accept = Input::AcceptTeleport {
        id: 1,
        position,
        rotation: [0.0, 0.0],
    };
    game.input(id, accept).unwrap();
    game.input(id, Input::Loaded).unwrap();
}

#[test]
fn what_others_will_see_changes_with_the_effect_not_a_tick_later() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let glows = |game: &Game| game.players[&id].body.data.flag(GLOWING);
    game.add_effect(id, MobEffect::GLOWING, Instance::new(2, 0));
    assert!(glows(&game));
    ticks(&mut game, 1);
    assert!(glows(&game));
    ticks(&mut game, 1);
    assert!(!glows(&game));
}

#[test]
fn a_spectator_is_invisible_without_particles() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    game.add_effect(id, MobEffect::SPEED, Instance::new(100, 0));
    let data = &mut game.players.get_mut(&id).unwrap().body.data;
    assert!(data.flag(INVISIBLE));
    let particles = data.for_newcomer();
    assert!(!particles.iter().any(|v| v.0 == EFFECT_PARTICLES));
    let sent = data.take_changes();
    assert!(!sent.iter().any(|v| v.0 == EFFECT_PARTICLES));
}

#[test]
fn the_dead_lose_their_effects_with_their_body() {
    let (mut game, id) = entered(GameType::Survival);
    ticks(&mut game, 1);
    game.add_effect(id, MobEffect::SPEED, Instance::new(100, 0));
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    // Until the body goes, they count down.
    ticks(&mut game, 1);
    let held = game.players[&id].player.effects.get(MobEffect::SPEED);
    assert_eq!(held.map(|i| i.duration), Some(99));
    told(&mut game, id);
    ticks(&mut game, 20);
    assert!(game.players[&id].player.effects.is_empty());
    assert_eq!(told(&mut game, id), []);
    game.input(id, Input::ClientCommand(0)).unwrap();
    ticks(&mut game, 3);
    assert_eq!(game.players[&id].player.health, 20.0);
    assert_eq!(told(&mut game, id), []);
}

#[test]
fn an_omen_is_heard_when_it_is_new() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let omen = MobEffect::BAD_OMEN;
    let heard = |game: &mut Game| {
        let sounds = packets(game, id).into_iter().filter_map(|p| match p {
            Clientbound::Sound(sound) => Some(sound.sound.registered().unwrap()),
            _ => None,
        });
        sounds.collect::<Vec<_>>()
    };
    let sound = SoundEvent::from_name("minecraft:event.mob_effect.bad_omen").unwrap();
    game.add_effect(id, omen, Instance::new(100, 0));
    assert_eq!(heard(&mut game), [i32::from(sound.id())]);
    game.add_effect(id, omen, Instance::new(200, 0));
    assert_eq!(heard(&mut game), Vec::<i32>::new());
}

/// `shouldApplyEffectTickThisTick` of vanilla: effect, amplifier, then ticks 1 to 100.
const INTERVALS: &str = include_str!("intervals.txt");

#[test]
fn effects_apply_on_vanillas_ticks() {
    // Those which wait for raids and freezing.
    let left = ["bad_omen", "raid_omen", "freezing", "absorption"];
    let mut rows = 0;
    for row in INTERVALS.lines() {
        let mut row = row.split(' ').skip(1);
        let effect = MobEffect::from_name(row.next().unwrap()).unwrap();
        let amplifier: u8 = row.next().unwrap().parse().unwrap();
        let wanted = row.next().unwrap();
        if left.iter().any(|name| effect.name().ends_with(name)) {
            continue;
        }
        let ticks = (1..=100).map(|tick| applies(effect, tick, amplifier));
        let ours: String = ticks.map(|on| if on { '1' } else { '0' }).collect();
        assert_eq!(ours, wanted, "{} {amplifier}", effect.name());
        rows += 1;
    }
    assert_eq!(rows, 77);
    // And no other effect does anything on a tick.
    let idle = |effect: MobEffect| (1..=100).all(|tick| !applies(effect, tick, 0));
    let ids = 0..MobEffect::REGISTRY.entries.len() as u16;
    let doing = ids.filter_map(MobEffect::from_id).filter(|&e| !idle(e));
    assert_eq!(doing.count(), 7);
}

/// A survival player, hurt down to `health`, too hungry to heal by itself.
fn hurt_to(health: f32) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    ticks(&mut game, 1);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.health, player.food, player.saturation) = (health, 17, 0.0);
    (game, id)
}

fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

#[test]
fn regeneration_and_instant_health_give_health_back() {
    let (mut game, id) = hurt_to(5.0);
    // Every 25 ticks at level 2: at the durations 50 and 25.
    game.add_effect(id, MobEffect::REGENERATION, Instance::new(60, 1));
    ticks(&mut game, 11);
    assert_eq!(health(&game, id), 6.0);
    ticks(&mut game, 25);
    assert_eq!(health(&game, id), 7.0);
    game.clear_effects(id);
    game.add_effect(id, MobEffect::INSTANT_HEALTH, Instance::new(1, 1));
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 15.0);
    // Others are to be told.
    let changes = game.players.get_mut(&id).unwrap().body.data.take_changes();
    assert!(changes.contains(&(HEALTH, EntityValue::Float(15.0))));
    // Never above the maximum.
    game.add_effect(id, MobEffect::INSTANT_HEALTH, Instance::new(1, 3));
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn an_infinite_effect_goes_by_the_age_of_the_player() {
    let (mut game, id) = hurt_to(5.0);
    game.add_effect(id, MobEffect::REGENERATION, Instance::new(INFINITE, 0));
    ticks(&mut game, 200);
    assert_eq!(health(&game, id), 9.0);
}

#[test]
fn poison_stops_at_one_and_wither_kills() {
    let (mut game, id) = hurt_to(3.0);
    game.add_effect(id, MobEffect::POISON, Instance::new(200, 0));
    ticks(&mut game, 200);
    assert_eq!(health(&game, id), 1.0);
    game.add_effect(id, MobEffect::WITHER, Instance::new(41, 0));
    ticks(&mut game, 2);
    assert_eq!(health(&game, id), 0.0);
}

#[test]
fn instant_damage_hurts_and_kills() {
    let (mut game, id) = hurt_to(20.0);
    game.add_effect(id, MobEffect::INSTANT_DAMAGE, Instance::new(1, 1));
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 8.0);
    ticks(&mut game, 20);
    game.add_effect(id, MobEffect::INSTANT_DAMAGE, Instance::new(1, 2));
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 0.0);
}

#[test]
fn hunger_tires_and_saturation_feeds() {
    let (mut game, id) = hurt_to(20.0);
    game.add_effect(id, MobEffect::HUNGER, Instance::new(10, 3));
    ticks(&mut game, 10);
    let exhaustion = game.players[&id].player.exhaustion;
    assert!((exhaustion - 0.2).abs() < 1.0e-6, "{exhaustion}");
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.food, player.saturation) = (10, 0.0);
    game.add_effect(id, MobEffect::SATURATION, Instance::new(1, 1));
    ticks(&mut game, 1);
    let player = &game.players[&id].player;
    assert_eq!((player.food, player.saturation), (12, 4.0));
}

#[test]
fn resistance_takes_a_fifth_a_level_and_fire_resistance_all_of_fire() {
    for (amplifier, left) in [(0, 12.0), (3, 18.0), (4, 20.0), (255, 20.0)] {
        let (mut game, id) = hurt_to(20.0);
        game.add_effect(id, MobEffect::RESISTANCE, Instance::new(100, amplifier));
        game.hurt(id, "minecraft:magic", 10.0);
        assert_eq!(health(&game, id), left, "{amplifier}");
        // Starving goes past all effects, the void past resistance alone.
        for (kind, after) in [("starve", left - 1.0), ("out_of_world", left - 2.0)] {
            game.players.get_mut(&id).unwrap().damage.cooldown = 0;
            game.hurt(id, &format!("minecraft:{kind}"), 1.0);
            assert_eq!(health(&game, id), after, "{kind}");
        }
    }
    let (mut game, id) = hurt_to(20.0);
    game.add_effect(id, MobEffect::FIRE_RESISTANCE, Instance::new(100, 0));
    assert!(!game.hurt(id, "minecraft:lava", 4.0));
    assert!(game.hurt(id, "minecraft:magic", 4.0));
    assert_eq!(health(&game, id), 16.0);
}

/// `(attribute, base, modifier amounts)` of the last snapshot of each attribute sent to `viewer`
/// about `target`.
fn attributes(game: &mut Game, viewer: i32, target: i32) -> Vec<(&'static str, f64, Vec<f64>)> {
    let mut held: Vec<(&str, f64, Vec<f64>)> = Vec::new();
    for packet in packets(game, viewer) {
        let Clientbound::UpdateAttributes(update) = packet else {
            continue;
        };
        if update.entity_id.0 != target {
            continue;
        }
        for AttributeSnapshot {
            attribute,
            base,
            modifiers,
        } in update.attributes.0
        {
            let name = attribute.0.name();
            held.retain(|a| a.0 != name);
            let amounts = modifiers.0.iter().map(|m| m.amount).collect();
            held.push((name, base, amounts));
        }
    }
    held.sort_by_key(|a| a.0);
    held
}

#[test]
fn health_boost_raises_the_maximum_and_takes_its_health_back() {
    let (mut game, other, id) = watched();
    packets(&mut game, id);
    packets(&mut game, other);
    game.add_effect(id, MobEffect::HEALTH_BOOST, Instance::new(100, 1));
    game.add_effect(id, MobEffect::SPEED, Instance::new(100, 0));
    ticks(&mut game, 1);
    assert_eq!(game.players[&id].player.max_health, 28.0);
    let told = [
        ("minecraft:max_health", 20.0, vec![8.0]),
        (
            "minecraft:movement_speed",
            f64::from(0.1f32),
            vec![f64::from(0.2f32)],
        ),
    ];
    assert_eq!(attributes(&mut game, id, id), told);
    assert_eq!(attributes(&mut game, other, id), told);
    game.add_effect(id, MobEffect::INSTANT_HEALTH, Instance::new(1, 3));
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 28.0);
    packets(&mut game, other);
    // When it ends by itself, the health comes down with the maximum.
    ticks(&mut game, 100);
    assert_eq!(game.players[&id].player.max_health, 20.0);
    assert_eq!(health(&game, id), 20.0);
    let sent = packets(&mut game, other);
    let shown = sent.iter().any(|p| {
        matches!(p, Clientbound::SetEntityData(data)
        if data.values.contains(&(HEALTH, EntityValue::Float(20.0))))
    });
    assert!(shown);
}

/// A first player who sees a second one, too hungry to heal by itself: `(game, first, second)`.
fn watched() -> (Game, i32, i32) {
    let (mut game, other) = world(GameType::Survival, &[]);
    let id = arrive(&mut game, GameType::Survival, 2);
    ticks(&mut game, 3);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.food, player.saturation) = (17, 0.0);
    (game, other, id)
}

fn absorption(game: &Game, id: i32) -> f32 {
    game.players[&id].player.absorption
}

#[test]
fn absorption_hearts_go_before_health_and_the_effect_with_them() {
    let (mut game, other, id) = watched();
    packets(&mut game, other);
    game.add_effect(id, MobEffect::ABSORPTION, Instance::new(1000, 1));
    assert_eq!(absorption(&game, id), 8.0);
    ticks(&mut game, 1);
    let hearts = seen(&mut game, other, id, ABSORPTION);
    assert_eq!(hearts, [EntityValue::Float(8.0)]);
    assert!(game.hurt(id, "minecraft:magic", 5.0));
    assert_eq!((absorption(&game, id), health(&game, id)), (3.0, 20.0));
    ticks(&mut game, 1);
    let hearts = seen(&mut game, other, id, ABSORPTION);
    assert_eq!(hearts, [EntityValue::Float(3.0)]);
    // The same again fills it, although the effect does not change.
    assert!(!game.add_effect(id, MobEffect::ABSORPTION, Instance::new(10, 1)));
    assert_eq!(absorption(&game, id), 8.0);
    ticks(&mut game, 20);
    told(&mut game, id);
    assert!(game.hurt(id, "minecraft:magic", 9.0));
    assert_eq!((absorption(&game, id), health(&game, id)), (0.0, 19.0));
    ticks(&mut game, 1);
    assert_eq!(told(&mut game, id), [(MobEffect::ABSORPTION, 0, None)]);
    assert_eq!(game.players[&id].player.max_absorption, 0.0);
}

#[test]
fn absorption_goes_with_its_effect() {
    let (mut game, id) = hurt_to(20.0);
    game.add_effect(id, MobEffect::ABSORPTION, Instance::new(3, 0));
    ticks(&mut game, 2);
    assert_eq!(absorption(&game, id), 4.0);
    ticks(&mut game, 1);
    assert_eq!(absorption(&game, id), 0.0);
}

#[test]
fn a_hidden_effect_which_ends_as_it_comes_back_is_told_then_removed() {
    let (mut game, id) = entered(GameType::Survival);
    ticks(&mut game, 1);
    let instance = Instance {
        hidden: Some(Box::new(Instance::new(1, 0))),
        ..Instance::new(1, 1)
    };
    game.add_effect(id, MobEffect::SPEED, instance);
    told(&mut game, id);
    ticks(&mut game, 1);
    let sent = [
        (MobEffect::SPEED, 0, Some(2 | 4)),
        (MobEffect::SPEED, 0, None),
    ];
    assert_eq!(told(&mut game, id), sent);
}

#[test]
fn nothing_is_told_on_the_tick_of_the_burial() {
    let (mut game, id) = entered(GameType::Survival);
    ticks(&mut game, 1);
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    game.add_effect(id, MobEffect::SPEED, Instance::new(20, 0));
    told(&mut game, id);
    ticks(&mut game, 20);
    assert!(game.players[&id].death.buried);
    assert_eq!(told(&mut game, id), []);
}

#[test]
fn an_invisible_effect_does_not_count_for_the_ambient_flag() {
    let (mut game, viewer, id) = watched();
    let hidden = Instance {
        visible: false,
        ..Instance::new(100, 0)
    };
    let ambient = Instance {
        ambient: true,
        ..Instance::new(100, 0)
    };
    game.add_effect(id, MobEffect::SPEED, hidden);
    game.add_effect(id, MobEffect::LUCK, ambient);
    ticks(&mut game, 2);
    let shown = seen(&mut game, viewer, id, EFFECT_AMBIENT);
    assert_eq!(shown, [EntityValue::Boolean(true)]);
}

#[test]
fn the_same_absorption_does_not_add_hearts_to_those_left() {
    let (mut game, id) = entered(GameType::Survival);
    // With room to spare, from the file.
    let mut maximum = Compound::new();
    maximum.insert("id", Tag::String("minecraft:max_absorption".into()));
    maximum.insert("base", Tag::Double(20.0));
    let mut file = Compound::new();
    file.insert("attributes", Tag::List(vec![Tag::Compound(maximum)]));
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &Spawn::default(),
        random_yaw: 0.0,
    };
    let player = Player::join(Some(file), &rules, |_, _| [0.5, 0.0, 0.5]).unwrap();
    *game.players.get_mut(&id).unwrap().player = player;
    game.add_effect(id, MobEffect::ABSORPTION, Instance::new(100, 0));
    game.add_effect(id, MobEffect::ABSORPTION, Instance::new(100, 0));
    assert_eq!(absorption(&game, id), 4.0);
}

#[test]
fn an_instant_effect_shifts_as_java_does() {
    // `4 << 29` is negative and heals nothing, `4 << 32` is 4 and `6 << 32` is 6.
    for (effect, amplifier, left) in [
        (MobEffect::INSTANT_HEALTH, 29, 10.0),
        (MobEffect::INSTANT_HEALTH, 32, 14.0),
        (MobEffect::INSTANT_DAMAGE, 32, 4.0),
    ] {
        let (mut game, id) = hurt_to(10.0);
        game.add_effect(id, effect, Instance::new(1, amplifier));
        ticks(&mut game, 1);
        assert_eq!(health(&game, id), left, "{} {amplifier}", effect.name());
    }
}

#[test]
fn an_effect_with_no_time_left_does_nothing() {
    let (mut game, id) = hurt_to(3.0);
    game.add_effect(id, MobEffect::POISON, Instance::new(0, 0));
    ticks(&mut game, 1);
    assert_eq!(health(&game, id), 3.0);
    assert!(game.players[&id].player.effects.is_empty());
}

#[test]
fn effects_tire_before_hunger_counts() {
    let (mut game, id) = hurt_to(20.0);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.food, player.saturation, player.exhaustion) = (17, 5.0, 3.999);
    game.add_effect(id, MobEffect::HUNGER, Instance::new(10, 0));
    ticks(&mut game, 1);
    assert_eq!(game.players[&id].player.saturation, 4.0);
}

/// The vertical velocity the server keeps for a jump.
fn jumped(boost: Option<u8>) -> f64 {
    let (mut game, id) = world(GameType::Survival, &[]);
    if let Some(amplifier) = boost {
        game.add_effect(id, MobEffect::JUMP_BOOST, Instance::new(100, amplifier));
    }
    go(&mut game, id, SPAWN, true);
    go(&mut game, id, [SPAWN[0], FLOOR + 0.42, SPAWN[2]], false);
    game.players[&id].body.velocity[1]
}

#[test]
fn jump_boost_adds_a_tenth_a_level_to_a_jump() {
    assert_eq!(jumped(None), f64::from(0.42f32));
    assert_eq!(jumped(Some(1)), f64::from(0.42f32 + 0.2));
}

#[test]
fn slow_falling_and_levitation_take_the_fall_away() {
    for effect in [
        Some(MobEffect::SLOW_FALLING),
        Some(MobEffect::LEVITATION),
        None,
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        if let Some(effect) = effect {
            game.add_effect(id, effect, Instance::new(100, 0));
        }
        let player = &mut game.players.get_mut(&id).unwrap().player;
        player.position = [SPAWN[0], FLOOR + 30.0, SPAWN[2]];
        player.on_ground = false;
        advance(&mut game, &[]);
        for left in (0..15).rev() {
            let at = [SPAWN[0], FLOOR + f64::from(left) * 2.0, SPAWN[2]];
            go(&mut game, id, at, left == 0);
            advance(&mut game, &[]);
        }
        let fallen = health(&game, id) < 20.0;
        assert_eq!(fallen, effect.is_none(), "{effect:?}");
    }
}

/// A client rising by levitation for `ticks`, the effect lasting `duration` of them: `false` if
/// the server brought them back.
fn rises(amplifier: u8, duration: i32, ticks: i32) -> bool {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.add_effect(
        id,
        MobEffect::LEVITATION,
        Instance::new(duration, amplifier),
    );
    let target = 0.05 * (f64::from(amplifier) + 1.0);
    let (mut at, mut speed) = (SPAWN, 0.0_f64);
    (0..ticks).all(|tick| {
        at[1] += speed;
        go(&mut game, id, at, false);
        advance(&mut game, &[]);
        speed = if tick < duration {
            speed + (target - speed) * 0.2
        } else {
            speed - 0.08
        } * f64::from(0.98f32);
        game.players[&id].player.position == at
    })
}

#[test]
fn the_speed_check_follows_a_rise_by_levitation() {
    for amplifier in [0, 127, 230, 255] {
        assert!(rises(amplifier, 100, 25), "{amplifier}");
    }
    // It ends in the air: the client goes on up for a while.
    assert!(rises(255, 10, 30));
}

fn climb_speed(game: &Game, id: i32) -> f64 {
    game.players[&id].body.velocity[1]
}

#[test]
fn a_player_at_rest_is_lifted_and_slow_falling_lets_down_gently() {
    let (mut game, id) = world(GameType::Survival, &[]);
    ticks(&mut game, 5);
    // In the air, without a packet: the server's own velocity.
    game.add_effect(id, MobEffect::LEVITATION, Instance::new(1000, 9));
    ticks(&mut game, 3);
    let drag = f64::from(0.98f32);
    let mut wanted = 0.0;
    for _ in 0..3 {
        wanted = (wanted + (0.5 - wanted) * 0.2) * drag;
    }
    assert_eq!(climb_speed(&game, id), wanted);
    game.clear_effects(id);
    ticks(&mut game, 1);
    assert_eq!(climb_speed(&game, id), (wanted - 0.08) * drag);
    let speed = climb_speed(&game, id);
    // Slow falling leaves the gravity of a rise alone.
    game.add_effect(id, MobEffect::SLOW_FALLING, Instance::new(1000, 0));
    ticks(&mut game, 1);
    assert_eq!(climb_speed(&game, id), (speed - 0.08) * drag);
    ticks(&mut game, 20);
    let speed = climb_speed(&game, id);
    assert!((-0.02..0.0).contains(&speed), "{speed}");
}

#[test]
fn a_gentle_fall_bounces_where_gravity_would_not() {
    // Bounced then pulled down by the whole gravity of a rise; without the bounce, slow falling
    // would leave -0.0098.
    for (effect, wanted) in [(Some(MobEffect::SLOW_FALLING), -0.0259), (None, -0.0784)] {
        let under = [0, FLOOR as i32 - 1, 0];
        let (mut game, id) = world(GameType::Survival, &[(under, Block::SLIME_BLOCK)]);
        if let Some(effect) = effect {
            game.add_effect(id, effect, Instance::new(100, 0));
        }
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.position = [SPAWN[0], FLOOR + 0.02, SPAWN[2]];
        playing.player.on_ground = false;
        // Faster than the gentle gravity, slower than the usual one.
        playing.body.velocity = [0.0, -0.05, 0.0];
        advance(&mut game, &[]);
        let speed = climb_speed(&game, id);
        assert!((speed - wanted).abs() < 0.0005, "{effect:?} {speed}");
    }
}
