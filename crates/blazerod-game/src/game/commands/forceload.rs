//! `ForceLoadCommand`: the chunks of a dimension which stay loaded and ticking with nobody
//! near, and their saved data, `chunk_tickets.dat`.

use blazerod_data::TicketType;
use blazerod_nbt::{Compound, Tag};
use blazerod_text::Text;
use blazerod_world::ChunkPos;

use super::admin::count;
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::Game;

/// `MAX_CHUNK_LIMIT`: the most one command may force or release.
const MOST: i64 = 256;
/// The columns which may be named, on each axis.
const COLUMNS: std::ops::Range<i32> = -30_000_000..30_000_000;
/// The highest level of a ticket which is read back: beyond, it holds nothing.
const FARTHEST_LEVEL: i32 = 44;

#[derive(Debug, Clone, Copy)]
pub(super) enum Forceload {
    Add,
    Remove,
    RemoveAll,
    Query,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let forceload = tree.literal(root, "forceload");
    tree.require(forceload, 2);
    for (name, asked) in [("add", Forceload::Add), ("remove", Forceload::Remove)] {
        let literal = tree.literal(forceload, name);
        let from = tree.argument(literal, "from", ArgumentType::ColumnPos);
        tree.executes(from, Action::Forceload(asked));
        let to = tree.argument(from, "to", ArgumentType::ColumnPos);
        tree.executes(to, Action::Forceload(asked));
        if matches!(asked, Forceload::Remove) {
            let all = tree.literal(literal, "all");
            tree.executes(all, Action::Forceload(Forceload::RemoveAll));
        }
    }
    let query = tree.literal(forceload, "query");
    tree.executes(query, Action::Forceload(Forceload::Query));
    let pos = tree.argument(query, "pos", ArgumentType::ColumnPos);
    tree.executes(pos, Action::Forceload(Forceload::Query));
}

/// `ChunkPos.toString`.
fn shown(pos: ChunkPos) -> String {
    format!("[{}, {}]", pos.x, pos.z)
}

impl Game {
    pub(super) fn forceload_command(
        &mut self,
        source: &Source,
        asked: Forceload,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let stance = self.stance(source);
        // The column of a block.
        #[allow(clippy::cast_possible_truncation)]
        let column = |wanted: &str| {
            let found = arguments.iter().find(|(name, _)| *name == wanted);
            match found {
                Some(&(_, Value::BlockPos(pos))) => {
                    let [x, _, z] = stance.place(pos).map(|c| c.floor() as i32);
                    Some([x, z])
                }
                _ => None,
            }
        };
        let (from, to) = (column("from"), column("to"));
        let dimension = self.dimension();
        match asked {
            Forceload::Add | Forceload::Remove => {
                let Some(from) = from else {
                    return;
                };
                let adds = matches!(asked, Forceload::Add);
                match self.change_forced(from, to.unwrap_or(from), adds) {
                    Ok((message, changed)) => {
                        self.succeed(source, message, true, count(changed), output);
                    }
                    Err(error) => self.fail(source, error, output),
                }
            }
            Forceload::RemoveAll => {
                let forced: Vec<ChunkPos> = self.tickets.forced().collect();
                for pos in forced {
                    self.tickets.set_forced(pos, false);
                }
                let message = Text::translatable("commands.forceload.removed.all").arg(dimension);
                self.succeed(source, message, true, 0, output);
            }
            Forceload::Query => match column("pos") {
                Some([x, z]) => {
                    let pos = ChunkPos {
                        x: x >> 4,
                        z: z >> 4,
                    };
                    let forced = self.tickets.forced().any(|other| other == pos);
                    let key = if forced { "success" } else { "failure" };
                    let message = Text::translatable(format!("commands.forceload.query.{key}"))
                        .arg(shown(pos))
                        .arg(dimension);
                    match forced {
                        true => self.succeed(source, message, false, 1, output),
                        false => self.fail(source, message, output),
                    }
                }
                None => self.list_forced(source, output),
            },
        }
    }

    /// `changeForceLoad` of the chunks of the rectangle of two columns: what to say and how
    /// many changed.
    fn change_forced(
        &mut self,
        [x, z]: [i32; 2],
        [other_x, other_z]: [i32; 2],
        adds: bool,
    ) -> Result<(Text, usize), Text> {
        let (low, high) = (
            [x.min(other_x), z.min(other_z)],
            [x.max(other_x), z.max(other_z)],
        );
        if !low.iter().chain(&high).all(|c| COLUMNS.contains(c)) {
            return Err(Text::translatable("argument.pos.outofworld"));
        }
        let (low, high) = (low.map(|c| c >> 4), high.map(|c| c >> 4));
        let side = |axis: usize| i64::from(high[axis]) - i64::from(low[axis]) + 1;
        let chunks = side(0) * side(1);
        if chunks > MOST {
            let error = Text::translatable("commands.forceload.toobig");
            return Err(error.arg(MOST).arg(chunks));
        }
        let mut changed = Vec::new();
        for x in low[0]..=high[0] {
            for z in low[1]..=high[1] {
                let pos = ChunkPos { x, z };
                if self.tickets.set_forced(pos, adds) {
                    changed.push(pos);
                }
            }
        }
        let key = if adds { "added" } else { "removed" };
        let message = match changed[..] {
            [] => {
                let key = format!("commands.forceload.{key}.failure");
                return Err(Text::translatable(key));
            }
            [one] => Text::translatable(format!("commands.forceload.{key}.single"))
                .arg(shown(one))
                .arg(self.dimension()),
            _ => Text::translatable(format!("commands.forceload.{key}.multiple"))
                .arg(i32::try_from(changed.len()).unwrap_or(i32::MAX))
                .arg(self.dimension())
                .arg(shown(ChunkPos {
                    x: low[0],
                    z: low[1],
                }))
                .arg(shown(ChunkPos {
                    x: high[0],
                    z: high[1],
                })),
        };
        Ok((message, changed.len()))
    }

