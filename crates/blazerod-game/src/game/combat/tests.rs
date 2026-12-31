use blazerod_data::{Block, EntityType, MobEffect, ParticleType, SoundEvent};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::SwingKind;
use blazerod_protocol::play::serverbound::{PlayerActionKind, PlayerCommandAction};
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;

use super::*;

use crate::effect::Instance;
use crate::game::Input;
use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive, packets, world};
use crate::inventory::{Inventory, Slot};
use crate::mob::Mob;

mod charge;
mod mace;
mod shield;

/// Where the victim stands: east of the attacker.
const EAST: [f64; 3] = [2.0, FLOOR, 0.5];

/// An attacker at spawn who looks east and a victim in front of them, long enough for the charge.
fn duel() -> (Game, i32, i32) {
    let (mut game, attacker) = world(GameType::Survival, &[]);
    let victim = arrive(&mut game, GameType::Survival, 2);
    ticks(&mut game, 20);
    place(&mut game, attacker, SPAWN, -90.0);
    place(&mut game, victim, EAST, 0.0);
    packets(&mut game, attacker);
    packets(&mut game, victim);
    (game, attacker, victim)
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        advance(game, &[]);
    }
}

fn place(game: &mut Game, id: i32, position: [f64; 3], yaw: f32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = position;
    playing.player.yaw = yaw;
    playing.player.on_ground = true;
    playing.body.velocity = [0.0; 3];
}

fn attack(game: &mut Game, id: i32, target: i32) {
    game.input(id, Input::Attack(target)).unwrap();
}

fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

/// The victim whole again and ready to take a full hit.
fn heal(game: &mut Game, id: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.health = 20.0;
    playing.damage = Default::default();
}

/// A cow of the duel, standing at `at`.
fn cow(game: &mut Game, at: [f64; 3]) -> i32 {
    let before: Vec<i32> = game.mobs().iter().map(|mob| mob.id).collect();
    let [x, y, z] = at;
    // With a point, or the command would take the middle of the block.
    // Still: a cow which strolls could leave the reach of the hit.
    game.run_console(&format!("summon cow {x:?} {y:?} {z:?} {{NoAI:1b}}"), true);
    let new = game.mobs().iter().find(|mob| !before.contains(&mob.id));
    new.unwrap().id
}

fn velocity(game: &Game, cow: i32) -> [f64; 3] {
    game.mobs().get(cow).unwrap().body.velocity
}

/// Puts the stack which the file writes as `text` in the slot `slot`, then applies it.
fn give(game: &mut Game, id: i32, slot: usize, text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(mut entry), _) = snbt::parse_argument(&units, 0).unwrap() else {
        panic!("{text}");
    };
    entry.insert("Slot", Tag::Byte(0));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let read = Inventory::read(&file).slots[0].clone();
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[slot] = read;
    playing.body.equipment.touch();
    ticks(game, 3);
}

/// The attack fully charged, the victim whole, then one hit of the attacker.
fn charged_hit(game: &mut Game, attacker: i32, victim: i32) {
    ticks(game, 30);
    heal(game, victim);
    place(game, victim, EAST, 0.0);
    packets(game, attacker);
    packets(game, victim);
    attack(game, attacker, victim);
}

fn sounds(packets: &[Clientbound]) -> Vec<i32> {
    let event = |p: &Clientbound| match p {
        Clientbound::Sound(sound) => Some(sound.sound.registered().unwrap()),
        _ => None,
    };
    packets.iter().filter_map(event).collect()
}

fn id_of(sound: SoundEvent) -> i32 {
    sound.id().into()
}

/// The velocity the motion packet about `of` gives, to the thousandth: the wire rounds it.
fn motion(packets: &[Clientbound], of: i32) -> [f64; 3] {
    let motion = |p: &Clientbound| match p {
        Clientbound::SetEntityMotion(motion) if motion.entity_id.0 == of => {
            let moved = motion.movement;
            Some([moved.x, moved.y, moved.z].map(|c| (c * 1000.0).round() / 1000.0))
        }
        _ => None,
    };
    packets.iter().find_map(motion).expect("a motion")
}

/// The packets a hit sends, in order, by name.
fn order(packets: &[Clientbound]) -> Vec<&'static str> {
    let name = |p: &Clientbound| match p {
        Clientbound::DamageEvent(_) => Some("damage"),
        Clientbound::HurtAnimation(_) => Some("tilt"),
        Clientbound::SetEntityMotion(_) => Some("motion"),
        Clientbound::Sound(_) => Some("sound"),
        _ => None,
    };
    packets.iter().filter_map(name).collect()
}

#[test]
fn a_hit_hurts_knocks_back_and_is_heard() {
    let (mut game, attacker, victim) = duel();
    attack(&mut game, attacker, victim);
    assert_eq!(health(&game, victim), 19.0);
    // `player_attack` costs both a tenth.
    assert_eq!(game.players[&attacker].player.exhaustion, 0.1);
    assert_eq!(game.players[&victim].player.exhaustion, 0.1);
    let told = packets(&mut game, victim);
    assert_eq!(order(&told), ["damage", "tilt", "motion", "sound"]);
    let damage = told.iter().find_map(|p| match p {
        Clientbound::DamageEvent(event) => Some(event.clone()),
        _ => None,
    });
    let damage = damage.unwrap();
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert_eq!(damage.source_type.0, i32::from(kind));
    assert_eq!(
        (damage.source_cause.0, damage.source_direct.0),
        (attacker + 1, attacker + 1)
    );
    // Thrown east, off the ground; the hit came from the west, straight behind their back.
    assert_eq!(motion(&told, victim), [0.4, 0.4, 0.0]);
    let tilt = told.iter().find_map(|p| match p {
        Clientbound::HurtAnimation(tilt) => Some((tilt.entity_id.0, tilt.yaw)),
        _ => None,
    });
    assert_eq!(tilt, Some((victim, 180.0)));
    // Vanilla gives back to the server the velocity of before the hit.
    assert_eq!(game.players[&victim].body.velocity, [0.0; 3]);
    let strong = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_STRONG);
    assert_eq!(sounds(&told), [strong]);
    let hurt = id_of(SoundEvent::ENTITY_PLAYER_HURT);
    assert_eq!(sounds(&packets(&mut game, attacker)), [hurt, strong]);
    // Nothing more on the next tick.
    advance(&mut game, &[]);
    assert!(!order(&packets(&mut game, victim)).contains(&"motion"));
}

#[test]
fn the_charge_weighs_the_damage_and_the_sound() {
    // Ticks since the last attack, damage of a bare hand: 0.2 + 0.8 s², s = (t + 0.5) / 5.
    for (waited, damage) in [(0, 0.208), (2, 0.4), (4, 0.848), (5, 1.0)] {
        let (mut game, attacker, victim) = duel();
        attack(&mut game, attacker, victim);
        ticks(&mut game, waited);
        heal(&mut game, victim);
        packets(&mut game, attacker);
        attack(&mut game, attacker, victim);
        let lost = 20.0 - health(&game, victim);
        assert!((lost - damage).abs() < 1.0e-5, "{waited}: {lost}");
        // Above nine tenths the hit sounds strong.
        let strong = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_STRONG);
        let weak = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_WEAK);
        let wanted = if waited >= 5 { strong } else { weak };
        assert!(
            sounds(&packets(&mut game, attacker)).contains(&wanted),
            "{waited}"
        );
    }
}

