use blazerod_data::ParticleType;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_protocol::play::particle::Particle;

use super::*;
use crate::entity_data::{EFFECT_AMBIENT, EFFECT_PARTICLES, FLAGS, GLOWING, INVISIBLE};
use crate::game::Out;
use crate::game::entity_files::EntityJob;
use crate::game::tests::{advance, game, join};

fn ready() -> (Game, i32, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    for job in game.take_entity_jobs() {
        let EntityJob::Read { pos, request } = job else {
            panic!("{job:?}");
        };
        game.entities_read(pos, request, Vec::new());
    }
    game.run_console("summon cow 4 -60 4", true);
    let cow = game.mobs().iter().next().unwrap().id;
    advance(&mut game);
    game.take_out(player);
    (game, player, cow)
}

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn sent(game: &mut Game, player: i32) -> String {
    let out = game.take_out(player);
    let bodies = out.iter().filter_map(|out| match out {
        Out::Packet(body) => Some(format!("{:?}", Packet::decode(body).unwrap())),
        _ => None,
    });
    bodies.collect::<Vec<_>>().join("\n")
}

fn health(game: &Game, cow: i32) -> f32 {
    game.mobs().get(cow).unwrap().health
}

#[test]
fn a_poisoned_cow_is_hurt_by_time_and_shows_it() {
    let (mut game, player, cow) = ready();
    assert_eq!(
        run(&mut game, "effect give @e[type=cow] poison 3"),
        ["System chat: Applied 1 effect(s) to Cow"]
    );
    for _ in 0..80 {
        advance(&mut game);
    }
    assert_eq!(health(&game, cow), 8.0);
    let packets = sent(&mut game, player);
    let color = (0xff << 24 | MobEffect::POISON.data().color) as i32;
    let particle = Particle::of(ParticleType::ENTITY_EFFECT, Some(color));
    let shown = EntityValue::Particles(vec![particle]);
    assert!(
        packets.contains(&format!("({EFFECT_PARTICLES}, {shown:?})")),
        "{packets}"
    );
    let none = format!("({EFFECT_PARTICLES}, Particles([]))");
    assert!(packets.contains(&none), "{packets}");
    assert!(packets.contains("DamageEvent"), "{packets}");
}

#[test]
fn invisibility_and_glowing_are_flags_and_speed_is_told_as_an_attribute() {
    let (mut game, player, cow) = ready();
    for effect in ["invisibility", "glowing", "speed"] {
        run(&mut game, &format!("effect give @e[type=cow] {effect} 100"));
    }
    let packets = sent(&mut game, player);
    assert!(packets.contains("UpdateAttributes"), "{packets}");
    advance(&mut game);
    let packets = sent(&mut game, player);
    let flags = (INVISIBLE | GLOWING) as i8;
    assert!(
        packets.contains(&format!("({FLAGS}, Byte({flags}))")),
        "{packets}"
    );
    assert_eq!(
        run(&mut game, "effect clear @e[type=cow] speed"),
        ["System chat: Removed 1 effect(s) from Cow"]
    );
    assert!(sent(&mut game, player).contains("UpdateAttributes"));
    run(&mut game, "effect clear @e[type=cow]");
    assert!(game.mobs().get(cow).unwrap().effects.is_empty());
}

#[test]
fn a_splash_and_an_instant_effect_from_the_command_reach_a_cow() {
    let (mut game, _, cow) = ready();
    let one = game.living_in(game.mobs().get(cow).unwrap().bounds());
    let cause = crate::game::thrown::splash::Cause {
        id: 0,
        position: [0.0; 3],
        name: "entity.minecraft.splash_potion",
        owner: None,
    };
    let wither = (MobEffect::WITHER, Instance::new(100, 0));
    game.potion_effect(&cause, &one[0], None, wither.0, wither.1, 1.0);
    assert!(
        game.mobs()
            .get(cow)
            .unwrap()
            .effects
            .get(wither.0)
            .is_some()
    );
    run(&mut game, "effect give @e[type=cow] instant_damage 1");
    advance(&mut game);
    assert!(health(&game, cow) < 10.0);
}

fn line_of_fire(game: &mut Game, item: &str) {
    let line = format!("summon {item} 4.5 -59.5 2.5 {{Motion:[0.0d,0.0d,1.0d]");
    run(
        game,
        &format!(
            "{line},item:{{id:\"minecraft:tipped_arrow\",count:1,components:{{\"minecraft:potion_contents\":{{potion:\"minecraft:poison\"}}}}}}}}"
        ),
    );
}

#[test]
fn a_tipped_arrow_of_poison_poisons_a_cow() {
    let (mut game, _, cow) = ready();
    line_of_fire(&mut game, "arrow");
    for _ in 0..3 {
        advance(&mut game);
    }
    let held = &game.mobs().get(cow).unwrap().effects;
    assert!(held.get(MobEffect::POISON).is_some(), "{held:?}");
}

