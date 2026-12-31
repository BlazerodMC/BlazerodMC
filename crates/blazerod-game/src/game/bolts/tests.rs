use blazerod_data::{Block, EntityType, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_protocol::play::serverbound::PlayerActionKind;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::LegacyRandom;

use crate::arrow::Arrow;
use crate::bolt::Bolt;
use crate::collision::BlockView;
use crate::entities::Of;
use crate::game::Game;
use crate::game::Input;
use crate::game::breaking::tests::hold;
use crate::game::movement::tests::{FLOOR, advance, packets, world};
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;
use crate::world_change::UPDATE_ALL;

fn bolts(game: &Game) -> usize {
    let bolts: Of<'_, Bolt> = game.entities.store.of();
    bolts.len()
}

fn fires(game: &Game, [x, y, z]: [i32; 3]) -> usize {
    let near = (x - 1..=x + 1).flat_map(|x| (z - 1..=z + 1).map(move |z| [x, z]));
    let near = near.flat_map(|[x, z]| (y - 1..=y + 1).map(move |y| [x, y, z]));
    near.filter(|&[x, y, z]| {
        let state = game.chunks.block_state(x, y, z);
        state.is_some_and(|state| state.block() == Block::FIRE)
    })
    .count()
}

/// A survival player at the origin, and a bolt summoned `away` blocks to the south.
fn struck(difficulty: Difficulty, away: f64) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.rules.difficulty = difficulty;
    game.players.get_mut(&id).unwrap().loading = 0;
    packets(&mut game, id);
    game.run_console(
        &format!("summon lightning_bolt 0.5 {FLOOR} {}", 0.5 + away),
        true,
    );
    assert_eq!(bolts(&game), 1);
    (game, id)
}

#[test]
fn a_bolt_is_seen_harms_those_around_and_goes() {
    let (mut game, id) = struck(Difficulty::Easy, 2.0);
    let at = game.players[&id].player.position;
    game.run_console(&format!("summon cow 1.5 {} 3.5", at[1]), true);
    let cow = game.mobs().iter().next().unwrap().id;
    let whole = game.mobs().get(cow).unwrap().health;
    let (mut seen, mut least) = (0, 20.0_f32);
    for _ in 0..80 {
        advance(&mut game, &[]);
        // It heals between the strikes, or does not.
        least = least.min(game.players[&id].player.health);
        seen += packets(&mut game, id)
            .into_iter()
            .filter(|packet| {
                matches!(packet, Clientbound::AddEntity(added)
                    if added.kind.0 == EntityType::LIGHTNING_BOLT)
            })
            .count();
    }
    assert_eq!((seen, bolts(&game)), (1, 0));
    // Five, and what it burns after that.
    assert!(least <= 15.0);
    assert!(
        game.mobs()
            .get(cow)
            .is_none_or(|cow| cow.health <= whole - 5.0)
    );
}

#[test]
fn a_bolt_far_off_harms_nobody_and_lights_no_fire_on_easy() {
    let (mut game, id) = struck(Difficulty::Easy, 8.0);
    for _ in 0..40 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.players[&id].player.health, 20.0);
    // Easy has the fire of a new flash alone, at its spot.
    let at = [0, FLOOR as i32, 8];
    assert!(fires(&game, at) <= 1);
}

#[test]
fn a_bolt_lights_fires_on_normal_unless_the_rule_forbids() {
    for (radius, lit) in [(-1, true), (0, false)] {
        let (mut game, _) = struck(Difficulty::Normal, 8.0);
        game.set_fire_spread_radius(radius);
        advance(&mut game, &[]);
        let at = [0, FLOOR as i32, 8];
        assert_eq!(fires(&game, at) > 0, lit, "{radius}");
    }
}

