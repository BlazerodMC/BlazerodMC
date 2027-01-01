//! Zombies, and what a kind of creature does besides its goals.

use crate::enchantment;
use crate::mob::equipment::SPAWN_ENCHANTMENTS;
use std::sync::Arc;

use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_world::ChunkPos;
use blazerod_world::light::SectionLight;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::game::Out;
use crate::game::tests::{advance, game, join};
use crate::game::weather::tests::land;
use crate::mob::{PIGLIN, ZOMBIE};
use crate::world_change::UPDATE_ALL;
use blazerod_world::save::GameType;

fn special(difficulty: u8, time: i64, lived: i64, moon: f32) -> f32 {
    multiplier(effective(difficulty, time, lived, moon))
}

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

/// A game at noon with a loaded player.
fn ready() -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, crate::game::Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    run(&mut game, "time set noon");
    game.take_out(player);
    (game, player)
}

/// A zombie of `data` six blocks south of the player.
fn summon(game: &mut Game, player: i32, data: &str) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let line = format!("summon zombie {x} {y} {} {data}", z + 6.0);
    run(game, &line);
    game.mobs().iter().last().unwrap().id
}

/// Whether a printed tag holds the string `text`.
fn has(printed: &str, text: &str) -> bool {
    printed.contains(&format!("{:?}", Tag::String(text.into())))
}

fn mob(game: &Game, id: i32) -> Mob {
    game.mobs().get(id).unwrap().clone()
}

/// `(source, sound, pitch)` of every sound the player got.
fn heard(game: &mut Game, player: i32) -> Vec<(i32, String, f32)> {
    let out = game.take_out(player);
    let sounds = out.iter().filter_map(|out| match out {
        Out::Packet(body) => match Packet::decode(body) {
            Ok(Packet::Sound(sound)) => {
                Some((sound.source.0, format!("{:?}", sound.sound), sound.pitch))
            }
            _ => None,
        },
        _ => None,
    });
    sounds.collect()
}

fn named(event: SoundEvent) -> String {
    let (mut game, player) = ready();
    let at = game.players[&player].player.position;
    game.play_sound(None, at, i32::from(event.id()), 0, 1.0, 1.0);
    heard(&mut game, player).remove(0).1
}

/// The multipliers `DifficultyInstance` gives, called in vanilla's own class:
/// difficulty, day time, inhabited time, moon brightness, multiplier.
#[test]
fn the_difficulty_multiplier_is_vanillas() {
    let cases = [
        (1, 0, 0, 1.0, 0.0),
        (2, 0, 0, 1.0, 0.0),
        (3, 0, 0, 1.0, 0.125),
        (2, 72_000, 0, 1.0, 0.0),
        (2, 1_512_000, 0, 1.0, 0.25),
        (3, 1_512_000, 0, 1.0, 0.875),
        (2, 1_512_000, 3_600_000, 0.0, 0.75),
        (3, 1_512_000, 3_600_000, 0.0, 1.0),
        (1, 1_512_000, 3_600_000, 1.0, 0.0),
        (3, 792_000, 0, 1.0, 0.5),
        (3, 792_000, 1_800_000, 0.25, 1.0),
        (2, 9_000_000, 9_000_000, 1.0, 1.0),
        (0, 1_512_000, 3_600_000, 1.0, 0.0),
        (3, 400_000, 0, 1.0, 0.295_833_35),
        (2, 1_512_000, 0, 0.25, 0.0625),
    ];
    for (difficulty, time, lived, moon, expected) in cases {
        let found = special(difficulty, time, lived, moon);
        assert!(
            (found - expected).abs() < 1.0e-6,
            "{difficulty} {time} {lived} {moon}: {found} for {expected}"
        );
    }
}

/// The difficulty and the moon of the world: hard, far into it, under a full then a new moon.
#[test]
fn the_multiplier_of_a_place_follows_the_world() {
    let (mut game, player) = ready();
    let at = game.players[&player].player.position;
    run(&mut game, "difficulty hard");
    // A day of a full moon, far enough.
    game.set_day_time(24_000 * 64);
    let lived = game.chunks.get(ChunkPos { x: 0, z: 0 }).unwrap();
    let lived = lived.inhabited_time();
    let full = special(3, 24_000 * 64, lived, 1.0);
    assert_eq!(game.special_difficulty(at), full);
    game.set_day_time(24_000 * 68);
    let new = special(3, 24_000 * 68, lived, 0.0);
    assert_eq!(game.special_difficulty(at), new);
    // No moon where no chunk is.
    game.set_day_time(24_000 * 64);
    let far = [1.0e6, 0.0, 1.0e6];
    assert_eq!(
        game.special_difficulty(far),
        special(3, 24_000 * 64, 0, 0.0)
    );
}

