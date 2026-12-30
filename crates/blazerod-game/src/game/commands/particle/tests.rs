use blazerod_data::{Block, Item};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::item::ItemStack;
use blazerod_protocol::play::particle::{Particle, ParticleData};
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Input, Out};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// What a packet of particles says, the fields copied.
#[derive(Debug, PartialEq)]
struct Seen {
    particle: Particle,
    forced: bool,
    always: bool,
    randomization: i32,
    at: [f64; 3],
    spread: [f32; 3],
    speed: [f32; 3],
    count: i32,
}

fn seen(game: &mut Game, id: i32) -> Vec<Seen> {
    let outs = game.take_out(id);
    let packets = outs.iter().filter_map(|out| match out {
        Out::Packet(bytes) => Packet::decode(bytes).ok(),
        _ => None,
    });
    let shown = packets.filter_map(|packet| match packet {
        Packet::LevelParticles(p) => Some(Seen {
            particle: p.particle,
            forced: p.override_limiter,
            always: p.always_show,
            randomization: p.randomization.0,
            at: [p.x, p.y, p.z],
            spread: [p.x_dist, p.y_dist, p.z_dist],
            speed: [p.x_speed, p.y_speed, p.z_speed],
            count: p.count.0,
        }),
        _ => None,
    });
    shown.collect()
}

fn two() -> (Game, i32, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    let other = arrive(&mut game, GameType::Creative, 2);
    game.tick();
    place(&mut game, id, [0.5, 64.0, 0.5]);
    place(&mut game, other, [0.5, 64.0, 0.5]);
    game.take_out(id);
    game.take_out(other);
    (game, id, other)
}

fn place(game: &mut Game, id: i32, at: [f64; 3]) {
    game.players.get_mut(&id).unwrap().player.position = at;
}

fn kind(name: &str) -> i32 {
    i32::from(ParticleType::REGISTRY.id(name).unwrap())
}

#[test]
fn every_number_of_the_line_is_in_the_packet() {
    let (mut game, id, other) = two();
    assert_eq!(
        run(
            &mut game,
            "particle flame 1 65 2 0.25 0.5 0.75 1.5 7 normal p1"
        ),
        said("commands.particle.success", &["minecraft:flame"])
    );
    let wanted = Seen {
        particle: Particle::simple(kind("minecraft:flame")),
        forced: false,
        always: false,
        randomization: 0,
        // The middle of a block for whole x and z, not for the distances.
        at: [1.5, 65.0, 2.5],
        spread: [0.25, 0.5, 0.75],
        speed: [1.5; 3],
        count: 7,
    };
    assert_eq!(seen(&mut game, id), [wanted]);
    assert_eq!(seen(&mut game, other), []);
    run(&mut game, "particle flame 1 65 2 1 2 3 0 0 force");
    let shown = seen(&mut game, other);
    assert_eq!((shown[0].spread, shown[0].forced), ([1.0, 2.0, 3.0], true));
}

#[test]
fn only_those_near_enough_are_shown_and_counted() {
    let (mut game, id, other) = two();
    for (away, forced, near) in [
        (31.0, false, true),
        (32.0, false, false),
        (511.0, true, true),
        (512.0, true, false),
    ] {
        place(&mut game, other, [away + 0.5, 64.0, 0.5]);
        let force = if forced { "force" } else { "normal" };
        let line = format!("particle flame 0.5 64.5 0.5 0 0 0 0 1 {force} p2");
        let told = run(&mut game, &line);
        assert_eq!(seen(&mut game, other).len() == 1, near, "{away} {forced}");
        let failed = said("commands.particle.failed", &[]);
        assert_eq!(told == failed, !near, "{away} {forced}");
    }
    assert_eq!(
        run(&mut game, "particle flame 0 64 0 0 0 0 0 1 force nobody"),
        said("argument.entity.notfound.player", &[])
    );
    // Without viewers, every player.
    place(&mut game, other, [0.5, 64.0, 0.5]);
    run(&mut game, "particle flame 0 64 0");
    assert_eq!(seen(&mut game, id).len(), 1);
    assert_eq!(seen(&mut game, other).len(), 1);
}