#[test]
fn a_summoned_cow_has_the_effects_of_its_data_and_a_dead_one_takes_none() {
    let (mut game, player, _) = ready();
    run(&mut game, "kill @e[type=cow]");
    let cow = game.mobs().iter().next().unwrap().id;
    assert!(!game.add_mob_effect(cow, MobEffect::SPEED, Instance::new(100, 0)));
    for _ in 0..30 {
        advance(&mut game);
    }
    sent(&mut game, player);
    run(
        &mut game,
        "summon cow 4 -60 4 {active_effects:[{id:\"minecraft:glowing\",duration:50}]}",
    );
    advance(&mut game);
    let mob = game.mobs().iter().next().unwrap();
    assert!(mob.effects.get(MobEffect::GLOWING).is_some());
    let flags = format!("({FLAGS}, Byte({}))", GLOWING as i8);
    let packets = sent(&mut game, player);
    assert!(packets.contains(&flags), "{packets}");
}

#[test]
fn a_cow_with_fire_resistance_is_not_burnt_but_still_poisoned() {
    let (mut game, _, cow) = ready();
    run(&mut game, "effect give @e[type=cow] fire_resistance 100");
    let kind = |name| DAMAGE_TYPE.registry.id(name).unwrap();
    for name in ["minecraft:in_fire", "minecraft:on_fire", "minecraft:lava"] {
        assert!(!game.hurt_mob(cow, kind(name), 4.0, None), "{name}");
    }
    assert_eq!(health(&game, cow), 10.0);
    assert!(game.hurt_mob(cow, kind("minecraft:magic"), 1.0, None));
}

#[test]
fn wither_hurts_a_cow_in_the_world_and_instant_health_heals_it() {
    let (mut game, _, cow) = ready();
    run(&mut game, "effect give @e[type=cow] wither 2 1");
    for _ in 0..45 {
        advance(&mut game);
    }
    assert_eq!(health(&game, cow), 8.0);
    run(&mut game, "effect give @e[type=cow] instant_health 1");
    advance(&mut game);
    assert_eq!(health(&game, cow), 10.0);
}

#[test]
fn the_end_of_a_speed_is_told_and_an_ambient_effect_shows_as_one() {
    let (mut game, player, _) = ready();
    run(&mut game, "effect give @e[type=cow] speed 1");
    sent(&mut game, player);
    for _ in 0..19 {
        advance(&mut game);
        assert!(!sent(&mut game, player).contains("UpdateAttributes"));
    }
    advance(&mut game);
    assert!(sent(&mut game, player).contains("UpdateAttributes"));

    run(&mut game, "kill @e[type=cow]");
    for _ in 0..30 {
        advance(&mut game);
    }
    let ambient = format!("({EFFECT_AMBIENT}, Boolean(true))");
    for (data, shown) in [("", false), (",ambient:1b", true)] {
        sent(&mut game, player);
        let effect = format!("{{id:\"minecraft:speed\",duration:50{data}}}");
        run(
            &mut game,
            &format!("summon cow 4 -60 4 {{active_effects:[{effect}]}}"),
        );
        advance(&mut game);
        assert_eq!(sent(&mut game, player).contains(&ambient), shown, "{data}");
    }
}

fn damage_types(packets: &str, name: &str) -> bool {
    let kind = DAMAGE_TYPE.registry.id(name).unwrap();
    packets.contains(&format!("source_type: VarInt({kind})"))
}

#[test]
fn poison_and_wither_hurt_by_their_own_damage_types() {
    let (mut game, player, _) = ready();
    run(&mut game, "effect give @e[type=cow] poison 2");
    for _ in 0..40 {
        advance(&mut game);
    }
    assert!(damage_types(&sent(&mut game, player), "minecraft:magic"));
    run(&mut game, "effect clear @e[type=cow]");
    run(&mut game, "effect give @e[type=cow] wither 3");
    for _ in 0..60 {
        advance(&mut game);
    }
    assert!(damage_types(&sent(&mut game, player), "minecraft:wither"));
}

#[test]
fn a_hidden_effect_shows_no_particles_and_nothing_left_is_not_ambient() {
    let (mut game, player, _) = ready();
    run(&mut game, "effect give @e[type=cow] poison 100 0 true");
    run(&mut game, "effect give @e[type=cow] glowing 100");
    advance(&mut game);
    let packets = sent(&mut game, player);
    let color = |effect: MobEffect| (0xff << 24 | effect.data().color) as i32;
    let poison = color(MobEffect::POISON).to_string();
    assert!(!packets.contains(&poison), "{packets}");
    assert!(packets.contains(&color(MobEffect::GLOWING).to_string()));
    run(&mut game, "effect clear @e[type=cow]");
    advance(&mut game);
    let packets = sent(&mut game, player);
    let ambient = format!("({EFFECT_AMBIENT}, Boolean(true))");
    assert!(!packets.contains(&ambient), "{packets}");
}

