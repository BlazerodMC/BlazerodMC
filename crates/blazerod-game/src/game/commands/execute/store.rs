//! `execute store result|success score`: the callback which vanilla puts on a source.

use std::sync::Arc;

use blazerod_text::Text;

use super::Step;
use crate::command::{ArgumentType, NodeId, Tree, Value};
use crate::game::Game;
use crate::game::commands::scoreboard::value;
use crate::game::commands::{Action, Source};

/// One `store` of a line.
#[derive(Debug)]
pub(in crate::game::commands) struct Store {
    /// Whether the command succeeded is stored, not what it gave back.
    success: bool,
    holders: Vec<String>,
    objective: String,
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
            holders,
            objective,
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
            // The command itself may have removed the objective, and what the game counts
            // is not for commands to write.
            let writable = self.scoreboard.get(&store.objective);
            if writable.is_none_or(|objective| objective.criterion.is_read_only()) {
                continue;
            }
            for holder in &store.holders {
                self.set_score(holder, &store.objective, value);
            }
        }
    }
}
