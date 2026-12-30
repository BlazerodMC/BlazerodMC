//! `EntitySelector`: the players, or the players, items and creatures, a selector names.

use blazerod_nbt::Tag;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Source;
use super::kill::{item_name, mob_name};
use super::tag::tagged;
use crate::collision::Bounds;
use crate::command::{Order, Range, Selector, Target};
use crate::game::{Game, Playing, wrap_degrees};
use crate::item_entity::{HEIGHT, ItemEntity};
use crate::mob::Mob;

/// Whether `value` is within the bounds, each included.
fn within<T: PartialOrd>(range: &Range<T>, value: &T) -> bool {
    range.min.as_ref().is_none_or(|min| value >= min)
        && range.max.as_ref().is_none_or(|max| value <= max)
}

/// `createRotationPredicate`: the range may cross ±180.
fn faces(range: Range<f32>, angle: f32) -> bool {
    let min = wrap_degrees(range.min.unwrap_or(0.0));
    let max = wrap_degrees(range.max.unwrap_or(359.0));
    let angle = wrap_degrees(angle);
    if min > max {
        angle >= min || angle <= max
    } else {
        angle >= min && angle <= max
    }
}

fn squared_distance(position: [f64; 3], from: [f64; 3]) -> f64 {
    let apart = |axis: usize| position[axis] - from[axis];
    (0..3).map(|axis| apart(axis) * apart(axis)).sum()
}

/// `getPredicate`, for a selector whose position is `from`.
fn matches(selector: &Selector, playing: &Playing, from: [f64; 3]) -> bool {
    let player = &playing.player;
    let mode = |&(mode, excluded): &(GameType, bool)| (player.game_mode == mode) != excluded;
    (!selector.alive_only || player.health > 0.0)
        && selector.modes.iter().all(mode)
        && selector.level.is_none_or(|l| within(&l, &player.xp_level))
        && of_entity(
            selector,
            from,
            Entity {
                kind: "minecraft:player",
                name: &playing.name,
                tags: playing.player.tags(),
                position: player.position,
                bounds: playing.bounds(),
                rotation: [player.pitch, player.yaw],
            },
        )
}

/// `getPredicate` of a selector which includes entities, for an item: it has no level and
/// no game mode. `name` is its `getPlainTextName`.
fn matches_item(selector: &Selector, item: &ItemEntity, name: &str, from: [f64; 3]) -> bool {
    let [x, y, z] = item.position;
    // `EntityTypes.ITEM` is as wide as high.
    let half = HEIGHT / 2.0;
    selector.modes.is_empty()
        && selector.level.is_none()
        && of_entity(
            selector,
            from,
            Entity {
                kind: "minecraft:item",
                name,
                tags: item.tags(),
                position: item.position,
                bounds: Bounds {
                    min: [x - half, y, z - half],
                    max: [x + half, y + HEIGHT, z + half],
                },
                rotation: [item.pitch, item.yaw],
            },
        )
}

/// `matches_item` for a creature.
fn matches_mob(selector: &Selector, mob: &Mob, name: &str, from: [f64; 3]) -> bool {
    selector.modes.is_empty()
        && selector.level.is_none()
        // `Entity::isAlive`: a creature which lies dead is not picked.
        && (!selector.alive_only || !mob.dead())
        && of_entity(
            selector,
            from,
            Entity {
                kind: mob.species.kind.name(),
                name,
                tags: mob.tag("Tags"),
                position: mob.position,
                bounds: mob.bounds(),
                rotation: [mob.pitch, mob.yaw],
            },
        )
}

/// What the options common to all entities read of one.
struct Entity<'a> {
    kind: &'static str,
    name: &'a str,
    tags: Option<&'a Tag>,
    position: [f64; 3],
    bounds: Bounds,
    /// Pitch and yaw.
    rotation: [f32; 2],
}

fn of_entity(selector: &Selector, from: [f64; 3], entity: Entity) -> bool {
    let kind = |(id, excluded): &(blazerod_protocol::Identifier, bool)| {
        (id.as_str() == entity.kind) != *excluded
    };
    let [pitch, yaw] = selector.rotation;
    // `createAabb`: one block more on the positive side, or around the maximum distance.
    let farthest = selector.distance.and_then(|range| range.max);
    let sides = if selector.delta.iter().any(Option::is_some) {
        Some(selector.delta.map(|d| {
            let d = d.unwrap_or(0.0);
            (d.min(0.0), d.max(0.0) + 1.0)
        }))
    } else {
        farthest.map(|far| [(-far, far + 1.0); 3])
    };
    let inside = sides.is_none_or(|sides| {
        let bounds = entity.bounds;
        (0..3).all(|axis| {
            let (low, high) = sides[axis];
            bounds.max[axis] > from[axis] + low && bounds.min[axis] < from[axis] + high
        })
    });
    let in_range = selector.distance.is_none_or(|range| {
        let squared = Range {
            min: range.min.map(|d| d * d),
            max: range.max.map(|d| d * d),
        };
        within(&squared, &squared_distance(entity.position, from))
    });
    selector
        .names
        .iter()
        .all(|(name, excluded)| (entity.name == name) != *excluded)
        && selector
            .tags
            .iter()
            .all(|(name, excluded)| tagged(entity.tags, name) != *excluded)
        && selector.types.iter().all(kind)
        && pitch.is_none_or(|range| faces(range, entity.rotation[0]))
        && yaw.is_none_or(|range| faces(range, entity.rotation[1]))
        && inside
        && in_range
}

