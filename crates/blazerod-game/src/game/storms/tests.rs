use blazerod_data::{Block, BlockState, properties};
use blazerod_protocol::play::Clientbound;
use blazerod_world::ChunkPos;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::block::is_lightning_rod;
use crate::collision::BlockView;
use crate::entities::Of;
use crate::game::movement::tests::{FLOOR, advance, advance_biome, entered, packets, world};
use crate::mob::Mob;
use crate::world_change::UPDATE_ALL;

const GROUND: i32 = FLOOR as i32;

/// A survival player at the origin of a thunderstorm over plains, which strikes of its own.
fn storm() -> (Game, i32) {
    let (game, id) = storm_over("minecraft:plains");
    assert!(game.is_raining_at([0, GROUND, 0]));
    (game, id)
}

fn storm_over(biome: &str) -> (Game, i32) {
    let (mut game, id) = entered(GameType::Survival);
    let biome = blazerod_data::synced::WORLDGEN_BIOME
        .registry
        .id(biome)
        .unwrap();
    game.set_weather(0, 100_000, true, true);
    for _ in 0..200 {
        advance_biome(&mut game, biome, &[]);
    }
    assert!(game.is_thundering());
    game.natural_strikes = true;
    game.players.get_mut(&id).unwrap().loading = 0;
    packets(&mut game, id);
    (game, id)
}

/// Seeds far from each other: the first draws of small ones are much alike.
fn spread(seed: i64) -> i64 {
    seed.wrapping_mul(0x1234_5678_9ABC_DEF1)
}

fn bolts(game: &Game) -> Vec<([f64; 3], bool)> {
    let bolts: Of<'_, Bolt> = game.entities.store.of();
    bolts
        .iter()
        .map(|bolt| (bolt.position, bolt.visual_only))
        .collect()
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn set(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, UPDATE_ALL);
}

fn rod(facing: properties::Facing) -> BlockState {
    let state = Block::LIGHTNING_ROD.default_state();
    state.set(properties::FACING, facing).unwrap()
}

fn powered(game: &Game, at: [i32; 3]) -> bool {
    state(game, at).get(properties::POWERED) == Some(true)
}

/// The first seed whose first chance in 100000 comes up.
fn lucky() -> LegacyRandom {
    // Said here too: the same seed gives nought for a divisor of it.
    assert_eq!(CHANCE, 100_000);
    (0..)
        .map(LegacyRandom::new)
        .find(|random| random.clone().next_int_bounded(100_000) == 0)
        .unwrap()
}

#[test]
fn storms_strike_of_their_own_unless_a_test_has_no_use_for_it() {
    let (game, _) = world(GameType::Survival, &[]);
    assert!(!game.natural_strikes);
    assert!(Game::new(game.rules, 100).natural_strikes);
}

/// `raining && isThundering()` comes before the draw: a world which is dry, or in plain
/// rain, draws nothing for it.
#[test]
fn a_tick_without_a_storm_draws_nothing() {
    let (mut game, _) = storm();
    for (raining, thundering) in [(false, false), (true, false)] {
        game.set_weather(0, 100_000, raining, thundering);
        for _ in 0..200 {
            advance(&mut game, &[]);
        }
        let before = game.loot.level.clone();
        game.tick_thunder();
        assert_eq!(
            game.loot.level.clone().next_long(),
            before.clone().next_long()
        );
    }
}

/// One draw for each chunk which a player is close to and whose entities tick.
#[test]
fn each_chunk_of_a_storm_draws_once_in_its_tick() {
    let (mut game, id) = storm();
    let chunks = game.thunder_chunks();
    assert!(chunks.contains(&(0, 0)) && chunks.len() >= 9, "{chunks:?}");
    let mut expected = LegacyRandom::new(1);
    game.loot.level = expected.clone();
    for _ in &chunks {
        assert_ne!(expected.next_int_bounded(CHANCE), 0);
    }
    game.tick_thunder();
    assert_eq!(game.loot.level.next_long(), expected.next_long());
    assert!(bolts(&game).is_empty());
    // A second player at the same place adds none; a spectator brings none.
    let other = crate::game::tests::join(&mut game, 7);
    assert_eq!(game.thunder_chunks(), chunks);
    for id in [id, other] {
        game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    }
    assert!(game.thunder_chunks().is_empty());
}

