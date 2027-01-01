//! `DamageCommand`: damage of a type on one entity, from a place or from entities.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_protocol::commands::{Bounds, EntityFlags};
use blazerod_text::Text;

use super::kill::stored_display_name;
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Selector, Tree, Value, Vec3};
use crate::entities::Entity as Stored;
use crate::game::damage::{Placed, Through};
use crate::game::{Game, decorated_name};

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let damage = tree.literal(root, "damage");
    tree.require(damage, 2);
    let one = ArgumentType::Entity(EntityFlags {
        single: true,
        players_only: false,
    });
    let target = tree.argument(damage, "target", one);
    let bounds = Bounds {
        min: Some(0.0),
        max: None,
    };
    let amount = tree.argument(target, "amount", ArgumentType::Float(bounds));
    tree.executes(amount, Action::Damage);
    let kind = tree.argument(amount, "damageType", ArgumentType::DamageType);
    tree.executes(kind, Action::Damage);
    let at = tree.literal(kind, "at");
    let location = tree.argument(at, "location", ArgumentType::Vec3);
    tree.executes(location, Action::Damage);
    let by = tree.literal(kind, "by");
    let entity = tree.argument(by, "entity", one);
    tree.executes(entity, Action::Damage);
    let from = tree.literal(entity, "from");
    let cause = tree.argument(from, "cause", one);
    tree.executes(cause, Action::Damage);
}

impl Game {
    /// `damage <target> <amount> [<damageType> [at <location> | by <entity> [from <cause>]]]`.
    pub(super) fn damage_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut target, mut by, mut from): (Option<&Selector>, _, _) = (None, None, None);
        let (mut amount, mut kind, mut location) = (0.0, None, None::<Vec3>);
        for (name, value) in arguments {
            match (*name, value) {
                ("target", Value::Selector(found)) => target = Some(found),
                ("entity", Value::Selector(found)) => by = Some(&**found),
                ("cause", Value::Selector(found)) => from = Some(&**found),
                ("amount", &Value::Float(found)) => amount = found,
                ("damageType", &Value::DamageType(found)) => kind = u16::try_from(found).ok(),
                ("location", Value::Vec3(found)) => location = Some(*found),
                _ => {}
            }
        }
        let generic = DAMAGE_TYPE.registry.id("minecraft:generic");
        let (Some(target), Some(kind)) = (target, kind.or(generic)) else {
            return;
        };
        // Each entity asked for is looked for, and its absence is what is said.
        let mut found = [None; 3];
        for (found, asked) in found.iter_mut().zip([Some(target), by, from]) {
            let Some(asked) = asked else {
                continue;
            };
            *found = self.find_entities(source, asked).first().copied();
            if found.is_none() {
                let error = Text::translatable("argument.entity.notfound.entity");
                return self.fail(source, error, output);
            }
        }
        let [Some(target), by, from] = found else {
            return;
        };
        // What hurts a player does so in their dimension.
        if self.elsewhere(target).is_some() {
            self.at_player(target, |game| {
                game.damage_command(source, arguments, output)
            });
            return;
        }
        let Some(name) = self.entity_name(target) else {
            return;
        };
        let at = location.map(|location| {
            let stance = self.stance(source);
            stance.place(location)
        });
        if self.deal(target, kind, amount, by, from.or(by), at) {
            let message = Text::translatable("commands.damage.success")
                .arg(amount)
                .arg(name);
            self.succeed(source, message, true, 1, output);
        } else {
            let error = Text::translatable("commands.damage.invulnerable");
            self.fail(source, error, output);
        }
    }

    /// Where an entity which can be damaged or damage stands.
    fn entity_position(&self, id: i32) -> Option<[f64; 3]> {
        if let Some(playing) = self.player(id) {
            return Some(playing.player.position);
        }
        self.stored(id).map(|entity| entity.body().position)
    }

    /// `getDisplayName`.
    pub(in crate::game) fn entity_name(&self, id: i32) -> Option<Text> {
        if let Some(playing) = self.player(id) {
            return Some(decorated_name(playing));
        }
        self.stored(id).map(stored_display_name)
    }

    /// The entity `id` which is no player.
    pub(in crate::game) fn stored(&self, id: i32) -> Option<&Stored> {
        let here = std::iter::once(&self.entities);
        let others = self.others.iter().map(|level| &level.entities);
        here.chain(others).find_map(|entities| {
            let store = &entities.store;
            Some(&store.entry(store.index(id)?).entity)
        })
    }

    /// `hurtServer` of the target: whether it was hurt. Items keep no health here and are
    /// never hurt.
    fn deal(
        &mut self,
        target: i32,
        kind: u16,
        amount: f32,
        direct: Option<i32>,
        cause: Option<i32>,
        at: Option<[f64; 3]>,
    ) -> bool {
        let Some(position) = self.entity_position(target) else {
            return false;
        };
        let attacker = cause.filter(|&id| self.player(id).is_some());
        let other = cause.filter(|_| attacker.is_none());
        let placed = Placed {
            at,
            no_projectile: true,
            untold: false,
            creature: other.is_some_and(|id| matches!(self.stored(id), Some(Stored::Mob(_)))),
            cause: other.and_then(|id| Some((id, self.entity_name(id)?))),
            uncaused: false,
        };
        // A player who is all of the source strikes by itself.
        let through = direct.filter(|&id| direct != cause || attacker != Some(id));
        let through = through.and_then(|id| {
            let from = self.entity_position(id)?;
            Some(Through {
                id,
                position: from,
                // Nothing here flies: the target is thrown away from where it stands.
                velocity: [position[0] - from[0], 0.0, position[2] - from[2]],
                name: self.entity_name(id)?,
                knocks: false,
                pierces: false,
            })
        });
        if self.players.contains_key(&target) {
            self.damaged_from(target, kind, amount, attacker, through, placed)
        } else {
            let through = through.map(|through| (through.id, through.velocity));
            self.hurt_mob_from(target, kind, amount, attacker, through, &placed)
        }
    }
}

#[cfg(test)]
mod tests;
