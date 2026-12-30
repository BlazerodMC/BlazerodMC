//! `RandomCommand`: `random value`, `roll` and `reset`.

use blazerod_protocol::commands::Bounds;
use blazerod_text::Text;
use blazerod_worldgen::random::RandomSource;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::Game;

#[derive(Debug, Clone, Copy)]
pub(super) enum Random {
    /// A draw, told to everyone (`roll`) or to who asked (`value`).
    Draw {
        roll: bool,
    },
    ResetAll,
    Reset,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let random = tree.literal(root, "random");
    for (name, roll) in [("value", false), ("roll", true)] {
        let literal = tree.literal(random, name);
        let range = tree.argument(literal, "range", ArgumentType::IntRange);
        tree.executes(range, Action::Random(Random::Draw { roll }));
        let sequence = tree.argument(range, "sequence", ArgumentType::Sequence);
        tree.require(sequence, 2);
        tree.executes(sequence, Action::Random(Random::Draw { roll }));
    }
    let reset = tree.literal(random, "reset");
    tree.require(reset, 2);
    let any = Bounds {
        min: None,
        max: None,
    };
    let all = tree.literal(reset, "*");
    tree.executes(all, Action::Random(Random::ResetAll));
    let seeded = |tree: &mut Tree<Action>, parent, what| {
        let seed = tree.argument(parent, "seed", ArgumentType::Integer(any));
        tree.executes(seed, Action::Random(what));
        let world = tree.argument(seed, "includeWorldSeed", ArgumentType::Bool);
        tree.executes(world, Action::Random(what));
        let id = tree.argument(world, "includeSequenceId", ArgumentType::Bool);
        tree.executes(id, Action::Random(what));
    };
    seeded(tree, all, Random::ResetAll);
    let sequence = tree.argument(reset, "sequence", ArgumentType::Sequence);
    tree.executes(sequence, Action::Random(Random::Reset));
    seeded(tree, sequence, Random::Reset);
}

impl Game {
    pub(super) fn random_command(
        &mut self,
        source: &Source,
        what: Random,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let argument = |wanted: &str| {
            let found = arguments.iter().find(|(name, _)| *name == wanted);
            found.map(|(_, value)| value)
        };
        let sequence = match argument("sequence") {
            Some(Value::String(name)) => Some(name.as_str()),
            _ => None,
        };
        // `reset` with a seed: the two flags are true unless said otherwise.
        let flag = |name| !matches!(argument(name), Some(Value::Bool(false)));
        let seeding = match argument("seed") {
            Some(&Value::Integer(salt)) => {
                Some((salt, flag("includeWorldSeed"), flag("includeSequenceId")))
            }
            _ => None,
        };
        match what {
            Random::Draw { roll } => {
                if let Some(&Value::IntRange(min, max)) = argument("range") {
                    let range = [min.unwrap_or(i32::MIN), max.unwrap_or(i32::MAX)];
                    self.draw_command(source, range, sequence, roll, output);
                }
            }
            Random::Reset => {
                let Some(name) = sequence else { return };
                let seed = self.world_seed();
                self.loot.sequences.reset(name, seed, seeding);
                let message = Text::translatable("commands.random.reset.success")
                    .arg(Text::literal(name.to_owned()));
                self.succeed(source, message, false, 1, output);
            }
            Random::ResetAll => {
                if let Some(seeding) = seeding {
                    self.loot.sequences.set_defaults(seeding);
                }
                let count = i32::try_from(self.loot.sequences.clear()).unwrap_or(i32::MAX);
                let message = Text::translatable("commands.random.reset.all.success").arg(count);
                self.succeed(source, message, false, count, output);
            }
        }
    }

    /// `randomSample`: from the sequence, else from the generator of the level.
    fn draw_command(
        &mut self,
        source: &Source,
        [min, max]: [i32; 2],
        sequence: Option<&str>,
        roll: bool,
        output: &mut ConsoleOutput,
    ) {
        let span = i64::from(max) - i64::from(min);
        // How many values there are, if that can be drawn from.
        let bound = i32::try_from(span)
            .ok()
            .filter(|&span| span > 0 && span < i32::MAX)
            .map(|span| span + 1);
        let seed = self.world_seed();
        let drawn = match sequence {
            // The sequence is there from now on, even for a refused range.
            Some(name) => self.loot.sequences.draw(name, seed, bound),
            None => bound.map(|bound| self.loot.level.next_int_bounded(bound)),
        };
        let Some(drawn) = drawn else {
            let key = match span {
                0 => "commands.random.error.range_too_small",
                _ => "commands.random.error.range_too_large",
            };
            return self.fail(source, Text::translatable(key), output);
        };
        // No overflow: what is drawn is under the span.
        let value = drawn.wrapping_add(min);
        if !roll {
            let message = Text::translatable("commands.random.sample.success").arg(value);
            return self.succeed(source, message, false, value, output);
        }
        // `PlayerList.broadcastSystemMessage`: the log and everyone.
        let message = Text::translatable("commands.random.roll")
            .arg(source.name.clone())
            .arg(value)
            .arg(min)
            .arg(max);
        output.result = Some(value);
        output.lines.push(message.plain());
        for id in self.ids() {
            self.tell(id, &message);
        }
    }
}
