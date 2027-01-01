//! The conditions of `execute if` and `execute unless`, as steps of a chain or as its end.

use blazerod_data::Block;
use blazerod_nbt::{Compound, JavaString, Tag};
use blazerod_text::Text;

use super::Step;
use crate::collision::BlockView;
use crate::command::{ArgumentType, NodeId, Tree, Value};
use crate::game::commands::admin::count;
use crate::game::commands::clone::Area;
use crate::game::commands::data;
use crate::game::commands::scoreboard::value;
use crate::game::commands::{Action, ConsoleOutput, Source};
use crate::game::entities::listed;
use crate::game::{Game, LEVELS};
use blazerod_protocol::commands::EntityFlags;

/// `MAX_TEST_AREA`: the most blocks `if blocks` compares.
const MOST_COMPARED: i64 = 32768;

#[derive(Debug, Clone, Copy)]
pub(in crate::game::commands) enum Condition {
    Block,
    Biome,
    Loaded,
    Dimension,
    /// `masked` passes over the air of the first box.
    Blocks {
        masked: bool,
    },
    Entity,
    /// What a path leads to in the data of a holder.
    Data,
    Score(Comparison),
}

/// How `if score` compares the score of `target`.
#[derive(Debug, Clone, Copy)]
pub(in crate::game::commands) enum Comparison {
    /// With that of `source`.
    Equal,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    /// With a range.
    Matches,
}

pub(super) fn register(tree: &mut Tree<Action>, execute: NodeId, parent: NodeId, expected: bool) {
    let end = |tree: &mut Tree<Action>, node, condition| {
        let action = Action::Execute(Step::If(condition, expected));
        tree.fork(node, execute, action);
        tree.executes(node, action);
    };
    let block = tree.literal(parent, "block");
    let pos = tree.argument(block, "pos", ArgumentType::BlockPos);
    let wanted = tree.argument(pos, "block", ArgumentType::BlockPredicate);
    end(tree, wanted, Condition::Block);
    let biome = tree.literal(parent, "biome");
    let pos = tree.argument(biome, "pos", ArgumentType::BlockPos);
    let wanted = tree.argument(pos, "biome", ArgumentType::Biome);
    end(tree, wanted, Condition::Biome);
    let loaded = tree.literal(parent, "loaded");
    let pos = tree.argument(loaded, "pos", ArgumentType::BlockPos);
    end(tree, pos, Condition::Loaded);
    let dimension = tree.literal(parent, "dimension");
    let wanted = tree.argument(dimension, "dimension", ArgumentType::Dimension);
    end(tree, wanted, Condition::Dimension);
    let score = tree.literal(parent, "score");
    let one = ArgumentType::ScoreHolder { multiple: false };
    let target = tree.argument(score, "target", one);
    let objective = tree.argument(target, "targetObjective", ArgumentType::Objective);
    for (operator, comparison) in [
        ("=", Comparison::Equal),
        ("<", Comparison::Less),
        ("<=", Comparison::LessOrEqual),
        (">", Comparison::Greater),
        (">=", Comparison::GreaterOrEqual),
    ] {
        let operator = tree.literal(objective, operator);
        let source = tree.argument(operator, "source", one);
        let other = tree.argument(source, "sourceObjective", ArgumentType::Objective);
        end(tree, other, Condition::Score(comparison));
    }
    let matches = tree.literal(objective, "matches");
    let range = tree.argument(matches, "range", ArgumentType::IntRange);
    end(tree, range, Condition::Score(Comparison::Matches));
    let blocks = tree.literal(parent, "blocks");
    let start = tree.argument(blocks, "start", ArgumentType::BlockPos);
    let last = tree.argument(start, "end", ArgumentType::BlockPos);
    let destination = tree.argument(last, "destination", ArgumentType::BlockPos);
    for (name, masked) in [("all", false), ("masked", true)] {
        let how = tree.literal(destination, name);
        end(tree, how, Condition::Blocks { masked });
    }
    let entity = tree.literal(parent, "entity");
    let flags = EntityFlags {
        single: false,
        players_only: false,
    };
    let targets = tree.argument(entity, "entities", ArgumentType::Entity(flags));
    end(tree, targets, Condition::Entity);
    let data = tree.literal(parent, "data");
    let sources = [
        ("entity", data::one()),
        ("block", ArgumentType::BlockPos),
        ("storage", ArgumentType::Storage),
    ];
    for (literal, argument) in sources {
        let literal = tree.literal(data, literal);
        let source = tree.argument(literal, "source", argument);
        let path = tree.argument(source, "path", ArgumentType::NbtPath);
        end(tree, path, Condition::Data);
    }
}