/// A tick a game tick, however many are near, and written with the chunk when it goes.
#[test]
fn the_time_lived_near_a_chunk_is_counted_and_kept() {
    let (mut game, player) = ready();
    let at = game.players[&player].player.position;
    let here = ChunkPos { x: 0, z: 0 };
    let lived = |game: &Game| game.chunks.get(here).unwrap().inhabited_time();
    let before = lived(&game);
    join(&mut game, 2);
    for _ in 0..10 {
        game.tick();
    }
    assert_eq!(lived(&game), before + 10);
    // Nobody is close 200 blocks away, and a spectator counts for none.
    for playing in game.players.values_mut() {
        playing.player.position = [200.0, -60.0, 0.5];
    }
    game.tick();
    assert_eq!(lived(&game), before + 10);
    for playing in game.players.values_mut() {
        playing.player.position = at;
        playing.player.game_mode = GameType::Spectator;
    }
    game.tick();
    assert_eq!(lived(&game), before + 10);
    // Written with the chunk, once something of it is.
    game.chunks
        .change_block([1, -60, 1], Block::STONE.default_state(), UPDATE_ALL);
    game.chunks.want(here, false);
    let written = game.chunks.take_unloaded();
    let saved = written.iter().find_map(|chunk| chunk.saved()).unwrap();
    assert_eq!(saved.inhabited_time, before + 10);
}

#[test]
fn a_chunk_long_lived_in_is_harder() {
    let (mut game, player) = ready();
    let at = game.players[&player].player.position;
    run(&mut game, "difficulty hard");
    game.set_day_time(24_000 * 68);
    let fresh = game.effective_difficulty(at);
    let here = ChunkPos { x: 0, z: 0 };
    let chunk = game.chunks.get(here).unwrap().clone();
    for now in 0..1_800_000 {
        chunk.live(-1 - now);
    }
    // Half of the 3,600,000 ticks, of a share of 1 in hard, three times over.
    assert!((game.effective_difficulty(at) - fresh - 1.5).abs() < 1.0e-3);
}

/// What the file of a vanilla world says counts for the difficulty.
#[test]
fn the_time_a_file_tells_of_makes_a_chunk_harder() {
    let (mut game, player) = ready();
    let at = game.players[&player].player.position;
    run(&mut game, "difficulty hard");
    game.set_day_time(24_000 * 68);
    let fresh = game.effective_difficulty(at);
    game.chunks
        .set_inhabited(ChunkPos { x: 0, z: 0 }, 1_800_000);
    assert!((game.effective_difficulty(at) - fresh - 1.5).abs() < 1.0e-3);
}

/// A chunk which stays loaded has its count written, as by an autosave, and counted once.
#[test]
fn the_time_of_a_chunk_which_stays_is_written_too() {
    let (mut game, _) = ready();
    let here = ChunkPos { x: 0, z: 0 };
    game.chunks
        .change_block([1, -60, 1], Block::STONE.default_state(), UPDATE_ALL);
    let lived = game.chunks.get(here).unwrap().inhabited_time();
    assert!(lived > 0);
    game.chunks.take_changed(std::time::Instant::now());
    let chunk = game.chunks.get(here).unwrap();
    assert_eq!(chunk.saved().unwrap().inhabited_time, lived);
    assert_eq!(chunk.inhabited_time(), lived);
}

/// Chunks which are there without ticking their blocks, near as they are, are not lived in.
#[test]
fn a_chunk_which_does_not_tick_is_not_counted() {
    let (game, _) = ready();
    let mut still = 0;
    for (at, _) in game.chunks.loaded_chunks() {
        // Within 128 blocks of the player, both ways.
        let near = at.x.abs() <= 5 && at.z.abs() <= 5;
        if near && game.tickets.levels(at).loading > crate::chunk_levels::BLOCK_TICKING_LEVEL {
            assert_eq!(game.chunks.get(at).unwrap().inhabited_time(), 0, "{at:?}");
            still += 1;
        }
    }
    assert!(still > 0);
}

#[test]
fn a_summoned_zombie_is_one_and_is_told_to_the_player() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    let lines = run(&mut game, &format!("summon zombie {x} {y} {}", z + 6.0));
    assert_eq!(lines, ["System chat: Summoned new Zombie"]);
    let zombie = game.mobs().iter().next().unwrap().clone();
    assert_eq!(zombie.species.kind, EntityType::ZOMBIE);
    assert_eq!(zombie.health, 20.0);
    let saved = zombie.save();
    assert_eq!(saved.get("IsBaby"), Some(&Tag::Byte(zombie.baby().into())));
    for key in ["CanBreakDoors", "CanPickUpLoot"] {
        assert!(saved.get(key).is_some(), "{key}");
    }
    let attributes = format!("{:?}", saved.get("attributes"));
    for wanted in [
        "minecraft:follow_range",
        "minecraft:spawn_reinforcements",
        "minecraft:knockback_resistance",
        "minecraft:random_spawn_bonus",
    ] {
        assert!(has(&attributes, wanted), "{wanted}: {attributes}");
    }
}

