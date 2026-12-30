use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::DamageEvent;
use blazerod_text::english_message;
use blazerod_world::save::{Difficulty, GameType};

use crate::game::commands::CommandRules;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Input, Out};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// A survival player at `[0.5, 64, 0.5]`, who can be hurt.
fn survivor() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.players.get_mut(&id).unwrap().player.position = [0.5, -60.0, 0.5];
    game.take_out(id);
    (game, id)
}

/// The cow summoned at `at`.
fn cow(game: &mut Game, at: &str) -> i32 {
    let before: Vec<i32> = game.mobs().iter().map(|mob| mob.id).collect();
    run(game, &format!("summon cow {at}"));
    let mut mobs = game.mobs().iter();
    mobs.find(|mob| !before.contains(&mob.id))
        .expect("a cow")
        .id
}

fn health(game: &Game, id: i32) -> f32 {
    match game.players.get(&id) {
        Some(playing) => playing.player.health,
        None => game.mobs().get(id).expect("a creature").health,
    }
}

/// Takes away what the last hit left: the next one is a full one.
fn rested(game: &mut Game, id: i32) {
    if let Some(playing) = game.players.get_mut(&id) {
        playing.damage.cooldown = 0;
        playing.player.health = 20.0;
    }
}

fn events(game: &mut Game, id: i32) -> Vec<DamageEvent> {
    let outs = game.take_out(id);
    let packets = outs.iter().filter_map(|out| match out {
        Out::Packet(bytes) => Packet::decode(bytes).ok(),
        _ => None,
    });
    let hits = packets.filter_map(|packet| match packet {
        Packet::DamageEvent(event) => Some(event),
        _ => None,
    });
    hits.collect()
}

fn kind(name: &str) -> i32 {
    i32::from(DAMAGE_TYPE.registry.id(name).unwrap())
}

#[test]
fn a_player_is_hurt_by_the_amount_of_the_type() {
    let (mut game, id) = survivor();
    let told = run(&mut game, "damage p1 4");
    assert_eq!(told, said("commands.damage.success", &["4.0", "p1"]));
    assert_eq!(health(&game, id), 16.0);
    let event = &events(&mut game, id)[0];
    assert_eq!(event.source_type.0, kind("minecraft:generic"));
    assert_eq!((event.source_cause.0, event.source_direct.0), (0, 0));
    assert_eq!(event.source_position, None);
    rested(&mut game, id);
    run(&mut game, "damage p1 2 minecraft:magic");
    assert_eq!(health(&game, id), 18.0);
    let event = &events(&mut game, id)[0];
    assert_eq!(event.source_type.0, kind("minecraft:magic"));
}

#[test]
fn what_cannot_be_hurt_is_said_to_be_invulnerable() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let refused = said("commands.damage.invulnerable", &[]);
    assert_eq!(run(&mut game, "damage p1 4"), refused);
    // A type which passes through the creative mode.
    let told = run(&mut game, "damage p1 4 generic_kill");
    assert_eq!(told, said("commands.damage.success", &["4.0", "p1"]));
    assert_eq!(health(&game, id), 16.0);
    run(&mut game, "summon item 1 -60 1 {Item:{id:'stone',count:1}}");
    let item = game.items().iter().next().expect("an item").id;
    assert_eq!(run(&mut game, "damage @e[type=item,limit=1] 4"), refused);
    assert!(game.items().get(item).is_some());
}