#[test]
fn a_swing_a_drop_and_another_item_start_the_charge_over() {
    let drop = Input::Action {
        action: PlayerActionKind::DropItem,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    for input in [Input::Punch, drop, Input::HeldSlot(1)] {
        let (mut game, attacker, victim) = duel();
        give(&mut game, attacker, 1, r#"{id:"minecraft:stick",count:1}"#);
        ticks(&mut game, 20);
        let name = format!("{input:?}");
        game.input(attacker, input).unwrap();
        advance(&mut game, &[]);
        attack(&mut game, attacker, victim);
        assert!(
            health(&game, victim) > 19.5,
            "{name}: {}",
            health(&game, victim)
        );
    }
    // More of the same item does not.
    let (mut game, attacker, victim) = duel();
    give(&mut game, attacker, 0, r#"{id:"minecraft:stick",count:1}"#);
    ticks(&mut game, 20);
    give(&mut game, attacker, 0, r#"{id:"minecraft:stick",count:2}"#);
    attack(&mut game, attacker, victim);
    assert_eq!(health(&game, victim), 19.0);
}

#[test]
fn a_hit_within_the_cooldown_only_adds_what_is_stronger() {
    let (mut game, attacker, victim) = duel();
    attack(&mut game, attacker, victim);
    ticks(&mut game, 5);
    let before = health(&game, victim);
    packets(&mut game, attacker);
    packets(&mut game, victim);
    attack(&mut game, attacker, victim);
    assert_eq!(health(&game, victim), before);
    let told = packets(&mut game, victim);
    let none = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_NODAMAGE);
    assert_eq!((order(&told), sounds(&told)), (vec!["sound"], vec![none]));
    // A sword is stronger: the excess counts, without knockback nor damage event.
    give(
        &mut game,
        attacker,
        0,
        r#"{id:"minecraft:diamond_sword",count:1}"#,
    );
    ticks(&mut game, 9);
    game.players.get_mut(&victim).unwrap().damage.cooldown = 15;
    let before = health(&game, victim);
    packets(&mut game, victim);
    attack(&mut game, attacker, victim);
    assert!(health(&game, victim) < before - 1.0);
    assert_eq!(order(&packets(&mut game, victim)), ["sound"]);
}

#[test]
fn a_weapon_hits_by_its_attributes_and_wears() {
    let (mut game, attacker, victim) = duel();
    give(
        &mut game,
        attacker,
        0,
        r#"{id:"minecraft:diamond_sword",count:1}"#,
    );
    charged_hit(&mut game, attacker, victim);
    assert_eq!(health(&game, victim), 13.0);
    let wear = |game: &Game, id: i32, slot: usize| match &game.players[&id].player.inventory().slots
        [slot]
    {
        Slot::Stack(stack) => stack.durability().unwrap().0,
        _ => panic!("empty"),
    };
    assert_eq!(wear(&game, attacker, 0), 1);
    // A tool wears by two, what is no weapon not at all.
    give(
        &mut game,
        attacker,
        0,
        r#"{id:"minecraft:iron_pickaxe",count:1}"#,
    );
    charged_hit(&mut game, attacker, victim);
    assert_eq!(wear(&game, attacker, 0), 2);
    give(
        &mut game,
        attacker,
        0,
        r#"{id:"minecraft:fishing_rod",count:1}"#,
    );
    charged_hit(&mut game, attacker, victim);
    assert_eq!(wear(&game, attacker, 0), 0);
}

#[test]
fn armor_reduces_the_hit_and_wears() {
    let (mut game, attacker, victim) = duel();
    give(
        &mut game,
        attacker,
        0,
        r#"{id:"minecraft:diamond_sword",count:1}"#,
    );
    give(
        &mut game,
        victim,
        38,
        r#"{id:"minecraft:iron_chestplate",count:1}"#,
    );
    charged_hit(&mut game, attacker, victim);
    // 6 points of armor, no toughness: 7 loses 2 / 25 of 6 - 7 / 2.
    let left = 20.0 - 7.0 * (1.0 - 2.5_f32 / 25.0);
    assert!(
        (health(&game, victim) - left).abs() < 1.0e-4,
        "{}",
        health(&game, victim)
    );
    let slots = game.players[&victim].player.inventory().slots;
    let Slot::Stack(chest) = &slots[38] else {
        panic!("no chestplate");
    };
    assert_eq!(chest.durability().unwrap().0, 1);
}

#[test]
fn a_weapon_with_knockback_throws_along_the_eyes_of_the_attacker() {
    let (mut game, attacker, victim) = duel();
    let stick = concat!(
        r#"{id:"minecraft:stick",count:1,components:{"minecraft:attribute_modifiers":"#,
        r#"[{type:"minecraft:attack_knockback",id:"test:k",amount:2.0,operation:"add_value"}]}}"#
    );
    give(&mut game, attacker, 0, stick);
    ticks(&mut game, 30);
    place(&mut game, victim, EAST, 0.0);
    game.players.get_mut(&attacker).unwrap().body.velocity = [1.0, 0.5, 1.0];
    packets(&mut game, victim);
    attack(&mut game, attacker, victim);
    // 0.4 away, halved, then half of the attribute toward where the attacker looks.
    let told = packets(&mut game, victim);
    assert_eq!(motion(&told, victim), [1.2, 0.4, 0.0]);
    // The attacker is slowed, not in height.
    assert_eq!(game.players[&attacker].body.velocity, [0.6, 0.5, 0.6]);
}

#[test]
fn knockback_resistance_and_the_air_change_the_throw() {
    let (mut game, attacker, victim) = duel();
    let ring = concat!(
        r#"{id:"minecraft:stick",count:1,components:{"minecraft:attribute_modifiers":"#,
        r#"[{type:"minecraft:knockback_resistance",id:"test:r",amount:0.5,operation:"add_value"}]}}"#
    );
    give(&mut game, victim, 0, ring);
    charged_hit(&mut game, attacker, victim);
    let told = packets(&mut game, victim);
    assert_eq!(motion(&told, victim), [0.2, 0.2, 0.0]);
    // In the air the height is kept.
    ticks(&mut game, 30);
    heal(&mut game, victim);
    place(&mut game, victim, EAST, 0.0);
    let playing = game.players.get_mut(&victim).unwrap();
    playing.player.on_ground = false;
    playing.body.velocity = [0.0, -0.3, 0.0];
    packets(&mut game, victim);
    attack(&mut game, attacker, victim);
    let told = packets(&mut game, victim);
    assert_eq!(motion(&told, victim), [0.2, -0.3, 0.0]);
}

#[test]
fn the_reach_is_that_of_the_attribute_with_three_blocks_of_leeway() {
    // The box of the victim starts 0.3 before their middle.
    for (mode, x, hit) in [
        (GameType::Survival, 6.79, true),
        (GameType::Survival, 6.81, false),
        (GameType::Creative, 8.79, true),
        (GameType::Creative, 8.81, false),
    ] {
        let (mut game, attacker, victim) = duel();
        game.players.get_mut(&attacker).unwrap().player.game_mode = mode;
        place(&mut game, victim, [x, FLOOR, 0.5], 0.0);
        attack(&mut game, attacker, victim);
        assert_eq!(health(&game, victim) < 20.0, hit, "{mode:?} {x}");
    }
    // A weapon with its own range: at least 2 blocks, with its margin.
    let range = concat!(
        r#"{id:"minecraft:stick",count:1,components:{"minecraft:attack_range":"#,
        r#"{min_reach:4.0,max_reach:4.5,hitbox_margin:0.5}}}"#
    );
    for (x, hit) in [
        (1.29, false),
        (1.31, true),
        (8.79 - 0.5, true),
        (8.81 + 0.5, false),
    ] {
        let (mut game, attacker, victim) = duel();
        give(&mut game, attacker, 0, range);
        ticks(&mut game, 30);
        place(&mut game, victim, [x, FLOOR, 0.5], 0.0);
        attack(&mut game, attacker, victim);
        assert_eq!(health(&game, victim) < 20.0, hit, "{x}");
    }
}

/// What a case changes, of the game, the attacker and the victim.
type Set = fn(&mut Game, i32, i32);

#[test]
fn who_cannot_attack_or_be_hit_is_left_alone() {
    let cases: [(&str, Set); 6] = [
        ("spectator attacker", |game, attacker, _| {
            game.players.get_mut(&attacker).unwrap().player.game_mode = GameType::Spectator;
        }),
        ("loading attacker", |game, attacker, _| {
            game.players.get_mut(&attacker).unwrap().loading = 5;
        }),
        ("invulnerable victim", |game, _, victim| {
            game.players
                .get_mut(&victim)
                .unwrap()
                .player
                .abilities
                .invulnerable = true;
        }),
        ("loading victim", |game, _, victim| {
            game.players.get_mut(&victim).unwrap().loading = 5;
        }),
        ("no pvp", |game, _, _| {
            let mut rules = game.game_rules.values;
            rules.pvp = false;
            game.set_game_rules(rules);
        }),
        ("outside the border", |game, _, _| {
            game.border.resize(2.0);
        }),
    ];
    for (name, set) in cases {
        let (mut game, attacker, victim) = duel();
        set(&mut game, attacker, victim);
        attack(&mut game, attacker, victim);
        assert_eq!(health(&game, victim), 20.0, "{name}");
        assert_eq!(game.players[&victim].body.velocity, [0.0; 3], "{name}");
        assert!(game.take_expelled().is_empty(), "{name}");
    }
    // Numbers which name nothing.
    let (mut game, attacker, victim) = duel();
    for target in [-1, victim + 1000, i32::MAX, i32::MIN] {
        attack(&mut game, attacker, target);
    }
    assert!(game.take_expelled().is_empty());
    assert_eq!(health(&game, victim), 20.0);
}

#[test]
fn hitting_oneself_is_refused() {
    let (mut game, attacker, _) = duel();
    attack(&mut game, attacker, attacker);
    attack(&mut game, attacker, attacker);
    assert_eq!(health(&game, attacker), 20.0);
    // Said once, however many follow.
    assert_eq!(game.take_expelled(), [(attacker, INVALID_TARGET)]);
}

#[test]
fn a_weapon_which_waits_for_its_charge_or_stabs_does_nothing() {
    let slow = r#"{id:"minecraft:stick",count:1,components:{"minecraft:minimum_attack_charge":1.0,"minecraft:attribute_modifiers":[{type:"minecraft:attack_speed",id:"test:s",amount:-3.0,operation:"add_value"}]}}"#;
    let (mut game, attacker, victim) = duel();
    give(&mut game, attacker, 0, slow);
    // A delay of 20 ticks, and the server allows five more: 14 do, 13 do not.
    for (waited, hit) in [(14, false), (15, true)] {
        game.players.get_mut(&attacker).unwrap().charge.ticks = waited;
        heal(&mut game, victim);
        attack(&mut game, attacker, victim);
        assert_eq!(health(&game, victim) < 20.0, hit, "{waited}");
    }
    give(
        &mut game,
        attacker,
        0,
        r#"{id:"minecraft:iron_spear",count:1}"#,
    );
    charged_hit(&mut game, attacker, victim);
    assert_eq!(health(&game, victim), 20.0);
    assert_eq!(order(&packets(&mut game, attacker)), Vec::<&str>::new());
}

/// The message of the death screen of `id`, as a tree.
fn died(game: &mut Game, id: i32) -> Compound {
    let told = packets(game, id);
    let message = told.iter().find_map(|p| match p {
        Clientbound::PlayerCombatKill(kill) => Some(kill.message.0.to_vec()),
        _ => None,
    });
    let message = message.expect("a death");
    match blazerod_nbt::read_network(&message, u64::MAX) {
        Ok((Some(Tag::Compound(message)), _)) => message,
        other => panic!("{other:?}"),
    }
}

fn key(message: &Compound) -> String {
    match message.get("translate") {
        Some(Tag::String(key)) => key.to_string_lossy(),
        other => panic!("{other:?}"),
    }
}

fn argument(message: &Compound, at: usize) -> String {
    let Some(Tag::List(arguments)) = message.get("with") else {
        panic!("{message:?}");
    };
    Text::from_nbt(&arguments[at]).0.unwrap().plain()
}

#[test]
fn a_death_names_the_killer_and_the_named_weapon() {
    for (item, expected) in [
        (
            r#"{id:"minecraft:diamond_sword",count:1}"#,
            "death.attack.player",
        ),
        (
            r#"{id:"minecraft:diamond_sword",count:1,components:{"minecraft:custom_name":"Bane"}}"#,
            "death.attack.player.item",
        ),
    ] {
        let (mut game, attacker, victim) = duel();
        give(&mut game, attacker, 0, item);
        ticks(&mut game, 30);
        game.players.get_mut(&victim).unwrap().player.health = 1.0;
        packets(&mut game, victim);
        attack(&mut game, attacker, victim);
        let message = died(&mut game, victim);
        assert_eq!(key(&message), expected);
        assert_eq!(
            (argument(&message, 0), argument(&message, 1)),
            ("p2".into(), "p1".into())
        );
        if expected.ends_with(".item") {
            assert!(argument(&message, 2).contains("Bane"));
        }
    }
}

#[test]
fn who_hurt_last_is_credited_for_a_hundred_ticks() {
    for (waited, expected) in [(99, "death.attack.lava.player"), (102, "death.attack.lava")] {
        let (mut game, attacker, victim) = duel();
        attack(&mut game, attacker, victim);
        ticks(&mut game, waited);
        packets(&mut game, victim);
        assert!(game.hurt(victim, "minecraft:lava", 100.0));
        assert_eq!(key(&died(&mut game, victim)), expected, "{waited}");
    }
}

#[test]
fn a_fall_after_a_hit_names_who_pushed() {
    let (mut game, attacker, victim) = duel();
    attack(&mut game, attacker, victim);
    let playing = game.players.get_mut(&victim).unwrap();
    playing.damage.cooldown = 0;
    playing.damage.landing = Some(crate::game::damage::Landing {
        distance: 40.0,
        on: blazerod_data::Block::STONE.default_state(),
        climbed: None,
    });
    packets(&mut game, victim);
    game.land(victim);
    let message = died(&mut game, victim);
    assert_eq!(key(&message), "death.fell.assist");
    assert_eq!(argument(&message, 1), "p1");
}

const SWORD: &str = r#"{id:"minecraft:diamond_sword",count:1}"#;

/// The player `id`, above the ground after a fall of one block.
fn falling(game: &mut Game, id: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.on_ground = false;
    playing.player.fall_distance = 1.0;
}

fn flashes(packets: &[Clientbound]) -> Vec<(i32, u8)> {
    let flash = |p: &Clientbound| match p {
        Clientbound::Animate(animate) => Some((animate.entity_id.0, animate.action)),
        _ => None,
    };
    packets.iter().filter_map(flash).collect()
}

/// The particles: their kind, their number and where.
fn particles(packets: &[Clientbound]) -> Vec<(u16, i32, [f64; 3])> {
    let shown = |p: &Clientbound| match p {
        Clientbound::LevelParticles(shown) => Some((
            shown.particle.kind as u16,
            shown.count.0,
            [shown.x, shown.y, shown.z],
        )),
        _ => None,
    };
    packets.iter().filter_map(shown).collect()
}

#[test]
fn a_hit_while_falling_is_critical() {
    let (mut game, attacker, victim) = duel();
    falling(&mut game, attacker);
    attack(&mut game, attacker, victim);
    assert_eq!(health(&game, victim), 18.5);
    let told = packets(&mut game, victim);
    let crit = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_CRIT);
    assert_eq!(sounds(&told), [crit]);
    assert_eq!(flashes(&packets(&mut game, attacker)), [(victim, 1)]);
    // Who does not see the attacker sees no flash, the one hit included.
    assert_eq!(flashes(&told), []);
}

#[test]
fn what_keeps_a_fall_from_a_critical_hit() {
    type Set = fn(&mut Playing);
    let cases: [(&str, Set); 5] = [
        ("ground", |playing| playing.player.on_ground = true),
        ("rising", |playing| playing.player.fall_distance = 0.0),
        ("water", |playing| playing.body.wet.water = true),
        ("blindness", |playing| {
            let blind = Instance::new(100, 0);
            playing.player.effects.add(MobEffect::BLINDNESS, blind);
        }),
        ("charge", |playing| playing.charge.reset()),
    ];
    for (name, set) in cases {
        let (mut game, attacker, victim) = duel();
        falling(&mut game, attacker);
        set(game.players.get_mut(&attacker).unwrap());
        packets(&mut game, victim);
        attack(&mut game, attacker, victim);
        let crit = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_CRIT);
        let told = packets(&mut game, victim);
        assert!(!sounds(&told).contains(&crit), "{name}");
        assert!(health(&game, victim) < 20.0, "{name}");
    }
}

#[test]
fn a_hit_of_a_sprinting_player_throws_further_and_ends_the_sprint() {
    let (mut game, attacker, victim) = duel();
    let sprint = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(attacker, sprint).unwrap();
    game.players.get_mut(&attacker).unwrap().body.velocity = [1.0, 0.0, 0.5];
    // A sprinting player falls without a critical hit.
    falling(&mut game, attacker);
    packets(&mut game, victim);
    attack(&mut game, attacker, victim);
    assert_eq!(health(&game, victim), 19.0);
    let told = packets(&mut game, victim);
    assert_eq!(motion(&told, victim), [0.7, 0.4, 0.0]);
    let knockback = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_KNOCKBACK);
    let strong = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_STRONG);
    assert_eq!(sounds(&told), [knockback, strong]);
    let playing = &game.players[&attacker];
    assert_eq!(playing.body.velocity, [0.6, 0.0, 0.3]);
    assert!(!playing.body.data.flag(SPRINT));
}