/// The draws of `finalizeSpawn` and `handleAttributes`, in order, with a multiplier of 1.
#[test]
fn a_new_zombie_takes_its_draws_in_vanillas_order() {
    let (mut game, _) = ready();
    run(&mut game, "difficulty hard");
    game.set_day_time(24_000 * 200);
    let at = [0.5, -60.0, 0.5];
    // Far into a hard world, under a full moon, a chunk hardly lived in.
    let special = game.special_difficulty(at);
    assert!((special - 0.875).abs() < 1.0e-4, "{special}");
    let (mut babies, mut leaders, mut far, mut held_back) = (0, 0, 0, 0);
    let (mut armed, mut enchanted) = (0, 0);
    for seed in 0..600_i64 {
        // Spread over the seeds: close ones draw close values.
        let seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d);
        game.entities.random = LegacyRandom::new(seed);
        let zombie = game.new_mob(&ZOMBIE, at);
        let mut random = LegacyRandom::new(seed);
        random.next_long();
        random.next_long();
        // The bonus on the follow range and the hand, as every creature.
        random.next_double();
        random.next_double();
        random.next_float();
        let flag = |key| zombie.tag(key) == Some(&Tag::Byte(1));
        assert_eq!(
            flag("CanPickUpLoot"),
            random.next_float() < 0.55 * special,
            "{seed}"
        );
        let baby = random.next_float() < 0.05;
        assert_eq!(zombie.baby(), baby, "{seed}");
        babies += i32::from(baby);
        if baby && random.next_float() >= 0.05 {
            random.next_float();
        }
        let draw = random.next_float();
        let doors = draw < special * 0.1;
        // What only the multiplier holds back from the doors.
        held_back += i32::from(!doors && draw < 0.1);
        // Its armour, its weapon, then their enchantments.
        let mut worn = std::collections::BTreeMap::new();
        if random.next_float() < 0.15 * special {
            random.next_int_bounded(3);
            for _ in 0..3 {
                random.next_float();
            }
            for (place, slot) in ["head", "chest", "legs", "feet"].into_iter().enumerate() {
                if place > 0 && random.next_float() < 0.1 {
                    break;
                }
                worn.insert(slot, zombie.equipped(slot).expect(slot).kind.item);
            }
        }
        if random.next_float() < 0.05 {
            random.next_int_bounded(6);
            worn.insert("mainhand", zombie.equipped("mainhand").unwrap().kind.item);
            armed += 1;
        }
        for (slot, chance) in [
            ("mainhand", 0.25),
            ("feet", 0.5),
            ("legs", 0.5),
            ("chest", 0.5),
            ("head", 0.5),
        ] {
            let Some(&item) = worn.get(slot) else {
                assert!(zombie.equipped(slot).is_none(), "{seed} {slot}");
                continue;
            };
            if random.next_float() < chance * special {
                let cost = 5 + random.next_int_bounded((special * 17.0) as i32 + 1);
                let value = item.defaults().enchantability.unwrap();
                enchantment::select(&mut random, item, value, cost, &SPAWN_ENCHANTMENTS);
                enchanted += 1;
            }
        }
        let help = random.next_double() * f64::from(0.1_f32);
        let resistance = random.next_double() * f64::from(0.05_f32);
        let follow = random.next_double() * 1.5 * f64::from(special);
        let leader = random.next_float() < special * 0.05;
        let saved = format!("{:?}", zombie.save().get("attributes"));
        for drawn in [help, resistance] {
            let drawn = format!("{:?}", Tag::Double(drawn));
            assert!(saved.contains(&drawn), "{seed}: {saved}");
        }
        let extra = has(&saved, "minecraft:zombie_random_spawn_bonus");
        assert_eq!(extra, follow > 1.0, "{seed}");
        far += i32::from(follow > 1.0);
        let led = has(&saved, "minecraft:leader_zombie_bonus");
        assert_eq!(led, leader, "{seed}");
        assert_eq!(flag("CanBreakDoors"), doors || leader, "{seed}");
        if leader {
            leaders += 1;
            let more = random.next_double() * 0.25 + 0.5;
            let health = random.next_double() * 3.0 + 1.0;
            for drawn in [more, health] {
                let drawn = format!("{:?}", Tag::Double(drawn));
                assert!(saved.contains(&drawn), "{seed}: {saved}");
            }
            let most = (20.0 * (1.0 + health)) as f32;
            assert_eq!((zombie.health, zombie.max_health()), (most, most), "{seed}");
        } else {
            assert_eq!(zombie.health, 20.0, "{seed}");
        }
    }
    assert!(babies > 0 && leaders > 0 && far > 0 && held_back > 0);
    assert!(armed > 0 && enchanted > 0);
}