impl Game {
    /// The ids of the players `selector` names, for `source`.
    pub(super) fn find_players(&mut self, source: &Source, selector: &Selector) -> Vec<i32> {
        let by = |found: &dyn Fn(&Playing) -> bool| -> Vec<i32> {
            let mut players = self.players.iter();
            let player = players.find(|(_, playing)| found(playing));
            player.map(|(&id, _)| id).into_iter().collect()
        };
        match &selector.target {
            Target::Name(name) => return by(&|p| p.name.eq_ignore_ascii_case(name)),
            Target::Uuid(uuid) => return by(&|p| p.uuid == *uuid),
            Target::Search => {}
        }
        let from = self.search_origin(source, selector);
        // `isWorldLimited`: a position or a distance searches the players of the level,
        // which a removed body has left. `@s` asks its sender alone.
        let limited = selector.position.iter().any(Option::is_some)
            || selector.delta.iter().any(Option::is_some)
            || selector.distance.is_some();
        let candidates = self.listed().filter(|&(id, playing)| {
            let there = match selector.current_entity {
                true => source.entity == Some(id),
                false => !(limited && playing.death.buried),
            };
            there && matches(selector, playing, from)
        });
        let found: Vec<(i32, f64)> = candidates
            .take(arbitrary_limit(selector))
            .map(|(id, playing)| (id, squared_distance(playing.player.position, from)))
            .collect();
        self.sort_and_limit(selector, found)
    }

    /// `findEntities`: the players, the items on the ground and the creatures `selector` names.
    pub(super) fn find_entities(&mut self, source: &Source, selector: &Selector) -> Vec<i32> {
        // `@s` of who is no player is searched among all, and only itself kept.
        let itself = selector.current_entity
            && source
                .entity
                .is_some_and(|id| !self.players.contains_key(&id));
        if !selector.includes_entities || (selector.current_entity && !itself) {
            return self.find_players(source, selector);
        }
        match &selector.target {
            Target::Name(_) => return self.find_players(source, selector),
            // `ServerLevel.getEntity`: a removed body has left the level, like a removed
            // item.
            Target::Uuid(uuid) => {
                let mut found = self.find_players(source, selector);
                found.retain(|id| self.players.get(id).is_some_and(|p| !p.death.buried));
                let mut items = self.items().iter();
                let item = items.find(|item| item.uuid == *uuid && !item.removed);
                found.extend(item.map(|item| item.id));
                let mut mobs = self.mobs().iter();
                let mob = mobs.find(|mob| mob.uuid == *uuid && !mob.removed);
                found.extend(mob.map(|mob| mob.id));
                return found;
            }
            Target::Search => {}
        }
        let from = self.search_origin(source, selector);
        // The entities of the level, which a removed body has left.
        let players = self.listed().filter(|(_, playing)| {
            !selector.current_entity && !playing.death.buried && matches(selector, playing, from)
        });
        let players = players.map(|(id, playing)| (id, playing.player.position));
        let items = self.items().iter().filter(|item| {
            // The name is only asked for by the options which read it.
            let name = match selector.names.is_empty() {
                true => String::new(),
                false => item_name(item).plain(),
            };
            let asked = !selector.current_entity || source.entity == Some(item.id);
            asked && !item.removed && matches_item(selector, item, &name, from)
        });
        let items = items.map(|item| (item.id, item.position));
        let mobs = self.mobs().iter().filter(|mob| {
            let name = match selector.names.is_empty() {
                true => String::new(),
                false => mob_name(mob).plain(),
            };
            let asked = !selector.current_entity || source.entity == Some(mob.id);
            asked && !mob.removed && matches_mob(selector, mob, &name, from)
        });
        let mobs = mobs.map(|mob| (mob.id, mob.position));
        let found: Vec<(i32, f64)> = players
            .chain(items)
            .chain(mobs)
            .take(arbitrary_limit(selector))
            .map(|(id, position)| (id, squared_distance(position, from)))
            .collect();
        self.sort_and_limit(selector, found)
    }

    /// Where a search measures from. The console stands at the lower corner of the spawn
    /// block.
    fn search_origin(&self, source: &Source, selector: &Selector) -> [f64; 3] {
        let at = self.stance(source).position;
        [0, 1, 2].map(|axis| selector.position[axis].unwrap_or(at[axis]))
    }

    /// `sortAndLimit` of the ids found, each with its squared distance.
    fn sort_and_limit(&mut self, selector: &Selector, mut found: Vec<(i32, f64)>) -> Vec<i32> {
        match selector.order {
            Order::Arbitrary => {}
            Order::Nearest => found.sort_by(|a, b| a.1.total_cmp(&b.1)),
            Order::Furthest => found.sort_by(|a, b| b.1.total_cmp(&a.1)),
            Order::Random => {
                for last in (1..found.len()).rev() {
                    let bound = i32::try_from(last + 1).unwrap_or(i32::MAX);
                    let drawn = self.entities.random.next_int_bounded(bound);
                    found.swap(last, usize::try_from(drawn).unwrap_or(0));
                }
            }
        }
        found.truncate(selector.max_results);
        found.into_iter().map(|(id, _)| id).collect()
    }
}

/// `getResultLimit`: an arbitrary order stops the search at the limit.
fn arbitrary_limit(selector: &Selector) -> usize {
    match selector.order {
        Order::Arbitrary => selector.max_results,
        _ => usize::MAX,
    }
}