/// The attacker, the victim, and others where `at` says.
fn crowd(at: &[[f64; 3]], weapon: &str) -> (Game, i32, i32, Vec<i32>) {
    let (mut game, attacker, victim) = duel();
    let others: Vec<i32> = (0..at.len())
        .map(|nth| arrive(&mut game, GameType::Survival, 3 + nth as u128))
        .collect();
    give(&mut game, attacker, 0, weapon);
    ticks(&mut game, 30);
    for (&other, &at) in others.iter().zip(at) {
        place(&mut game, other, at, 0.0);
    }
    (game, attacker, victim, others)
}

/// Next to the victim and in reach of a sweep.
const BESIDE: [f64; 3] = [2.0, FLOOR, 1.5];

#[test]
fn a_sword_sweeps_those_next_to_the_target() {
    // Beside the victim; too far from its box; too far from the attacker.
    let at = [BESIDE, [2.0, FLOOR, 3.0], [3.5, FLOOR, 0.5]];
    let (mut game, attacker, victim, others) = crowd(&at, SWORD);
    packets(&mut game, attacker);
    attack(&mut game, attacker, victim);
    assert_eq!(health(&game, victim), 13.0);
    let left: Vec<f32> = others.iter().map(|&other| health(&game, other)).collect();
    assert_eq!(left, [19.0, 20.0, 20.0]);
    // Away from the attacker, then where they look: east.
    assert!(game.players[&others[0]].body.velocity[0] > 0.4);
    let told = packets(&mut game, attacker);
    let sweep = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_SWEEP);
    let strong = id_of(SoundEvent::ENTITY_PLAYER_ATTACK_STRONG);
    assert!(sounds(&told).contains(&sweep));
    assert!(!sounds(&told).contains(&strong));
    let arc = (ParticleType::SWEEP_ATTACK.id(), 0, [1.5, FLOOR + 0.9, 0.5]);
    let hearts = [2.0, FLOOR + 0.9, 0.5];
    let hearts = (ParticleType::DAMAGE_INDICATOR.id(), 3, hearts);
    let shown = particles(&told);
    assert_eq!(shown.len(), 2, "{shown:?}");
    for (shown, wanted) in shown.iter().zip([arc, hearts]) {
        assert_eq!((shown.0, shown.1), (wanted.0, wanted.1));
        let off: f64 = (0..3).map(|a| (shown.2[a] - wanted.2[a]).abs()).sum();
        assert!(off < 1.0e-6, "{:?}", shown.2);
    }
}