/// A young one is small, fast, shown as such, and stays young across a save.
#[test]
fn a_baby_zombie_is_small_fast_and_stays_one() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, "{IsBaby:1b,NoAI:1b}");
    let packets = game.take_out(player);
    let packets = packets.iter().filter_map(|out| match out {
        Out::Packet(body) => Some(format!("{:?}", Packet::decode(body).unwrap())),
        _ => None,
    });
    let packets = packets.collect::<Vec<_>>().join("\n");
    assert!(packets.contains("(16, Boolean(true))"), "{packets}");
    // The speed is told once it has ticked.
    let mut walked = mob(&game, id);
    walked.ticks = 1;
    let told = format!("{:?}", crate::game::mobs::after_data(&walked));
    assert!(told.contains("minecraft:baby"), "{told}");
    let zombie = mob(&game, id);
    let adult = f64::from(0.23_f32);
    assert_eq!(zombie.movement_speed(), adult * 1.5);
    assert_eq!(zombie.eye_height(), f64::from(0.775_f32));
    let bounds = zombie.bounds();
    assert!((bounds.max[1] - bounds.min[1] - f64::from(0.98_f32)).abs() < 1.0e-9);
    for _ in 0..50 {
        game.tick();
    }
    assert!(mob(&game, id).baby());
    let saved = mob(&game, id).save();
    assert_eq!(saved.get("IsBaby"), Some(&Tag::Byte(1)));
    assert!(saved.get("Age").is_none());
    assert!(Mob::load(1000, &saved, 1).unwrap().baby());

    let id = summon(&mut game, player, "{NoAI:1b}");
    let zombie = mob(&game, id);
    assert_eq!(zombie.movement_speed(), adult);
    assert_eq!(zombie.save().get("IsBaby"), Some(&Tag::Byte(0)));
}

/// `igniteForSeconds(8)`: what one tick has taken of 160 when it is first seen.
#[test]
fn the_sun_sets_a_zombie_alight_for_eight_seconds() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, "{}");
    let first = (0..400).find_map(|_| {
        game.tick();
        game.mobs().get(id).map(|mob| mob.fire).filter(|&f| f > 0)
    });
    assert!(matches!(first, Some(158..=160)), "{first:?}");
}

/// The fire first hurts in the tick after the one the sun sets it in.
#[test]
fn a_zombie_set_alight_is_first_hurt_a_tick_later() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, "{}");
    let lit = (0..400).find(|_| {
        game.tick();
        mob(&game, id).fire > 0
    });
    assert!(lit.is_some());
    assert_eq!(mob(&game, id).health, 20.0);
    game.tick();
    assert_eq!(mob(&game, id).health, 19.0);
}

/// Under the open sky late in the day, with a brightness of 11: not above one half, though
/// vanilla's draw would succeed one tick in two thousand.
#[test]
fn a_dim_day_does_not_burn() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, "{}");
    let [x, y, z] = mob(&game, id).position;
    let eyes = [x, y + 1.74, z].map(|c| c.floor() as i32);
    let late = (6000..DUSK).find(|&time| {
        game.set_day_time(time);
        game.brightness_now(eyes) == 11
    });
    assert!(late.is_some());
    for _ in 0..20_000 {
        game.burn_monsters();
        assert!(mob(&game, id).fire <= 0);
    }
}

/// At midnight the sky gives nothing, and lamps do not burn.
#[test]
fn lamps_at_night_do_not_burn() {
    let (mut game, player) = land("minecraft:plains", false);
    game.input(player, crate::game::Input::Loaded).unwrap();
    run(&mut game, "time set midnight");
    let id = summon(&mut game, player, "{}");
    let [x, _, z] = mob(&game, id).position.map(|c| c.floor() as i32);
    for dx in -1..=1 {
        for dz in -1..=1 {
            let pos = ChunkPos {
                x: (x >> 4) + dx,
                z: (z >> 4) + dz,
            };
            let mut lit = (**game.chunks.get(pos).expect("loaded")).clone();
            let light = Arc::make_mut(&mut lit.light);
            light.block.fill(SectionLight::Uniform(15));
            game.chunks.lit(pos, Ok(Arc::new(lit)), true, false);
        }
    }
    for _ in 0..200 {
        game.burn_monsters();
        assert!(mob(&game, id).fire <= 0);
    }
}