#[test]
fn what_changes_nothing_is_refused_by_the_command() {
    let (mut game, _, _) = ready();

    let lines = run(&mut game, "effect clear @e[type=cow]");
    assert!(
        lines != ["System chat: Removed 1 effect(s) from Cow"],
        "{lines:?}"
    );
    let lines = run(&mut game, "effect clear @e[type=cow] speed");
    assert!(!lines[0].contains("Removed"), "{lines:?}");
    run(&mut game, "effect give @e[type=cow] speed 100 1");
    let lines = run(&mut game, "effect give @e[type=cow] speed 100 0");
    assert!(!lines[0].contains("Applied"), "{lines:?}");
    run(&mut game, "effect give @e[type=cow] glowing 100");
    run(&mut game, "effect clear @e[type=cow] speed");
    let held = &game.mobs().iter().next().unwrap().effects;
    assert!(held.get(MobEffect::GLOWING).is_some() && held.get(MobEffect::SPEED).is_none());
    game.run_console(
        "summon item 4 -60 4 {Item:{id:\"minecraft:stone\",count:1}}",
        true,
    );
    let lines = run(&mut game, "effect give @e[type=item] speed 100");
    assert!(!lines[0].contains("Applied"), "{lines:?}");
}

#[test]
fn the_attributes_are_told_once_with_the_modifier_and_an_omen_is_heard_once() {
    let (mut game, player, _) = ready();
    run(&mut game, "effect give @e[type=cow] speed 100");
    let packets = sent(&mut game, player);
    assert_eq!(packets.matches("UpdateAttributes(").count(), 1, "{packets}");
    assert!(packets.contains("effect.speed"), "{packets}");
    advance(&mut game);
    assert!(!sent(&mut game, player).contains("UpdateAttributes"));

    let sound = SoundEvent::from_name("minecraft:event.mob_effect.bad_omen")
        .unwrap()
        .id();
    let heard = |packets: String| {
        packets
            .lines()
            .filter(|l| l.starts_with("Sound(") && l.contains(&sound.to_string()))
            .count()
    };
    run(&mut game, "effect give @e[type=cow] bad_omen 100");
    assert_eq!(heard(sent(&mut game, player)), 1);
    run(&mut game, "effect give @e[type=cow] bad_omen 100 1");
    assert_eq!(heard(sent(&mut game, player)), 0);
}

#[test]
fn a_cow_given_levitation_by_the_command_rises_and_tells_it() {
    let (mut game, player, cow) = ready();
    run(&mut game, "effect give @e[type=cow] levitation 100");
    let from = game.mobs().get(cow).unwrap().position[1];
    for _ in 0..20 {
        advance(&mut game);
    }
    assert!(game.mobs().get(cow).unwrap().position[1] > from + 0.5);
    assert!(sent(&mut game, player).contains("SetEntityMotion"));
}

#[test]
fn an_effect_and_a_modifier_set_by_hand_each_outlive_the_other() {
    let (mut game, _, cow) = ready();
    let speed = |game: &Game| game.mobs().get(cow).unwrap().movement_speed();
    let base = speed(&game);
    let line = |end: &str| format!("attribute @e[type=cow,limit=1] movement_speed {end}");
    run(&mut game, &line("modifier add test:hand 1 add_value"));
    run(&mut game, "effect give @e[type=cow] speed 100 1");
    let fast = 1.0 + 2.0 * f64::from(0.2_f32);
    assert!((speed(&game) - (base + 1.0) * fast).abs() < 1.0e-12);
    run(&mut game, "effect clear @e[type=cow]");
    assert_eq!(speed(&game), base + 1.0);
    run(&mut game, "effect give @e[type=cow] speed 100 1");
    run(&mut game, &line("modifier remove test:hand"));
    assert!((speed(&game) - base * fast).abs() < 1.0e-12);
    run(&mut game, &line("base set 0.5"));
    run(&mut game, "effect clear @e[type=cow]");
    assert_eq!(speed(&game), 0.5);
}

/// What a modifier is added to is what the creature has by itself, and an attribute it has not
/// gets none.
#[test]
fn an_effect_leaves_the_base_of_a_cow_and_gives_it_no_attribute_it_has_not() {
    let (mut game, _, cow) = ready();
    for (effect, attribute, base) in [
        ("jump_boost", "minecraft:safe_fall_distance", 3.0),
        ("absorption", "minecraft:max_absorption", 0.0),
        ("health_boost", "minecraft:max_health", 10.0),
    ] {
        run(&mut game, &format!("effect give @e[type=cow] {effect} 100"));
        run(&mut game, "effect clear @e[type=cow]");
        let line = format!("attribute @e[type=cow,limit=1] {attribute} base get");
        let said = run(&mut game, &line);
        assert!(said[0].ends_with(&format!(" is {base:?}")), "{said:?}");
    }
    for effect in ["strength", "haste", "luck"] {
        run(&mut game, &format!("effect give @e[type=cow] {effect} 100"));
    }
    let held = format!("{:?}", game.mobs().get(cow).unwrap().attributes());
    // Text is shown as its bytes: the names are compared as tags.
    for none in ["attack_damage", "attack_speed", "luck"] {
        let name = Tag::String(format!("minecraft:{none}").as_str().into());
        assert!(!held.contains(&format!("{name:?}")), "{none}: {held}");
    }
}