#[test]
fn the_sweep_grows_with_its_attribute() {
    let ratio = r#"{id:"minecraft:diamond_sword",count:1,components:{"minecraft:attribute_modifiers":[{type:"minecraft:sweeping_damage_ratio",id:"a:b",amount:0.5d,operation:"add_value",slot:"mainhand"}]}}"#;
    let (mut game, attacker, victim, others) = crowd(&[BESIDE], ratio);
    attack(&mut game, attacker, victim);
    // One, plus half of the damage of the hit, which the component left bare.
    assert_eq!(health(&game, victim), 19.0);
    assert_eq!(health(&game, others[0]), 18.5);
}

#[test]
fn what_keeps_a_sword_from_sweeping() {
    type Set = fn(&mut Playing);
    let cases: [(&str, bool, Set); 5] = [
        ("slow", true, |playing| {
            playing.known_movement = [0.2, 1.0, 0.0]
        }),
        ("fast", false, |playing| {
            playing.known_movement = [0.2, 0.0, 0.2]
        }),
        ("air", false, |playing| playing.player.on_ground = false),
        ("charge", false, |playing| playing.charge.reset()),
        ("sprint", false, |playing| {
            playing.body.data.set_flag(SPRINT, true);
        }),
    ];
    for (name, sweeps, set) in cases {
        let (mut game, attacker, victim, others) = crowd(&[BESIDE], SWORD);
        set(game.players.get_mut(&attacker).unwrap());
        attack(&mut game, attacker, victim);
        assert!(health(&game, victim) < 20.0, "{name}");
        assert_eq!(health(&game, others[0]) < 20.0, sweeps, "{name}");
    }
    // An axe is no sword.
    let axe = r#"{id:"minecraft:diamond_axe",count:1}"#;
    let (mut game, attacker, victim, others) = crowd(&[BESIDE], axe);
    attack(&mut game, attacker, victim);
    assert!(health(&game, victim) < 20.0);
    assert_eq!(health(&game, others[0]), 20.0);
}

#[test]
fn the_known_movement_is_that_of_the_latest_tick() {
    let (mut game, attacker, _) = duel();
    let step = Input::Move {
        position: Some([SPAWN[0] + 0.1, SPAWN[1], SPAWN[2]]),
        rotation: None,
        on_ground: true,
    };
    game.input(attacker, Input::TickEnd).unwrap();
    game.input(attacker, step).unwrap();
    game.input(attacker, Input::TickEnd).unwrap();
    let moved = game.players[&attacker].known_movement;
    assert!((moved[0] - 0.1).abs() < 1.0e-9, "{moved:?}");
    game.input(attacker, Input::TickEnd).unwrap();
    assert_eq!(game.players[&attacker].known_movement, [0.0; 3]);
}

const SPEAR: &str = r#"{id:"minecraft:iron_spear",count:1}"#;

fn jab(game: &mut Game, id: i32) {
    let stab = Input::Action {
        action: PlayerActionKind::Stab,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, stab).unwrap();
    advance(game, &[]);
}

/// The swings the packets show: who, how and for how long.
fn swings(packets: &[Clientbound]) -> Vec<(i32, SwingKind, i32)> {
    let swing = |p: &Clientbound| match p {
        Clientbound::SwingAnimation(swing) => {
            Some((swing.entity_id.0, swing.kind, swing.duration.0))
        }
        _ => None,
    };
    packets.iter().filter_map(swing).collect()
}

/// A player with a spear and two others in line, farther than a bare hand reaches. The one who
/// jabs is the second to join: the first one sees them.
fn spear_line() -> (Game, i32, i32, i32) {
    let (mut game, near, jabber) = duel();
    let far = arrive(&mut game, GameType::Survival, 3);
    give(&mut game, jabber, 0, SPEAR);
    ticks(&mut game, 30);
    place(&mut game, jabber, SPAWN, -90.0);
    place(&mut game, near, [3.5, FLOOR, 0.5], 0.0);
    place(&mut game, far, [4.5, FLOOR, 0.5], 0.0);
    packets(&mut game, jabber);
    packets(&mut game, near);
    (game, jabber, near, far)
}

