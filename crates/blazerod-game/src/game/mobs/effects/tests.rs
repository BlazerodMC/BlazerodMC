use blazerod_data::ParticleType;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_protocol::play::particle::Particle;

use super::*;
use crate::entity_data::{EFFECT_PARTICLES, FLAGS, GLOWING, INVISIBLE};
use crate::game::Out;
use crate::game::entity_files::EntityJob;
use crate::game::tests::{advance, game, join};
use blazerod_data::synced::DAMAGE_TYPE;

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
