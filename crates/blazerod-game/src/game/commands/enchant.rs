//! `EnchantCommand`: an enchantment on what the targets hold in their main hand.

use blazerod_data::synced::{ENCHANTMENT, TAGS};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::commands::Bounds;
use blazerod_protocol::commands::EntityFlags;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{EquipmentSlot, SetEquipment};
use blazerod_text::{Color, Text};

use super::kill::{display_name, item_name, mob_name};
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Selector, Tree, Value};
use crate::enchantment::definition;
use crate::game::{Game, decorated_name};
use crate::inventory::{Slot, Stack, read_slot, wire_stack};
use crate::mob::Mob;
use crate::player::number;

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let enchant = tree.literal(root, "enchant");
    tree.require(enchant, 2);
    let entities = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: false,
    });
    let targets = tree.argument(enchant, "targets", entities);
    let enchantment = tree.argument(targets, "enchantment", ArgumentType::Enchantment);
    tree.executes(enchantment, Action::Enchant);
    let bounds = Bounds {
        min: Some(0),
        max: None,
    };
    let level = tree.argument(enchantment, "level", ArgumentType::Integer(bounds));
    tree.executes(level, Action::Enchant);
}

/// Who is enchanted, and how to reach what they hold.
enum Holder {
    Player,
    Mob,
}

/// An enchantment as its registry names it, with its definition.
struct Enchantment {
    name: &'static str,
    definition: Compound,
}

impl Enchantment {
    fn max_level(&self) -> i32 {
        let max = self.definition.get("max_level").and_then(number);
        max.map_or(1, |max| max as i32)
    }

    /// `canEnchant` and `isEnchantmentCompatible`: the item is one it supports, and none of
    /// those on it is this one or excludes it.
    fn fits(&self, stack: &Stack) -> bool {
        let supported = self.definition.get("supported_items");
        let supported = supported.is_some_and(|set| {
            named(set, |name| {
                crate::game::wear::item_in(name, stack.kind.item)
            })
        });
        supported
            && on(stack).iter().all(|(other, _)| {
                other != self.name
                    && !excludes(&self.definition, other)
                    && !definition(other).is_some_and(|there| excludes(&there, self.name))
            })
    }

    /// `getFullname`: in grey, or red for a curse, with its level unless it has only one.
    fn full_name(&self, level: i32) -> Text {
        let description = self.definition.get("description");
        let mut shown = description
            .and_then(|tag| Text::from_nbt(tag).0)
            .unwrap_or_else(|| Text::literal(self.name));
        let curse = in_tag("minecraft:curse", self.name);
        let style = shown.style_mut();
        style
            .color
            .get_or_insert(if curse { Color::RED } else { Color::GRAY });
        if level != 1 || self.max_level() != 1 {
            let number = Text::translatable(format!("enchantment.level.{level}"));
            shown = shown.append(Text::literal(" ")).append(number);
        }
        shown
    }
}

/// Whether an entry of a set of a definition, a name or a list of names, is accepted.
fn named(set: &Tag, accepted: impl Fn(&str) -> bool) -> bool {
    match set {
        Tag::String(name) => accepted(&name.to_string_lossy()),
        Tag::List(names) => names.iter().any(|name| match name {
            Tag::String(name) => accepted(&name.to_string_lossy()),
            _ => false,
        }),
        _ => false,
    }
}

/// Whether the enchantment `name` is in the tag `tag` of the enchantments.
fn in_tag(tag: &str, name: &str) -> bool {
    let mut tags = TAGS
        .iter()
        .filter(|tags| tags.registry == ENCHANTMENT.registry.name);
    let ids = tags.find_map(|tags| tags.tags.iter().find(|(found, _)| *found == tag));
    let id = ENCHANTMENT.registry.id(name);
    ids.zip(id).is_some_and(|((_, ids), id)| ids.contains(&id))
}

/// Whether the `exclusive_set` of `definition` holds `name`.
fn excludes(definition: &Compound, name: &str) -> bool {
    let set = definition.get("exclusive_set");
    set.is_some_and(|set| {
        named(set, |entry| match entry.strip_prefix('#') {
            Some(tag) => in_tag(tag, name),
            None => entry == name,
        })
    })
}

/// The enchantments of `stack`, by full name, with their levels.
fn on(stack: &Stack) -> Vec<(String, Tag)> {
    let Some(Tag::Compound(levels)) = stack.component("enchantments") else {
        return Vec::new();
    };
    let full = |name: &str| match name.contains(':') {
        true => name.to_owned(),
        false => format!("minecraft:{name}"),
    };
    let entries = levels.iter();
    entries
        .map(|(name, level)| (full(&name.to_string_lossy()), level.clone()))
        .collect()
}

/// `ItemStack.enchant`: a level of 0 changes nothing.
fn enchanted(stack: &Stack, name: &str, level: i32) -> Option<Stack> {
    // Nor does a stack from which the component was taken get one.
    if level <= 0 || stack.patch("enchantments") == Some(None) {
        return None;
    }
    let mut levels = Compound::new();
    for (other, level) in on(stack) {
        levels.insert(other.as_str(), level);
    }
    levels.insert(name, Tag::Int(level.min(255)));
    Some(stack.with_component("enchantments", Some(Tag::Compound(levels))))
}

