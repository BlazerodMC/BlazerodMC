use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound as Packet;

use super::*;
use crate::game::Out;
use crate::game::entity_files::EntityJob;
use crate::game::tests::{advance, game, join};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

/// A game with a player whose chunks are loaded and read.
fn ready() -> (Game, i32) {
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
    game.take_out(player);
    (game, player)
}

fn received(game: &mut Game, player: i32) -> Vec<String> {
    let out = game.take_out(player);
    let bodies = out.iter().filter_map(|out| match out {
        Out::Packet(body) => Some(format!("{:?}", Packet::decode(body).unwrap())),
        _ => None,
    });
    bodies.collect()
}

fn only(game: &Game) -> &Mob {
    let mut mobs = game.mobs().iter();
    let mob = mobs.next().unwrap();
    assert!(mobs.next().is_none());
    mob
}

#[test]
fn a_summoned_cow_is_shown_falls_and_is_killed() {
    let (mut game, player) = ready();
    assert_eq!(
        run(&mut game, "summon cow 4 -58 4"),
        ["System chat: Summoned new Cow"]
    );
    let mob = only(&game);
    assert_eq!(mob.position, [4.5, -58.0, 4.5]);
    assert_eq!((mob.health, mob.yaw), (10.0, 0.0));
    let packets = received(&mut game, player).join("\n");
    for wanted in ["AddEntity", "SetEntityData", "CowVariant", "Float(10.0)"] {
        assert!(packets.contains(wanted), "{wanted}: {packets}");
    }
    for _ in 0..30 {
        game.tick();
    }
    assert_eq!(only(&game).position[1], -60.0);
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("SetEntityMotion"), "{packets}");
    assert_eq!(
        run(&mut game, "kill @e[type=cow]"),
        ["System chat: Killed Cow"]
    );
    assert!(game.mobs().is_empty());
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("RemoveEntities"), "{packets}");
}

#[test]
fn a_cow_is_written_with_its_chunk_and_read_back() {
    let (mut game, _) = ready();
    run(&mut game, "summon cow 4 -60 4");
    let (uuid, variant) = (only(&game).uuid, only(&game).variant);
    game.release_entities();
    assert!(game.mobs().is_empty());
    let jobs = game.take_entity_jobs();
    let written: Vec<Compound> = jobs
        .into_iter()
        .filter_map(|job| match job {
            EntityJob::Write { entities, .. } => Some(entities),
            EntityJob::Read { .. } => None,
        })
        .flatten()
        .collect();
    assert_eq!(written.len(), 1);
    // `Mob.finalizeSpawn`: the bonus drawn on the follow range.
    let attributes = format!("{:?}", written[0].get("attributes"));
    let bonus = Tag::String("minecraft:random_spawn_bonus".into());
    assert!(attributes.contains(&format!("{bonus:?}")), "{attributes}");
    let id = game.last_entity_id + 1;
    let back = Mob::load(id, &written[0], 0).unwrap();
    assert_eq!((back.uuid, back.variant), (uuid, variant));
    assert_eq!(back.position, [4.5, -60.0, 4.5]);
}

#[test]
fn summon_takes_data_and_refuses_what_it_cannot_make() {
    let (mut game, _) = ready();
    run(&mut game, "summon cow 1 -60 1 {Age:-100,Health:3f,NoAI:1b}");
    let mob = only(&game);
    assert_eq!((mob.age, mob.health, mob.no_ai), (-100, 3.0, true));
    for (line, message) in [
        ("summon pig", "Unable to summon entity"),
        (
            "summon player",
            "Can't summon entity of type minecraft:player",
        ),
        ("summon cow 0 30000000 0", "Invalid position for summon"),
        (
            "summon cow 1 -60 1 {Passengers:[]}",
            "Unable to summon entity",
        ),
    ] {
        let lines = run(&mut game, line).join("\n");
        assert!(lines.ends_with(message), "{line}: {lines}");
    }
    let uuid = "UUID:[I;0,0,0,9]";
    run(&mut game, &format!("summon cow 1 -60 1 {{{uuid}}}"));
    let again = run(&mut game, &format!("summon cow 1 -60 1 {{{uuid}}}"));
    assert_eq!(game.mobs().len(), 2);
    assert!(again[0].ends_with("due to duplicate UUIDs"), "{again:?}");
}