#[test]
fn a_spear_jabs_through_everyone_in_line() {
    let (mut game, attacker, near, far) = spear_line();
    jab(&mut game, attacker);
    let lost = [health(&game, near), health(&game, far)];
    assert!(lost.iter().all(|&left| left < 18.0), "{lost:?}");
    let told = packets(&mut game, near);
    assert_eq!(swings(&told), [(attacker, SwingKind::Stab, 19)]);
    let use_sound = id_of(SoundEvent::ITEM_SPEAR_ATTACK);
    let hit_sound = id_of(SoundEvent::ITEM_SPEAR_HIT);
    let heard = sounds(&told);
    assert!(heard.contains(&hit_sound) && heard.contains(&use_sound));
    // The client of the attacker has played the jab itself.
    let told = packets(&mut game, attacker);
    assert!(swings(&told).is_empty());
    let heard = sounds(&told);
    assert!(heard.contains(&hit_sound) && !heard.contains(&use_sound));
    // Each hit costs, the spear wears by both, and the charge starts over.
    assert_eq!(game.players[&attacker].player.exhaustion, 0.2);
    assert_eq!(game.players[&attacker].charge.ticks, 1);
    match &game.players[&attacker].player.inventory().slots[0] {
        Slot::Stack(stack) => assert_eq!(stack.durability().unwrap().0, 2),
        _ => panic!("empty"),
    }
}

#[test]
fn a_jab_stops_at_its_range_and_at_what_it_cannot_reach() {
    // Nearer than two blocks, beyond four and a half, beside the line.
    for at in [[1.6, FLOOR, 0.5], [6.0, FLOOR, 0.5], [3.5, FLOOR, 1.5]] {
        let (mut game, attacker, near, far) = spear_line();
        place(&mut game, near, at, 0.0);
        place(&mut game, far, at, 0.0);
        jab(&mut game, attacker);
        assert_eq!(health(&game, near), 20.0, "{at:?}");
    }
    // Looking away.
    let (mut game, attacker, near, _) = spear_line();
    game.players.get_mut(&attacker).unwrap().player.yaw = 90.0;
    jab(&mut game, attacker);
    assert_eq!(health(&game, near), 20.0);
    // Within the margin of the box.
    let (mut game, attacker, near, _) = spear_line();
    place(&mut game, near, [3.5, FLOOR, 0.9], 0.0);
    jab(&mut game, attacker);
    assert!(health(&game, near) < 20.0);
    // Forward movement lengthens the reach.
    let (mut game, attacker, near, _) = spear_line();
    place(&mut game, near, [6.0, FLOOR, 0.5], 0.0);
    game.players.get_mut(&attacker).unwrap().known_movement = [1.0, 0.0, 0.0];
    jab(&mut game, attacker);
    assert!(health(&game, near) < 20.0);
}

#[test]
fn a_wall_stops_a_jab() {
    let (mut game, attacker, near, _) = spear_line();
    for y in [FLOOR as i32, FLOOR as i32 + 1] {
        let chunk = ChunkPos { x: 0, z: 0 };
        game.set_block(chunk, (2, y, 0), Block::STONE.default_state());
    }
    jab(&mut game, attacker);
    assert_eq!(health(&game, near), 20.0);
}

#[test]
fn a_jab_needs_a_charged_spear_and_pvp() {
    let (mut game, attacker, near, _) = spear_line();
    game.players.get_mut(&attacker).unwrap().charge.reset();
    jab(&mut game, attacker);
    assert_eq!(health(&game, near), 20.0);
    let (mut game, attacker, near, _) = spear_line();
    game.game_rules.values.pvp = false;
    jab(&mut game, attacker);
    assert_eq!(health(&game, near), 20.0);
    // Anything else does not jab.
    let (mut game, attacker, victim) = duel();
    give(&mut game, attacker, 0, SWORD);
    ticks(&mut game, 30);
    jab(&mut game, attacker);
    assert_eq!(health(&game, victim), 20.0);
}

#[test]
fn a_punch_swings_as_its_item_says() {
    let cases = [
        (SPEAR, SwingKind::Stab, 19),
        (SWORD, SwingKind::Whack, 6),
        (
            r#"{id:"minecraft:stick",count:1,components:{"minecraft:attack_animation":{type:"none",duration:40}}}"#,
            SwingKind::None,
            40,
        ),
    ];
    for (item, kind, duration) in cases {
        // The first to join sees the second.
        let (mut game, watcher, puncher) = duel();
        give(&mut game, puncher, 0, item);
        ticks(&mut game, 30);
        packets(&mut game, watcher);
        game.input(puncher, Input::Punch).unwrap();
        advance(&mut game, &[]);
        let told = packets(&mut game, watcher);
        assert_eq!(swings(&told), [(puncher, kind, duration)], "{item}");
        // No other swing for half of its duration.
        ticks(&mut game, duration as usize / 2 - 2);
        packets(&mut game, watcher);
        game.input(puncher, Input::Punch).unwrap();
        advance(&mut game, &[]);
        assert!(swings(&packets(&mut game, watcher)).is_empty(), "{item}");
    }
}

#[test]
fn the_knockback_of_a_hit_is_the_32_bit_one_of_vanilla() {
    let (mut game, _, victim) = duel();
    let west = [EAST[0] - 1.0, FLOOR, EAST[2]];
    game.default_knockback(victim, Some(west), false);
    let thrown = game.players[&victim].body.velocity;
    // Sideways as widened, upward held by a 64 bit bound.
    assert_eq!(thrown, [f64::from(0.4_f32), 0.4, 0.0]);
}

#[test]
fn the_flash_of_a_critical_hit_goes_to_those_who_see_the_attacker() {
    // The first to join sees the second, who does not see them.
    let (mut game, watcher, puncher) = duel();
    place(&mut game, puncher, SPAWN, -90.0);
    place(&mut game, watcher, EAST, 0.0);
    falling(&mut game, puncher);
    packets(&mut game, watcher);
    packets(&mut game, puncher);
    attack(&mut game, puncher, watcher);
    assert_eq!(flashes(&packets(&mut game, watcher)), [(watcher, 1)]);
    assert_eq!(flashes(&packets(&mut game, puncher)), [(watcher, 1)]);
}

/// An iron spear with `component` written over its own, as a player file may keep it.
fn spear_with(component: &str) -> String {
    format!("{{id:\"minecraft:iron_spear\",count:1,components:{{{component}}}}}")
}

#[test]
fn a_stored_reach_out_of_range_leaves_that_of_the_item() {
    for value in ["1.0e30f", "1.0e7f", "65.0f", "-1.0f", "\"far\""] {
        let (mut game, attacker, near, _) = spear_line();
        place(&mut game, near, [6.0, FLOOR, 0.5], 0.0);
        let range = format!("\"minecraft:attack_range\":{{max_reach:{value}}}");
        give(&mut game, attacker, 0, &spear_with(&range));
        ticks(&mut game, 30);
        jab(&mut game, attacker);
        // Four blocks and a half, as any iron spear.
        assert_eq!(health(&game, near), 20.0, "{value}");
        place(&mut game, near, [3.5, FLOOR, 0.5], 0.0);
        ticks(&mut game, 30);
        jab(&mut game, attacker);
        assert!(health(&game, near) < 20.0, "{value}");
    }
}

#[test]
fn numbers_which_are_not_numbers_are_not_kept() {
    let item = blazerod_data::Item::from_name("minecraft:iron_spear").unwrap();
    let own = item.defaults().attack_range;
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut range = Compound::new();
        range.insert("max_reach", Tag::Float(value));
        let mut components = Compound::new();
        components.insert("minecraft:attack_range", Tag::Compound(range));
        components.insert("minecraft:minimum_attack_charge", Tag::Float(value));
        let mut raw = Compound::new();
        raw.insert("components", Tag::Compound(components));
        let stack = crate::inventory::Stack::new(item, 1, raw);
        assert_eq!(attack_range(&stack), own, "{value}");
        assert_eq!(minimum_charge(&stack), 1.0, "{value}");
    }
}

