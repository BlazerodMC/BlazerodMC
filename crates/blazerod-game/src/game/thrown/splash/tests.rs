use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;

use super::super::{Hit, NEUTRAL_SOURCE};
use super::*;
use crate::entity_data::FLAGS;
use crate::game::movement::tests::{FLOOR, advance, arrive, packets, world};
use crate::inventory::Stack;
use blazerod_protocol::play::entity::EntityValue;

/// Where the flask breaks, at the feet of the first player.
const AT: [f64; 3] = [0.5, FLOOR, 0.5];

/// The first player at the splash, the second `east` of it.
fn pair(mode: GameType, east: f64) -> (Game, i32, i32) {
    let (mut game, id) = world(mode, &[]);
    advance(&mut game, &[]);
    let other = arrive(&mut game, mode, 2);
    for (who, x) in [(id, 0.0), (other, east)] {
        let playing = game.players.get_mut(&who).unwrap();
        playing.player.position = [AT[0] + x, AT[1], AT[2]];
        (playing.loading, playing.player.health) = (0, 10.0);
        packets(&mut game, who);
    }
    (game, id, other)
}

fn flask(contents: Tag) -> Stack {
    Stack::plain(Item::SPLASH_POTION, 1).with_component("potion_contents", Some(contents))
}

fn of(potion: &str) -> Stack {
    flask(Tag::String(potion.into()))
}

fn splash(game: &mut Game, stack: Stack, owner: i32, struck: Struck) {
    let hit = Hit {
        yaw: 0.0,
        id: 999,
        kind: blazerod_data::EntityType::SPLASH_POTION,
        stack,
        ticks: 0,
        owner: Some(game.players[&owner].uuid),
        position: AT,
        velocity: [0.0; 3],
        last: AT,
    };
    game.splash(&hit, struck);
}

const FLOOR_HIT: Struck = Struck::Block([0, -61, 0], Direction::Up);

fn speed(game: &Game, id: i32) -> Option<i32> {
    let held = game.players[&id].player.effects.get(MobEffect::SPEED);
    held.map(|one| one.duration)
}

/// The nearer, the longer; none from 4 blocks on.
#[test]
fn the_effects_weaken_with_the_distance() {
    // The boxes are 0.425 nearer than the players.
    for (east, expected) in [(0.0, Some(3600)), (2.425, Some(1800)), (4.5, None)] {
        let (mut game, id, other) = pair(GameType::Survival, east);
        splash(&mut game, of("minecraft:swiftness"), id, FLOOR_HIT);
        assert_eq!(speed(&game, id), Some(3600));
        assert_eq!(speed(&game, other), expected, "{east}");
    }
}

#[test]
fn what_would_last_a_second_is_not_given() {
    for (scale, expected) in [(0.0058, Some(21)), (0.0056, None)] {
        let (mut game, id, _) = pair(GameType::Survival, 6.0);
        let stack = of("minecraft:swiftness")
            .with_component("potion_duration_scale", Some(Tag::Float(scale)));
        splash(&mut game, stack, id, FLOOR_HIT);
        assert_eq!(speed(&game, id), expected, "{scale}");
    }
}

#[test]
fn harming_and_healing_are_weighed_by_the_distance() {
    for (potion, expected) in [("minecraft:harming", 7.0), ("minecraft:healing", 12.0)] {
        let (mut game, id, other) = pair(GameType::Survival, 2.425);
        splash(&mut game, of(potion), id, FLOOR_HIT);
        assert_eq!(game.players[&other].player.health, expected, "{potion}");
    }
}

/// Without `pvp` others are not harmed, and in creative nobody, though the effects are given.
#[test]
fn who_cannot_be_harmed_is_not() {
    let (mut game, id, other) = pair(GameType::Survival, 1.0);
    game.game_rules.values.pvp = false;
    splash(&mut game, of("minecraft:harming"), id, FLOOR_HIT);
    assert_eq!(game.players[&other].player.health, 10.0);
    let (mut game, id, other) = pair(GameType::Creative, 0.0);
    splash(&mut game, of("minecraft:harming"), id, FLOOR_HIT);
    splash(&mut game, of("minecraft:swiftness"), id, FLOOR_HIT);
    assert_eq!(game.players[&other].player.health, 10.0);
    assert_eq!(speed(&game, other), Some(3600));
}