/// A survival player on the ground of a thunderstorm, or of a clear day.
fn storm(thundering: bool) -> (Game, i32) {
    let (mut game, id) = struck(Difficulty::Easy, 40.0);
    // No monster of the dark of the storm in the way.
    game.run_console("gamerule spawn_mobs false", true);
    game.set_weather(0, 100_000, thundering, thundering);
    for _ in 0..200 {
        advance(&mut game, &[]);
    }
    assert_eq!(bolts(&game), 0);
    packets(&mut game, id);
    (game, id)
}

fn trident(game: &mut Game, id: i32, channeling: bool) -> Stack {
    let mut components = Compound::new();
    if channeling {
        let mut levels = Compound::new();
        levels.insert("minecraft:channeling", Tag::Int(1));
        components.insert("minecraft:enchantments", Tag::Compound(levels));
    }
    hold(game, id, 0, "minecraft:trident", Some(components));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[0] {
        Slot::Stack(stack) => stack.clone(),
        _ => panic!("no trident"),
    }
}

#[test]
fn channeling_calls_a_bolt_on_who_is_hurt_under_the_sky_in_a_thunderstorm() {
    let cases = [
        (true, true, 0, 1),
        (false, true, 0, 0),
        (true, false, 0, 0),
        (true, true, 1, 0),
    ];
    for (thundering, channeling, roofed, called) in cases {
        let (mut game, id) = storm(thundering);
        if roofed == 1 {
            // In the ground, where no light of the sky comes.
            game.players.get_mut(&id).unwrap().player.position[1] = FLOOR - 3.0;
        }
        let trident = trident(&mut game, id, channeling);
        game.channel_into_body(&trident, id);
        assert_eq!(bolts(&game), called, "{thundering} {channeling} {roofed}");
    }
}

/// And on a rod, at the spot it is struck, kept inside the block; on no other block.
#[test]
fn channeling_calls_a_bolt_on_a_lightning_rod_alone() {
    let (mut game, id) = storm(true);
    let y = game.players[&id].player.position[1] as i32;
    let spot = [3.5, f64::from(y) + 3.0, 0.5];
    let trident = trident(&mut game, id, true);
    game.run_console(&format!("setblock 3 {y} 0 stone"), true);
    advance(&mut game, &[]);
    game.channel_into_block(&trident, [3, y, 0], spot);
    assert_eq!(bolts(&game), 0);
    game.run_console(
        &format!("setblock 3 {y} 0 waxed_oxidized_lightning_rod"),
        true,
    );
    advance(&mut game, &[]);
    packets(&mut game, id);
    game.channel_into_block(&trident, [3, y, 0], spot);
    let called: Of<'_, Bolt> = game.entities.store.of();
    let at: Vec<f64> = called.iter().map(|bolt| bolt.position[1]).collect();
    assert_eq!(at, [f64::from(y) + 1.0 - f64::from(1.0e-5_f32)]);
    let sound = i32::from(SoundEvent::ITEM_TRIDENT_THUNDER.id());
    let heard = packets(&mut game, id).into_iter().any(|packet| {
        matches!(packet, Clientbound::Sound(heard) if heard.sound.registered() == Some(sound))
    });
    assert!(heard);
}

/// `thunderHit`: a tick more of fire, and eight seconds for whom that brings to none.
#[test]
fn a_creature_struck_may_catch_fire() {
    let (mut game, id) = struck(Difficulty::Easy, 2.0);
    let at = game.players[&id].player.position;
    game.run_console(&format!("summon cow 1.5 {} 3.5", at[1]), true);
    let cow = game.mobs().iter().next().unwrap().id;
    game.entities.store.get_mut::<Mob>(cow).unwrap().fire = -1;
    advance(&mut game, &[]);
    let burns = game.mobs().get(cow).unwrap().fire;
    assert!(burns > 100, "{burns}");
}