/// Whether a zombie summoned with `data` catches fire within twenty seconds, after `prepare`.
fn burns(data: &str, prepare: impl FnOnce(&mut Game, [i32; 3])) -> bool {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    let cell = [x, y, z + 6.0].map(|c| c.floor() as i32);
    prepare(&mut game, cell);
    let id = summon(&mut game, player, data);
    (0..400).any(|_| {
        game.tick();
        game.mobs().get(id).is_some_and(|mob| mob.fire > 0)
    })
}

fn put(game: &mut Game, at: [i32; 3], block: Block) {
    assert!(
        game.chunks
            .change_block(at, block.default_state(), UPDATE_ALL)
    );
}

#[test]
fn the_sun_sets_a_zombie_alight_unless_something_guards_it() {
    let still = "{}";
    assert!(burns(still, |_, _| {}));
    // `burnUndead` asks nothing of `NoAI`.
    assert!(burns("{NoAI:1b}", |_, _| {}));
    assert!(!burns(
        r#"{equipment:{head:{id:"minecraft:stone"}}}"#,
        |_, _| {}
    ));
    assert!(burns(
        r#"{equipment:{chest:{id:"minecraft:stone"}}}"#,
        |_, _| {}
    ));
    assert!(!burns(still, |game, _| {
        run(game, "time set midnight");
    }));
}

/// The test world is too hot for rain: this one is in the plains.
#[test]
fn a_zombie_in_the_rain_does_not_burn() {
    let burns = |rain: bool| {
        let (mut game, player) = land("minecraft:plains", false);
        game.input(player, crate::game::Input::Loaded).unwrap();
        run(&mut game, "time set noon");
        if rain {
            run(&mut game, "weather rain");
            for _ in 0..40 {
                game.tick();
            }
        }
        let id = summon(&mut game, player, "{}");
        (0..400).any(|_| {
            game.tick();
            game.mobs().get(id).is_some_and(|mob| mob.fire > 0)
        })
    };
    assert!(burns(false));
    assert!(!burns(true));

    // Standing in a slab, under the rain's floor: its head is in the rain all the same.
    let (mut game, player) = land("minecraft:plains", false);
    game.input(player, crate::game::Input::Loaded).unwrap();
    run(&mut game, "time set noon");
    run(&mut game, "weather rain");
    for _ in 0..40 {
        game.tick();
    }
    let id = summon(&mut game, player, "{NoAI:1b}");
    let feet = mob(&game, id).position.map(|c| c.floor() as i32);
    put(&mut game, feet, Block::OAK_SLAB);
    assert!(!game.is_raining_at(feet));
    for _ in 0..400 {
        game.burn_monsters();
        assert!(mob(&game, id).fire <= 0);
    }
}

/// `canSeeSky`: as bright as day by lamps, under no sky.
#[test]
fn a_zombie_which_does_not_see_the_sky_does_not_burn() {
    let burns = |dark: bool| {
        let (mut game, player) = land("minecraft:plains", dark);
        game.input(player, crate::game::Input::Loaded).unwrap();
        run(&mut game, "time set noon");
        let id = summon(&mut game, player, "{}");
        for x in -2..=2 {
            for z in -2..=2 {
                let pos = ChunkPos { x, z };
                let mut lit = (**game.chunks.get(pos).expect("loaded")).clone();
                let light = Arc::make_mut(&mut lit.light);
                light.block.fill(SectionLight::Uniform(15));
                game.chunks.lit(pos, Ok(Arc::new(lit)), true, false);
            }
        }
        (0..400).any(|_| {
            game.tick();
            game.mobs().get(id).is_some_and(|mob| mob.fire > 0)
        })
    };
    assert!(burns(false));
    assert!(!burns(true));
}

#[test]
fn a_zombie_in_water_does_not_burn() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, "{}");
    let [x, y, z] = mob(&game, id).position.map(|c| c.floor() as i32);
    for dx in -3..=3 {
        for dz in -3..=3 {
            let edge = [dx, dz].iter().any(|d: &i32| d.abs() == 3);
            let block = if edge { Block::STONE } else { Block::WATER };
            for dy in 0..3 {
                put(&mut game, [x + dx, y + dy, z + dz], block);
            }
        }
    }
    // The sun alone, without the tick of the zombie, which would put it out.
    for _ in 0..400 {
        game.burn_monsters();
        assert!(mob(&game, id).fire <= 0);
    }
}