#[test]
fn the_longest_swing_does_not_overflow_under_mining_fatigue() {
    let (mut game, attacker, _) = duel();
    let fatigue = Instance {
        duration: 600,
        amplifier: 4,
        ambient: false,
        visible: true,
        show_icon: true,
        hidden: None,
    };
    let playing = game.players.get_mut(&attacker).unwrap();
    playing
        .player
        .effects
        .add(MobEffect::MINING_FATIGUE, fatigue);
    let animation = "\"minecraft:attack_animation\":{duration:2147483647}";
    give(&mut game, attacker, 0, &spear_with(animation));
    game.input(attacker, Input::Punch).unwrap();
    ticks(&mut game, 3);
}

#[test]
fn a_target_nearer_than_the_range_is_not_met_through_the_margin() {
    // The range starts at 2.5; the box of the near one ends at 2.4375, its margin past it.
    let range = "\"minecraft:attack_range\":{min_reach:2.0f,max_reach:4.5f,hitbox_margin:0.125f}";
    for (x, hit) in [(2.1375, false), (2.25, true)] {
        let (mut game, attacker, near, far) = spear_line();
        give(&mut game, attacker, 0, &spear_with(range));
        ticks(&mut game, 30);
        place(&mut game, near, [x, FLOOR, 0.5], 0.0);
        place(&mut game, far, [x, FLOOR, 5.5], 0.0);
        jab(&mut game, attacker);
        assert_eq!(health(&game, near) < 20.0, hit, "{x}");
    }
}

#[test]
fn a_jab_spares_the_invulnerable() {
    let (mut game, attacker, near, _) = spear_line();
    game.players.get_mut(&near).unwrap().player.invulnerable = true;
    jab(&mut game, attacker);
    assert_eq!(game.players[&near].body.velocity[0], 0.0, "not pushed");
    match &game.players[&attacker].player.inventory().slots[0] {
        // Worn by the far one alone.
        Slot::Stack(stack) => assert_eq!(stack.durability().unwrap().0, 1),
        _ => panic!("empty"),
    }
}

#[test]
fn a_spear_which_breaks_on_one_hits_the_next_as_a_bare_hand() {
    let (mut game, attacker, near, far) = spear_line();
    give(
        &mut game,
        attacker,
        0,
        &spear_with("\"minecraft:damage\":249"),
    );
    ticks(&mut game, 30);
    packets(&mut game, near);
    jab(&mut game, attacker);
    let slot = &game.players[&attacker].player.inventory().slots[0];
    assert!(matches!(slot, Slot::Empty), "{slot:?}");
    let kind = |name| {
        i32::from(
            blazerod_data::synced::DAMAGE_TYPE
                .registry
                .id(name)
                .unwrap(),
        )
    };
    let events: Vec<(i32, i32)> = packets(&mut game, near)
        .iter()
        .filter_map(|p| match p {
            Clientbound::DamageEvent(e) => Some((e.entity_id.0, e.source_type.0)),
            _ => None,
        })
        .collect();
    assert_eq!(
        events,
        [
            (near, kind("minecraft:spear")),
            (far, kind("minecraft:player_attack"))
        ]
    );
}

#[test]
fn a_stored_wear_under_zero_leaves_that_of_the_item() {
    let item = blazerod_data::Item::from_name("minecraft:iron_sword").unwrap();
    let mut weapon = Compound::new();
    weapon.insert("item_damage_per_attack", Tag::Int(-5));
    let mut components = Compound::new();
    components.insert("minecraft:weapon", Tag::Compound(weapon));
    let mut raw = Compound::new();
    raw.insert("components", Tag::Compound(components));
    let stack = crate::inventory::Stack::new(item, 1, raw);
    assert_eq!(weapon_damage(&stack), Some(1));
}

/// A sword of `item` with `levels` of enchantments.
fn blade(item: &str, levels: &str) -> String {
    let components = format!("{{\"minecraft:enchantments\":{{{levels}}}}}");
    format!("{{id:\"minecraft:{item}\",count:1,components:{components}}}")
}

/// What one full blow with `stack` takes from the other player.
fn blow_of(stack: &str) -> f32 {
    let (mut game, attacker, victim) = duel();
    give(&mut game, attacker, 0, stack);
    charged_hit(&mut game, attacker, victim);
    20.0 - health(&game, victim)
}

/// Sharpness adds 0.5 a level and 0.5, outside the critical multiplier, weighed by the charge.
#[test]
fn sharpness_adds_to_a_blow_and_shows_its_stars() {
    let plain = blow_of(&blade("iron_sword", ""));
    let sharp = blow_of(&blade("iron_sword", "\"minecraft:sharpness\":3"));
    assert_eq!((plain, sharp), (6.0, 8.0));
    // Smite and Impaling are not for a player.
    let holy = "\"minecraft:smite\":5,\"minecraft:impaling\":5";
    assert_eq!(blow_of(&blade("iron_sword", holy)), 6.0);

    for (levels, stars) in [("", false), ("\"minecraft:sharpness\":1", true)] {
        let (mut game, attacker, victim) = duel();
        give(&mut game, attacker, 0, &blade("iron_sword", levels));
        charged_hit(&mut game, attacker, victim);
        let shown = packets(&mut game, attacker).into_iter().any(|packet| {
            matches!(packet, Clientbound::Animate(animate) if animate.action == MAGIC_CRITICAL_HIT)
        });
        assert_eq!(shown, stars, "{levels}");
    }

    // At once after a blow, the charge weighs it: it is not the whole 2.
    let (mut game, attacker, victim) = duel();
    let sword = blade("iron_sword", "\"minecraft:sharpness\":3");
    give(&mut game, attacker, 0, &sword);
    charged_hit(&mut game, attacker, victim);
    ticks(&mut game, 1);
    heal(&mut game, victim);
    attack(&mut game, attacker, victim);
    let weak = 20.0 - health(&game, victim);
    assert!(weak < 2.0, "{weak}");
}

#[test]
fn knockback_and_fire_aspect_act_on_who_is_struck() {
    let throw = |levels: &str| {
        let (mut game, attacker, victim) = duel();
        give(&mut game, attacker, 0, &blade("iron_sword", levels));
        charged_hit(&mut game, attacker, victim);
        let told = packets(&mut game, victim);
        (
            motion(&told, victim)[0],
            game.players[&victim].player.fire_ticks,
        )
    };
    let (plain, unlit) = throw("");
    let (thrown, _) = throw("\"minecraft:knockback\":2");
    assert!(thrown - plain > 0.5, "{thrown} {plain}");
    assert!(unlit <= 0, "{unlit}");
    // Four seconds a level.
    let (_, lit) = throw("\"minecraft:fire_aspect\":2");
    assert_eq!(lit, 160);
}

/// A cow swept takes 1 plus the share of Sweeping Edge of the blow, its own Sharpness and fire.
#[test]
fn a_sweep_is_enchanted_too() {
    let swept = |levels: &str| {
        let (mut game, attacker, victim) = duel();
        give(&mut game, attacker, 0, &blade("iron_sword", levels));
        ticks(&mut game, 30);
        let beside = [EAST[0], EAST[1], EAST[2] + 0.8];
        let cow = cow(&mut game, beside);
        let whole = game.mobs().get(cow).unwrap().health;
        charged_hit(&mut game, attacker, victim);
        let cow = game.mobs().get(cow).unwrap();
        (whole - cow.health, cow.fire)
    };
    assert_eq!(swept("").0, 1.0);
    // Three fourths of 6, then 1.
    assert_eq!(swept("\"minecraft:sweeping_edge\":3").0, 5.5);
    let (taken, fire) = swept("\"minecraft:sharpness\":1,\"minecraft:fire_aspect\":1");
    assert_eq!(taken, 2.0);
    assert!(fire > 0, "{fire}");
}