#[test]
fn the_data_of_each_kind_is_written_and_read_back() {
    let (mut game, id, _) = two();
    let stone = Block::from_name("minecraft:stone").unwrap().default_state();
    let log = Block::from_name("minecraft:oak_log")
        .unwrap()
        .default_state();
    let lying = log.with_property("axis", "x").unwrap();
    let state = |s: blazerod_data::BlockState| ParticleData::VarInt(s.id().into());
    let diamond = Item::from_name("minecraft:diamond").unwrap();
    let item = |n| ParticleData::Item(Box::new(ItemStack::new(diamond, n)));
    let cases: Vec<(&str, ParticleData)> = vec![
        ("block{block_state:'stone'}", state(stone)),
        (
            "block_marker{block_state:{id:'oak_log',properties:{axis:'x'}}}",
            state(lying),
        ),
        (
            "dust_pillar{block_state:{id:'oak_log',properties:{axis:'up',other:'x'}}}",
            state(log),
        ),
        ("falling_dust{block_state:{id:'stone'}}", state(stone)),
        ("block_crumble{block_state:'minecraft:stone'}", state(stone)),
        (
            "dust{color:[1.0,0.5,0.0],scale:2}",
            ParticleData::IntFloat(0xffff7f00_u32 as i32, 2.0),
        ),
        ("dust{color:255,scale:4}", ParticleData::IntFloat(255, 4.0)),
        (
            "entity_effect{color:[1.0,0.0,0.0,0.5]}",
            ParticleData::Int(0x7fff0000),
        ),
        ("flash{color:-1}", ParticleData::Int(-1)),
        ("tinted_leaves{color:3}", ParticleData::Int(3)),
        (
            "dust_color_transition{from_color:1,to_color:2,scale:0.01}",
            ParticleData::Dust {
                from: 1,
                to: 2,
                scale: 0.01,
            },
        ),
        ("effect", ParticleData::IntFloat(-1, 1.0)),
        (
            "instant_effect{color:5,power:3}",
            ParticleData::IntFloat(5, 3.0),
        ),
        ("dragon_breath", ParticleData::Float(1.0)),
        ("dragon_breath{power:2}", ParticleData::Float(2.0)),
        ("sculk_charge{roll:-1.5}", ParticleData::Float(-1.5)),
        ("current_down{radius:0}", ParticleData::Float(0.0)),
        ("bubble_column_up", ParticleData::Float(0.0)),
        ("bubble_column_up{pop_chance:1}", ParticleData::Float(1.0)),
        ("shriek{delay:-3}", ParticleData::VarInt(-3)),
        ("geyser{water_blocks:2}", ParticleData::Int(2)),
        ("geyser_plume{water_blocks:2}", ParticleData::Int(2)),
        (
            "geyser_base{water_blocks:2,burst_impulse_base:0.5}",
            ParticleData::IntFloat(2, 0.5),
        ),
        (
            "geyser_poof{water_blocks:2,burst_impulse_base:0.5}",
            ParticleData::IntFloat(2, 0.5),
        ),
        ("item{item:'diamond'}", item(1)),
        ("item{item:{id:'diamond',count:99}}", item(99)),
        (
            "vibration{destination:{type:'block',pos:[1,-2,3]},arrival_in_ticks:20}",
            ParticleData::Vibration {
                to: BlockPos { x: 1, y: -2, z: 3 },
                ticks: 20,
            },
        ),
        (
            "trail{target:[1.5,2.0,3.0],color:7,duration:1}",
            ParticleData::Trail {
                target: [1.5, 2.0, 3.0],
                color: 7,
                duration: 1,
            },
        ),
    ];
    for (text, data) in cases {
        let name = text.split('{').next().unwrap();
        let name = format!("minecraft:{name}");
        let told = run(&mut game, &format!("particle {text} 0 64 0"));
        assert_eq!(told, said("commands.particle.success", &[&name]), "{text}");
        let shown = seen(&mut game, id);
        let wanted = Particle {
            kind: kind(&name),
            data,
        };
        assert_eq!(shown[0].particle, wanted, "{text}");
    }
}

