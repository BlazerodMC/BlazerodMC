//! `TickCommand`: `tick query`, `rate` and `sprint`.

use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::Game;

#[derive(Debug, Clone, Copy)]
pub(super) enum Tick {
    Query,
    Rate,
    Sprint,
    StopSprint,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let tick = tree.literal(root, "tick");
    tree.require(tick, 3);
    let query = tree.literal(tick, "query");
    tree.executes(query, Action::Tick(Tick::Query));
    let rate = tree.literal(tick, "rate");
    let rate = tree.argument(rate, "rate", ArgumentType::TickRate);
    tree.executes(rate, Action::Tick(Tick::Rate));
    let sprint = tree.literal(tick, "sprint");
    let stop = tree.literal(sprint, "stop");
    tree.executes(stop, Action::Tick(Tick::StopSprint));
    let time = ArgumentType::TickTime(&["60s", "1d", "3d"]);
    let time = tree.argument(sprint, "time", time);
    tree.executes(time, Action::Tick(Tick::Sprint));
}

/// `nanosToMilisString`: one decimal of a `float`.
fn millis(nanos: i64) -> String {
    one_decimal(nanos as f32 / 1_000_000.0)
}

/// Java's `%.1f`, which rounds a half up.
fn one_decimal(value: f32) -> String {
    let tenths = (f64::from(value) * 10.0).round();
    format!("{:.1}", tenths / 10.0)
}

fn report((per_second, each): (i32, String)) -> Text {
    Text::translatable("commands.tick.sprint.report")
        .arg(per_second)
        .arg(each)
}

impl Game {
    /// What is said of a sprint which ran to its end, by the server itself
    /// (`sendSuccessAsServer`).
    pub fn report_sprint(&mut self, ran: (i32, String), inform_ops: bool) -> ConsoleOutput {
        let source = self.console_source(inform_ops);
        let mut output = ConsoleOutput::default();
        self.succeed(&source, report(ran), true, 1, &mut output);
        output
    }

    pub(super) fn tick_command(
        &mut self,
        source: &Source,
        asked: Tick,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        match (asked, arguments.last()) {
            (Tick::Query, _) => self.query_ticks(source, output),
            (Tick::Rate, Some(&(_, Value::Float(rate)))) => {
                self.tick_rate.rate = rate.max(1.0);
                self.tell_tick_rate();
                let message = Text::translatable("commands.tick.rate.success");
                let message = message.arg(one_decimal(rate));
                self.succeed(source, message, true, rate as i32, output);
            }
            (Tick::Sprint, Some(&(_, Value::Integer(ticks)))) => {
                if self.tick_rate.sprint(ticks) {
                    let message = Text::translatable("commands.tick.sprint.stop.success");
                    self.succeed(source, message, true, 1, output);
                }
                let message = Text::translatable("commands.tick.status.sprinting");
                self.succeed(source, message, true, 1, output);
            }
            (Tick::StopSprint, _) => match self.tick_rate.stop() {
                Some(ran) => {
                    self.succeed(source, report(ran), true, 1, output);
                    let message = Text::translatable("commands.tick.sprint.stop.success");
                    self.succeed(source, message, true, 1, output);
                }
                None => {
                    let message = Text::translatable("commands.tick.sprint.stop.fail");
                    self.fail(source, message, output);
                }
            },
            _ => {}
        }
    }

    fn query_ticks(&mut self, source: &Source, output: &mut ConsoleOutput) {
        let rate = &self.tick_rate;
        let (tick_rate, busy) = (one_decimal(rate.rate), millis(rate.average));
        let result = rate.rate as i32;
        let [status, figures] = if rate.sprinting() {
            let figures = Text::translatable("commands.tick.query.rate.sprinting")
                .arg(tick_rate)
                .arg(busy);
            [
                Text::translatable("commands.tick.status.sprinting"),
                figures,
            ]
        } else {
            let key = match rate.nanos_per_tick() < rate.average {
                true => "commands.tick.status.lagging",
                false => "commands.tick.status.running",
            };
            let figures = Text::translatable("commands.tick.query.rate.running")
                .arg(tick_rate)
                .arg(busy)
                .arg(millis(rate.nanos_per_tick()));
            [Text::translatable(key), figures]
        };
        let [p50, p95, p99] = rate.percentiles.map(millis);
        let percentiles = Text::translatable("commands.tick.query.percentiles")
            .arg(p50)
            .arg(p95)
            .arg(p99)
            .arg(100);
        for message in [status, figures, percentiles] {
            self.succeed(source, message, false, result, output);
        }
    }
}
