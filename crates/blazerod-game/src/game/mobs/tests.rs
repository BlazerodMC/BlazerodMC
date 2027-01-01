use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound as Packet;

use super::*;
use crate::game::Out;
use crate::game::entity_files::EntityJob;
use crate::game::tests::{advance, game, join};
use crate::inventory::{Slot, Stack};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

pub(in crate::game) fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

/// A game with a player whose chunks are loaded and read.
pub(in crate::game) fn ready() -> (Game, i32) {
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

pub(in crate::game) fn received(game: &mut Game, player: i32) -> Vec<String> {
    let out = game.take_out(player);
    let bodies = out.iter().filter_map(|out| match out {
        Out::Packet(body) => Some(format!("{:?}", Packet::decode(body).unwrap())),
        _ => None,
    });
    bodies.collect()
}

pub(in crate::game) fn only(game: &Game) -> &Mob {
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
    // It lies twenty ticks before it goes.
    assert!(only(&game).dead());
    for _ in 0..20 {
        game.tick();
    }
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
        ("summon wolf", "Unable to summon entity"),
        (
            "summon player",
            "Can't summon entity of type minecraft:player",
        ),
        ("summon cow 0 30000000 0", "Invalid position for summon"),
        (
            "summon tnt 1 -60 1 {Passengers:[]}",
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

/// A player hits a cow with an empty hand until it dies: health, knockback, drops, experience.
#[test]
fn a_cow_hit_by_a_player_is_hurt_thrown_and_dies_with_its_loot() {
    let (mut game, player) = ready();
    game.input(player, crate::game::Input::Loaded).unwrap();
    let at = game.players[&player].player.position;
    let [x, y, z] = at;
    // A cow which is hit runs off by chance: this one is held still, and thrown all the same.
    let command = format!("summon cow {x} {y} {} {{NoAI:1b}}", z + 2.0);
    run(&mut game, &command);
    let cow = only(&game).id;
    game.take_out(player);
    game.attack_packet(player, cow);
    let mob = only(&game);
    assert!(mob.health < 10.0, "{}", mob.health);
    assert!(mob.velocity[2] > 0.0, "{:?}", mob.velocity);
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("DamageEvent"), "{packets}");
    // Within the cooldown, a hit no stronger does nothing.
    let health = only(&game).health;
    game.attack_packet(player, cow);
    assert_eq!(only(&game).health, health);
    // An empty hand takes 1 of its 10 points.
    for _ in 0..20 {
        for _ in 0..20 {
            game.tick();
        }
        if game.mobs().is_empty() {
            break;
        }
        let at = only(&game).position;
        game.players.get_mut(&player).unwrap().player.position = [at[0], at[1], at[2] - 2.0];
        game.attack_packet(player, cow);
        if only(&game).dead() {
            // At once: the player is near enough to pick it up later.
            assert!(!game.items().is_empty(), "beef");
        }
    }
    assert!(game.mobs().is_empty());
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("event: 60"), "{packets}");
    // The orbs lie there, or have already come to the player.
    let got = game.players[&player].player.xp_total;
    assert!(!game.orbs().is_empty() || got > 0, "experience");
}

/// A game whose player, loaded and facing south, has a cow of the data `data` in front of them.
pub(super) fn facing(data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, crate::game::Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.yaw = 0.0;
    let [x, y, z] = playing.player.position;
    let command = format!("summon cow {x} {y} {} {data}", z + 2.0);
    run(&mut game, command.trim_end());
    let cow = only(&game).id;
    game.take_out(player);
    (game, player, cow)
}

/// What the cow left on the ground.
fn dropped(game: &Game) -> Vec<blazerod_data::Item> {
    game.items()
        .iter()
        .map(|item| item.stack.kind.item)
        .collect()
}

#[test]
fn kill_is_heard_right_after_a_hit_and_gives_no_experience_by_itself() {
    let (mut game, player, cow) = facing("");
    game.attack_packet(player, cow);
    received(&mut game, player);
    run(&mut game, "kill @e[type=cow]");
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("DamageEvent"), "{packets}");
    assert!(packets.contains("event: 3"), "{packets}");
    // The body which lies there is not picked any more.
    let again = run(&mut game, "kill @e[type=cow]");
    assert_eq!(again, ["System chat: No entity was found"]);

    let (mut game, _, _) = facing("");
    run(&mut game, "kill @e[type=cow]");
    assert!(game.orbs().is_empty());
}