/// The entries of a block entity which say what it holds, not where and what it is.
fn held(entity: Option<&Compound>) -> impl Iterator<Item = (&JavaString, &Tag)> {
    let place = ["id", "x", "y", "z", "keepPacked"];
    let all = entity.into_iter().flat_map(Compound::iter);
    all.filter(move |(key, _)| !place.iter().any(|name| key.as_bytes() == name.as_bytes()))
}

/// Whether two block entities hold the same.
fn same_contents(one: Option<&Compound>, other: Option<&Compound>) -> bool {
    held(one).count() == held(other).count()
        && held(one).all(|(key, tag)| other.and_then(|other| other.get_java(key)) == Some(tag))
}

impl Game {
    /// `execute if ...` and `execute unless ...` with nothing after the condition.
    pub(in crate::game::commands) fn condition_command(
        &mut self,
        source: &Source,
        step: Step,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let Step::If(condition, expected) = step else {
            return;
        };
        let counted = matches!(
            condition,
            Condition::Blocks { .. } | Condition::Entity | Condition::Data
        );
        let passed = Text::translatable("commands.execute.conditional.pass");
        let (message, result) = match (self.holds(source, condition, arguments), expected) {
            (Err(error), _) => return self.fail(source, error, output),
            (Ok(Some(count)), true) if counted => {
                let message = Text::translatable("commands.execute.conditional.pass_count");
                (message.arg(count), count)
            }
            (Ok(Some(_)), true) | (Ok(None), false) => (passed, 1),
            (Ok(Some(count)), false) if counted => {
                let message = Text::translatable("commands.execute.conditional.fail_count");
                return self.fail(source, message.arg(count), output);
            }
            (Ok(_), _) => {
                let message = Text::translatable("commands.execute.conditional.fail");
                return self.fail(source, message, output);
            }
        };
        self.succeed(source, message, false, result, output);
    }

    /// `None` when the condition does not hold, else how many it found.
    pub(super) fn holds(
        &mut self,
        source: &Source,
        condition: Condition,
        arguments: &[(&str, Value)],
    ) -> Result<Option<i32>, Text> {
        let mut places = arguments.iter().filter_map(|(_, value)| match value {
            Value::BlockPos(pos) => Some(*pos),
            _ => None,
        });
        let mut place = || {
            let found = places.next();
            found.ok_or_else(|| Text::translatable("argument.pos.unloaded"))
        };
        let last = arguments.last().map(|(_, value)| value);
        let holds = match (condition, last) {
            (Condition::Block, Some(Value::Filter(wanted))) => {
                let [x, y, z] = self.loaded_block_pos(source, place()?)?;
                let air = Block::AIR.default_state();
                let state = self.chunks.block_state(x, y, z).unwrap_or(air);
                wanted.matches(state)
            }
            (Condition::Biome, Some(Value::Biomes { ids, .. })) => {
                let pos = self.loaded_block_pos(source, place()?)?;
                self.biome_at(pos).is_some_and(|id| ids.contains(&id))
            }
            (Condition::Loaded, Some(Value::BlockPos(pos))) => {
                let stance = self.stance(source);
                let at = stance.place(*pos);
                // Saturating, as Java's cast.
                #[allow(clippy::cast_possible_truncation)]
                let [x, _, z] = at.map(|c| c.floor() as i32);
                // `isChunkLoaded`: its entities are there, and tick.
                listed(&self.chunks, &self.tickets, [x >> 4, z >> 4])
            }
            (Condition::Dimension, Some(Value::Dimension(id))) => {
                if !LEVELS.contains(&id.as_str()) {
                    return Err(Text::translatable("argument.dimension.invalid").arg(id.clone()));
                }
                // The one of the source, where its conditions are looked at.
                id == LEVELS[self.rank()]
            }
            (Condition::Blocks { masked }, _) => {
                let [start, end, to] = [place()?, place()?, place()?];
                let start = self.loaded_block_pos(source, start)?;
                let end = self.loaded_block_pos(source, end)?;
                let to = self.loaded_block_pos(source, to)?;
                return self.compare_blocks([start, end], to, masked);
            }
            (Condition::Entity, Some(Value::Selector(selector))) => {
                let found = self.find_entities(source, selector).len();
                return Ok((found > 0).then(|| count(found)));
            }
            (Condition::Data, Some(Value::NbtPath(path))) => {
                let from = arguments.iter().find(|(name, _)| *name == "source");
                let Some((_, from)) = from else {
                    return Ok(None);
                };
                let data = Tag::Compound(self.data_of(source, from)?.1);
                let found = path.get(&data).map_or(0, |found| found.len());
                return Ok((found > 0).then(|| count(found)));
            }
            (Condition::Score(comparison), _) => self.compares(source, comparison, arguments)?,
            _ => false,
        };
        Ok(holds.then_some(1))
    }