/// `Mob.baseTick`: overdue, it speaks as a hostile one, and waits 80 ticks before it may again.
#[test]
fn a_zombie_groans_now_and_then() {
    let ambient = named(SoundEvent::ENTITY_ZOMBIE_AMBIENT);
    let (mut game, player) = ready();
    // Not in the sun, which would hurt it before the hit of this test.
    game.entities.random = LegacyRandom::new(7);
    run(&mut game, "time set midnight");
    let id = summon(&mut game, player, "{NoAI:1b}");
    let baby = summon(&mut game, player, "{NoAI:1b,IsBaby:1b}");
    game.take_out(player);
    for id in [id, baby] {
        game.entities.store.get_mut::<Mob>(id).unwrap().ambient_time = 2000;
    }
    game.tick();
    let said: Vec<_> = heard(&mut game, player);
    let said: Vec<_> = said.iter().filter(|one| one.1 == ambient).collect();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said.iter().all(|one| one.0 == 5), "{said:?}");
    let pitches = [said[0].2, said[1].2];
    assert!((0.8..=1.2).contains(&pitches[0]), "{pitches:?}");
    assert!((1.3..=1.7).contains(&pitches[1]), "{pitches:?}");
    assert_eq!(mob(&game, id).ambient_time, -80);
    // A hit is heard in its place.
    game.entities.store.get_mut::<Mob>(id).unwrap().ambient_time = 500;
    let kind = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:generic")
        .unwrap();
    game.hurt_mob(id, kind, 1.0, None);
    assert_eq!(mob(&game, id).ambient_time, -80);
}

/// Two points of armor: `CombatRules.getDamageAfterAbsorb`.
#[test]
fn the_armor_of_a_zombie_softens_what_it_can() {
    let health = |kind: &str, data: &str| {
        let (mut game, player) = ready();
        let id = summon(&mut game, player, data);
        let kind = blazerod_data::synced::DAMAGE_TYPE
            .registry
            .id(kind)
            .unwrap();
        game.hurt_mob(id, kind, 10.0, None);
        mob(&game, id).health
    };
    // Of 2 points, 0.4 hold against a hit of 10: 1.6 in a hundred.
    let soft = health("minecraft:cactus", "{NoAI:1b}");
    assert!(
        (soft - (20.0 - 10.0 * (1.0 - 0.4 / 25.0))).abs() < 1.0e-5,
        "{soft}"
    );
    assert_eq!(health("minecraft:on_fire", "{NoAI:1b}"), 10.0);
    // Twelve points of its file, with eight of toughness: 12 - 10 / 4 hold.
    let armored = r#"{NoAI:1b,attributes:[{id:"minecraft:armor",base:12d},{id:"minecraft:armor_toughness",base:8d}]}"#;
    let soft = health("minecraft:cactus", armored);
    assert!(
        (soft - (20.0 - 10.0 * (1.0 - 9.5 / 25.0))).abs() < 1.0e-5,
        "{soft}"
    );
}

#[test]
fn resistance_to_knockback_takes_its_share() {
    let speed = |resistance: f64| {
        let (mut game, player) = ready();
        let data = format!(
            "{{NoAI:1b,attributes:[{{id:\"minecraft:knockback_resistance\",base:{resistance}d}}]}}"
        );
        let id = summon(&mut game, player, &data);
        game.throw_mob(id, 0.4, [0.0, -1.0]);
        mob(&game, id).velocity[2]
    };
    assert!((speed(0.0) - 0.4).abs() < 1.0e-9);
    assert!((speed(0.25) - 0.3).abs() < 1.0e-9);
    assert_eq!(speed(1.0), 0.0);
}

/// Five points, twelve for a young one, and rotten flesh with it.
#[test]
fn a_zombie_killed_by_a_player_gives_points_and_flesh() {
    // One game: the sequence of the table goes on from one to the next.
    let (mut game, player) = ready();
    let mut kill = |data: &str| {
        let id = summon(&mut game, player, data);
        let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
        mob.hurt_by_player();
        let before: i32 = game.orbs().iter().map(|o| o.value * o.count).sum();
        game.kill_mob(id);
        let points: i32 = game.orbs().iter().map(|o| o.value * o.count).sum();
        let items: Vec<Item> = game.items().iter().map(|i| i.stack.kind.item).collect();
        (points - before, items)
    };
    let found: Vec<_> = (0..40).map(|_| kill("{NoAI:1b}")).collect();
    assert!(found.iter().all(|one| one.0 == 5));
    let all = found.iter().flat_map(|one| &one.1);
    assert!(all.clone().any(|item| *item == Item::ROTTEN_FLESH));
    assert!(all.clone().all(|item| *item != Item::RED_MUSHROOM));
    assert!(
        all.clone()
            .all(|item| *item != Item::MUSIC_DISC_LAVA_CHICKEN)
    );
    assert_eq!(kill("{NoAI:1b,IsBaby:1b}").0, 12);
}