#[test]
fn creatures_are_harmed_and_healed() {
    let (mut game, id, _) = pair(GameType::Survival, 9.0);
    game.run_console(&format!("summon cow 1.5 {FLOOR} 0.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    splash(&mut game, of("minecraft:harming"), id, FLOOR_HIT);
    let health = game.entities.store.get::<Mob>(cow).unwrap().health;
    assert!(health < 10.0, "{health}");
    splash(&mut game, of("minecraft:strong_healing"), id, FLOOR_HIT);
    assert_eq!(game.entities.store.get::<Mob>(cow).unwrap().health, 10.0);
}

#[test]
fn a_creature_which_a_thrown_potion_kills_is_its_throwers_kill() {
    let (mut game, id, _) = pair(GameType::Survival, 9.0);
    game.run_console(&format!("summon cow 1.5 {FLOOR} 0.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    mob.set_health(1.0);
    splash(&mut game, of("minecraft:harming"), id, FLOOR_HIT);
    // Far enough not to take the orbs.
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, 40.5];
    for _ in 0..25 {
        advance(&mut game, &[]);
    }
    // Only what a player had a hand in leaves experience.
    assert!(game.orbs().iter().next().is_some());
}

/// The splash and the sound of the glass, in the colour of what it held.
#[test]
fn the_splash_is_told_in_its_colour() {
    let custom = {
        let mut contents = Compound::new();
        contents.insert("custom_color", Tag::Int(0x12_34_56));
        Tag::Compound(contents)
    };
    let speed = MobEffect::SPEED.data().color;
    let swiftness = (0xFF00_0000 | speed) as i32;
    for (stack, events) in [
        (of("minecraft:swiftness"), [(2002, swiftness), (1053, 0)]),
        (of("minecraft:water"), [(2002, -13_083_194), (1053, 0)]),
        (flask(custom), [(2002, 0x12_34_56), (1053, 0)]),
    ] {
        let (mut game, id, _) = pair(GameType::Survival, 1.0);
        splash(&mut game, stack, id, FLOOR_HIT);
        let told: Vec<(i32, i32)> = packets(&mut game, id)
            .iter()
            .filter_map(|packet| match packet {
                Clientbound::LevelEvent(event) => Some((event.event, event.data)),
                _ => None,
            })
            .collect();
        assert_eq!(told, events);
    }
    let (mut game, id, _) = pair(GameType::Survival, 1.0);
    splash(&mut game, of("minecraft:healing"), id, FLOOR_HIT);
    let told = packets(&mut game, id);
    let has = |wanted| {
        told.iter()
            .any(|packet| matches!(packet, Clientbound::LevelEvent(event) if event.event == wanted))
    };
    assert!(has(2007) && has(1054));
}

/// Water puts out the burning around, and no other potion does.
#[test]
fn water_puts_out_the_burning() {
    for (potion, left) in [("minecraft:water", false), ("minecraft:swiftness", true)] {
        let (mut game, id, other) = pair(GameType::Survival, 2.0);
        game.players.get_mut(&other).unwrap().player.fire_ticks = 100;
        splash(&mut game, of(potion), id, FLOOR_HIT);
        assert_eq!(game.players[&other].player.fire_ticks > 0, left, "{potion}");
    }
}

#[test]
fn water_puts_out_fires_candles_and_campfires() {
    let (mut game, id, _) = pair(GameType::Survival, 9.0);
    let y = FLOOR as i32;
    let cells = [
        ([0, y, 0], "fire"),
        ([0, y, -1], "fire"),
        ([0, y, 1], "soul_fire"),
        ([-1, y, 0], "candle[lit=true]"),
        ([1, y, 0], "campfire[lit=true]"),
    ];
    for ([x, y, z], block) in cells {
        game.run_console(
            &format!("setblock {x} {y} {z} minecraft:{block} strict"),
            true,
        );
    }
    packets(&mut game, id);
    splash(
        &mut game,
        of("minecraft:water"),
        id,
        Struck::Block([0, y - 1, 0], Direction::Up),
    );
    for ([x, y, z], name) in cells {
        let state = game.chunks.block_state(x, y, z).unwrap();
        match name.split_once('[') {
            None => assert_eq!(state.block(), Block::AIR, "{name}"),
            Some(_) => assert_eq!(state.get(properties::LIT), Some(false), "{name}"),
        }
    }
    let told = packets(&mut game, id);
    assert!(
        told.iter()
            .any(|packet| matches!(packet, Clientbound::LevelEvent(event) if event.event == 1009))
    );
}

#[test]
fn a_thrown_potion_is_raised_slow_and_heavy() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    crate::game::breaking::tests::hold(&mut game, id, 0, "minecraft:splash_potion", None);
    game.players.get_mut(&id).unwrap().loading = 0;
    let input = crate::game::Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, 0.0],
    };
    game.input(id, input).unwrap();
    let one = game.thrown().iter().next().unwrap();
    assert_eq!(one.kind, blazerod_data::EntityType::SPLASH_POTION);
    // `sin 20` up and the look ahead, made 0.5 long; the spread is under 0.009.
    let [_, up, ahead] = one.velocity;
    assert!((up - 0.162).abs() < 0.009, "{up}");
    assert!((ahead - 0.473).abs() < 0.009, "{ahead}");
    let next = one.next_movement();
    assert_eq!(next[1], (up - 0.05) * f64::from(0.99_f32));
}

