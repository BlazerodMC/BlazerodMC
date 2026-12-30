//! `AttributeCommand`: the attributes of a player or a creature, read and written.

use blazerod_data::Attribute;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::commands::EntityFlags;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::UpdateAttributes;
use blazerod_protocol::{Identifier, List, VarInt};
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::Game;
use crate::mob::Mob;
use crate::player::{
    ATTRIBUTES, OPERATIONS, Range, Synced, attribute, attribute_entry, set_base, set_modifier,
};

/// What `attribute <target> <attribute>` is asked to do.
#[derive(Debug, Clone, Copy)]
pub(super) enum Asked {
    Get,
    BaseGet,
    BaseSet,
    BaseReset,
    /// With the place of the operation in [`OPERATIONS`].
    Add(usize),
    Remove,
    ModifierGet,
}

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let command = tree.literal(root, "attribute");
    tree.require(command, 2);
    let one = ArgumentType::Entity(EntityFlags {
        single: true,
        players_only: false,
    });
    let target = tree.argument(command, "target", one);
    let kind = tree.argument(target, "attribute", ArgumentType::Attribute);
    let number = ArgumentType::Double(Default::default());
    // A value may be read with a scale, which only counts for the result of the command.
    let read = |tree: &mut Tree<Action>, node, asked| {
        tree.executes(node, Action::Attribute(asked));
        let scale = tree.argument(node, "scale", number);
        tree.executes(scale, Action::Attribute(asked));
    };
    let get = tree.literal(kind, "get");
    read(tree, get, Asked::Get);
    let base = tree.literal(kind, "base");
    let set = tree.literal(base, "set");
    let value = tree.argument(set, "value", number);
    tree.executes(value, Action::Attribute(Asked::BaseSet));
    let get = tree.literal(base, "get");
    read(tree, get, Asked::BaseGet);
    let reset = tree.literal(base, "reset");
    tree.executes(reset, Action::Attribute(Asked::BaseReset));
    let modifier = tree.literal(kind, "modifier");
    let add = tree.literal(modifier, "add");
    let id = tree.argument(add, "id", ArgumentType::Identifier);
    let value = tree.argument(id, "value", number);
    for (place, operation) in OPERATIONS.into_iter().enumerate() {
        let literal = tree.literal(value, operation);
        tree.executes(literal, Action::Attribute(Asked::Add(place)));
    }
    let remove = tree.literal(modifier, "remove");
    let id = tree.argument(remove, "id", ArgumentType::Modifier);
    tree.executes(id, Action::Attribute(Asked::Remove));
    let read_value = tree.literal(modifier, "value");
    let get = tree.literal(read_value, "get");
    let id = tree.argument(get, "id", ArgumentType::Modifier);
    read(tree, id, Asked::ModifierGet);
}

/// The default and bounds of an attribute a creature has: those of every living entity, and of
/// a mob and an animal (`Cow.createAttributes`).
fn of_creature(mob: &Mob, name: &str) -> Option<Range> {
    const PLAYERS_ONLY: [&str; 10] = [
        "minecraft:attack_damage",
        "minecraft:attack_speed",
        "minecraft:block_break_speed",
        "minecraft:block_interaction_range",
        "minecraft:luck",
        "minecraft:mining_efficiency",
        "minecraft:sneaking_speed",
        "minecraft:submerged_mining_speed",
        "minecraft:sweeping_damage_ratio",
        "minecraft:waypoint_receive_range",
    ];
    match name {
        "minecraft:follow_range" => Some((mob.species.follow_range, 0.0, 2048.0)),
        "minecraft:armor" => Some((mob.species.armor, 0.0, 30.0)),
        "minecraft:tempt_range" => Some((10.0, 0.0, 2048.0)),
        "minecraft:movement_speed" => Some((mob.species.speed, 0.0, 1024.0)),
        "minecraft:max_health" => Some((mob.species.max_health, 1.0, 1024.0)),
        "minecraft:waypoint_transmit_range" => Some((0.0, 0.0, 6.0e7)),
        name if PLAYERS_ONLY.contains(&name) => None,
        name => ATTRIBUTES.iter().find(|a| a.name == name).map(|a| a.range),
    }
}

/// One attribute of one entity, as it stands.
struct Found {
    /// The entity's default and the bounds.
    range: Range,
    base: f64,
    value: f64,
    /// Its modifiers: identifier, operation and amount.
    modifiers: Synced,
}

