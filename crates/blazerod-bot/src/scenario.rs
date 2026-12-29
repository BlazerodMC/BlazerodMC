//! The scenarios, at a client's pace: one step every 50 ms.

use std::fmt::Write;
use std::thread::sleep;
use std::time::{Duration, Instant};

use blazerod_protocol::play::serverbound::{
    ClientTickEnd, Input, MovePlayerPos, MovePlayerRot, MovementFlags, PlayerInput, Punch,
};
use blazerod_protocol::play::{Serverbound, Vec3};

use crate::client::{TICK, status};
use crate::{Bot, Local, Result};

pub const SCENARIOS: [&str; 7] = ["idle", "walk", "meet", "watch", "jump", "hop", "rejoin"];

/// Blocks per tick, below vanilla walking speed.
const STEP: f64 = 0.2;

/// Advances all bots by one tick.
pub(crate) fn tick(bots: &mut [Bot]) -> Result {
    sleep(TICK);
    let end = Instant::now();
    for bot in bots.iter_mut() {
        bot.pump(end)?;
        if bot.loaded {
            bot.play(Serverbound::ClientTickEnd(ClientTickEnd {}))?;
        }
    }
    Ok(())
}

pub(crate) fn ticks(bots: &mut [Bot], count: usize) -> Result {
    (0..count).try_for_each(|_| tick(bots))
}

/// Waits until each bot has joined and has received no more chunks for one second.
pub(crate) fn settle(bots: &mut [Bot]) -> Result {
    let chunks = |bots: &[Bot]| bots.iter().map(|b| b.stats.chunks).sum::<usize>();
    let (mut seen, mut quiet) = (0, 0);
    for _ in 0..600 {
        tick(bots)?;
        quiet = if chunks(bots) == seen { quiet + 1 } else { 0 };
        seen = chunks(bots);
        if quiet >= 20 && bots.iter().all(|b| b.loaded) {
            return Ok(());
        }
    }
    Err("the world does not arrive within 30 s".into())
}

pub(crate) fn place(bot: &mut Bot, position: Vec3, on_ground: bool) -> Result {
    bot.position = Some(position);
    bot.play(Serverbound::MovePlayerPos(MovePlayerPos {
        position,
        flags: MovementFlags {
            on_ground,
            horizontal_collision: false,
        },
    }))
}

pub(crate) fn position(bot: &Bot) -> Result<Vec3> {
    bot.position.ok_or_else(|| "player never placed".into())
}

/// Walks in a straight line along the x axis. The bot faces south: the strafe key, like a client,
/// left toward +x.
fn walk(bots: &mut [Bot], index: usize, blocks: f64) -> Result {
    let keys = Input {
        left: blocks > 0.0,
        right: blocks < 0.0,
        ..Input::default()
    };
    input(&mut bots[index], keys)?;
    let from = position(&bots[index])?;
    let steps = (blocks.abs() / STEP).ceil() as u32;
    for step in 1..=steps {
        let x = from.x + blocks * f64::from(step) / f64::from(steps);
        place(&mut bots[index], Vec3 { x, ..from }, true)?;
        tick(bots)?;
    }
    input(&mut bots[index], Input::default())
}

pub(crate) fn input(bot: &mut Bot, input: Input) -> Result {
    bot.play(Serverbound::PlayerInput(PlayerInput { input }))
}

fn look(bot: &mut Bot, y_rot: f32) -> Result {
    bot.rotation.0 = y_rot;
    bot.play(Serverbound::MovePlayerRot(MovePlayerRot {
        y_rot,
        x_rot: 0.0,
        flags: MovementFlags {
            on_ground: true,
            horizontal_collision: false,
        },
    }))
}

/// A full turn on the spot, in two seconds.
fn turn(bots: &mut [Bot]) -> Result {
    for step in 1..=40_u8 {
        look(&mut bots[0], f32::from(step) * 9.0)?;
        tick(bots)?;
    }
    Ok(())
}

/// The heights of a jump: `BASE_JUMP_POWER`, then the gravity and air drag of `LivingEntity`, at
/// each tick, down to the ground.
fn jump_heights() -> Vec<f64> {
    let (mut height, mut speed) = (0.0_f64, f64::from(0.42_f32));
    let mut heights = Vec::new();
    loop {
        height = (height + speed).max(0.0);
        speed = (speed - 0.08) * f64::from(0.98_f32);
        heights.push(height);
        if height == 0.0 {
            return heights;
        }
    }
}

