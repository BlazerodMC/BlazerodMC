//! What a hostile client costs the tick (#369). Benchmark, to run in release: `cargo test --release
//! -p blazerod-game --lib hostile -- --ignored --nocapture`.

use std::time::Instant;

use super::*;

const PLAYERS: u128 = 100;
/// The server's `INBOX`, plus the one extra packet it reads per tick (`Players::serve`).
const DRAINED: usize = 129;
const VIEW: i8 = 5;

#[derive(Clone, Copy)]
struct Scenario {
    name: &'static str,
    mode: GameType,
    /// What is stacked on the 4 blocks of stone of the ground.
    fill: Option<(Block, u16)>,
    /// One block of stone every 16: no empty section, almost nothing to touch.
    pillars: bool,
    /// Blocks placed one by one.
    blocks: &'static [([i32; 3], Block)],
    /// One block every 16, outside what the box sweeps.
    scattered: Option<Block>,
    /// The player claims to be on the ground.
    grounded: bool,
    /// Snow layers, two to five, following the blocks.
    snow: bool,
    /// All the targets are on the same side.
    one_way: bool,
    center: [f64; 3],
    /// The targets alternate between the center plus and minus this.
    reach: [f64; 3],
    /// The velocity the client made the server keep, restored on every tick.
    velocity: [f64; 3],
    sneaking: bool,
}

const AIR: Scenario = Scenario {
    name: "air",
    mode: GameType::Creative,
    fill: None,
    pillars: false,
    blocks: &[],
    scattered: None,
    grounded: false,
    snow: false,
    one_way: false,
    center: [0.5, 10.0, 0.5],
    reach: [32.0, 32.0, 32.0],
    velocity: [64.0, 0.0, 64.0],
    sneaking: false,
};