#[test]
fn a_baby_leaves_nothing_and_a_burning_cow_leaves_cooked_beef() {
    let (mut game, _, _) = facing("{Age:-24000}");
    run(&mut game, "kill @e[type=cow]");
    assert!(game.items().is_empty() && game.orbs().is_empty());

    let (mut game, _, _) = facing("{Fire:100s}");
    run(&mut game, "kill @e[type=cow]");
    assert!(dropped(&game).contains(&blazerod_data::Item::COOKED_BEEF));
    assert!(!dropped(&game).contains(&blazerod_data::Item::BEEF));
}

#[test]
fn an_invulnerable_cow_is_only_killed_by_the_command() {
    let (mut game, player, cow) = facing("{Invulnerable:1b}");
    // Only a player in creative mode gets through.
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.abilities.instabuild = false;
    game.attack_packet(player, cow);
    assert_eq!(only(&game).health, 10.0);
    run(&mut game, "kill @e[type=cow]");
    assert!(only(&game).dead());
}

#[test]
fn a_sprinting_hit_throws_a_cow_further() {
    let thrown = |sprinting: bool| {
        let (mut game, player, cow) = facing("");
        if sprinting {
            let start = blazerod_protocol::play::serverbound::PlayerCommandAction::StartSprinting;
            game.input(player, crate::game::Input::Command(start))
                .unwrap();
        }
        game.attack_packet(player, cow);
        only(&game).velocity[2]
    };
    assert!(thrown(true) > thrown(false) + 0.2);
}

/// From 10 blocks up: 7 points of fall damage; then the void takes the rest.
#[test]
fn a_cow_is_hurt_by_its_fall_and_killed_by_the_void() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon cow {x:.2} {:.2} {z:.2}", y + 10.0),
    );
    for _ in 0..60 {
        game.tick();
    }
    let health: Vec<f32> = game.mobs().iter().map(|mob| mob.health).collect();
    assert_eq!(health, [3.0]);
    run(&mut game, &format!("summon cow {x:.2} -200 {z:.2}"));
    for _ in 0..60 {
        game.tick();
    }
    assert_eq!(game.mobs().iter().count(), 1);
}