impl Game {
    pub(super) fn attribute_command(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut target, mut kind, mut id, mut value) = (None, None, None, 0.0);
        for (name, found) in arguments {
            match (*name, found) {
                ("target", Value::Selector(found)) => target = Some(&**found),
                ("attribute", &Value::Attribute(found)) => {
                    kind = Attribute::REGISTRY.entries.get(found).copied()
                }
                ("id", Value::String(found)) => id = Identifier::parse(found).ok(),
                ("value", &Value::Double(found)) => value = found,
                _ => {}
            }
        }
        let (Some(target), Some(kind)) = (target, kind) else {
            return;
        };
        let Some(&target) = self.find_entities(source, target).first() else {
            let error = Text::translatable("argument.entity.notfound.entity");
            return self.fail(source, error, output);
        };
        let Some(name) = self.entity_name(target) else {
            return;
        };
        if !self.players.contains_key(&target) && self.mobs().get(target).is_none() {
            let error = Text::translatable("commands.attribute.failed.entity").arg(name);
            return self.fail(source, error, output);
        }
        let short = kind.strip_prefix("minecraft:").unwrap_or(kind);
        let described = Text::translatable(format!("attribute.name.{short}"));
        let Some(found) = self.found_attribute(target, kind) else {
            let error = Text::translatable("commands.attribute.failed.no_attribute");
            return self.fail(source, error.arg(name).arg(described), output);
        };
        let said = |key: &str| Text::translatable(format!("commands.attribute.{key}.success"));
        let held = |id: &Identifier| found.modifiers.1.iter().find(|m| m.0 == *id);
        let named = |id: &Identifier| Text::literal(id.as_str().to_owned());
        let no_modifier = |id: &Identifier, name: Text, described: Text| {
            let error = Text::translatable("commands.attribute.failed.no_modifier");
            error.arg(described).arg(name).arg(named(id))
        };
        let message = match (asked, id) {
            (Asked::Get, _) => said("value.get").arg(described).arg(name).arg(found.value),
            (Asked::BaseGet, _) => said("base_value.get")
                .arg(described)
                .arg(name)
                .arg(found.base),
            (Asked::BaseSet, _) => {
                self.edit_attribute(target, |list| set_base(list, kind, value));
                said("base_value.set").arg(described).arg(name).arg(value)
            }
            (Asked::BaseReset, _) => {
                let default = found.range.0;
                self.edit_attribute(target, |list| set_base(list, kind, default));
                said("base_value.reset")
                    .arg(described)
                    .arg(name)
                    .arg(default)
            }
            (Asked::Add(operation), Some(id)) => {
                if held(&id).is_some() {
                    let key = "commands.attribute.failed.modifier_already_present";
                    let error = Text::translatable(key).arg(named(&id)).arg(described);
                    return self.fail(source, error.arg(name), output);
                }
                let mut modifier = Compound::new();
                modifier.insert("id", Tag::String(id.as_str().into()));
                modifier.insert("amount", Tag::Double(value));
                modifier.insert("operation", Tag::String(OPERATIONS[operation].into()));
                let default = found.range.0;
                self.edit_attribute(target, |list| {
                    let added = Some(Tag::Compound(modifier));
                    set_modifier(list, kind, default, id.as_str(), added);
                });
                said("modifier.add")
                    .arg(named(&id))
                    .arg(described)
                    .arg(name)
            }
            (Asked::Remove, Some(id)) => {
                if held(&id).is_none() {
                    return self.fail(source, no_modifier(&id, name, described), output);
                }
                let default = found.range.0;
                // One which equipment gives goes too, until that equipment changes.
                if let Some(playing) = self.players.get_mut(&target) {
                    playing.player.drop_worn_modifier(kind, &id);
                }
                self.edit_attribute(target, |list| {
                    set_modifier(list, kind, default, id.as_str(), None);
                });
                said("modifier.remove")
                    .arg(named(&id))
                    .arg(described)
                    .arg(name)
            }
            (Asked::ModifierGet, Some(id)) => {
                let Some(&(_, _, amount)) = held(&id) else {
                    return self.fail(source, no_modifier(&id, name, described), output);
                };
                said("modifier.value.get")
                    .arg(named(&id))
                    .arg(described)
                    .arg(name)
                    .arg(amount)
            }
            (_, None) => return,
        };
        self.succeed(source, message, false, output);
    }

    /// The attribute `kind` of the player or creature `id`, if it has it.
    fn found_attribute(&self, id: i32, kind: &str) -> Option<Found> {
        if let Some(playing) = self.players.get(&id) {
            let which = ATTRIBUTES.iter().position(|a| a.name == kind)?;
            let modifiers = playing.player.synced_attribute(which);
            return Some(Found {
                range: ATTRIBUTES[which].range,
                base: modifiers.0,
                value: playing.player.value(which),
                modifiers,
            });
        }
        let mob = self.mobs().get(id)?;
        let range = of_creature(mob, kind)?;
        let modifiers = attribute_entry(mob.attributes(), kind, range.0);
        Some(Found {
            range,
            base: modifiers.0,
            value: attribute(mob.attributes(), kind, range),
            modifiers,
        })
    }

    /// Changes the list of attributes of `id`, and tells whoever is to know.
    fn edit_attribute(&mut self, id: i32, edit: impl FnOnce(&mut Vec<Tag>)) {
        if let Some(playing) = self.players.get_mut(&id) {
            let health = playing.player.health;
            playing.player.edit_attributes(edit);
            playing.show_attributes(health);
            return;
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let mut list = match mob.attributes() {
            Some(Tag::List(list)) => list.clone(),
            _ => Vec::new(),
        };
        edit(&mut list);
        mob.set_tag("attributes", Tag::List(list));
        mob.set_health(mob.health);
        let update = UpdateAttributes {
            entity_id: VarInt(id),
            attributes: List(crate::game::mobs::attributes(mob, mob.ticks > 0)),
        };
        self.send_to_viewers(id, &Clientbound::UpdateAttributes(update));
    }
}

#[cfg(test)]
mod tests;