/// Smite is for the undead alone, and Density for each block fallen.
#[test]
fn what_smite_and_density_add() {
    let weapon = |levels: &str| {
        let (mut game, attacker, _) = duel();
        give(&mut game, attacker, 0, &blade("mace", levels));
        match game.players[&attacker].player.inventory().slots[0].clone() {
            Slot::Stack(stack) => stack,
            _ => panic!("no weapon"),
        }
    };
    let smite = weapon("\"minecraft:smite\":2,\"minecraft:density\":4");
    let on = |kind| {
        let by = EntityType::PLAYER;
        enchanted::enchanted(Some(&smite), enchanted::DAMAGE, Some(kind), by, 1.0)
    };
    assert_eq!((on(EntityType::ZOMBIE), on(EntityType::COW)), (6.0, 1.0));
    let by = EntityType::PLAYER;
    let per_block = enchanted::enchanted(Some(&smite), enchanted::SMASH_PER_BLOCK, None, by, 0.0);
    assert_eq!(per_block, 2.0);
}

/// `Mob.doHurtTarget`: a zombie with an enchanted sword.
#[test]
fn a_creature_strikes_with_the_enchantments_of_its_weapon() {
    let struck = |levels: &str| {
        let (mut game, _, victim) = duel();
        let [x, y, z] = EAST;
        let hand = blade("iron_sword", levels);
        game.run_console(
            &format!("summon zombie {x:?} {y:?} {z:?} {{NoAI:1b,equipment:{{mainhand:{hand}}}}}"),
            true,
        );
        let zombie = game.mobs().iter().next().unwrap().id;
        heal(&mut game, victim);
        game.entities
            .store
            .get_mut::<Mob>(zombie)
            .unwrap()
            .hunt
            .blow = Some(victim);
        game.mob_attacks();
        let them = &game.players[&victim].player;
        (20.0 - them.health, them.fire_ticks)
    };
    let (plain, unlit) = struck("");
    let (sharp, lit) = struck("\"minecraft:sharpness\":3,\"minecraft:fire_aspect\":1");
    // Easy halves and adds 1: 3 is 2.5, and 5 is 3.5.
    assert_eq!((plain, sharp), (2.5, 3.5));
    assert_eq!((unlit.max(0), lit), (0, 80));
}

/// `stabAttack`: the bonus is added to the stab, and Fire Aspect takes.
#[test]
fn a_stab_is_enchanted_too() {
    let stabbed = |levels: &str| {
        let (mut game, attacker, near, _) = spear_line();
        give(&mut game, attacker, 0, &blade("iron_spear", levels));
        ticks(&mut game, 30);
        jab(&mut game, attacker);
        let them = &game.players[&near].player;
        (20.0 - them.health, them.fire_ticks)
    };
    let (plain, unlit) = stabbed("");
    let (sharp, lit) = stabbed("\"minecraft:sharpness\":3,\"minecraft:fire_aspect\":1");
    assert!(sharp > plain + 0.9, "{plain} {sharp}");
    assert!(unlit <= 0 && lit > 0, "{unlit} {lit}");
}

/// `magicBoost` is added after the multiplier of a critical hit.
#[test]
fn a_critical_hit_does_not_multiply_the_bonus() {
    let (mut game, attacker, victim) = duel();
    let sword = blade("diamond_sword", "\"minecraft:sharpness\":3");
    give(&mut game, attacker, 0, &sword);
    ticks(&mut game, 30);
    falling(&mut game, attacker);
    attack(&mut game, attacker, victim);
    // 7 times 1.5, and 2.
    assert_eq!(20.0 - health(&game, victim), 12.5);
}

/// Half of what the weapon gives, and 0.5 for a sprinting hit, after the default knockback.
#[test]
fn the_push_of_knockback_is_half_of_its_amount() {
    for (sprint, level, wanted) in [(false, 2, 1.2), (true, 2, 1.7), (false, 1, 0.7)] {
        let (mut game, attacker, victim) = duel();
        let levels = format!("\"minecraft:knockback\":{level}");
        give(&mut game, attacker, 0, &blade("iron_sword", &levels));
        ticks(&mut game, 30);
        if sprint {
            let start = Input::Command(PlayerCommandAction::StartSprinting);
            game.input(attacker, start).unwrap();
        }
        charged_hit(&mut game, attacker, victim);
        let thrown = motion(&packets(&mut game, victim), victim)[0];
        assert!((thrown - wanted).abs() < 0.01, "{sprint} {level} {thrown}");
    }
}

/// `causeExtraKnockback` of a creature: its target is thrown and it is slowed.
#[test]
fn a_creature_with_knockback_throws_its_target_and_slows_down() {
    let (mut game, _, victim) = duel();
    let [x, y, z] = [EAST[0] - 1.0, EAST[1], EAST[2]];
    let hand = blade("iron_sword", "\"minecraft:knockback\":2");
    game.run_console(
        &format!("summon zombie {x:?} {y:?} {z:?} {{NoAI:1b,equipment:{{mainhand:{hand}}}}}"),
        true,
    );
    let zombie = game.mobs().iter().next().unwrap().id;
    let mob = game.entities.store.get_mut::<Mob>(zombie).unwrap();
    (mob.yaw, mob.hunt.blow, mob.velocity) = (-90.0, Some(victim), [1.0, 0.0, 1.0]);
    packets(&mut game, victim);
    game.mob_attacks();
    let thrown = motion(&packets(&mut game, victim), victim)[0];
    assert!((thrown - 1.2).abs() < 0.01, "{thrown}");
    assert_eq!(game.mobs().get(zombie).unwrap().velocity, [0.6, 0.0, 0.6]);
}

/// The type of a creature struck is what the requirements are asked about.
#[test]
fn smite_counts_in_a_blow_on_the_undead() {
    let lost = |levels: &str| {
        let (mut game, attacker, _) = duel();
        give(&mut game, attacker, 0, &blade("diamond_sword", levels));
        ticks(&mut game, 30);
        let [x, y, z] = [EAST[0], EAST[1], EAST[2] + 1.0];
        game.run_console(
            &format!("summon zombie {x:?} {y:?} {z:?} {{NoAI:1b}}"),
            true,
        );
        let zombie = game.mobs().iter().next().unwrap().id;
        let whole = game.mobs().get(zombie).unwrap().health;
        attack(&mut game, attacker, zombie);
        whole - game.mobs().get(zombie).unwrap().health
    };
    let (plain, smitten) = (lost(""), lost("\"minecraft:smite\":2"));
    assert!(smitten > plain + 4.0, "{plain} {smitten}");
}

/// A player in the whole diamond armor, 20 points and 8 of toughness.
fn armored(game: &mut Game, id: i32) {
    for (slot, piece) in [
        (36, "boots"),
        (37, "leggings"),
        (38, "chestplate"),
        (39, "helmet"),
    ] {
        give(
            game,
            id,
            slot,
            &format!("{{id:\"minecraft:diamond_{piece}\",count:1}}"),
        );
    }
}

/// `CombatRules.getDamageAfterAbsorb`: Breach takes 0.15 a level from the share of the armor.
#[test]
fn breach_weakens_the_armor_of_a_player_and_of_a_creature() {
    let lost = |levels: &str| {
        let (mut game, attacker, victim) = duel();
        armored(&mut game, victim);
        give(&mut game, attacker, 0, &blade("diamond_sword", levels));
        charged_hit(&mut game, attacker, victim);
        20.0 - health(&game, victim)
    };
    // 20 - 7 / 4 points of armor are 0.73 of the blow.
    for (levels, share) in [("", 0.73_f32), ("\"minecraft:breach\":2", 0.43)] {
        let taken = lost(levels);
        assert!((taken - 7.0 * (1.0 - share)).abs() < 1.0e-4, "{taken}");
    }

    // The 2 points of a zombie are nothing left under Breach I, and no less than nothing.
    let of_zombie = |levels: &str| {
        let (mut game, attacker, _) = duel();
        give(&mut game, attacker, 0, &blade("diamond_sword", levels));
        ticks(&mut game, 30);
        let [x, y, z] = [EAST[0], EAST[1], EAST[2] + 1.0];
        game.run_console(
            &format!("summon zombie {x:?} {y:?} {z:?} {{NoAI:1b}}"),
            true,
        );
        let zombie = game.mobs().iter().next().unwrap().id;
        let whole = game.mobs().get(zombie).unwrap().health;
        attack(&mut game, attacker, zombie);
        whole - game.mobs().get(zombie).unwrap().health
    };
    assert!(of_zombie("") < 7.0);
    assert_eq!(of_zombie("\"minecraft:breach\":1"), 7.0);
}

