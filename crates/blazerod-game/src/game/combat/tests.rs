use blazerod_data::SoundEvent;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::PlayerActionKind;
use blazerod_world::save::GameType;

use super::*;
use crate::game::Input;
use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive, packets, world};
use crate::inventory::Inventory;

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
        Clientbound::Sound(sound) => Some(sound.sound.0 - 1),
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

#[test]
fn the_knockback_of_a_hit_is_the_32_bit_one_of_vanilla() {
    let (mut game, _, victim) = duel();
    let west = [EAST[0] - 1.0, FLOOR, EAST[2]];
    game.default_knockback(victim, Some(west));
    let thrown = game.players[&victim].body.velocity;
    // Sideways as widened, upward held by a 64 bit bound.
    assert_eq!(thrown, [f64::from(0.4_f32), 0.4, 0.0]);
}
