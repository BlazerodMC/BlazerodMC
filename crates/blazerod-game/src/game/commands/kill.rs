//! `KillCommand`: `Entity.kill` of players, items on the ground and creatures. A creature goes at
//! once: it cannot die yet.

use std::collections::BTreeMap;

use blazerod_text::{Entity, HoverEvent, Text};
use blazerod_world::save::hyphenated;

use super::admin::count;
use super::{ConsoleOutput, Source};
use crate::command::Selector;
use crate::entities::Entity as Stored;
use crate::game::{Game, decorated_name};
use crate::item_entity::ItemEntity;
use crate::mob::Mob;

/// `ItemEntity.getName`: its custom name, or `getItemName` of its stack. The names which
/// potions, player heads, shields and lodestone compasses give themselves are not read.
pub(super) fn item_name(item: &ItemEntity) -> Text {
    let read = |tag| Text::from_nbt(tag).0;
    if let Some(custom) = item.custom_name().and_then(read) {
        return custom;
    }
    // A stack without the component has `CommonComponents.EMPTY` for a name.
    if item.stack.has_component("!minecraft:item_name") || item.stack.has_component("!item_name") {
        return Text::literal("");
    }
    let own = item.stack.component("item_name").and_then(read);
    own.unwrap_or_else(|| Text::translatable(item.stack.kind.item.defaults().name))
}

/// `Entity.getName` of a creature: its custom name, or that of its type.
pub(crate) fn mob_name(mob: &Mob) -> Text {
    let custom = mob.tag("CustomName").and_then(|tag| Text::from_nbt(tag).0);
    custom.unwrap_or_else(|| Text::translatable(mob.species.name))
}

/// `Entity.getName`: the custom name, or else that of the type, and of an item that of its
/// stack.
pub(super) fn stored_name(entity: &Stored) -> Text {
    match entity {
        Stored::Item(item) => item_name(item),
        Stored::Mob(mob) => mob_name(mob),
        _ => {
            let custom = entity.tag("CustomName");
            let custom = custom.and_then(|tag| Text::from_nbt(tag).0);
            custom.unwrap_or_else(|| entity.type_name())
        }
    }
}

/// `Entity.getDisplayName`.
pub(super) fn stored_display_name(entity: &Stored) -> Text {
    display_name(entity.kind_name(), entity.uuid(), stored_name(entity))
}

/// `Entity.getDisplayName`.
pub(super) fn display_name(id: &str, uuid: u128, name: Text) -> Text {
    let mut shown = name.clone();
    let style = shown.style_mut();
    style.hover = Some(HoverEvent::ShowEntity(Box::new(Entity {
        id: id.to_owned(),
        uuid,
        name: Some(name),
    })));
    style.insertion = Some(hyphenated(uuid));
    shown
}

impl Game {
    /// `kill [<targets>]`: the sender without targets.
    pub(super) fn kill_command(
        &mut self,
        source: &Source,
        targets: Option<&Selector>,
        output: &mut ConsoleOutput,
    ) {
        let (victims, missing) = match targets {
            // `getEntityOrException`.
            None => (
                source.entity.into_iter().collect(),
                "permissions.requires.entity",
            ),
            Some(targets) => (
                self.find_entities(source, targets),
                "argument.entity.notfound.entity",
            ),
        };
        if victims.is_empty() {
            return self.fail(source, Text::translatable(missing), output);
        }
        // Only a single victim is named.
        let alone = victims.len() == 1;
        let mut name = None;
        // Those discarded, by dimension: each one's go together, or the store is gone
        // over once for each.
        let mut gone: BTreeMap<usize, Vec<i32>> = BTreeMap::new();
        for &id in &victims {
            if let Some(playing) = self.player(id) {
                name = alone.then(|| decorated_name(playing));
                // `LivingEntity.kill`. It does nothing to the dead, nor to a client not
                // loaded yet.
                self.at_player(id, |game| game.hurt(id, "minecraft:generic_kill", f32::MAX));
            } else if let Some(entity) = self.stored(id) {
                name = alone.then(|| stored_display_name(entity));
                if matches!(entity, Stored::Mob(_)) {
                    // `LivingEntity.kill`: it dies like from any hit.
                    self.at_player(id, |game| game.kill_mob(id));
                } else {
                    // `Entity.kill`: it is discarded.
                    let level = self.elsewhere(id).unwrap_or_else(|| self.rank());
                    gone.entry(level).or_default().push(id);
                }
            }
        }
        for (level, ids) in gone {
            self.in_level(level, |game| game.remove_entities(&ids));
        }
        let message = match (victims.len(), name) {
            (1, Some(name)) => Text::translatable("commands.kill.success.single").arg(name),
            (count, _) => {
                let count = i32::try_from(count).unwrap_or(i32::MAX);
                Text::translatable("commands.kill.success.multiple").arg(count)
            }
        };
        self.succeed(source, message, true, count(victims.len()), output);
    }
}