/// The weapon of a creature counts as that of a player, and that of an arrow is what shot it.
#[test]
fn breach_of_a_creature_and_of_what_shot_an_arrow() {
    let struck = |levels: &str| {
        let (mut game, _, victim) = duel();
        armored(&mut game, victim);
        let [x, y, z] = EAST;
        let hand = blade("iron_sword", levels);
        game.run_console(
            &format!("summon zombie {x:?} {y:?} {z:?} {{NoAI:1b,equipment:{{mainhand:{hand}}}}}"),
            true,
        );
        let zombie = game.mobs().iter().next().unwrap().id;
        heal(&mut game, victim);
        let mob = game.entities.store.get_mut::<Mob>(zombie).unwrap();
        mob.hunt.blow = Some(victim);
        game.mob_attacks();
        20.0 - health(&game, victim)
    };
    assert!(struck("\"minecraft:breach\":4") > 2.0 * struck(""));

    let (mut game, _, victim) = duel();
    let raw = |text: &str| {
        let units: Vec<u16> = text.encode_utf16().collect();
        match snbt::parse_argument(&units, 0).unwrap().0 {
            Tag::Compound(raw) => raw,
            _ => panic!("{text}"),
        }
    };
    let breach = raw("{components:{\"minecraft:enchantments\":{\"minecraft:breach\":2}}}");
    let stack = crate::inventory::Stack::new(blazerod_data::Item::BOW, 1, breach);
    for (number, item) in [
        (900_000, blazerod_data::Item::ARROW),
        (900_001, blazerod_data::Item::TRIDENT),
    ] {
        let ammunition = crate::inventory::Stack::new(item, 1, Compound::new());
        let mut arrow = crate::arrow::Arrow::new(number, 1, SPAWN, ammunition);
        arrow.weapon = Some(stack.clone());
        game.add_entity(arrow);
    }
    let share = game.armor_effectiveness(Some(900_000), EntityType::PLAYER);
    assert_eq!(share, -0.3);
    // A trident is its own weapon.
    game.entities
        .store
        .get_mut::<crate::arrow::Arrow>(900_001)
        .unwrap()
        .kind = EntityType::TRIDENT;
    assert_eq!(
        game.armor_effectiveness(Some(900_001), EntityType::PLAYER),
        0.0
    );
    assert_eq!(
        game.armor_effectiveness(Some(victim), EntityType::PLAYER),
        0.0
    );
}

/// The `post_attack` of Bane of Arthropods: Slowness IV for 1.5 s, up to half a second more a
/// level, on what it is made for.
#[test]
fn bane_of_arthropods_slows_what_it_strikes() {
    let slowed = |creature: &str, levels: &str| {
        let (mut game, attacker, _) = duel();
        give(&mut game, attacker, 0, &blade("wooden_sword", levels));
        ticks(&mut game, 30);
        let [x, y, z] = [EAST[0], EAST[1], EAST[2] + 1.0];
        game.run_console(
            &format!("summon {creature} {x:?} {y:?} {z:?} {{NoAI:1b}}"),
            true,
        );
        let id = game.mobs().iter().next().unwrap().id;
        attack(&mut game, attacker, id);
        let mob = game.mobs().get(id).unwrap();
        let slow = mob.effects.get(MobEffect::SLOWNESS);
        slow.map(|slow| (slow.duration, slow.amplifier))
    };
    let bane = "\"minecraft:bane_of_arthropods\":1";
    assert_eq!(slowed("spider", bane), Some((30, 3)));
    assert_eq!(slowed("spider", ""), None);
    assert_eq!(slowed("cow", bane), None);
    let (duration, amplifier) =
        slowed("spider", "\"minecraft:bane_of_arthropods\":4").expect("slowed");
    assert!(
        (30..=70).contains(&duration) && amplifier == 3,
        "{duration}"
    );
}

/// The sweep and the spear run the `post_attack` of the weapon too.
#[test]
fn bane_of_arthropods_slows_through_a_sweep_and_a_spear() {
    let slowed = |game: &Game, id: i32| {
        let mob = game.mobs().get(id).unwrap();
        mob.effects.get(MobEffect::SLOWNESS).is_some()
    };
    let spider = |game: &mut Game, at: [f64; 3]| {
        let [x, y, z] = at;
        game.run_console(
            &format!("summon spider {x:?} {y:?} {z:?} {{NoAI:1b}}"),
            true,
        );
        game.mobs().iter().next().unwrap().id
    };
    let bane = "\"minecraft:bane_of_arthropods\":1";

    let (mut game, attacker, victim) = duel();
    give(&mut game, attacker, 0, &blade("iron_sword", bane));
    ticks(&mut game, 30);
    let beside = spider(&mut game, [EAST[0], EAST[1], EAST[2] + 0.8]);
    charged_hit(&mut game, attacker, victim);
    assert!(slowed(&game, beside), "sweep");

    let (mut game, attacker, near, far) = spear_line();
    for id in [near, far] {
        place(&mut game, id, [0.5, FLOOR, 8.5], 0.0);
    }
    give(&mut game, attacker, 0, &blade("iron_spear", bane));
    ticks(&mut game, 30);
    let ahead = spider(&mut game, [3.5, FLOOR, 0.5]);
    // Down at it: a spider is lower than the eyes.
    game.players.get_mut(&attacker).unwrap().player.pitch = 20.0;
    jab(&mut game, attacker);
    assert!(slowed(&game, ahead), "spear");
}

/// The length of the slowness is drawn anew each time, between 1.5 s and what the level allows.
#[test]
fn the_slowness_of_bane_lasts_between_its_bounds() {
    let (mut game, attacker, _) = duel();
    let sword = blade("wooden_sword", "\"minecraft:bane_of_arthropods\":4");
    give(&mut game, attacker, 0, &sword);
    let Slot::Stack(sword) = game.players[&attacker].player.inventory().slots[0].clone() else {
        panic!("no sword");
    };
    game.run_console(&format!("summon spider 3.5 {FLOOR} 3.5 {{NoAI:1b}}"), true);
    let id = game.mobs().iter().next().unwrap().id;
    let lengths: Vec<i32> = (0..200)
        .map(|_| {
            game.remove_mob_effect(id, None);
            game.after_blow(id, Some(&sword));
            let mob = game.mobs().get(id).unwrap();
            mob.effects
                .get(MobEffect::SLOWNESS)
                .expect("slowed")
                .duration
        })
        .collect();
    let (shortest, longest) = (lengths.iter().min(), lengths.iter().max());
    assert!(matches!(shortest, Some(30..=34)), "{shortest:?}");
    assert!(matches!(longest, Some(56..=60)), "{longest:?}");
}

/// An arrow which strikes reads Breach on the bow which shot it.
#[test]
fn a_shot_arrow_goes_through_armor_by_the_breach_of_its_bow() {
    let lost = |levels: &str| {
        let (mut game, _, victim) = duel();
        armored(&mut game, victim);
        heal(&mut game, victim);
        let [x, y, z] = [EAST[0], EAST[1] + 3.0, EAST[2]];
        let bow = blade("bow", levels);
        game.run_console(
            &format!("summon arrow {x:?} {y:?} {z:?} {{Motion:[0.0d,-2.0d,0.0d],weapon:{bow}}}"),
            true,
        );
        ticks(&mut game, 3);
        20.0 - health(&game, victim)
    };
    let (plain, breached) = (lost(""), lost("\"minecraft:breach\":4"));
    assert!(plain > 0.0 && breached > 2.0 * plain, "{plain} {breached}");
}