    /// `checkScore`: a score which was never given passes nothing.
    fn compares(
        &mut self,
        source: &Source,
        comparison: Comparison,
        arguments: &[(&str, Value)],
    ) -> Result<bool, Text> {
        let target = self.score_of(source, arguments, "target", "targetObjective")?;
        if let Comparison::Matches = comparison {
            let Some(&Value::IntRange(min, max)) = value(arguments, "range") else {
                return Ok(false);
            };
            return Ok(target.is_some_and(|score| {
                min.is_none_or(|min| score >= min) && max.is_none_or(|max| score <= max)
            }));
        }
        let other = self.score_of(source, arguments, "source", "sourceObjective")?;
        let (Some(target), Some(other)) = (target, other) else {
            return Ok(false);
        };
        Ok(match comparison {
            Comparison::Equal => target == other,
            Comparison::Less => target < other,
            Comparison::LessOrEqual => target <= other,
            Comparison::Greater => target > other,
            _ => target >= other,
        })
    }

    /// The score of the one holder `holder` names for the objective `objective` names.
    fn score_of(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        holder: &str,
        objective: &str,
    ) -> Result<Option<i32>, Text> {
        let holders = self.holders(source, value(arguments, holder), false)?;
        let objective = &self.objective(value(arguments, objective))?.name;
        let first = holders.first();
        Ok(first.and_then(|holder| self.scoreboard.score(&holder.name, objective)))
    }

    /// `checkRegions`: how many blocks of the box between `corners` are the same as those of
    /// the box which starts at `to`, if all are.
    fn compare_blocks(
        &mut self,
        [start, end]: [[i32; 3]; 2],
        to: [i32; 3],
        masked: bool,
    ) -> Result<Option<i32>, Text> {
        let from = Area::between(start, end);
        let volume = from.volume();
        if volume > MOST_COMPARED {
            let message = Text::translatable("commands.execute.blocks.toobig");
            let most = i32::try_from(MOST_COMPARED).unwrap_or(i32::MAX);
            return Err(message.arg(most).arg(volume.to_string()));
        }
        // Corners are in the world: far from the ends of the numbers.
        let offset: [i32; 3] = std::array::from_fn(|axis| to[axis] - from.low[axis]);
        let moved = |pos: [i32; 3]| std::array::from_fn(|axis| pos[axis] + offset[axis]);
        let destination = Area {
            low: to,
            high: moved(from.high),
        };
        if !self.all_loaded(from) || !self.all_loaded(destination) {
            return Err(Text::translatable("argument.pos.unloaded"));
        }
        for at in from.chunks().chain(destination.chunks()) {
            self.chunks.sync_containers(at);
            self.chunks.sync_movers(at);
        }
        // Past the height of the world there is nothing that the first box can hold.
        let out = Block::VOID_AIR.default_state();
        let mut same = 0;
        for z in from.low[2]..=from.high[2] {
            for y in from.low[1]..=from.high[1] {
                for x in from.low[0]..=from.high[0] {
                    let state = self.chunks.block_state(x, y, z).unwrap_or(out);
                    if masked && state.block() == Block::AIR {
                        continue;
                    }
                    let [there_x, there_y, there_z] = moved([x, y, z]);
                    let there = self.chunks.block_state(there_x, there_y, there_z);
                    if there.unwrap_or(out) != state {
                        return Ok(None);
                    }
                    if state.block_entity() {
                        let one = self.chunks.block_entity([x, y, z]);
                        let other = self.chunks.block_entity([there_x, there_y, there_z]);
                        if !same_contents(one, other) {
                            return Ok(None);
                        }
                    }
                    same += 1;
                }
            }
        }
        Ok(Some(same))
    }
}

#[cfg(test)]
mod tests;