    /// `listForceLoad`, in the order of vanilla's packed positions.
    fn list_forced(&mut self, source: &Source, output: &mut ConsoleOutput) {
        let mut forced: Vec<ChunkPos> = self.tickets.forced().collect();
        forced.sort_unstable_by_key(|pos| (pos.z, pos.x.cast_unsigned()));
        let dimension = self.dimension();
        let list: Vec<String> = forced.iter().copied().map(shown).collect();
        let list = list.join(", ");
        let message = match forced.len() {
            0 => {
                let message = Text::translatable("commands.forceload.added.none").arg(dimension);
                // Said as a failure, but the command gives 0 back without throwing.
                self.fail(source, message, output);
                output.result = Some(0);
                return;
            }
            1 => Text::translatable("commands.forceload.list.single")
                .arg(dimension)
                .arg(list),
            many => Text::translatable("commands.forceload.list.multiple")
                .arg(i32::try_from(many).unwrap_or(i32::MAX))
                .arg(dimension)
                .arg(list),
        };
        self.succeed(source, message, false, count(forced.len()), output);
    }

    /// Takes the data of `chunk_tickets.dat` of the dimension in the fields. False, and
    /// nothing taken, if it has no list.
    #[must_use]
    pub fn load_chunk_tickets(&mut self, data: &Tag) -> bool {
        if !chunk_tickets_are_read(data) {
            return false;
        }
        let Tag::Compound(data) = data else {
            return false;
        };
        let Some(Tag::List(list)) = data.get("tickets") else {
            return true;
        };
        for entry in list {
            if let Some((kind, pos, level, ticks_left)) = read(entry) {
                self.tickets.restore(kind, pos, level, ticks_left);
            }
        }
        true
    }

    /// What `chunk_tickets.dat` of the dimension in the fields must hold, if a ticket which
    /// is saved came or went since it was last taken.
    pub fn take_chunk_tickets(&mut self) -> Option<Tag> {
        self.tickets.take_unsaved().then(|| {
            let tickets = self.tickets.persisted().into_iter();
            let tickets = tickets.map(|(pos, kind, level, ticks_left)| {
                let mut entry = Compound::new();
                entry.insert("chunk_pos", Tag::IntArray(vec![pos.x, pos.z]));
                entry.insert("type", Tag::String(kind.name().into()));
                entry.insert("level", Tag::Int(level.into()));
                if ticks_left != 0 {
                    entry.insert("ticks_left", Tag::Long(ticks_left));
                }
                Tag::Compound(entry)
            });
            let mut data = Compound::new();
            data.insert("tickets", Tag::List(tickets.collect()));
            Tag::Compound(data)
        })
    }
}

/// Whether `data` has the shape of `chunk_tickets.dat`: a list of tickets, or none.
#[must_use]
pub fn chunk_tickets_are_read(data: &Tag) -> bool {
    let Tag::Compound(data) = data else {
        return false;
    };
    matches!(data.get("tickets"), None | Some(Tag::List(_)))
}

/// One saved ticket, if it is one.
fn read(entry: &Tag) -> Option<(TicketType, ChunkPos, u8, i64)> {
    let Tag::Compound(entry) = entry else {
        return None;
    };
    let Some(Tag::IntArray(pos)) = entry.get("chunk_pos") else {
        return None;
    };
    let &[x, z] = &pos[..] else {
        return None;
    };
    let within = |c: i32| COLUMNS.contains(&c.saturating_mul(16));
    let Some(Tag::String(kind)) = entry.get("type") else {
        return None;
    };
    let kind = TicketType::from_name(&kind.to_string_lossy())?;
    let level = entry.get("level").and_then(Tag::as_int)?;
    if !(within(x) && within(z) && (0..=FARTHEST_LEVEL).contains(&level)) {
        return None;
    }
    let ticks_left = match entry.get("ticks_left") {
        Some(&Tag::Long(left)) => left,
        _ => 0,
    };
    Some((
        kind,
        ChunkPos { x, z },
        u8::try_from(level).ok()?,
        ticks_left,
    ))
}