#[test]
fn an_entity_which_is_not_there_is_said_and_nobody_is_hurt() {
    let (mut game, id) = survivor();
    let missing = said("argument.entity.notfound.entity", &[]);
    for line in [
        "damage nobody 4",
        "damage p1 4 generic by nobody",
        "damage p1 4 generic by p1 from nobody",
    ] {
        assert_eq!(run(&mut game, line), missing, "{line}");
    }
    assert!(run(&mut game, "damage p1 -1").len() > 1);
    assert!(run(&mut game, "damage p1 1 no_such_type").len() > 1);
    assert!(run(&mut game, "damage @e 1").len() > 1);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn a_place_is_told_to_the_client_and_throws_away_from_it() {
    let (mut game, id) = survivor();
    run(&mut game, "damage p1 1 mob_attack at 3.5 -60 0.5");
    game.tick();
    let outs: Vec<_> = game.take_out(id);
    let mut told = None;
    let mut thrown = None;
    for out in &outs {
        let Out::Packet(bytes) = out else { continue };
        match Packet::decode(bytes) {
            Ok(Packet::DamageEvent(event)) => told = event.source_position,
            Ok(Packet::SetEntityMotion(motion)) => thrown = Some(motion),
            _ => {}
        }
    }
    let told = told.expect("a place");
    assert_eq!([told.x, told.y, told.z], [3.5, -60.0, 0.5]);
    let thrown = thrown.expect("a motion");
    assert!(thrown.movement.x < -0.39, "{thrown:?}");
}

#[test]
fn the_entities_of_the_source_are_the_cause_and_the_direct_one() {
    let (mut game, id) = survivor();
    let first = cow(&mut game, "3 -60 3");
    let second = cow(&mut game, "-3 -60 -3");
    game.tick();
    game.take_out(id);
    let by = "damage p1 1 mob_attack by @e[type=cow,x=3,y=-60,z=3,distance=..2,limit=1]";
    let told = run(&mut game, by);
    assert_eq!(told.len(), 1, "{told:?}");
    let event = &events(&mut game, id)[0];
    let ids = (event.source_cause.0, event.source_direct.0);
    assert_eq!(ids, (first + 1, first + 1));
    assert_eq!(event.source_position, None);
    rested(&mut game, id);
    let from = format!("{by} from @e[type=cow,x=-3,y=-60,z=-3,distance=..2,limit=1]");
    run(&mut game, &from);
    let event = &events(&mut game, id)[0];
    let ids = (event.source_cause.0, event.source_direct.0);
    assert_eq!(ids, (second + 1, first + 1));
}

#[test]
fn only_a_living_cause_which_is_no_player_makes_the_difficulty_count() {
    let (mut game, id) = survivor();
    game.rules.difficulty = Difficulty::Hard;
    cow(&mut game, "3 -60 3");
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    for (line, left) in [
        ("damage p1 4 mob_attack by @e[type=cow,limit=1]", 14.0),
        ("damage p1 4 mob_attack by p2", 16.0),
        ("damage p1 4 generic by @e[type=cow,limit=1]", 14.0),
        ("damage p1 4 mob_attack", 16.0),
    ] {
        rested(&mut game, id);
        run(&mut game, line);
        assert_eq!(health(&game, id), left, "{line}");
    }
    assert!(game.players.contains_key(&other));
}

#[test]
fn a_death_names_the_cause() {
    let (mut game, id) = survivor();
    cow(&mut game, "3 -60 3");
    game.take_out(id);
    run(&mut game, "damage p1 40 mob_attack by @e[type=cow,limit=1]");
    game.tick();
    let outs = game.take_out(id);
    let killed = outs.iter().find_map(|out| match out {
        Out::Packet(bytes) => match Packet::decode(bytes) {
            Ok(Packet::PlayerCombatKill(kill)) => Some(kill.message.0),
            _ => None,
        },
        _ => None,
    });
    let message = killed.expect("a death");
    let message = String::from_utf8_lossy(message);
    assert!(message.contains("death.attack.mob"), "{message}");
    assert!(message.contains("entity.minecraft.cow"), "{message}");
}

#[test]
fn a_creature_is_hurt_and_thrown_from_the_place() {
    let (mut game, id) = survivor();
    let target = cow(&mut game, "3 -60 0.5");
    game.tick();
    game.take_out(id);
    let line = "damage @e[type=cow,limit=1] 4 mob_attack at 6 -60 0.5";
    let told = run(&mut game, line);
    assert_eq!(told, said("commands.damage.success", &["4.0", "Cow"]));
    assert_eq!(health(&game, target), 6.0);
    let event = &events(&mut game, id)[0];
    assert!(event.source_position.is_some());
    let velocity = game.mobs().get(target).map(|mob| mob.velocity).unwrap();
    // Along x, away from the place, and not some other way.
    assert!(
        velocity[0] < -0.3 && velocity[2].abs() < 0.01,
        "{velocity:?}"
    );
    // A second hit of no more, at once, does nothing.
    let refused = said("commands.damage.invulnerable", &[]);
    assert_eq!(run(&mut game, line), refused);
    assert_eq!(health(&game, target), 6.0);
}

#[test]
fn a_player_is_thrown_away_from_the_one_who_strikes() {
    let (mut game, id) = survivor();
    cow(&mut game, "3.5 -60 0.5");
    game.tick();
    game.take_out(id);
    run(&mut game, "damage p1 1 mob_attack by @e[type=cow,limit=1]");
    game.tick();
    let outs = game.take_out(id);
    let thrown = outs.iter().find_map(|out| match out {
        Out::Packet(bytes) => match Packet::decode(bytes) {
            Ok(Packet::SetEntityMotion(motion)) if motion.entity_id.0 == id => Some(motion),
            _ => None,
        },
        _ => None,
    });
    let thrown = thrown.expect("a motion").movement;
    assert!(thrown.x < -0.39 && thrown.z.abs() < 0.01, "{thrown:?}");
}

#[test]
fn level_2_is_needed_and_the_other_operators_are_told() {
    let (mut game, id) = survivor();
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    let line = || Input::ChatCommand("damage p1 1 generic_kill".to_owned());
    game.input(id, line()).unwrap();
    game.tick();
    assert_eq!(health(&game, id), 20.0);
    game.set_command_rules(CommandRules {
        operators: [(1, 2), (2, 2)].into_iter().collect(),
        ..Default::default()
    });
    game.take_out(other);
    game.input(id, line()).unwrap();
    game.tick();
    assert_eq!(health(&game, id), 19.0);
    let outs = game.take_out(other);
    let chats = outs.iter().filter(|out| match out {
        Out::Packet(bytes) => matches!(Packet::decode(bytes), Ok(Packet::SystemChat(_))),
        _ => false,
    });
    assert_eq!(chats.count(), 1);
}

#[test]
fn a_place_beyond_any_number_leaves_every_velocity_finite() {
    let (mut game, id) = survivor();
    let target = cow(&mut game, "3 -60 3");
    let far = format!("1{}", "0".repeat(400));
    for victim in ["p1", "@e[type=cow,limit=1]"] {
        let line = format!("damage {victim} 1 mob_attack at {far} -60 0.5");
        assert_eq!(run(&mut game, &line).len(), 1);
    }
    game.tick();
    let player = game.players[&id].body.velocity;
    let creature = game.mobs().get(target).unwrap().velocity;
    for velocity in [player, creature] {
        assert!(velocity.iter().all(|v| v.is_finite()), "{velocity:?}");
    }
}

#[test]
fn peaceful_spares_from_a_creature() {
    let (mut game, id) = survivor();
    game.rules.difficulty = Difficulty::Peaceful;
    cow(&mut game, "3 -60 3");
    let line = "damage p1 4 mob_attack by @e[type=cow,limit=1]";
    let refused = said("commands.damage.invulnerable", &[]);
    assert_eq!(run(&mut game, line), refused);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn a_relative_place_is_counted_from_the_source() {
    let (mut game, id) = survivor();
    game.rules.spawn.pos = [7, -60, -9];
    let spawn = game.rules.spawn.pos.map(f64::from);
    run(&mut game, "damage p1 1 generic at ~3 ~ ~");
    let told = events(&mut game, id)[0].source_position.expect("a place");
    let wanted = [spawn[0] + 3.0, spawn[1], spawn[2]];
    assert_eq!([told.x, told.y, told.z], wanted);
}

#[test]
fn a_death_names_a_cause_which_is_not_the_direct_entity() {
    let (mut game, id) = survivor();
    cow(&mut game, "3 -60 3");
    arrive(&mut game, GameType::Survival, 2);
    game.tick();
    game.take_out(id);
    run(
        &mut game,
        "damage p1 40 mob_attack by p2 from @e[type=cow,limit=1]",
    );
    game.tick();
    let outs = game.take_out(id);
    let killed = outs.iter().find_map(|out| match out {
        Out::Packet(bytes) => match Packet::decode(bytes) {
            Ok(Packet::PlayerCombatKill(kill)) => Some(kill.message.0),
            _ => None,
        },
        _ => None,
    });
    let message = killed.expect("a death");
    let message = String::from_utf8_lossy(message);
    assert!(message.contains("entity.minecraft.cow"), "{message}");
}