#[test]
fn what_the_codec_refuses_is_refused() {
    let (mut game, id, _) = two();
    for text in [
        "nothing",
        "block",
        "block{block_state:'nothing'}",
        "block{block_state:5}",
        "dust{color:1}",
        "dust{scale:1}",
        "dust{color:1,scale:0.009}",
        "dust{color:1,scale:4.1}",
        "dust{color:[1.0,0.0],scale:1}",
        "entity_effect{color:[1.0,0.0,0.0]}",
        "current_down{radius:-1}",
        "bubble_column_up{pop_chance:1.1}",
        "sculk_charge",
        "shriek{delay:'a'}",
        "geyser{water_blocks:0}",
        "item{item:'air'}",
        "item{item:{id:'diamond',count:100}}",
        "item{item:{id:'diamond',components:{}}}",
        "vibration{destination:{type:'entity',pos:[0,0,0]},arrival_in_ticks:1}",
        "trail{target:[1.0,2.0],color:1,duration:1}",
        "trail{target:[1.0,2.0,3.0,'a'],color:1,duration:1}",
        "dust{color:[1.0,0.0,0.0,'a'],scale:1}",
        "trail{target:[1.0,2.0,3.0],color:1,duration:0}",
        "flame{",
        "block{block_state:{id:'stone',properties:{a:[[[[[[[[[[1]]]]]]]]]]}}}",
    ] {
        // Where the players stand: what is accepted is seen.
        let told = run(&mut game, &format!("particle {text} 0 64 0"));
        assert_ne!(
            told,
            said("commands.particle.success", &["minecraft:flame"])
        );
        assert_eq!(seen(&mut game, id), [], "{text}: {told:?}");
    }
    run(&mut game, "particle flame 0 64 0");
    assert_eq!(seen(&mut game, id).len(), 1);
}

#[test]
fn the_distance_is_from_the_middle_of_the_block_of_the_player() {
    let (mut game, id, _) = two();
    place(&mut game, id, [0.0, 64.0, 0.5]);
    run(
        &mut game,
        "particle flame 32.2 64.5 0.5 0 0 0 0 1 normal p1",
    );
    assert_eq!(seen(&mut game, id).len(), 1);
}

#[test]
fn the_other_operators_are_told() {
    let (mut game, id, other) = two();
    game.set_command_rules(crate::game::commands::CommandRules {
        operators: [(1, 2), (2, 2)].into_iter().collect(),
        ..Default::default()
    });
    game.take_out(other);
    let line = Input::ChatCommand("particle flame 0 64 0".to_owned());
    game.input(id, line).unwrap();
    game.tick();
    let outs = game.take_out(other);
    let chats = outs.iter().filter(|out| match out {
        Out::Packet(bytes) => matches!(Packet::decode(bytes), Ok(Packet::SystemChat(_))),
        _ => false,
    });
    assert_eq!(chats.count(), 1);
}

#[test]
fn level_2_is_needed() {
    let (mut game, id, _) = two();
    let line = Input::ChatCommand("particle flame".to_owned());
    game.input(id, line).unwrap();
    game.tick();
    assert_eq!(seen(&mut game, id), []);
}

/// The bytes `ParticleTypes.STREAM_CODEC` of vanilla writes for each shape of data.
#[test]
fn each_particle_is_written_as_vanilla_writes_it() {
    let (mut game, id, _) = two();
    let vectors = include_str!("vectors.txt");
    assert_eq!(vectors.lines().count(), 30);
    for line in vectors.lines() {
        let (text, hex) = line.split_once('\t').unwrap();
        run(&mut game, &format!("particle {text} 0 64 0"));
        let outs = game.take_out(id);
        let sent = outs.iter().find_map(|out| match out {
            Out::Packet(bytes) => match Packet::decode(bytes) {
                Ok(Packet::LevelParticles(_)) => Some(bytes),
                _ => None,
            },
            _ => None,
        });
        let sent = sent.unwrap_or_else(|| panic!("{text}: nothing is shown"));
        // After the number of the packet, which is one byte.
        let written: String = sent[1..].iter().map(|b| format!("{b:02x}")).collect();
        assert!(written.starts_with(hex), "{text}: {written}, vanilla {hex}");
    }
}

#[test]
fn a_relative_distance_is_counted_from_where_the_source_stands() {
    let (mut game, id, _) = two();
    // Away from the origin, where to add the place or not would be alike.
    game.rules.spawn.pos = [3, 70, -5];
    let spawn = game.rules.spawn.pos.map(f64::from);
    run(&mut game, "particle flame 0 64 0 ~1 ~ ~-1 0 1");
    let spread = [spawn[0] + 1.0, spawn[1], spawn[2] - 1.0].map(|d| d as f32);
    assert_eq!(seen(&mut game, id)[0].spread, spread);
}

#[test]
fn refused_data_is_said_without_the_line_it_was_on() {
    let (mut game, _, _) = two();
    let told = run(&mut game, "particle block 0 64 0");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(!told[0].contains("HERE"), "{told:?}");
    assert!(run(&mut game, "particle nothing").len() > 1);
}
