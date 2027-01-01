//! `execute store result|success score`: the callback which vanilla puts on a source.

use std::sync::Arc;

use blazerod_data::Block;
use blazerod_nbt::Tag;
use blazerod_text::Text;

use super::Step;
use crate::MAX_KEPT_DEPTH;
use crate::block_data::without;
use crate::collision::BlockView;
use crate::command::{ArgumentType, NbtPath, NodeId, Tree, Value};
use crate::game::Game;
use crate::game::commands::data::{Holder, one};
use crate::game::commands::scoreboard::value;
use crate::game::commands::{Action, Source};

/// One `store` of a line.
#[derive(Debug)]
pub(in crate::game::commands) struct Store {
    /// Whether the command succeeded is stored, not what it gave back.
    success: bool,
    kept: Kept,
}

#[derive(Debug)]
enum Kept {
    Score {
        holders: Vec<String>,
        objective: String,
    },
    /// In the data of a holder, at `path`, as `kind` once multiplied by `scale`.
    Data {
        holder: Holder,
        /// Where `holder` was found.
        dimension: usize,
        /// What stood at a block position when the line was read: another is not written.
        block: Option<Block>,
        path: Box<NbtPath>,
        kind: Number,
        scale: f64,
    },
}

/// The type of the number which `store` writes.
#[derive(Debug, Clone, Copy)]
pub(in crate::game::commands) enum Number {
    Int,
    Float,
    Short,
    Long,
    Double,
    Byte,
}

impl Number {
    const ALL: [(&'static str, Self); 6] = [
        ("int", Self::Int),
        ("float", Self::Float),
        ("short", Self::Short),
        ("long", Self::Long),
        ("double", Self::Double),
        ("byte", Self::Byte),
    ];

    /// Java's casts of a double: to an int it stops at the ends, and from there to a short or a
    /// byte it wraps.
    fn tag(self, value: f64) -> Tag {
        match self {
            Self::Int => Tag::Int(value as i32),
            Self::Float => Tag::Float(value as f32),
            Self::Short => Tag::Short(value as i32 as i16),
            Self::Long => Tag::Long(value as i64),
            Self::Double => Tag::Double(value),
            Self::Byte => Tag::Byte(value as i32 as i8),
        }
    }
}

pub(super) fn register(tree: &mut Tree<Action>, execute: NodeId) {
    let store = tree.literal(execute, "store");
    for (name, success) in [("result", false), ("success", true)] {
        let what = tree.literal(store, name);
        let score = tree.literal(what, "score");
        let several = ArgumentType::ScoreHolder { multiple: true };
        let targets = tree.argument(score, "targets", several);
        let objective = tree.argument(targets, "objective", ArgumentType::Objective);
        let step = Action::Execute(Step::Store { success });
        tree.redirect(objective, execute, Some(step));
        let targets = [
            ("entity", one()),
            ("block", ArgumentType::BlockPos),
            ("storage", ArgumentType::Storage),
        ];
        for (literal, argument) in targets {
            let literal = tree.literal(what, literal);
            let target = tree.argument(literal, "target", argument);
            let path = tree.argument(target, "path", ArgumentType::NbtPath);
            for (name, kind) in Number::ALL {
                let kind_of = tree.literal(path, name);
                let number = ArgumentType::Double(Default::default());
                let scale = tree.argument(kind_of, "scale", number);
                let step = Action::Execute(Step::StoreData { success, kind });
                tree.redirect(scale, execute, Some(step));
            }
        }
    }
}

impl Game {
    /// The source which keeps what comes of it: who and where are settled now.
    pub(super) fn storing(
        &mut self,
        source: &Source,
        success: bool,
        arguments: &[(&str, Value)],
    ) -> Result<Source, Text> {
        let holders = self.holders(source, value(arguments, "targets"), true)?;
        let objective = self.objective(value(arguments, "objective"))?.name.clone();
        let holders = holders.into_iter().map(|holder| holder.name).collect();
        let mut made = source.clone();
        made.stores.push(Arc::new(Store {
            success,
            kept: Kept::Score { holders, objective },
        }));
        Ok(made)
    }

    /// `storeData`: the holder is settled now, its data is read when there is a result.
    pub(super) fn storing_data(
        &mut self,
        source: &Source,
        success: bool,
        kind: Number,
        arguments: &[(&str, Value)],
    ) -> Result<Source, Text> {
        let named = |wanted| arguments.iter().find(|(name, _)| *name == wanted);
        let target = named("target").map(|(_, value)| value);
        let path = named("path").map(|(_, value)| value);
        let scale = named("scale").map(|(_, value)| value);
        let (Some(target), Some(Value::NbtPath(path)), Some(&Value::Double(scale))) =
            (target, path, scale)
        else {
            return Err(Text::translatable("commands.data.block.invalid"));
        };
        let holder = self.data_of(source, target)?.0;
        let block = match holder {
            Holder::Block([x, y, z]) => self.chunks.block_state(x, y, z).map(|s| s.block()),
            _ => None,
        };
        let mut made = source.clone();
        made.stores.push(Arc::new(Store {
            success,
            kept: Kept::Data {
                holder,
                dimension: source.dimension,
                block,
                path: path.clone(),
                kind,
                scale,
            },
        }));
        Ok(made)
    }

    /// Puts what came of a command, `None` if it failed, where its source says.
    pub(in crate::game::commands) fn store_result(
        &mut self,
        stores: &[Arc<Store>],
        result: Option<i32>,
    ) {
        for store in stores {
            let value = if store.success {
                i32::from(result.is_some())
            } else {
                result.unwrap_or(0)
            };
            match &store.kept {
                Kept::Score { holders, objective } => {
                    // The command itself may have removed the objective, and what the game
                    // counts is not for commands to write.
                    let writable = self.scoreboard.get(objective);
                    if writable.is_none_or(|objective| objective.criterion.is_read_only()) {
                        continue;
                    }
                    for holder in holders {
                        self.set_score(holder, objective, value);
                    }
                }
                Kept::Data {
                    holder,
                    dimension,
                    block,
                    path,
                    kind,
                    scale,
                } => {
                    let value = kind.tag(f64::from(value) * scale);
                    self.in_level(*dimension, |game| {
                        game.store_data(holder, *block, path, &value);
                    });
                }
            }
        }
    }
}

impl Game {
    /// `value` at `path` of the data of `holder` as it is now. Nothing is said of what cannot
    /// be: a holder which is gone, a player, a path which leads nowhere.
    fn store_data(&mut self, holder: &Holder, block: Option<Block>, path: &NbtPath, value: &Tag) {
        let data = match holder {
            Holder::Storage(id) => self.command_storage.get(id),
            Holder::Entity(id, _) => match self.stored(*id) {
                Some(entity) => without(&entity.save(), &["id"]),
                None => return,
            },
            Holder::Block(pos @ [x, y, z]) => {
                let now = self
                    .chunks
                    .block_state(*x, *y, *z)
                    .map(|state| state.block());
                let entry = self.chunks.synced_block_entity(*pos).cloned();
                match entry {
                    Some(entry) if now == block => without(&entry, &["keepPacked"]),
                    _ => return,
                }
            }
        };
        let mut root = Tag::Compound(data.clone());
        if path.set(&mut root, value).is_err() || root.nests_more_than(MAX_KEPT_DEPTH) {
            return;
        }
        if let Tag::Compound(changed) = root
            && changed != data
        {
            // Errors are swallowed, as vanilla's callback does.
            let _ = self.set_data(holder, changed);
        }
    }
}