fn scenarios() -> Vec<Scenario> {
    let buried = |name, block| Scenario {
        name,
        fill: Some((block, 112)),
        center: [0.5, -20.0, 0.5],
        ..AIR
    };
    let small = |name, block| Scenario {
        fill: Some((block, 112)),
        center: [0.5, -20.0, 0.5],
        reach: [3.5, 3.5, 3.5],
        velocity: [7.0, 0.0, 7.0],
        grounded: true,
        name,
        ..AIR
    };
    vec![
        AIR,
        Scenario {
            name: "pillars",
            pillars: true,
            ..AIR
        },
        buried("plants", Block::SHORT_GRASS),
        buried("stone", Block::STONE),
        buried("stone, survival", Block::STONE),
        buried("fences", Block::OAK_FENCE),
        buried("stairs", Block::OAK_STAIRS),
        Scenario {
            name: "edge, sneaking",
            sneaking: true,
            reach: [32.0, 0.0, 32.0],
            velocity: [64.0, 0.0, 64.0],
            ..AIR
        },
        Scenario {
            name: "walking among the pillars",
            pillars: true,
            center: [0.5, -59.0, 0.5],
            reach: [30.0, 0.0, 30.0],
            sneaking: false,
            ..AIR
        },
        Scenario {
            name: "walking 64 among the pillars",
            pillars: true,
            center: [0.5, -59.0, 0.5],
            reach: [63.0, 0.0, 63.0],
            ..AIR
        },
        Scenario {
            name: "edge 64, pillars",
            pillars: true,
            sneaking: true,
            reach: [63.0, 0.0, 63.0],
            ..AIR
        },
        Scenario {
            name: "64 in the air, pillars",
            pillars: true,
            reach: [63.0, 63.0, 63.0],
            velocity: [64.0, 64.0, 64.0],
            ..AIR
        },
        // The worlds of the lookups, and their neighbors.
        Scenario {
            name: "a block under the sneaking player",
            blocks: &[([0, 9, 0], Block::STONE)],
            sneaking: true,
            grounded: true,
            reach: [63.0, 0.0, 63.0],
            velocity: [64.0, 0.0, 64.0],
            ..AIR
        },
        Scenario {
            name: "one stone per section, flush",
            // The player's face 1e-9 from a block: the sweep leaves almost nothing.
            blocks: &[([1, 73, 0], Block::STONE), ([1, 74, 0], Block::STONE)],
            scattered: Some(Block::STONE),
            center: [1.0 - 0.300_000_011_920_929 - 1.0e-9, 10.0, 0.5],
            reach: [63.0, 63.0, 63.0],
            velocity: [64.0, 64.0, 64.0],
            ..AIR
        },
        Scenario {
            name: "powder snow",
            fill: Some((Block::POWDER_SNOW, 112)),
            center: [0.5, -20.0, 0.5],
            reach: [63.0, 31.0, 63.0],
            velocity: [64.0, 64.0, 64.0],
            ..AIR
        },
        Scenario {
            name: "scaffolding, sneaking",
            fill: Some((Block::SCAFFOLDING, 112)),
            center: [0.5, -20.0, 0.5],
            reach: [63.0, 31.0, 63.0],
            sneaking: true,
            ..AIR
        },
        Scenario {
            name: "stairs on the ground, 63 blocks",
            fill: Some((Block::OAK_STAIRS, 112)),
            center: [0.5, -20.0, 0.5],
            reach: [63.0, 0.0, 63.0],
            grounded: true,
            ..AIR
        },
        buried("composters", Block::COMPOSTER),
        buried("hoppers", Block::HOPPER),
        Scenario {
            name: "layered snow, on the ground",
            fill: Some((Block::SNOW, 112)),
            center: [0.5, -20.0, 0.5],
            reach: [63.0, 0.0, 63.0],
            grounded: true,
            ..AIR
        },
        // Just under [`LARGE`]: they go through even when the tick has cost too much.
        small("small ones, powder snow", Block::POWDER_SNOW),
        small("small ones, stone", Block::STONE),
        small("small ones, stairs", Block::OAK_STAIRS),
        small("small ones, composters", Block::COMPOSTER),
        small("small ones, hoppers", Block::HOPPER),
        small("small ones, fences", Block::OAK_FENCE),
        Scenario {
            name: "small ones, sneaking on a block",
            blocks: &[([0, 9, 0], Block::STONE)],
            sneaking: true,
            grounded: true,
            reach: [0.45, 0.0, 0.45],
            velocity: [0.45, 0.0, 0.45],
            ..AIR
        },
        // Step heights all different, each one a new attempt.
        Scenario {
            name: "walking, varied steps",
            blocks: &[
                ([1, 10, 0], Block::STONE),
                ([1, 11, 0], Block::STONE),
                ([2, 10, 12], Block::WHITE_CARPET),
                ([3, 10, 12], Block::OAK_TRAPDOOR),
                ([4, 10, 12], Block::STONE_SLAB),
                ([5, 10, 12], Block::STONECUTTER),
                ([6, 10, 12], Block::CAMPFIRE),
                ([7, 10, 12], Block::LILY_PAD),
                ([8, 10, 12], Block::DAYLIGHT_DETECTOR),
            ],
            snow: true,
            one_way: true,
            grounded: true,
            center: [0.7 - 1.0e-9, 10.0, 0.5],
            reach: [12.0, 0.0, 12.0],
            velocity: [12.0, 0.0, 12.0],
            ..AIR
        },
        // The longest edge back-off under the threshold for large ones.
        Scenario {
            name: "small ones, sneaking over the void",
            sneaking: true,
            grounded: true,
            reach: [4.0, 0.0, 4.0],
            velocity: [4.0, 0.0, 4.0],
            ..AIR
        },
        Scenario {
            name: "walking, normal",
            center: SPAWN,
            reach: [0.1, 0.0, 0.1],
            velocity: [0.0; 3],
            mode: GameType::Survival,
            ..AIR
        },
    ]
}

fn populate(scenario: &Scenario) -> (Game, Vec<i32>) {
    let mut scenario = *scenario;
    if scenario.name.ends_with("survival") {
        scenario.mode = GameType::Survival;
    }
    let mut game = game_seeing(i32::from(VIEW));
    let ids: Vec<i32> = (1..=PLAYERS)
        .map(|uuid| arrive(&mut game, scenario.mode, uuid))
        .collect();
    let mut layers = vec![Layer {
        height: 4,
        block: Block::STONE,
    }];
    if let Some((block, height)) = scenario.fill {
        layers.push(Layer { height, block });
    }
    let mut pillars = Vec::new();
    if scenario.pillars {
        let stone = Block::STONE.default_state();
        for x in (-80..80).step_by(16) {
            for y in (-59..48).step_by(16) {
                for z in (-80..80).step_by(16) {
                    pillars.push(([x, y, z], stone));
                }
            }
        }
    }
    if let Some(block) = scenario.scattered {
        for x in (-80..80).step_by(16) {
            for y in (-64..96).step_by(16) {
                for z in (-80..80).step_by(16) {
                    pillars.push(([x + 14, y + 14, z + 1], block.default_state()));
                }
            }
        }
    }
    let placed = scenario.blocks.iter();
    pillars.extend(placed.map(|&(at, block)| (at, block.default_state())));
    if scenario.snow {
        for layers in 2..=5_u16 {
            let at = [7 + i32::from(layers), 10, 12];
            let state = Block::SNOW.default_state().id() + layers - 1;
            pillars.push((at, BlockState::from_id(state).unwrap()));
        }
    }
    for _ in 0..3 {
        advance_in(&mut game, (layers.clone(), 0), &pillars);
    }
    for &id in &ids {
        game.take_out(id);
    }
    (game, ids)
}