/// `ItemStack.getHoverName`, as the server writes it in an error.
fn hover_name(stack: &Stack) -> String {
    let read = |name| stack.component(name).and_then(|tag| Text::from_nbt(tag).0);
    let name = read("custom_name").or_else(|| read("item_name"));
    name.unwrap_or_else(|| Text::translatable(stack.kind.item.defaults().name))
        .plain()
}

impl Game {
    /// `enchant <targets> <enchantment> [<level>]`.
    pub(super) fn enchant_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let mut targets: Option<&Selector> = None;
        let (mut enchantment, mut level) = (None, 1);
        for (_, value) in arguments {
            match value {
                Value::Selector(found) => targets = Some(found),
                &Value::Enchantment(found) => enchantment = Some(found),
                &Value::Integer(found) => level = found,
                _ => {}
            }
        }
        let name = enchantment.and_then(|id| ENCHANTMENT.registry.entries.get(id));
        let (Some(targets), Some(&name)) = (targets, name) else {
            return;
        };
        let Some(definition) = definition(name) else {
            return;
        };
        let victims = self.find_entities(source, targets);
        if victims.is_empty() {
            let error = Text::translatable("argument.entity.notfound.entity");
            return self.fail(source, error, output);
        }
        let enchantment = Enchantment { name, definition };
        let max = enchantment.max_level();
        if level > max {
            let error = Text::translatable("commands.enchant.failed.level");
            return self.fail(source, error.arg(level).arg(max), output);
        }
        // A target which cannot take it is only said when it is the only one.
        let alone = victims.len() == 1;
        let mut done = Vec::new();
        for id in victims {
            match self.enchant_held(id, &enchantment, level) {
                Ok(Some(name)) => done.push(name),
                Err(error) if alone => return self.fail(source, error, output),
                _ => {}
            }
        }
        let full = enchantment.full_name(level);
        let message = match done.len() {
            0 => {
                let error = Text::translatable("commands.enchant.failed");
                return self.fail(source, error, output);
            }
            1 => Text::translatable("commands.enchant.success.single")
                .arg(full)
                .arg(done.remove(0)),
            count => Text::translatable("commands.enchant.success.multiple")
                .arg(full)
                .arg(i32::try_from(count).unwrap_or(i32::MAX)),
        };
        self.succeed(source, message, true, output);
    }

    /// Enchants what `id` holds, and gives their name. `None` for an entity which is gone.
    fn enchant_held(
        &mut self,
        id: i32,
        enchantment: &Enchantment,
        level: i32,
    ) -> Result<Option<Text>, Text> {
        let (holder, name, held) = if let Some(playing) = self.players.get(&id) {
            (
                Holder::Player,
                decorated_name(playing),
                playing.held_stack(),
            )
        } else if let Some(mob) = self.mobs().get(id) {
            let name = display_name(mob.species.kind.name(), mob.uuid, mob_name(mob));
            (Holder::Mob, name, main_hand(mob))
        } else if let Some(item) = self.items().get(id) {
            let error = Text::translatable("commands.enchant.failed.entity");
            return Err(error.arg(item_name(item).plain()));
        } else {
            return Ok(None);
        };
        let Some(held) = held else {
            let error = Text::translatable("commands.enchant.failed.itemless");
            return Err(error.arg(name.plain()));
        };
        if !enchantment.fits(&held) {
            let error = Text::translatable("commands.enchant.failed.incompatible");
            return Err(error.arg(hover_name(&held)));
        }
        if let Some(stack) = enchanted(&held, enchantment.name, level) {
            match holder {
                Holder::Player => self.hold_instead(id, stack),
                Holder::Mob => self.mob_holds_instead(id, &stack),
            }
        }
        Ok(Some(name))
    }

    /// Puts `stack` in the selected slot of the player `id`, told to them and to who sees them.
    fn hold_instead(&mut self, id: i32, stack: Stack) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let slot = usize::from(playing.player.selected_slot);
        if let Some(held) = playing.player.inventory_mut().slots.get_mut(slot) {
            *held = Slot::Stack(stack);
            playing.body.equipment.touch();
            playing.body.equipment.refresh();
        }
    }

    /// The same for a creature, whose equipment its file keeps.
    fn mob_holds_instead(&mut self, id: i32, stack: &Stack) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let Some(Tag::Compound(equipment)) = mob.tag("equipment") else {
            return;
        };
        let mut equipment = equipment.clone();
        let Some(Tag::Compound(entry)) = equipment.get("mainhand") else {
            return;
        };
        let mut entry = entry.clone();
        if let Some(components) = stack.kind.raw.get("components") {
            entry.insert("components", components.clone());
        }
        equipment.insert("mainhand", Tag::Compound(entry));
        mob.set_tag("equipment", Tag::Compound(equipment));
        let shown = wire_stack(stack);
        let shown = std::sync::Arc::unwrap_or_clone(crate::game::equipment::for_others(
            &std::sync::Arc::new(shown),
        ));
        let packet = Clientbound::SetEquipment(SetEquipment {
            entity_id: VarInt(id),
            slots: vec![(EquipmentSlot::MainHand, shown)],
        });
        self.send_to_viewers(id, &packet);
    }
}

/// What the file of a creature puts in its main hand.
fn main_hand(mob: &Mob) -> Option<Stack> {
    let Some(Tag::Compound(equipment)) = mob.tag("equipment") else {
        return None;
    };
    match read_slot(equipment.get("mainhand")?) {
        Slot::Stack(stack) => Some(stack),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
