use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_world::ChunkPos;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use crate::block::FireWorld;
use crate::collision::BlockView;
use crate::game::fire::SPREAD_RADIUS;
use crate::game::movement::tests::{advance_biome, entered, world, world_of};
use crate::game::{Game, Out};
use crate::world_change::UPDATE_ALL;

/// The first air above the stone of the flat world.
const Y: i32 = -60;
const FIRE: [i32; 3] = [8, Y + 1, 8];

/// A fire on `floor`, its first tick asked for, without random ticks.
fn lit(floor: Block, more: &[([i32; 3], BlockState)]) -> (Game, i32) {
    let mut edits = vec![([8, Y, 8], floor.default_state())];
    edits.extend_from_slice(more);
    let block = match floor {
        Block::SOUL_SAND => Block::SOUL_FIRE,
        _ => Block::FIRE,
    };
    edits.push((FIRE, block.default_state()));
    let (mut game, id) = world_of(GameType::Creative, &edits);
    game.set_random_tick_speed(0);
    game.chunks.schedule(FIRE, 1);
    (game, id)
}

fn block(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).expect("loaded").block()
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick();
    }
}

#[test]
fn fire_goes_out_on_stone_and_stays_on_netherrack() {
    let (mut stone, _) = lit(Block::STONE, &[]);
    let (mut netherrack, _) = lit(Block::NETHERRACK, &[]);
    run(&mut stone, 2000);
    run(&mut netherrack, 6000);
    assert_eq!(block(&stone, FIRE), Block::AIR);
    assert_eq!(block(&netherrack, FIRE), Block::FIRE);
    let state = netherrack.chunks.block_state(8, Y + 1, 8).expect("loaded");
    assert_eq!(state.get(properties::AGE), Some(15));
}

#[test]
fn fire_burns_planks_and_spreads() {
    let planks = Block::OAK_PLANKS.default_state();
    let wall: Vec<_> = (0..4)
        .flat_map(|x| (1..4).map(move |y| ([9 + x, Y + y, 8], planks)))
        .collect();
    let (mut game, _) = lit(Block::NETHERRACK, &wall);
    let count = |game: &Game, wanted| {
        let all = (5..16).flat_map(|x| (0..8).map(move |y| (x, y)));
        all.filter(|&(x, y)| block(game, [x, Y + y, 8]) == wanted)
            .count()
    };
    let mut most = 0;
    for _ in 0..200 {
        run(&mut game, 20);
        most = most.max(count(&game, Block::FIRE));
    }
    assert!(most > 1, "it never spread");
    assert!(count(&game, Block::OAK_PLANKS) < wall.len());
}

#[test]
fn the_game_rule_and_the_distance_of_players_stop_fire() {
    let aged = |game: &Game| {
        let state = game.chunks.block_state(8, Y + 1, 8).expect("loaded");
        state.block() != Block::FIRE || state.get(properties::AGE) != Some(0)
    };
    for (radius, changes) in [(0, false), (1, false), (200, true), (-1, true)] {
        let (mut game, _) = lit(Block::STONE, &[]);
        game.set_fire_spread_radius(radius);
        run(&mut game, 2000);
        assert_eq!(aged(&game), changes, "{radius}");
    }
    // A spectator does not count.
    let (mut game, id) = lit(Block::STONE, &[]);
    game.players.get_mut(&id).expect("player").player.game_mode = GameType::Spectator;
    run(&mut game, 2000);
    assert!(!aged(&game));
    // Held, not dropped: it goes on once allowed again.
    let (mut game, _) = lit(Block::STONE, &[]);
    game.set_fire_spread_radius(0);
    run(&mut game, 100);
    game.set_fire_spread_radius(-1);
    run(&mut game, 2000);
    assert!(aged(&game));
}

#[test]
fn a_fire_without_its_floor_goes_without_particles() {
    for floor in [Block::STONE, Block::SOUL_SAND] {
        let (mut game, id) = lit(floor, &[]);
        game.players.get_mut(&id).expect("player").out.clear();
        game.chunks
            .set([8, Y, 8], Block::AIR.default_state(), UPDATE_ALL);
        game.tick();
        assert_eq!(block(&game, FIRE), Block::AIR, "{floor:?}");
        let particles = game.players[&id].out.iter().any(|out| {
            let Out::Packet(body) = out else {
                return false;
            };
            matches!(Clientbound::decode(body), Ok(Clientbound::LevelEvent(_)))
        });
        assert!(!particles, "{floor:?}");
    }
}