fn custom(effects: &[(&str, i8, i32, bool)]) -> Stack {
    let one = |&(id, amplifier, duration, shown): &(&str, i8, i32, bool)| {
        let mut effect = Compound::new();
        effect.insert("id", Tag::String(id.into()));
        effect.insert("amplifier", Tag::Byte(amplifier));
        effect.insert("duration", Tag::Int(duration));
        effect.insert("show_particles", Tag::Byte(shown.into()));
        Tag::Compound(effect)
    };
    let mut contents = Compound::new();
    contents.insert(
        "custom_effects",
        Tag::List(effects.iter().map(one).collect()),
    );
    flask(Tag::Compound(contents))
}

/// Each effect which shows weighs its level in the colour.
#[test]
fn the_colour_weighs_the_levels_of_what_shows() {
    let stack = custom(&[
        ("minecraft:speed", 2, 100, true),
        ("minecraft:slowness", 0, 100, true),
        ("minecraft:strength", 9, 100, false),
    ]);
    let channel = |shift: u32| {
        let of = |effect: MobEffect| effect.data().color >> shift & 0xFF;
        (3 * of(MobEffect::SPEED) + of(MobEffect::SLOWNESS)) / 4
    };
    let expected = 0xFF00_0000_u32 | channel(16) << 16 | channel(8) << 8 | channel(0);
    assert_eq!(potion_contents(&stack).color(), expected as i32);
}

/// An instant effect other than health and harm is that of its own.
#[test]
fn saturation_feeds() {
    let (mut game, id, _) = pair(GameType::Survival, 9.0);
    game.players.get_mut(&id).unwrap().player.food = 10;
    let stack = custom(&[("minecraft:saturation", 0, 1, true)]);
    splash(&mut game, stack, id, FLOOR_HIT);
    assert_eq!(game.players[&id].player.food, 11);
}

#[test]
fn those_hurt_are_thrown_from_the_splash_and_the_healed_are_told() {
    let (mut game, id, other) = pair(GameType::Survival, 2.0);
    splash(&mut game, of("minecraft:harming"), id, FLOOR_HIT);
    advance(&mut game, &[]);
    let pushed = packets(&mut game, other).iter().any(|packet| {
        matches!(packet, Clientbound::SetEntityMotion(motion)
            if motion.entity_id.0 == other && motion.movement.x > 0.0)
    });
    assert!(pushed);
    advance(&mut game, &[]);
    packets(&mut game, id);
    splash(&mut game, of("minecraft:healing"), id, FLOOR_HIT);
    advance(&mut game, &[]);
    assert!(packets(&mut game, id).iter().any(|packet| matches!(
        packet,
        Clientbound::SetEntityData(data) if data.entity_id == other
    )));
}

/// Neither spectators, the dead nor those above the splash.
#[test]
fn only_the_living_around_are_reached() {
    for (mode, health, up, reached) in [
        (GameType::Survival, 10.0, 2.0, true),
        (GameType::Survival, 10.0, 2.5, false),
        (GameType::Survival, 0.0, 0.0, false),
        (GameType::Spectator, 10.0, 0.0, false),
    ] {
        let (mut game, id, other) = pair(GameType::Survival, 0.0);
        let player = &mut game.players.get_mut(&other).unwrap().player;
        (player.game_mode, player.health) = (mode, health);
        player.position[1] += up;
        splash(&mut game, of("minecraft:swiftness"), id, FLOOR_HIT);
        assert_eq!(speed(&game, other).is_some(), reached, "{health} {up}");
    }
}