/// The server keeps this packet, and those that follow, for a later tick.
fn held(game: &mut Game, id: i32, input: &Input) -> bool {
    game.must_wait(id, input)
}

/// The state a hostile client obtained from the server, restored before its packets and then before
/// the tick, whose drift then sweeps the kept velocity. Returns whether it claims to be on the
/// ground.
fn arm(game: &mut Game, id: i32, scenario: &Scenario) -> bool {
    let grounded = scenario.grounded || scenario.sneaking || scenario.name.starts_with("walking");
    let playing = game.players.get_mut(&id).unwrap();
    playing.place(scenario.center);
    playing.body.velocity = scenario.velocity;
    playing.body.data.set_flag(SHIFT, scenario.sneaking);
    playing.player.on_ground = grounded;
    grounded
}

/// What the connection of player `id` gets read in one tick; returns the packets read.
fn flood(game: &mut Game, id: i32, scenario: &Scenario, sent: &mut u32) -> usize {
    let [plus, minus] =
        [1.0, -1.0].map(|sign| [0, 1, 2].map(|a| scenario.center[a] + sign * scenario.reach[a]));
    if scenario.name == "walking, normal" {
        go(game, id, if *sent % 2 == 0 { plus } else { minus }, true);
        *sent += 1;
        return 2;
    }
    let grounded = arm(game, id, scenario);
    let mut read = 0;
    while read < DRAINED {
        let playing = &game.players[&id];
        let there = scenario.one_way || *sent % 2 == 0;
        let target = if there { plus } else { minus };
        let input = if playing.travel.teleport.awaiting.is_some() {
            Input::AcceptTeleport {
                id: playing.travel.teleport.id,
                position: target,
                rotation: [0.0; 2],
            }
        } else if playing.moved_this_tick {
            Input::TickEnd
        } else {
            Input::Move {
                position: Some(target),
                rotation: None,
                on_ground: grounded,
            }
        };
        if held(game, id, &input) {
            break;
        }
        *sent += u32::from(!matches!(input, Input::TickEnd));
        game.input(id, input).unwrap();
        read += 1;
    }
    read
}

#[test]
#[ignore = "measurement, in release"]
fn hostile_moves() {
    let ticks: usize = std::env::var("TICKS").map_or(10, |v| v.parse().unwrap());
    let only = std::env::var("ONLY").unwrap_or_default();
    for scenario in scenarios() {
        if !scenario.name.contains(&only) {
            continue;
        }
        let (mut game, ids) = populate(&scenario);
        let mut sent = vec![0; ids.len()];
        let mut times = Vec::new();
        let mut read = 0;
        for _ in 0..ticks {
            let start = Instant::now();
            for (&id, sent) in ids.iter().zip(&mut sent) {
                read += flood(&mut game, id, &scenario, sent);
            }
            if scenario.name != "walking, normal" {
                for &id in &ids {
                    arm(&mut game, id, &scenario);
                }
            }
            game.tick();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            for &id in &ids {
                game.take_out(id);
            }
        }
        times.sort_by(f64::total_cmp);
        let moves: u32 = sent.iter().sum();
        println!(
            "{:32} p50 {:10.2} ms  max {:10.2} ms  packets read {:5.1}  moves {:5.1} \
             (per player and per tick)",
            scenario.name,
            times[times.len() / 2],
            times[times.len() - 1],
            read as f64 / (ids.len() * ticks) as f64,
            f64::from(moves) / (ids.len() * ticks) as f64,
        );
    }
}

/// The velocity that sprint jumps make the server keep.
#[test]
#[ignore = "measurement"]
fn hostile_speed_is_inflated_by_jumps() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.players
        .get_mut(&id)
        .unwrap()
        .body
        .data
        .set_flag(SPRINT, true);
    for tick in 1..=40 {
        // 32 jumps: high enough not to touch the ground again between two.
        for _ in 0..32 {
            go(&mut game, id, SPAWN, true);
            go(&mut game, id, [0.5, FLOOR + 1.0, 0.5], false);
        }
        advance(&mut game, &[]);
        game.take_out(id);
        if tick % 10 == 0 {
            println!("tick {tick}: {:?}", game.players[&id].body.velocity);
        }
    }
}