#[test]
fn soul_fire_has_no_tick_and_stays() {
    let (mut game, _) = lit(Block::SOUL_SAND, &[]);
    run(&mut game, 500);
    assert_eq!(block(&game, FIRE), Block::SOUL_FIRE);
}

#[test]
fn only_the_swamps_and_their_like_damp_a_fire() {
    use blazerod_data::synced::WORLDGEN_BIOME;
    let damp = |name: &str| {
        let id = WORLDGEN_BIOME
            .registry
            .entries
            .iter()
            .position(|&n| n == name);
        super::DAMP.contains(&u16::try_from(id.expect("biome")).expect("id"))
    };
    assert_eq!(super::DAMP.len(), 8);
    assert!(damp("minecraft:swamp") && damp("minecraft:jungle"));
    assert!(!damp("minecraft:plains"));
}

/// Lava lights the planks above it, through the random ticks of the game.
#[test]
fn lava_sets_planks_alight() {
    let planks = Block::OAK_PLANKS.default_state();
    let mut edits = vec![([8, Y, 8], Block::LAVA.default_state())];
    edits.extend((5..12).flat_map(|x| (5..12).map(move |z| ([x, Y + 2, z], planks))));
    for (radius, lights) in [(SPREAD_RADIUS, true), (0, false)] {
        let (mut game, _) = world_of(GameType::Creative, &edits);
        game.set_fire_spread_radius(radius);
        game.set_random_tick_speed(4096);
        let lit = |game: &Game| {
            let mut cells = (4..13).flat_map(|x| (4..13).map(move |z| [x, z]));
            cells.any(|[x, z]| (Y..Y + 4).any(|y| block(game, [x, y, z]) == Block::FIRE))
        };
        let mut caught = false;
        for _ in 0..200 {
            game.tick();
            caught = caught || lit(&game);
        }
        assert_eq!(caught, lights, "{radius}");
    }
}

fn tag(fields: &[(&str, Tag)]) -> Tag {
    let mut compound = Compound::new();
    for (key, value) in fields {
        compound.insert(*key, value.clone());
    }
    Tag::Compound(compound)
}

/// The names and counts of the items on the ground, a split stack counted as one.
fn lying(game: &Game) -> Vec<(&'static str, i32)> {
    let items = game.items().iter();
    let mut lying: Vec<_> = items
        .map(|item| (item.stack.kind.item.name(), item.stack.count))
        .collect();
    lying.sort_unstable();
    lying.dedup_by(|next, kept| {
        let same = next.0 == kept.0;
        if same {
            kept.1 += next.1;
        }
        same
    });
    lying
}

/// A filled oak shelf and a lectern with its book, beside a fire on netherrack.
#[test]
fn what_a_shelf_and_a_lectern_hold_comes_out_when_fire_takes_their_place() {
    let text = |text: &str| Tag::String(text.into());
    let item = |id: &str, count| [("id", text(id)), ("count", Tag::Int(count))];
    let mut diamonds = item("minecraft:diamond", 64).to_vec();
    diamonds.push(("Slot", Tag::Byte(1)));
    let held = [
        (
            Block::OAK_SHELF.default_state(),
            "Items",
            Tag::List(vec![tag(&diamonds)]),
            ("minecraft:diamond", 64),
        ),
        (
            Block::LECTERN
                .default_state()
                .set(properties::HAS_BOOK, true)
                .expect("book"),
            "Book",
            tag(&item("minecraft:written_book", 1)),
            ("minecraft:written_book", 1),
        ),
    ];
    let at = [9, Y + 1, 8];
    for (state, field, value, out) in held {
        for burnt in [false, true] {
            let (mut game, _) = lit(Block::NETHERRACK, &[(at, state)]);
            let mut entity = Compound::new();
            for (key, c) in ["x", "y", "z"].iter().zip(at) {
                entity.insert(*key, Tag::Int(c));
            }
            entity.insert(field, value.clone());
            game.chunks.keep_block_entity(at, entity);
            if burnt {
                for _ in 0..20_000 {
                    if block(&game, at) != state.block() {
                        break;
                    }
                    game.tick();
                }
            } else {
                game.chunks.set(at, Block::FIRE.default_state(), UPDATE_ALL);
                game.tick();
            }
            assert_ne!(block(&game, at), state.block(), "{field} {burnt}");
            assert_eq!(lying(&game), [out], "{field} {burnt}");
            assert!(game.chunks.block_entity(at).is_none(), "{field} {burnt}");
            // Put out, or what fell burns as it lies.
            let [x, y, z] = at;
            for cell in (x - 3..=x + 3).flat_map(|x| {
                (y - 1..=y + 3).flat_map(move |y| (z - 3..=z + 3).map(move |z| [x, y, z]))
            }) {
                if block(&game, cell) == Block::FIRE {
                    game.chunks
                        .set(cell, Block::AIR.default_state(), UPDATE_ALL);
                }
            }
            run(&mut game, 5);
            assert_eq!(lying(&game), [out], "once only");
        }
    }
}