#[test]
fn a_chunk_which_draws_its_chance_is_struck() {
    let (mut game, _) = storm();
    game.game_rules.values.spawn_mobs = false;
    game.players
        .values_mut()
        .for_each(|p| p.player.health = 0.0);
    game.loot.level = lucky();
    let first = *game.thunder_chunks().first().unwrap();
    game.tick_thunder();
    let [(at, visual)] = bolts(&game)[..] else {
        panic!("one bolt");
    };
    assert!(!visual);
    // In that chunk, on the ground, in the middle of a column.
    let column = [at[0], at[2]].map(|c| (c.floor() as i32) >> 4);
    assert_eq!((column[0], column[1]), first);
    assert_eq!(at[1], FLOOR);
    assert_eq!([at[0].rem_euclid(1.0), at[2].rem_euclid(1.0)], [0.5, 0.5]);
}

/// `isRainingAt`: a storm which brings snow or nothing strikes nothing.
#[test]
fn no_bolt_falls_where_it_does_not_rain() {
    for biome in ["minecraft:desert", "minecraft:snowy_plains"] {
        let (mut game, _) = storm_over(biome);
        game.players
            .values_mut()
            .for_each(|p| p.player.health = 0.0);
        game.strike_in(ChunkPos { x: 0, z: 0 });
        assert!(bolts(&game).is_empty(), "{biome}");
    }
}

#[test]
fn a_tick_of_the_game_makes_the_strikes() {
    let (mut game, _) = storm();
    game.loot.level = lucky();
    advance(&mut game, &[]);
    assert_eq!(bolts(&game).len(), 1);
}

/// A chunk whose entities do not tick is not struck, however near.
#[test]
fn only_the_chunks_which_tick_may_be_struck() {
    let (mut game, _) = storm();
    let all = game.thunder_chunks();
    game.tickets.set_simulation_distance(1);
    advance(&mut game, &[]);
    let ticking = game.thunder_chunks();
    assert!(ticking.contains(&(0, 0)) && ticking.len() < all.len());
    let beyond = all.iter().find(|at| !ticking.contains(at)).unwrap();
    assert!(
        game.chunks
            .get(ChunkPos {
                x: beyond.0,
                z: beyond.1
            })
            .is_some()
    );
}

/// Our bolts are saved: one which is only seen comes back as such.
#[test]
fn a_bolt_which_is_only_seen_stays_so_once_saved() {
    for visual_only in [false, true] {
        let mut bolt = Bolt::new(1, 2, [0.5, FLOOR, 0.5]);
        bolt.visual_only = visual_only;
        let loaded = Bolt::load(3, &bolt.save(), 4).unwrap();
        assert_eq!(loaded.visual_only, visual_only);
    }
}

/// The closest rod within 128 blocks which has nothing over it, and the space above it.
#[test]
fn a_rod_with_nothing_over_it_draws_the_bolt() {
    let (mut game, _) = storm();
    let near = [5, GROUND, 0];
    let far = [-9, GROUND + 3, 0];
    set(&mut game, near, rod(properties::Facing::Up));
    set(&mut game, far, rod(properties::Facing::North));
    let center = [0, GROUND, 0];
    let above = |[x, y, z]: [i32; 3]| Some([x, y + 1, z]);
    assert_eq!(game.rod_near(center), above(near));
    // Before the creatures under the sky: the player stands at the centre.
    assert_eq!(game.lightning_target(0, 0), above(near));
    // Covered, the other is taken.
    set(&mut game, [5, GROUND + 1, 0], Block::GLASS.default_state());
    assert_eq!(game.rod_near(center), above(far));
    set(&mut game, far, Block::AIR.default_state());
    assert_eq!(game.rod_near(center), None);
    set(&mut game, [5, GROUND + 1, 0], Block::AIR.default_state());
    // 128 blocks and one more, to each side.
    for (dx, dz) in [(128_i32, 0_i32), (-128, 0), (0, 128), (0, -128)] {
        let from = |more: i32| {
            [
                near[0] + dx + more * dx.signum(),
                GROUND,
                dz + more * dz.signum(),
            ]
        };
        assert_eq!(game.rod_near(from(0)), above(near), "{dx} {dz}");
        assert_eq!(game.rod_near(from(1)), None, "{dx} {dz}");
    }
}

/// Else one of the living who see the sky, within 3 blocks of the column, drawn among them.
#[test]
fn a_creature_under_the_sky_draws_the_bolt() {
    let (mut game, id) = storm();
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    let top = [8, GROUND, 8];
    game.run_console(&format!("summon cow 11.5 {FLOOR} 8.5"), true);
    assert_eq!(game.lightning_target(8, 8), Some([11, GROUND, 8]));
    // Too far to each side: its box only just reaches, then does not.
    for (x, z, drawn) in [
        (12.4, 8.5, true),
        (12.5, 8.5, false),
        (4.6, 8.5, true),
        (4.5, 8.5, false),
        (8.5, 12.5, false),
        (8.5, 4.5, false),
    ] {
        let cow = game.mobs().iter().next().unwrap().id;
        game.entities.store.teleport(cow, [x, FLOOR, z]);
        assert_eq!(game.lightning_target(8, 8) != Some(top), drawn, "{x} {z}");
    }
    let cow = game.mobs().iter().next().unwrap().id;
    // High over the column, and where no light of the sky comes.
    game.entities.store.teleport(cow, [8.5, 100.0, 8.5]);
    assert_eq!(game.lightning_target(8, 8), Some([8, 100, 8]));
    game.entities.store.teleport(cow, [10.5, FLOOR - 3.0, 8.5]);
    assert_eq!(game.living_under_the_sky(top), [] as [[i32; 3]; 0]);
}