/// `appearance`: what follows the creature for one who comes to see it.
#[test]
fn a_newcomer_is_told_the_attributes_and_the_equipment() {
    let (mut game, player) = ready();
    let worn = r#"equipment:{head:{id:"minecraft:stone"}}"#;
    let health = r#"attributes:[{id:"minecraft:max_health",base:40d}]"#;
    run(
        &mut game,
        &format!("summon cow 1 -60 1 {{{worn},{health}}}"),
    );
    let packets = received(&mut game, player).join("\n");
    for wanted in ["SetEquipment", "UpdateAttributes"] {
        assert!(packets.contains(wanted), "{wanted}: {packets}");
    }
}

#[test]
fn summon_makes_an_orb_or_an_item_without_data() {
    let (mut game, _) = ready();
    assert_eq!(
        run(&mut game, "summon experience_orb 1 -60 1"),
        ["System chat: Summoned new Experience Orb"]
    );
    assert_eq!(game.orbs().iter().count(), 1);
    assert_eq!(
        run(&mut game, "summon item 1 -60 1"),
        ["System chat: Summoned new Air"]
    );
    assert!(game.items().is_empty());
}

/// The draws of `finalizeSpawn`: two for the UUID, the variant, the voice, the bonus, the hand.
#[test]
fn a_new_cow_takes_its_random_draws_in_vanillas_order() {
    let (mut game, _) = ready();
    for seed in 0..40 {
        game.entities.random = LegacyRandom::new(seed);
        let mob = game.new_mob(&crate::mob::COW, [0.5, -60.0, 0.5]);
        let mut expected = LegacyRandom::new(seed);
        expected.next_long();
        expected.next_long();
        expected.next_int_bounded(1);
        assert_eq!(i32::from(mob.sound), expected.next_int_bounded(2));
        let bonus = 0.114_850_000_000_000_01 * (expected.next_double() - expected.next_double());
        let saved = format!("{:?}", mob.save().get("attributes"));
        let drawn = format!("{:?}", blazerod_nbt::Tag::Double(bonus));
        assert!(saved.contains(&drawn), "{seed}: {saved}");
        assert_eq!(mob.left_handed, expected.next_float() < 0.05, "{seed}");
    }
}

/// `ServerEntity.sendChanges`: a head which turns alone is announced, and newcomers get it.
#[test]
fn a_cow_turned_by_rotate_turns_its_head_for_who_sees_it_and_for_newcomers() {
    let (mut game, player) = ready();
    run(&mut game, "summon cow 4 -60 4");
    for _ in 0..5 {
        game.tick();
    }
    let id = only(&game).id;
    received(&mut game, player);
    run(&mut game, "rotate @e[type=cow,limit=1] 90 0");
    // Told at the next interval.
    for _ in 0..3 {
        game.tick();
    }
    let packets = received(&mut game, player);
    let turn = format!("RotateHead(RotateHead {{ entity_id: VarInt({id}), ");
    let told: Vec<&String> = packets.iter().filter(|p| p.starts_with(&turn)).collect();
    assert_eq!(told.len(), 1, "{packets:?}");
    assert!(told[0].ends_with("head_y_rot: Angle(64) })"), "{told:?}");

    let newcomer = join(&mut game, 2);
    for _ in 0..10 {
        advance(&mut game);
    }
    received(&mut game, newcomer);
    game.reconsider_entities(newcomer);
    let packets = received(&mut game, newcomer);
    let add = packets
        .iter()
        .find(|p| p.starts_with("AddEntity") && p.contains(&format!("entity_id: VarInt({id})")));
    let add = add.unwrap_or_else(|| panic!("{packets:?}"));
    assert!(add.contains("head_y_rot: Angle(64)"), "{add}");
}