fn jump(bots: &mut [Bot], index: usize) -> Result {
    let ground = position(&bots[index])?;
    input(
        &mut bots[index],
        Input {
            jump: true,
            ..Input::default()
        },
    )?;
    for height in jump_heights() {
        let y = ground.y + height;
        place(&mut bots[index], Vec3 { y, ..ground }, height == 0.0)?;
        tick(bots)?;
    }
    input(&mut bots[index], Input::default())
}

/// Closes the bots and writes out their traces, one section per bot.
fn finish(trace: &mut String, bots: Vec<(&str, Bot)>) -> Result {
    for (name, mut bot) in bots {
        bot.leave()?;
        for line in bot.trace.take().unwrap_or_default() {
            let _ = writeln!(trace, "{name} {line}");
        }
    }
    Ok(())
}

/// A single bot, which joins, plays and leaves.
fn alone(
    address: Local,
    trace: &mut String,
    label: &str,
    play: impl FnOnce(&mut [Bot]) -> Result,
) -> Result {
    let mut bots = [Bot::join(address, "Alice", true)?];
    settle(&mut bots)?;
    play(&mut bots)?;
    let [bot] = bots;
    finish(trace, vec![(label, bot)])
}

/// Plays a scenario and returns its trace: the status, then the packets received by each bot.
pub fn run(scenario: &str, address: Local) -> Result<String> {
    let mut trace = format!("status status {}\n", status(address)?);
    match scenario {
        // More than 15 s: a keep-alive is expected.
        "idle" => alone(address, &mut trace, "Alice", |bots| ticks(bots, 340))?,
        "walk" => alone(address, &mut trace, "Alice", |bots| {
            walk(bots, 0, 64.0)?;
            settle(bots)
        })?,
        "jump" => alone(address, &mut trace, "Alice", |bots| {
            turn(bots)?;
            jump(bots, 0)?;
            jump(bots, 0)?;
            ticks(bots, 20)
        })?,
        // More than four seconds of jumping: prolonged flight would mean a kick.
        "hop" => alone(address, &mut trace, "Alice", |bots| {
            (0..10).try_for_each(|_| jump(bots, 0))?;
            ticks(bots, 20)
        })?,
        "meet" => {
            let mut bots = vec![Bot::join(address, "Alice", true)?];
            settle(&mut bots)?;
            bots.push(Bot::join(address, "Bob", true)?);
            settle(&mut bots)?;
            walk(&mut bots, 1, 5.0)?;
            let crouch = Input {
                shift: true,
                ..Input::default()
            };
            input(&mut bots[1], crouch)?;
            ticks(&mut bots, 10)?;
            input(&mut bots[1], Input::default())?;
            bots[1].play(Serverbound::Punch(Punch {}))?;
            walk(&mut bots, 1, -5.0)?;
            ticks(&mut bots, 20)?;
            // Bob leaves first: Alice receives the departure.
            let mut bob = bots.pop().ok_or("Bob is missing")?;
            bob.leave()?;
            ticks(&mut bots, 20)?;
            let alice = bots.pop().ok_or("Alice is missing")?;
            finish(&mut trace, vec![("Alice", alice)])?;
            for line in bob.trace.take().unwrap_or_default() {
                let _ = writeln!(trace, "Bob {line}");
            }
        }
        "watch" => {
            let mut bots = vec![Bot::join(address, "Alice", true)?];
            settle(&mut bots)?;
            bots.push(Bot::join(address, "Bob", true)?);
            settle(&mut bots)?;
            // Each direction is held: the server only looks every other tick.
            for y_rot in [90.0, 180.0, 0.0] {
                look(&mut bots[1], y_rot)?;
                ticks(&mut bots, 6)?;
            }
            jump(&mut bots, 1)?;
            ticks(&mut bots, 10)?;
            finish(&mut trace, ["Alice", "Bob"].into_iter().zip(bots).collect())?;
        }
        "rejoin" => {
            alone(address, &mut trace, "Alice", |bots| {
                walk(bots, 0, 32.0)?;
                // All the chunks of the walk before leaving, the same from one run to the next.
                settle(bots)
            })?;
            // The time of one tick for the server to register the departure.
            sleep(Duration::from_secs(1));
            alone(address, &mut trace, "Alice-2", |bots| ticks(bots, 20))?;
        }
        _ => {
            return Err(format!(
                "unknown scenario: {scenario} (known: {})",
                SCENARIOS.join(", ")
            ));
        }
    }
    Ok(trace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_rises_about_a_block_and_a_quarter_and_lands() {
        let heights = jump_heights();
        let top = heights.iter().copied().fold(0.0, f64::max);
        assert!((1.25..1.26).contains(&top), "{top}");
        assert_eq!(heights.last(), Some(&0.0));
    }
}