/// A burning creature is put out and heard to be, and a burning player too far is not.
#[test]
fn water_reaches_the_burning_within_four_blocks() {
    let (mut game, id, other) = pair(GameType::Survival, 4.2);
    game.run_console(&format!("summon cow 1.5 {FLOOR} 0.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    game.entities.store.get_mut::<Mob>(cow).unwrap().fire = 100;
    game.players.get_mut(&other).unwrap().player.fire_ticks = 100;
    packets(&mut game, id);
    splash(&mut game, of("minecraft:water"), id, FLOOR_HIT);
    assert_eq!(game.entities.store.get::<Mob>(cow).unwrap().fire, 0);
    assert!(game.players[&other].player.fire_ticks > 0);
    let neutral = i32::from(SoundEvent::ENTITY_GENERIC_EXTINGUISH_FIRE.id());
    assert!(packets(&mut game, id).iter().any(|packet| matches!(
        packet,
        Clientbound::Sound(heard) if heard.sound.registered().unwrap() == neutral
            && heard.source.0 == NEUTRAL_SOURCE && heard.volume == 0.7
    )));
    game.players.get_mut(&other).unwrap().player.position = [AT[0] + 2.0, AT[1], AT[2]];
    splash(&mut game, of("minecraft:water"), id, FLOOR_HIT);
    assert_eq!(game.players[&other].player.fire_ticks, 0);
    assert!(packets(&mut game, id).iter().any(|packet| matches!(
        packet,
        Clientbound::Sound(heard) if heard.sound.registered().unwrap() == neutral
            && heard.source.0 == PLAYERS_SOURCE
    )));
}

#[test]
fn a_candle_is_heard_to_go_out() {
    for block in ["candle", "candle_cake"] {
        let (mut game, id, _) = pair(GameType::Survival, 9.0);
        let y = FLOOR as i32;
        game.run_console(
            &format!("setblock 0 {y} 0 minecraft:{block}[lit=true] strict"),
            true,
        );
        packets(&mut game, id);
        // Against the side of a block: what is beside the cell before the face.
        splash(
            &mut game,
            of("minecraft:water"),
            id,
            Struck::Block([1, y, 0], Direction::West),
        );
        let out = i32::from(SoundEvent::BLOCK_CANDLE_EXTINGUISH.id());
        assert!(packets(&mut game, id).iter().any(|packet| matches!(
            packet,
            Clientbound::Sound(heard) if heard.sound.registered().unwrap() == out && heard.source.0 == BLOCKS_SOURCE
        )));
        let state = game.chunks.block_state(0, y, 0).unwrap();
        assert_eq!(state.get(properties::LIT), Some(false));
    }
}

/// Thrown at the floor it splashes its thrower, with no pieces event.
#[test]
fn a_thrown_potion_splashes_where_it_breaks() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    let held = r#"{id:"minecraft:splash_potion",count:1,components:{"minecraft:potion_contents":"minecraft:swiftness"}}"#;
    game.players.get_mut(&id).unwrap().loading = 0;
    let line = format!(
        "summon splash_potion 0.5 {} 0.5 {{Item:{held},Motion:[0.0d,-1.0d,0.0d]}}",
        FLOOR + 2.0
    );
    game.run_console(&line, true);
    packets(&mut game, id);
    for _ in 0..5 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.thrown().len(), 0);
    assert!(speed(&game, id).is_some());
    let sent = packets(&mut game, id);
    assert!(
        !sent
            .iter()
            .any(|packet| matches!(packet, Clientbound::EntityEvent(event) if event.event == 3))
    );
}

/// The block met is put out too, by water alone.
#[test]
fn only_water_puts_out_the_campfire_it_breaks_on() {
    for (potion, lit) in [("minecraft:swiftness", true), ("minecraft:water", false)] {
        let (mut game, id, _) = pair(GameType::Survival, 9.0);
        let y = FLOOR as i32;
        let line = format!("setblock 0 {y} 0 minecraft:campfire[lit=true] strict");
        game.run_console(&line, true);
        let top = Struck::Block([0, y, 0], Direction::Up);
        splash(&mut game, of(potion), id, top);
        let state = game.chunks.block_state(0, y, 0).unwrap();
        assert_eq!(state.get(properties::LIT), Some(lit), "{potion}");
    }
}

/// What `viewer` is told of the data of the entity `of` in the next tick.
fn told(game: &mut Game, viewer: i32, of: i32) -> Vec<(u8, EntityValue<'static>)> {
    advance(game, &[]);
    let mut values = Vec::new();
    for packet in packets(game, viewer) {
        if let Clientbound::SetEntityData(data) = packet
            && data.entity_id == of
        {
            values.extend(data.values);
        }
    }
    values
}

fn cow(game: &mut Game) -> i32 {
    game.run_console(&format!("summon cow -0.5 {FLOOR} 0.5 {{NoAI:1b}}"), true);
    advance(game, &[]);
    game.mobs().iter().next().unwrap().id
}