#[test]
fn the_living_who_draw_the_bolt_are_drawn_from_with_players_and_spectators() {
    let (mut game, id) = storm();
    game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
    game.run_console(&format!("summon cow 2.5 {FLOOR} 0.5"), true);
    let living = game.living_under_the_sky([0, GROUND, 0]);
    assert_eq!(living, [[0, GROUND, 0], [2, GROUND, 0]]);
    // A creature which is dying is not one of them.
    game.run_console(&format!("summon cow -2.5 {FLOOR} 0.5"), true);
    assert_eq!(game.living_under_the_sky([0, GROUND, 0]).len(), 3);
    let cows: Vec<i32> = {
        let mobs: Of<'_, Mob> = game.entities.store.of();
        mobs.iter().map(|mob| mob.id).collect()
    };
    game.entities.store.get_mut::<Mob>(cows[1]).unwrap().health = 0.0;
    // The dead draw nothing.
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    assert_eq!(game.living_under_the_sky([0, GROUND, 0]), [[2, GROUND, 0]]);
    game.players.get_mut(&id).unwrap().player.health = 20.0;
    let mut seen = [0; 2];
    for seed in 0..200 {
        game.loot.level = LegacyRandom::new(spread(seed));
        let drawn = LegacyRandom::new(spread(seed)).next_int_bounded(2) as usize;
        assert_eq!(game.lightning_target(0, 0), Some(living[drawn]), "{seed}");
        seen[drawn] += 1;
    }
    assert!(seen[0] > 0 && seen[1] > 0);
}

/// The draw of the skeleton trap follows: with it the bolt is only seen. Not with
/// `spawn_mobs` off, and not on a rod.
#[test]
fn a_bolt_of_the_trap_is_only_seen() {
    let (mut game, id) = storm();
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    game.rules.difficulty = Difficulty::Hard;
    let chunk = ChunkPos { x: 0, z: 0 };
    let chance = f64::from(game.effective_difficulty([0.5, FLOOR, 0.5])) * 0.01;
    assert!(chance > 0.02, "{chance}");
    let strike = |game: &mut Game, seed: i64| {
        game.loot.level = LegacyRandom::new(spread(seed));
        game.strike_in(chunk);
        let [(at, visual)] = bolts(game)[..] else {
            panic!("one bolt");
        };
        let ids: Vec<i32> = {
            let bolts: Of<'_, Bolt> = game.entities.store.of();
            bolts.iter().map(|bolt| bolt.id).collect()
        };
        game.entities.store.remove(&ids, |_| {});
        (at, visual)
    };
    let mut trapped = Vec::new();
    for seed in 0..200 {
        game.game_rules.values.spawn_mobs = true;
        let expected = LegacyRandom::new(spread(seed)).next_double() < chance;
        assert_eq!(strike(&mut game, seed).1, expected, "{seed}");
        if expected {
            trapped.push(seed);
        }
    }
    assert!(!trapped.is_empty());
    game.game_rules.values.spawn_mobs = false;
    assert!(!strike(&mut game, trapped[0]).1);
    // Every column of the chunk has a rod under the spot: no trap there.
    game.game_rules.values.spawn_mobs = true;
    for x in 0..16 {
        for z in 0..16 {
            set(&mut game, [x, GROUND, z], rod(properties::Facing::Up));
        }
    }
    let (at, visual) = strike(&mut game, trapped[0]);
    assert!(!visual);
    assert_eq!(at[1], FLOOR + 1.0);
}

/// A bolt at the top of `below`, after its first tick.
fn bolt_on(game: &mut Game, below: [i32; 3], visual_only: bool) {
    let [x, y, z] = below.map(f64::from);
    game.last_entity_id += 1;
    let mut bolt = Bolt::new(game.last_entity_id, 1, [x + 0.5, y + 1.0, z + 0.5]);
    bolt.visual_only = visual_only;
    game.add_entity(bolt);
    advance(game, &[]);
}