/// A game whose player, loaded and facing south, has `count` cows side by side in front of them.
fn herd(count: usize) -> (Game, i32, Vec<i32>) {
    let (mut game, player) = ready();
    game.input(player, crate::game::Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let playing = game.players.get_mut(&player).unwrap();
    (playing.player.yaw, playing.player.on_ground) = (0.0, true);
    let [x, y, z] = playing.player.position;
    for offset in 0..count {
        let x = x + offset as f64 * 0.8;
        run(
            &mut game,
            &format!("summon cow {x:.2} {y:.2} {:.2} {{NoAI:1b}}", z + 2.0),
        );
    }
    let cows = game.mobs().iter().map(|mob| mob.id).collect();
    game.take_out(player);
    (game, player, cows)
}

/// `lastHurtByPlayer`: the experience is still the player's when something else finishes.
#[test]
fn a_cow_finished_by_kill_after_a_hit_still_gives_experience() {
    let experience = |hit: bool| {
        let (mut game, player, cows) = herd(1);
        if hit {
            game.attack_packet(player, cows[0]);
        }
        run(&mut game, "kill @e[type=cow]");
        !game.orbs().is_empty()
    };
    assert!(experience(true));
    assert!(!experience(false));
}

#[test]
fn a_sword_sweeps_the_cow_beside_and_hearts_fly_off() {
    let (mut game, player, cows) = herd(2);
    let name = game.players[&player].name.clone();
    run(&mut game, &format!("give {name} netherite_sword"));
    for _ in 0..40 {
        game.tick();
    }
    game.players.get_mut(&player).unwrap().player.on_ground = true;
    game.take_out(player);
    game.attack_packet(player, cows[0]);
    let health: Vec<f32> = game.mobs().iter().map(|mob| mob.health).collect();
    assert!(health[0] < 3.0, "{health:?}");
    // `1 + ratio * damage`, without a ratio: one point.
    assert_eq!(health[1], 9.0);
    let packets = received(&mut game, player).join("\n");
    // The arc of the sweep, then the hearts of the cow which was hit hard.
    assert_eq!(packets.matches("LevelParticles(").count(), 2, "{packets}");
}

/// A creature of a file which names an attribute over and over is told it once, with at most
/// `MOST_SENT` modifiers, and keeps them all.
#[test]
fn a_repeated_attribute_is_told_once_and_written_back_whole() {
    let entries = (0..MOST_SENT + 10).map(|i| {
        let mut modifier = blazerod_nbt::Compound::new();
        modifier.insert("id", Tag::String(format!("m{i}").as_str().into()));
        modifier.insert("amount", Tag::Double(1.0));
        modifier.insert("operation", Tag::String("add_value".into()));
        let mut entry = blazerod_nbt::Compound::new();
        entry.insert("id", Tag::String("max_health".into()));
        entry.insert("base", Tag::Double(10.0));
        entry.insert("modifiers", Tag::List(vec![Tag::Compound(modifier)]));
        Tag::Compound(entry)
    });
    let list = Tag::List(entries.collect());
    let mut data = blazerod_nbt::Compound::new();
    data.insert("id", Tag::String("minecraft:cow".into()));
    data.insert("attributes", list.clone());
    let mob = Mob::load(1, &data, 7).unwrap();
    let told = attributes(&mob, false);
    assert_eq!(told.len(), 1);
    let modifiers = &told[0].modifiers.0;
    assert_eq!(modifiers.len(), MOST_SENT);
    // The last ones.
    assert_eq!(modifiers[0].id.as_str(), "minecraft:m10");
    assert_eq!(mob.attributes(), Some(&list));
}

/// `ServerEntity.sendChanges`: a head which turns alone is announced, and newcomers get it.
#[test]
fn a_cow_turned_by_rotate_turns_its_head_for_who_sees_it_and_for_newcomers() {
    let (mut game, player) = ready();
    run(&mut game, "summon cow 4 -60 4 {NoAI:1b}");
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

/// The head is part of an announcement, after the data: once an interval, however often it turns.
#[test]
fn a_head_which_turns_each_tick_is_told_once_an_interval_after_the_data() {
    let (mut game, player) = ready();
    run(&mut game, "summon cow 4 -60 4 {NoAI:1b}");
    for _ in 0..5 {
        game.tick();
    }
    let id = only(&game).id;
    received(&mut game, player);
    // Three intervals of a cow.
    for turn in 0..9_u8 {
        let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
        mob.head_yaw = f32::from(turn) * 10.0 + 5.0;
        game.tick();
    }
    let turns = |packets: &[String]| {
        let turns = packets.iter().filter(|p| p.starts_with("RotateHead"));
        turns.count()
    };
    assert_eq!(turns(&received(&mut game, player)), 3);

    let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
    (mob.head_yaw, mob.health) = (-90.0, 7.0);
    game.tick();
    let packets = received(&mut game, player);
    let at = |kind| packets.iter().position(|p| p.starts_with(kind));
    assert_eq!(turns(&packets), 1, "{packets:?}");
    assert!(
        at("SetEntityData").unwrap() < at("RotateHead").unwrap(),
        "{packets:?}"
    );
}

/// A game whose player has a netherite sword, charged, and a cow at each of `cows` blocks to the
/// east and to the south of them.
fn sweeping(cows: &[[f64; 2]]) -> (Game, i32, Vec<i32>) {
    let (mut game, player, _) = herd(0);
    let [x, y, z] = game.players[&player].player.position;
    for [east, south] in cows {
        let at = format!("{:.2} {y:.2} {:.2}", x + east, z + south);
        run(&mut game, &format!("summon cow {at} {{NoAI:1b}}"));
    }
    let name = game.players[&player].name.clone();
    run(&mut game, &format!("give {name} netherite_sword"));
    for _ in 0..40 {
        game.tick();
    }
    game.players.get_mut(&player).unwrap().player.on_ground = true;
    game.take_out(player);
    let ids = game.mobs().iter().map(|mob| mob.id).collect();
    (game, player, ids)
}

/// `doSweepAttack` reaches who is both in the box around the target and within 3 of the attacker,
/// and throws them where the attacker looks.
#[test]
fn a_sweep_is_bounded_by_the_box_of_the_target_and_by_the_attacker() {
    // The target, one beside it, one behind the attacker, one past the target.
    let cows = [[0.0, 2.0], [0.8, 2.0], [0.0, -1.5], [0.0, 3.2]];
    let (mut game, player, ids) = sweeping(&cows);
    game.attack_packet(player, ids[0]);
    let health: Vec<f32> = game.mobs().iter().map(|mob| mob.health).collect();
    assert_eq!(health[1..], [9.0, 10.0, 10.0], "{health:?}");
    // The hit throws away from the attacker, then the sweep to the south.
    let beside = game.mobs().get(ids[1]).unwrap().velocity;
    assert!(beside[2] > 0.5 && beside[0].abs() < 0.1, "{beside:?}");
}

/// A hit which the cooldown refuses does not renew the memory of the player.
#[test]
fn a_refused_hit_does_not_renew_the_memory_of_a_player() {
    let (mut game, player, cows) = herd(1);
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(game.hurt_mob(cows[0], kind, 2.0, Some(player)));
    for _ in 0..5 {
        game.tick();
    }
    assert!(!game.hurt_mob(cows[0], kind, 2.0, Some(player)));
    for _ in 0..96 {
        game.tick();
    }
    run(&mut game, "kill @e[type=cow]");
    assert!(game.orbs().is_empty());
}

/// Five thousand cows within reach of a player, left to themselves for a minute: what each tick
/// takes. Run with `--ignored --nocapture` on a quiet machine, here and on `main`.
#[test]
#[ignore = "a measurement, not a check"]
fn five_thousand_cows_about_a_player() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    for i in 0..5000 {
        let [dx, dz] = [i % 71, i / 71].map(|n| f64::from(n) * 0.6 - 21.0);
        run(&mut game, &format!("summon cow {} {y} {}", x + dx, z + dz));
    }
    // They fall into place first.
    for _ in 0..100 {
        game.tick();
        game.take_out(player);
    }
    let before: Vec<[f64; 3]> = game.mobs().iter().map(|mob| mob.position).collect();
    let mut took: Vec<std::time::Duration> = (0..1200)
        .map(|_| {
            let started = std::time::Instant::now();
            game.tick();
            let took = started.elapsed();
            game.take_out(player);
            took
        })
        .collect();
    let mean = took.iter().sum::<std::time::Duration>() / 1200;
    took.sort_unstable();
    let moved = game
        .mobs()
        .iter()
        .zip(&before)
        .filter(|(mob, at)| mob.position != **at)
        .count();
    println!(
        "{} cows, {moved} elsewhere after: mean {mean:?}, 99th {:?}, worst {:?}",
        before.len(),
        took[1187],
        took[1199]
    );
}

/// The damage type of a hit says whether the creature runs.
#[test]
fn a_hit_frightens_by_its_damage_type() {
    for (name, runs) in [
        ("minecraft:player_attack", true),
        ("minecraft:lava", true),
        ("minecraft:drown", false),
    ] {
        let (mut game, _, cows) = herd(1);
        let kind = DAMAGE_TYPE.registry.id(name).unwrap();
        assert!(game.hurt_mob(cows[0], kind, 1.0, None));
        let mob = game.mobs().get(cows[0]).unwrap();
        assert_eq!(mob.frightened(), runs, "{name}");
    }
}

/// Creatures weigh the light as it is at this hour.
#[test]
fn a_creature_is_told_how_dark_the_sky_is() {
    let (mut game, _, cows) = herd(1);
    game.set_day_time(18_000);
    game.tick();
    let dark = game.mobs().get(cows[0]).unwrap().darken;
    assert_eq!(dark, game.sky_darken());
    assert!(dark > 0);
}

/// `setLastDamageSource` is reached by a hit which did something, a partial one too.
#[test]
fn only_a_hit_which_does_something_is_remembered() {
    let kind = |name| DAMAGE_TYPE.registry.id(name).unwrap();
    let frightened = |game: &Game, cow| game.mobs().get(cow).unwrap().frightened();
    // Refused within the cooldown: the fright of the first goes on.
    let (mut game, _, cows) = herd(1);
    assert!(game.hurt_mob(cows[0], kind("minecraft:lava"), 4.0, None));
    assert!(!game.hurt_mob(cows[0], kind("minecraft:drown"), 1.0, None));
    assert!(frightened(&game, cows[0]));
    // Stronger within the cooldown: it takes the difference, and frightens.
    let (mut game, _, cows) = herd(1);
    assert!(game.hurt_mob(cows[0], kind("minecraft:drown"), 1.0, None));
    assert!(game.hurt_mob(cows[0], kind("minecraft:player_attack"), 5.0, None));
    assert!(frightened(&game, cows[0]));
}

/// What a creature sees in the hands of a player is what their inventory holds.
#[test]
fn creatures_see_what_a_player_holds() {
    let (mut game, player) = ready();
    run(&mut game, "summon cow 4 -60 4 {NoAI:1b}");
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.selected_slot = 3;
    let held = usize::from(playing.player.selected_slot);
    let inventory = playing.player.inventory_mut();
    inventory.slots[held] = Slot::Stack(Stack::plain(blazerod_data::Item::WHEAT, 1));
    inventory.slots[40] = Slot::Stack(Stack::plain(blazerod_data::Item::STICK, 1));
    let seen = game.followers();
    assert_eq!(
        seen[0].hands,
        [blazerod_data::Item::WHEAT, blazerod_data::Item::STICK]
    );
    assert!(!seen[0].crouching);
    // The sneak key tells, not the pose: a player who flies with it held stands.
    let playing = game.players.get_mut(&player).unwrap();
    playing.body.pose = blazerod_protocol::play::entity::Pose::Crouching;
    assert!(!game.followers()[0].crouching);
    let playing = game.players.get_mut(&player).unwrap();
    playing.body.pose = blazerod_protocol::play::entity::Pose::Standing;
    let shift = crate::entity_data::SHIFT;
    playing.body.data.set_flag(shift, true);
    assert!(game.followers()[0].crouching);
}

/// The hands of a player whose inventory was not touched since it was read are those of the file.
#[test]
fn the_hands_are_those_the_file_holds() {
    use blazerod_data::Item;
    let entry = |slot: i32, id: &str| {
        let mut data = Compound::new();
        if slot >= 0 {
            data.insert("Slot", Tag::Byte(slot as i8));
        }
        data.insert("id", Tag::String(id.into()));
        data.insert("count", Tag::Int(1));
        Tag::Compound(data)
    };
    let mut equipment = Compound::new();
    equipment.insert("offhand", entry(-1, "minecraft:stick"));
    let mut file = Compound::new();
    file.insert(
        "Inventory",
        Tag::List(vec![
            entry(2, "minecraft:apple"),
            entry(2, "minecraft:wheat"),
            entry(2, "minecraft:not_an_item"),
            entry(2, "minecraft:air"),
            entry(3, "minecraft:bread"),
        ]),
    );
    file.insert("equipment", Tag::Compound(equipment));
    let read = crate::inventory::Inventory::read(&file);
    let hands = crate::inventory::hands(&file, 2);
    assert_eq!(hands, [Item::WHEAT, Item::STICK]);
    for (slot, item) in [(2, hands[0]), (40, hands[1])] {
        assert!(matches!(&read.slots[slot], Slot::Stack(stack) if stack.kind.item == item));
    }
    assert_eq!(crate::inventory::hands(&file, 5)[0], Item::AIR);
}

/// From the wheat in their hand to the cow at their side.
#[test]
fn a_summoned_cow_comes_to_the_wheat_in_hand() {
    let (mut game, player, _) = facing("");
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.position[2] -= 6.0;
    let slot = playing.hand_slot(false);
    playing.player.inventory_mut().slots[slot] =
        Slot::Stack(Stack::plain(blazerod_data::Item::WHEAT, 1));
    for _ in 0..300 {
        game.tick();
        game.take_out(player);
    }
    let from = game.players[&player].player.position;
    let at = only(&game).position;
    let away = (at[0] - from[0]).hypot(at[2] - from[2]);
    assert!(away < 3.0, "{away}");
}