/// Iron, carrots and potatoes are for a player's kill alone.
#[test]
fn the_rare_drops_of_a_zombie_need_a_player() {
    let (mut game, player) = ready();
    let rare = [Item::IRON_INGOT, Item::CARROT, Item::POTATO];
    let mut kill = |by_player: bool| {
        let id = summon(&mut game, player, "{NoAI:1b}");
        if by_player {
            let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
            mob.hurt_by_player();
        }
        game.kill_mob(id);
        let items = game.items();
        items.iter().any(|i| rare.contains(&i.stack.kind.item))
    };
    assert!((0..300).all(|_| !kill(false)));
    assert!((0..300).any(|_| kill(true)));
}

#[test]
fn a_zombie_in_powder_snow_does_not_burn() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, "{}");
    let feet = mob(&game, id).position.map(|c| c.floor() as i32);
    put(&mut game, feet, Block::POWDER_SNOW);
    for _ in 0..400 {
        game.burn_monsters();
        assert!(mob(&game, id).fire <= 0);
    }
}

/// `Silent`: neither its groan nor what a hit or a death of it says.
#[test]
fn a_silent_zombie_is_not_heard() {
    let kind = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:generic")
        .unwrap();
    for (data, count) in [("{NoAI:1b}", 4), ("{NoAI:1b,Silent:1b}", 0)] {
        let (mut game, player) = ready();
        let id = summon(&mut game, player, data);
        game.take_out(player);
        game.entities.store.get_mut::<Mob>(id).unwrap().ambient_time = 2000;
        game.entities.store.get_mut::<Mob>(id).unwrap().speak();
        game.sound_mobs();
        run(&mut game, "effect give @e[type=zombie] minecraft:bad_omen");
        game.hurt_mob(id, kind, 1.0, None);
        game.kill_mob(id);
        let heard = heard(&mut game, player);
        assert_eq!(heard.len(), count, "{data}: {heard:?}");
    }
}

#[test]
fn no_zombie_is_summoned_in_a_peaceful_world() {
    let (mut game, _) = ready();
    run(&mut game, "difficulty peaceful");
    let lines = run(&mut game, "summon zombie ~ ~ ~3");
    let refused = blazerod_text::english_message("commands.summon.failed.peaceful", &[]);
    assert_eq!(lines, [format!("System chat: {refused}")]);
    assert!(game.mobs().is_empty());
    run(&mut game, "summon cow ~ ~ ~3");
    assert_eq!(game.mobs().len(), 1);
}

/// `Monster.updateNoActionTime`: in the light, with no player near, two ticks more each tick.
#[test]
fn the_light_tires_a_monster_left_alone() {
    let idle = |time: &str| {
        let (mut game, player) = ready();
        run(&mut game, &format!("time set {time}"));
        let [x, y, z] = game.players[&player].player.position;
        // A helmet: what the sun did would wake it.
        let line = format!(
            "summon zombie {x} {y} {} {{equipment:{{head:{{id:\"minecraft:stone\"}}}}}}",
            z + 40.0
        );
        run(&mut game, &line);
        for _ in 0..40 {
            game.tick();
        }
        game.mobs().iter().next().unwrap().idle()
    };
    assert_eq!(idle("noon"), 120);
    assert_eq!(idle("midnight"), 40);
}

/// `/attribute` knows the defaults of the kind.
#[test]
fn a_zombie_has_its_own_defaults_for_the_command() {
    let (mut game, _) = ready();
    run(&mut game, "summon zombie ~ ~ ~3");
    let zombie = "@e[type=zombie,limit=1]";
    for (line, value) in [("follow_range base reset", "35.0"), ("armor get", "2.0")] {
        let told = run(&mut game, &format!("attribute {zombie} {line}"));
        assert!(told.iter().any(|one| one.ends_with(value)), "{told:?}");
    }
}

/// Beyond the simulation distance nothing would burn a fire down: none is lit there.
#[test]
fn a_zombie_which_does_not_tick_does_not_catch_fire() {
    let mut game = crate::game::tests::game_with(|rules| {
        (rules.view_distance, rules.simulation_distance) = (10, 3);
    });
    let player = join(&mut game, 1);
    for _ in 0..40 {
        advance(&mut game);
    }
    run(&mut game, "time set noon");
    let [x, y, z] = game.players[&player].player.position;
    let [near, far] = [10.0, 100.0].map(|east| {
        let line = format!(
            "summon zombie {} {y} {z} {{PersistenceRequired:1b}}",
            x + east
        );
        run(&mut game, &line);
        game.mobs().iter().last().unwrap().id
    });
    for _ in 0..600 {
        game.burn_monsters();
    }
    assert!(mob(&game, near).fire > 0);
    assert_eq!(mob(&game, far).fire, 0);
}

