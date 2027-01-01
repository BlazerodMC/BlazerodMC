//! `CommandDispatcher.getCompletionSuggestions`.

use std::sync::LazyLock;

use blazerod_data::Attribute;
use blazerod_data::MobEffect;
use blazerod_data::recipes::BOOK;
use blazerod_data::synced::{DAMAGE_TYPE, ENCHANTMENT, TIMELINE, WORLD_CLOCK};

use super::argument::{ArgumentType, GAME_MODES, TIME_UNITS};
use super::block;
use super::item;
use super::reader::Reader;
use super::selector;
use super::tree::{Kind, NodeId, Tree};
use super::{Offer, Parsed};
use crate::advancements::tree::{NAMES, VANILLA};
use crate::timeline::TIMELINES;

/// The suggestions and the part of the line they replace, in UTF-16 units. When empty, the
/// part is `0..0`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Suggestions {
    pub start: usize,
    pub end: usize,
    pub values: Vec<String>,
}

impl<C> Parsed<'_, C> {
    /// `findSuggestionContext`: the node whose children complete position `cursor`, and the
    /// start of the word to complete.
    fn suggestion_context(&self, cursor: usize) -> Option<(NodeId, usize)> {
        let (mut root, mut start, mut rest) = (Tree::<C>::ROOT, self.start, &self.path[..]);
        loop {
            let len = rest.iter().position(|e| e.enter).unwrap_or(rest.len());
            let (nodes, after) = rest.split_at(len);
            let end = nodes.iter().map(|e| e.end).max().unwrap_or(start);
            if cursor < start {
                return None;
            }
            if cursor > end {
                if let Some((enter, after)) = after.split_first() {
                    (root, start, rest) = (enter.node, enter.start, after);
                    continue;
                }
                let last = nodes.last().map(|e| (e.node, e.end + 1));
                return Some(last.unwrap_or((root, start)));
            }
            let mut parent = root;
            for entry in nodes {
                if (entry.start..=entry.end).contains(&cursor) {
                    return Some((parent, entry.start));
                }
                parent = entry.node;
            }
            return Some((parent, start));
        }
    }

    /// The suggestions for a cursor at unit `cursor`. As in Brigadier, the permissions of the
    /// children are not checked.
    pub fn suggestions(&self, cursor: usize) -> Suggestions {
        self.suggestions_among(cursor, &[], &|_| Vec::new())
    }

    /// [`Parsed::suggestions`] where the players of these names are online, and `offered`
    /// gives the names of an [`Offer`].
    pub fn suggestions_among(
        &self,
        cursor: usize,
        players: &[&str],
        offered: &dyn Fn(Offer) -> Vec<String>,
    ) -> Suggestions {
        let cursor = cursor.min(self.input.len());
        let Some((parent, start)) = self.suggestion_context(cursor) else {
            return Suggestions::default();
        };
        let typed = String::from_utf16_lossy(&self.input[..cursor]);
        // Lowercased as a whole, then sliced at the same position, as in Java.
        let lower: Vec<u16> = typed.to_lowercase().encode_utf16().collect();
        let lower = lower.get(start..).unwrap_or(&[]);
        let matches = |name: &str| {
            let mut name = name.encode_utf16();
            lower.iter().all(|&c| name.next() == Some(c))
        };
        let word = String::from_utf16_lossy(lower);
        // The clock named before the cursor, else that of the overworld.
        let clock = self
            .path
            .iter()
            .find_map(|entry| entry.clock())
            .unwrap_or(0);
        let matching = |name: &&str| item::filtered(std::slice::from_ref(name), &word).count() > 0;
        let mut values: Vec<&str> = Vec::new();
        // Those of entity and item arguments, which may replace less than the whole
        // argument.
        let mut entities = Vec::new();
        // Numbers are in their own order already.
        let mut numbers = false;
        for &child in &self.tree.nodes[parent].children {
            match &self.tree.nodes[child].kind {
                Kind::Literal(name) if matches(&name.to_lowercase()) => values.push(name),
                Kind::Argument(_, ArgumentType::Bool) => {
                    values.extend(["true", "false"].into_iter().filter(|v| matches(v)));
                }
                Kind::Argument(_, ArgumentType::Anchor) => {
                    values.extend(["eyes", "feet"].into_iter().filter(|v| matches(v)));
                }
                Kind::Argument(_, ArgumentType::Dimension) => {
                    // The one which is served.
                    let names = ["minecraft:overworld", "overworld"];
                    if names.into_iter().any(&matches) {
                        values.push("minecraft:overworld");
                    }
                }
                Kind::Argument(_, ArgumentType::GameMode) => {
                    let names = GAME_MODES.iter().map(|&(name, _)| name);
                    values.extend(names.filter(|v| matches(v)));
                }
                Kind::Argument(_, kind) if kind.offer().is_some() => {
                    let typed = String::from_utf16_lossy(lower);
                    let mut names = kind.offer().map_or_else(Vec::new, offered);
                    let rest = String::from_utf16_lossy(&self.input[start..cursor]);
                    names.retain(|n| *n != rest && matches_part(&typed, &n.to_lowercase()));
                    entities.push((start, names));
                }
                Kind::Argument(
                    _,
                    ArgumentType::Entity(_)
                    | ArgumentType::GameProfile(_)
                    | ArgumentType::ScoreHolder { .. },
                ) => {
                    let mut reader = Reader {
                        input: &self.input[..cursor],
                        cursor: start,
                    };
                    let allowed = self.allow_selectors;
                    entities.push(selector::suggestions(&mut reader, allowed, players));
                }
                Kind::Argument(_, ArgumentType::Effect) => {
                    let names = MobEffect::REGISTRY.entries;
                    values.extend(item::filtered(names, &word));
                }
                Kind::Argument(_, ArgumentType::Attribute) => {
                    let names = Attribute::REGISTRY.entries;
                    values.extend(item::filtered(names, &word));
                }
                Kind::Argument(_, ArgumentType::DamageType) => {
                    values.extend(item::filtered(DAMAGE_TYPE.registry.entries, &word));
                }
                Kind::Argument(_, ArgumentType::Enchantment) => {
                    values.extend(item::filtered(ENCHANTMENT.registry.entries, &word));
                }
                Kind::Argument(_, ArgumentType::Advancement) => {
                    values.extend(item::filtered(&NAMES, &word));
                }
                Kind::Argument(_, ArgumentType::AdvancementCriterion) => {
                    let named = self.path.iter().find_map(|entry| entry.advancement());
                    let node = named.and_then(|name| VANILLA.iter().find(|node| node.id == name));
                    let all = node
                        .into_iter()
                        .flat_map(|node| node.requirements.iter().flatten());
                    values.extend(all.map(String::as_str).filter(|name| matches(name)));
                }
                Kind::Argument(_, ArgumentType::Recipe) => {
                    values.extend(item::filtered(&RECIPE_NAMES, &word));
                }
                Kind::Argument(_, ArgumentType::Clock) => {
                    let names = WORLD_CLOCK.registry.entries;
                    values.extend(names.iter().copied().filter(matching));
                }
                Kind::Argument(_, ArgumentType::Timeline) => {
                    let all = TIMELINE.registry.entries.iter().zip(TIMELINES.iter());
                    let of_clock = all.filter(|(_, timeline)| timeline.clock == clock);
                    values.extend(of_clock.map(|(&name, _)| name).filter(matching));
                }
                Kind::Argument(_, ArgumentType::TimeMarker) => {
                    let timelines = TIMELINES.iter().filter(|timeline| timeline.clock == clock);
                    let markers = timelines.flat_map(|timeline| &timeline.markers);
                    let shown = markers.filter(|marker| marker.in_commands);
                    values.extend(shown.map(|marker| marker.name.as_str()).filter(matching));
                }
                Kind::Argument(_, ArgumentType::Time(_)) => {
                    let (at, units) = time_units(&self.input[start..cursor]);
                    entities.push((start + at, units));
                }
                Kind::Argument(_, ArgumentType::Item) => {
                    let mut reader = Reader {
                        input: &self.input[..cursor],
                        cursor: start,
                    };
                    entities.push(item::suggestions(&mut reader));
                }
                Kind::Argument(_, ArgumentType::ItemPredicate) => {
                    let mut reader = Reader {
                        input: &self.input[..cursor],
                        cursor: start,
                    };
                    entities.push(item::predicate_suggestions(&mut reader));
                }
                Kind::Argument(
                    _,
                    kind @ (ArgumentType::BlockState | ArgumentType::BlockPredicate),
                ) => {
                    let mut reader = Reader {
                        input: &self.input[..cursor],
                        cursor: start,
                    };
                    let filter = *kind == ArgumentType::BlockPredicate;
                    let (at, found, as_numbers) = block::suggestions(&mut reader, filter);
                    numbers = as_numbers;
                    entities.push((at, found));
                }
                _ => {}
            }
        }
        // What is already typed in full is not suggested.
        let remaining = &self.input[start..cursor];
        values.retain(|v| !v.encode_utf16().eq(remaining.iter().copied()));
        // `Suggestions.create`: all replace the widest part.
        entities.retain(|(_, found)| !found.is_empty());
        let plain = (!values.is_empty()).then_some(start);
        let starts = entities.iter().map(|&(start, _)| start).chain(plain);
        let Some(from) = starts.min() else {
            return Suggestions::default();
        };
        let widen = |at: usize, value: &str| {
            let before = String::from_utf16_lossy(&self.input[from..at]);
            before + value
        };
        let mut values: Vec<String> = values.iter().map(|v| widen(start, v)).collect();
        for (at, found) in &entities {
            values.extend(found.iter().map(|v| widen(*at, v)));
        }
        // `compareToIgnoreCase`, for ASCII names; for names differing only in case, vanilla's
        // order comes from a `HashSet`.
        values.sort_by_cached_key(|v| (v.to_ascii_lowercase(), v.to_owned()));
        if numbers {
            // Brigadier's integer suggestions among themselves.
            values.sort_by(|a, b| in_number_order(a, b));
        }
        values.dedup();
        Suggestions {
            start: from,
            end: cursor,
            values,
        }
    }
}