#[test]
fn a_damp_biome_changes_how_a_fire_burns() {
    use blazerod_data::synced::WORLDGEN_BIOME;
    let swamp = WORLDGEN_BIOME.registry.entries.iter();
    let swamp = swamp.into_iter().position(|&n| n == "minecraft:swamp");
    let swamp = u16::try_from(swamp.expect("biome")).expect("id");
    let planks = Block::OAK_PLANKS.default_state();
    let cells: Vec<_> = (4..13)
        .flat_map(|x| (4..13).map(move |z| [x, Y, z]))
        .filter(|&cell| cell != [8, Y, 8])
        .collect();
    let history = |biome: u16| {
        let mut edits: Vec<_> = cells.iter().map(|&cell| (cell, planks)).collect();
        edits.push(([8, Y, 8], Block::NETHERRACK.default_state()));
        edits.push((FIRE, Block::FIRE.default_state()));
        let (mut game, _) = entered(GameType::Creative);
        game.set_random_tick_speed(0);
        advance_biome(&mut game, biome, &edits);
        game.chunks.schedule(FIRE, 1);
        let mut history = Vec::new();
        for _ in 0..100 {
            run(&mut game, 20);
            let fires = cells.iter().map(|&[x, _, z]| block(&game, [x, Y + 1, z]));
            history.push(fires.collect::<Vec<_>>());
        }
        history
    };
    // The same draws in both: only the biome differs.
    assert_ne!(history(0), history(swamp));
    assert_eq!(history(0), history(0));
}

#[test]
fn a_shape_change_which_rewrites_a_fire_asks_for_its_tick() {
    let planks = Block::OAK_PLANKS.default_state();
    // In the air beside planks, as read from a file without its tick.
    let edits = [
        ([9, Y + 2, 8], planks),
        ([8, Y + 2, 8], Block::FIRE.default_state()),
    ];
    let (mut game, _) = world_of(GameType::Creative, &edits);
    game.set_random_tick_speed(0);
    let fire = |game: &Game| game.chunks.block_state(8, Y + 2, 8).expect("loaded");
    let before = fire(&game);
    run(&mut game, 100);
    assert_eq!(fire(&game), before);
    game.chunks.set([8, Y + 2, 7], planks, UPDATE_ALL);
    let rewritten = fire(&game);
    assert_ne!(rewritten, before);
    run(&mut game, 2000);
    assert_ne!(fire(&game), rewritten);
}