/// With someone to reach, a creature drops as far as its health and the difficulty let it.
#[test]
fn a_creature_with_a_target_drops_further_the_easier_the_fight_and_the_healthier_it_is() {
    let (mut game, player) = land("minecraft:plains", false);
    let id = summon(&mut game, player, "{NoAI:1b}");
    let mut drop = |target: Option<i32>, difficulty: u8, health: f32| {
        let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
        (mob.hunt.target, mob.difficulty) = (target, difficulty);
        mob.health = health;
        mob.max_fall()
    };
    assert_eq!(drop(None, 3, 20.0), 3);
    // A third of its health is kept; four blocks less for each step below hard.
    assert_eq!(drop(Some(player), 3, 20.0), 16);
    assert_eq!(drop(Some(player), 2, 20.0), 12);
    assert_eq!(drop(Some(player), 1, 20.0), 8);
    assert_eq!(drop(Some(player), 3, 5.0), 3);
}

#[test]
fn a_way_is_sought_with_the_creatures_own_follow_range_and_nature() {
    let (mut game, player) = land("minecraft:plains", false);
    let data = "{NoAI:1b,attributes:[{id:\"minecraft:follow_range\",base:40d}]}";
    let id = summon(&mut game, player, data);
    let gait = game.mobs().get(id).unwrap().gait();
    assert_eq!((gait.range, gait.floats), (40.0, false));
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, &format!("summon cow {x} {y} {}", z + 3.0));
    let cow = game.mobs().iter().last().unwrap().gait();
    assert!(cow.floats && cow.drop == 3);
}

#[test]
fn the_difficulty_of_the_game_reaches_the_creatures() {
    let (mut game, player) = land("minecraft:plains", false);
    let id = summon(&mut game, player, "{NoAI:1b}");
    for (name, level) in [("hard", 3), ("easy", 1)] {
        run(&mut game, &format!("difficulty {name}"));
        game.tick();
        assert_eq!(mob(&game, id).difficulty, level);
    }
}

/// The way it looks for drops as far as it dares, and a creeper dares all but one point.
#[test]
fn the_way_of_a_hunter_drops_as_far_as_it_dares() {
    let (mut game, player) = land("minecraft:plains", false);
    let zombie = summon(&mut game, player, "{NoAI:1b}");
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon creeper {x} {y} {} {{NoAI:1b}}", z + 3.0),
    );
    let creeper = game.mobs().iter().last().unwrap().id;
    let mut drop = |id: i32, health: f32| {
        let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
        (mob.hunt.target, mob.health) = (Some(player), health);
        (mob.max_fall(), mob.gait().drop)
    };
    assert_eq!(drop(zombie, 20.0), (12, 12));
    assert_eq!(drop(creeper, 20.0), (22, 22));
    assert_eq!(drop(creeper, 5.0), (7, 7));
}

/// A new piglin's sword or crossbow and its gold are enchanted by the same draws as a
/// zombie's, after those which give them.
#[test]
fn a_new_piglin_is_enchanted_by_vanillas_draws() {
    let (mut game, _) = ready();
    run(&mut game, "difficulty hard");
    game.set_day_time(24_000 * 200);
    let at = [0.5, -60.0, 0.5];
    let special = game.special_difficulty(at);
    let mut enchanted = 0;
    for seed in 0..300_i64 {
        let seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d);
        game.entities.random = LegacyRandom::new(seed);
        let piglin = game.new_mob(&PIGLIN, at);
        let mut random = LegacyRandom::new(seed);
        random.next_long();
        random.next_long();
        random.next_double();
        random.next_double();
        random.next_float();
        if random.next_float() < 0.2 {
            // A child holds and wears nothing.
            assert!(piglin.equipped("mainhand").is_none(), "{seed}");
            continue;
        }
        if random.next_float() >= 0.5 {
            random.next_int_bounded(10);
        }
        let mut worn = vec!["mainhand"];
        for slot in ["head", "chest", "legs", "feet"] {
            if random.next_float() < 0.1 {
                worn.push(slot);
            }
        }
        for (slot, chance) in [
            ("mainhand", 0.25),
            ("feet", 0.5),
            ("legs", 0.5),
            ("chest", 0.5),
            ("head", 0.5),
        ] {
            if !worn.contains(&slot) {
                continue;
            }
            let stack = piglin.equipped(slot).expect(slot);
            let mut levels = Vec::new();
            if random.next_float() < chance * special {
                let cost = 5 + random.next_int_bounded((special * 17.0) as i32 + 1);
                let item = stack.kind.item;
                let value = item.defaults().enchantability.unwrap();
                levels = enchantment::select(&mut random, item, value, cost, &SPAWN_ENCHANTMENTS)
                    .into_iter()
                    .map(|(one, level)| (one.name, level))
                    .collect();
            }
            let mut found = crate::tool::enchantments(Some(&stack));
            found.sort_unstable();
            levels.sort_unstable();
            assert_eq!(found, levels, "{seed} {slot}");
            enchanted += usize::from(!levels.is_empty());
        }
    }
    assert!(enchanted > 0);
}