fn in_number_order(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.parse::<i32>(), b.parse::<i32>()) {
        (Ok(a), Ok(b)) => a.cmp(&b),
        _ => a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()),
    }
}

/// The recipes of the book, which are those a command names.
static RECIPE_NAMES: LazyLock<Vec<&str>> =
    LazyLock::new(|| BOOK.iter().map(|recipe| recipe.name).collect());

/// `TimeArgument.listSuggestions`: the units, once there is a number (`readFloat`), and where
/// they go in `typed`.
fn time_units(typed: &[u16]) -> (usize, Vec<String>) {
    let numeric =
        |c: &&u16| u8::try_from(**c).is_ok_and(|c| c.is_ascii_digit() || b".-".contains(&c));
    let number = typed.iter().take_while(numeric).count();
    if String::from_utf16_lossy(&typed[..number])
        .parse::<f32>()
        .is_err()
    {
        return (0, Vec::new());
    }
    let unit = String::from_utf16_lossy(&typed[number..]).to_lowercase();
    let units = TIME_UNITS.iter().map(|&(name, _)| name);
    let found = units.filter(|name| *name != unit && name.starts_with(&unit));
    (number, found.map(str::to_owned).collect())
}

/// `SharedSuggestionProvider.matchesSubStr`: `typed` begins `name`, or what follows one of
/// its `.`, `_` or `/`.
fn matches_part(typed: &str, name: &str) -> bool {
    let parts = name.match_indices(['.', '_', '/']).map(|(at, _)| at + 1);
    std::iter::once(0)
        .chain(parts)
        .any(|at| name[at..].starts_with(typed))
}