/// `FireBlock.tick` with `isNearRain`: a fire under the open sky between two walls of planks.
#[test]
fn rain_puts_a_fire_out_and_keeps_it_from_spreading() {
    use blazerod_data::synced::WORLDGEN_BIOME;
    let plains = WORLDGEN_BIOME.registry.entries.iter();
    let plains = plains.into_iter().position(|&n| n == "minecraft:plains");
    let plains = u16::try_from(plains.expect("biome")).expect("id");
    let planks = Block::OAK_PLANKS.default_state();
    // Two cells away, a wall which only a fire spreading to the air beside it can use.
    let far: Vec<_> = (6..11)
        .flat_map(|z| (1..4).map(move |y| [10, Y + y, z]))
        .collect();
    let new_fire = |game: &Game| {
        let cells = (5..14).flat_map(|x| (5..12).map(move |z| [x, z]));
        let mut cells = cells.flat_map(|[x, z]| (1..6).map(move |y| [x, Y + y, z]));
        cells.any(|at| at != FIRE && block(game, at) == Block::FIRE)
    };
    // Netherrack burns for ever, so only the spreading differs.
    for rain in [true, false] {
        let mut edits: Vec<_> = far.iter().map(|&at| (at, planks)).collect();
        edits.push(([8, Y, 8], Block::NETHERRACK.default_state()));
        edits.push((FIRE, Block::FIRE.default_state()));
        let (mut game, _) = entered(GameType::Creative);
        game.set_random_tick_speed(0);
        advance_biome(&mut game, plains, &edits);
        if rain {
            game.set_weather(0, 100_000, true, false);
            run(&mut game, 100);
        }
        game.chunks.schedule(FIRE, 1);
        let mut spread = false;
        for _ in 0..100 {
            run(&mut game, 20);
            spread |= new_fire(&game);
        }
        assert_eq!(spread, !rain, "{rain}");
        assert_eq!(block(&game, FIRE), Block::FIRE, "{rain}");
    }
    // Beside planks on stone, it lives on in the dry and goes out in the rain.
    for rain in [true, false] {
        let mut edits = vec![([9, Y + 1, 8], planks), ([7, Y + 1, 8], planks)];
        edits.push((FIRE, Block::FIRE.default_state()));
        let (mut game, _) = entered(GameType::Creative);
        game.set_random_tick_speed(0);
        advance_biome(&mut game, plains, &edits);
        if rain {
            game.set_weather(0, 100_000, true, false);
            run(&mut game, 100);
        }
        game.chunks.schedule(FIRE, 1);
        run(&mut game, 250);
        let there = block(&game, FIRE) == Block::FIRE;
        assert_eq!(there, !rain, "{rain}");
    }
}

/// One draw on lava runs the fluid twice, one after the other on the level's random.
#[test]
fn a_random_tick_of_lava_runs_its_fluid_twice() {
    let lava = Block::LAVA.default_state();
    let at = [8, Y, 8];
    let (mut game, _) = world_of(GameType::Creative, &[(at, lava)]);
    game.set_fire_spread_radius(SPREAD_RADIUS);
    // What comes next after a number of runs of the fluid, from where the game stands.
    let start = game.loot.level.clone();
    let after = |game: &mut Game, runs: usize| {
        game.loot.level = start.clone();
        for _ in 0..runs {
            game.tick_lava(at);
        }
        game.loot.level.next_int()
    };
    let [once, twice] = [1, 2].map(|runs| after(&mut game, runs));
    game.loot.level = start.clone();
    game.random_tick(at, lava);
    let ticked = game.loot.level.next_int();
    assert_ne!(once, twice);
    assert_eq!(ticked, twice);
}

/// `FireBlock.onPlace`: a fire written by a command ages and goes, as one which was lit.
#[test]
fn a_fire_of_a_command_asks_for_its_tick() {
    let at = [3, -60, 3];
    let asked = |game: &Game| {
        let chunk = ChunkPos { x: 0, z: 0 };
        game.chunks.ticks.waits(chunk, at, Block::FIRE)
    };
    for command in ["setblock 3 -60 3 fire", "fill 3 -60 3 3 -60 3 fire"] {
        let (mut game, _) = world(GameType::Creative, &[]);
        game.run_console(command, true);
        assert!(asked(&game), "{command}");
        run(&mut game, 3000);
        assert_eq!(block(&game, at), Block::AIR, "{command}");
    }
    // A chunk read with its fire keeps what its file says, and asks for nothing of its own.
    let fire = [(at, Block::FIRE.default_state())];
    let (game, _) = world_of(GameType::Creative, &fire);
    assert_eq!(block(&game, at), Block::FIRE);
    assert!(!asked(&game));
}