#[test]
fn a_struck_rod_of_any_facing_powers_what_it_stands_on_for_eight_ticks() {
    use properties::Facing::{Down, East, North, South, Up, West};
    let cases = [
        (Up, [0, 1, 0], 1),
        (Down, [0, -1, 0], 1),
        (East, [1, 0, 0], 0),
        (West, [-1, 0, 0], 0),
        (South, [0, 0, 1], 2),
        (North, [0, 0, -1], 2),
    ];
    for (facing, out, axis) in cases {
        let (mut game, id) = storm();
        game.natural_strikes = false;
        let at = [6, GROUND + 4, 6];
        let step = |from: [i32; 3], by: [i32; 3], n: i32| {
            std::array::from_fn::<i32, 3, _>(|a| from[a] + n * by[a])
        };
        let support = step(at, out, -1);
        let beyond = step(at, out, -2);
        set(&mut game, support, Block::STONE.default_state());
        set(&mut game, at, rod(facing));
        set(&mut game, beyond, Block::REDSTONE_LAMP.default_state());
        let lit = |game: &Game| state(game, beyond).get(properties::LIT) == Some(true);
        assert!(!powered(&game, at) && !lit(&game), "{facing:?}");
        packets(&mut game, id);
        // The bolt stands on the rod's block.
        bolt_on(&mut game, at, false);
        assert!(powered(&game, at) && lit(&game), "{facing:?}");
        for _ in 0..7 {
            advance(&mut game, &[]);
        }
        // Told with the blocks of the next tick.
        let sparks = packets(&mut game, id).into_iter().filter(|packet| {
            matches!(packet, Clientbound::LevelEvent(event)
                if event.event == 3002 && event.data == axis)
        });
        assert_eq!(sparks.count(), 1, "{facing:?}");
        assert!(powered(&game, at), "{facing:?}");
        advance(&mut game, &[]);
        assert!(!powered(&game, at), "{facing:?}");
        // The bolt flashes again without powering it anew.
        for _ in 0..60 {
            advance(&mut game, &[]);
            assert!(!powered(&game, at), "{facing:?}");
        }
        assert!(!lit(&game), "{facing:?}");
    }
}

#[test]
fn a_powered_rod_goes_quiet_however_it_came_to_be_and_tells_when_it_goes() {
    let (mut game, _) = storm();
    game.natural_strikes = false;
    let at = [6, GROUND, 6];
    let lamp = [6, GROUND - 1, 7];
    set(&mut game, lamp, Block::REDSTONE_LAMP.default_state());
    let on = rod(properties::Facing::Up)
        .set(properties::POWERED, true)
        .unwrap();
    set(&mut game, at, on);
    for _ in 0..8 {
        advance(&mut game, &[]);
    }
    assert!(!powered(&game, at));
    // Removed while powered: what its support powered is told. The lamp is lit by hand, a
    // rod which is written telling its own neighbours alone.
    set(&mut game, at, on);
    let shining = Block::REDSTONE_LAMP
        .default_state()
        .set(properties::LIT, true)
        .unwrap();
    set(&mut game, lamp, shining);
    let lit = |game: &Game| state(game, lamp).get(properties::LIT) == Some(true);
    for _ in 0..6 {
        advance(&mut game, &[]);
    }
    assert!(lit(&game));
    set(&mut game, at, Block::AIR.default_state());
    for _ in 0..6 {
        advance(&mut game, &[]);
    }
    assert!(!lit(&game));
}

#[test]
fn a_bolt_which_is_only_seen_harms_and_lights_nothing_but_powers_a_rod() {
    let (mut game, id) = storm();
    game.natural_strikes = false;
    game.rules.difficulty = Difficulty::Hard;
    game.players.get_mut(&id).unwrap().loading = 0;
    let at = [1, GROUND, 0];
    set(&mut game, at, rod(properties::Facing::Up));
    bolt_on(&mut game, at, true);
    assert!(powered(&game, at));
    for _ in 0..40 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.players[&id].player.health, 20.0);
    let burning = (-3..=4)
        .flat_map(|x| (-3..=3).map(move |z| [x, GROUND, z]))
        .filter(|&near| state(&game, near).block() == Block::FIRE);
    assert_eq!(burning.count(), 0);
    // On the ground, where the other kind lays fire.
    for visual_only in [true, false] {
        let below = [-6, GROUND - 1, -6];
        bolt_on(&mut game, below, visual_only);
        let fire = state(&game, [-6, GROUND, -6]).block() == Block::FIRE;
        assert_eq!(fire, !visual_only);
    }
}

#[test]
fn every_lightning_rod_is_one_and_no_other_block() {
    let mut rods = 0;
    for state in (0..).map_while(BlockState::from_id) {
        let block = state.block();
        let tagged = crate::block::has_tag(block, "minecraft:lightning_rods");
        assert_eq!(is_lightning_rod(state), tagged, "{}", block.name());
        rods += u32::from(tagged);
    }
    assert!(rods > 24);
}