/// The box reaches 9 above the spot and 3 below it; a spectator is not in it.
#[test]
fn whom_a_bolt_strikes_above_and_below_and_how_they_burn() {
    let cases = [
        (FLOOR + 7.0, GameType::Survival, true),
        (FLOOR, GameType::Spectator, false),
    ];
    for (height, mode, struck_too) in cases {
        let (mut game, id) = struck(Difficulty::Easy, 0.0);
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.position[1] = height;
        playing.player.game_mode = mode;
        playing.player.fire_ticks = -1;
        advance(&mut game, &[]);
        let playing = &game.players[&id];
        assert_eq!(playing.player.fire_ticks > 100, struck_too, "{height}");
        assert_eq!(playing.player.health < 20.0, struck_too, "{height}");
    }
    // A bolt overhead reaches down to who stands under it.
    let (mut game, id) = struck(Difficulty::Easy, 40.0);
    let above = format!("summon lightning_bolt 0.5 {} 0.5", FLOOR + 4.0);
    game.run_console(&above, true);
    advance(&mut game, &[]);
    assert!(game.players[&id].player.health < 20.0);
}

/// The first flash lights around its spot too, and strikes for two ticks.
#[test]
fn the_first_flash_strikes_twice_and_lights_around() {
    let mut random = LegacyRandom::new(1);
    let mut bolt = Bolt::new(1, 1, [0.0; 3]);
    for tick in 0..2 {
        bolt.tick(&mut random);
        assert!(bolt.strikes, "{tick}");
    }

    let (mut game, _) = struck(Difficulty::Normal, 40.0);
    for x in 0..10 {
        let at = format!("summon lightning_bolt {}.5 {FLOOR} 8.5", x * 4 - 20);
        game.run_console(&at, true);
    }
    advance(&mut game, &[]);
    let lit: usize = (0..10)
        .map(|x| fires(&game, [x * 4 - 20, FLOOR as i32, 8]))
        .sum();
    assert!(lit > 10, "{lit}");
}

/// A trident of Channeling thrown from the hand, then set on an exact flight south `height`
/// above the feet; whether it called a bolt, and the loudness of the thunder heard.
fn throw(game: &mut Game, id: i32, height: f64) -> (bool, Option<f32>) {
    trident(game, id, true);
    packets(game, id);
    let used = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, 0.0],
    };
    game.input(id, used).unwrap();
    for _ in 0..10 {
        advance(game, &[]);
    }
    let release = Input::Action {
        sequence: 2,
        action: PlayerActionKind::ReleaseUseItem,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
    };
    game.input(id, release).unwrap();
    advance(game, &[]);
    let y = game.players[&id].player.position[1];
    let number = game.arrows().iter().next().expect("thrown").id;
    let flying = game.entities.store.get_mut::<Arrow>(number).unwrap();
    flying.position = [0.5, y + height, 2.5];
    flying.velocity = [0.0, 0.0, 2.5];
    let (mut called, mut heard) = (false, None);
    let thunder = i32::from(SoundEvent::ITEM_TRIDENT_THUNDER.id());
    for _ in 0..5 {
        advance(game, &[]);
        called |= bolts(game) > 0;
        for packet in packets(game, id) {
            if let Clientbound::Sound(sound) = packet
                && sound.sound.registered() == Some(thunder)
            {
                heard = Some(sound.volume);
            }
        }
    }
    (called, heard)
}

#[test]
fn a_thrown_trident_of_channeling_calls_a_bolt_on_a_creature_in_a_thunderstorm() {
    let cases = [
        (true, false, "", true, Some(5.0)),
        (true, false, "Silent:1b,", true, None),
        // Rain alone, then under a roof of earth.
        (false, false, "", false, None),
        (true, true, "", false, None),
    ];
    for (thundering, roofed, data, bolt, loud) in cases {
        let (mut game, id) = storm(true);
        if !thundering {
            game.set_weather(0, 100_000, true, false);
            for _ in 0..200 {
                advance(&mut game, &[]);
            }
        }
        let mut y = game.players[&id].player.position[1];
        if roofed {
            y = FLOOR - 3.0;
            let (low, high) = (y, y + 1.0);
            game.run_console(&format!("fill 0 {low} 0 0 {high} 6 air"), true);
            game.players.get_mut(&id).unwrap().player.position[1] = y;
        }
        game.run_console(&format!("summon cow 0.5 {y} 4.5 {{{data}NoAI:1b}}"), true);
        let cow = game.mobs().iter().next().unwrap().id;
        assert_eq!(
            throw(&mut game, id, 0.7),
            (bolt, loud),
            "{thundering} {roofed} {data}"
        );
        let left = game.mobs().get(cow).map(|cow| (cow.health, cow.position));
        assert!(
            left.is_none_or(|left| left.0 < 10.0),
            "{thundering} {roofed} {data} {left:?}"
        );
    }
}