#[test]
fn a_creature_put_out_or_healed_is_told_to_those_who_see_it() {
    let (mut game, id, _) = pair(GameType::Survival, 9.0);
    let cow = cow(&mut game);
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    mob.set_fire(100);
    mob.set_health(9.0);
    advance(&mut game, &[]);
    packets(&mut game, id);
    splash(&mut game, of("minecraft:water"), id, FLOOR_HIT);
    let put_out = (FLAGS, EntityValue::Byte(0));
    assert!(told(&mut game, id, cow).contains(&put_out));
    splash(&mut game, of("minecraft:healing"), id, FLOOR_HIT);
    let healed = (HEALTH, EntityValue::Float(10.0));
    assert!(told(&mut game, id, cow).contains(&healed));
}

/// The harm kills: the healing after it finds nobody.
#[test]
fn nothing_is_given_to_those_an_effect_before_killed() {
    let (mut game, id, other) = pair(GameType::Survival, 0.0);
    let cow = cow(&mut game);
    let stack = custom(&[
        ("minecraft:instant_damage", 3, 1, true),
        ("minecraft:instant_health", 1, 1, true),
        ("minecraft:speed", 0, 600, true),
    ]);
    splash(&mut game, stack, id, FLOOR_HIT);
    let dead = game.entities.store.get::<Mob>(cow).unwrap();
    assert!(dead.dead() && dead.health == 0.0);
    assert_eq!(game.players[&other].player.health, 0.0);
    assert_eq!(speed(&game, other), None);
    for _ in 0..40 {
        advance(&mut game, &[]);
    }
    assert!(game.mobs().is_empty());
}

#[test]
fn a_potion_which_has_flown_reaches_a_little_further() {
    let (mut game, id, other) = pair(GameType::Survival, 2.425);
    let hit = Hit {
        yaw: 0.0,
        id: 999,
        kind: blazerod_data::EntityType::SPLASH_POTION,
        stack: of("minecraft:swiftness"),
        ticks: 8,
        owner: Some(game.players[&id].uuid),
        position: AT,
        velocity: [0.0; 3],
        last: AT,
    };
    game.splash(&hit, FLOOR_HIT);
    assert_eq!(speed(&game, other), Some(2070));
}

#[test]
fn with_pvp_off_the_thrower_is_not_harmed_by_their_own() {
    let (mut game, id, other) = pair(GameType::Survival, 1.0);
    game.run_console("gamerule pvp false", true);
    splash(&mut game, of("minecraft:harming"), id, FLOOR_HIT);
    assert_eq!(game.players[&id].player.health, 10.0);
    assert_eq!(game.players[&other].player.health, 10.0);
}

#[test]
fn the_health_of_a_creature_stays_within_its_bounds_and_the_dead_do_not_heal() {
    let (mut game, _, _) = pair(GameType::Survival, 9.0);
    let cow = cow(&mut game);
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    mob.heal(100.0);
    assert_eq!(mob.health, 10.0);
    mob.set_health(-3.0);
    mob.heal(4.0);
    assert!(mob.dead() && mob.health == 0.0);
}

/// A creature whose attributes raise its maximum keeps its health above its species'.
#[test]
fn the_maximum_of_a_creature_is_that_of_its_attributes() {
    let (mut game, _, _) = pair(GameType::Survival, 9.0);
    let line = format!(
        "summon cow -0.5 {FLOOR} 0.5 {{NoAI:1b,Health:30f,attributes:[{{id:\"minecraft:max_health\",base:40d}}]}}"
    );
    game.run_console(&line, true);
    advance(&mut game, &[]);
    let id = game.mobs().iter().next().unwrap().id;
    let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
    assert_eq!(mob.health, 30.0);
    mob.set_health(mob.health - 1.0);
    assert_eq!(mob.health, 29.0);
    mob.heal(100.0);
    assert_eq!(mob.health, 40.0);
}

/// `HealOrHarmMobEffect`: on the undead, healing harms and harm heals.
#[test]
fn the_undead_are_harmed_by_healing_and_healed_by_harm() {
    let (mut game, id, _) = pair(GameType::Survival, 9.0);
    game.run_console(&format!("summon zombie 1.5 {FLOOR} 0.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let zombie = game.mobs().iter().next().unwrap().id;
    let health = |game: &Game| game.entities.store.get::<Mob>(zombie).unwrap().health;
    let whole = health(&game);
    splash(&mut game, of("minecraft:healing"), id, FLOOR_HIT);
    let hurt = health(&game);
    assert!(hurt < whole, "{hurt}");
    splash(&mut game, of("minecraft:strong_harming"), id, FLOOR_HIT);
    assert_eq!(health(&game), whole);
}