#[test]
fn a_thrown_trident_of_channeling_calls_a_bolt_on_a_lightning_rod() {
    for (thundering, block) in [
        (true, "lightning_rod"),
        (false, "lightning_rod"),
        (true, "stone"),
    ] {
        let (mut game, id) = storm(true);
        if !thundering {
            game.set_weather(0, 100_000, true, false);
            for _ in 0..200 {
                advance(&mut game, &[]);
            }
        }
        let y = game.players[&id].player.position[1];
        game.run_console(&format!("setblock 0 {y} 4 {block}"), true);
        advance(&mut game, &[]);
        let (called, _) = throw(&mut game, id, 0.5);
        assert_eq!(called, thundering && block == "lightning_rod", "{block}");
    }
}

/// Whether each word of the flags told of `whom` in this tick had the flames.
fn flames_told(game: &mut Game, id: i32, whom: i32) -> Vec<bool> {
    packets(game, id)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::SetEntityData(data) if data.entity_id == whom => Some(data.values),
            _ => None,
        })
        .flatten()
        .filter_map(|field| match field {
            (0, EntityValue::Byte(flags)) => Some(flags & 1 != 0),
            _ => None,
        })
        .collect()
}

/// Who is struck unlit is never told as alight, player or creature; who catches is.
#[test]
fn who_is_struck_is_seen_alight_only_if_their_tick_leaves_them_burning() {
    for (held, alight) in [(0, false), (-1, true)] {
        for creature in [false, true] {
            let (mut game, id) = struck(Difficulty::Easy, 2.0);
            let whom = if creature {
                let y = game.players[&id].player.position[1];
                game.run_console(&format!("summon cow 1.5 {y} 3.5"), true);
                let cow = game.mobs().iter().next().unwrap().id;
                game.entities.store.get_mut::<Mob>(cow).unwrap().fire = held;
                cow
            } else {
                game.players.get_mut(&id).unwrap().player.fire_ticks = held;
                id
            };
            let mut seen = false;
            for _ in 0..3 {
                advance(&mut game, &[]);
                seen |= flames_told(&mut game, id, whom).contains(&true);
            }
            assert_eq!(seen, alight, "{held} {creature}");
        }
    }
}

/// A body goes on burning down as it lies, and water puts it out at once.
#[test]
fn a_dead_creature_loses_its_flames() {
    for (ticks, wet, left) in [(100, false, true), (3, false, false), (100, true, false)] {
        let (mut game, _) = struck(Difficulty::Easy, 40.0);
        let y = FLOOR as i32;
        game.run_console(&format!("summon cow 4.5 {y} 4.5 {{NoAI:1b}}"), true);
        let cow = game.mobs().iter().next().unwrap().id;
        game.entities.store.get_mut::<Mob>(cow).unwrap().fire = 200;
        advance(&mut game, &[]);
        if wet {
            let water = Block::WATER.default_state();
            game.chunks.change_block([4, y, 4], water, UPDATE_ALL);
        }
        let body = game.entities.store.get_mut::<Mob>(cow).unwrap();
        (body.health, body.fire) = (0.0, ticks);
        for _ in 0..5 {
            advance(&mut game, &[]);
        }
        let burning = game.mobs().get(cow).expect("still lying").burning;
        assert_eq!(burning, left, "{ticks} {wet}");
    }
}
