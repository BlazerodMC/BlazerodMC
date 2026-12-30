//! `KillCommand`: `Entity.kill` of players, items on the ground and creatures. A creature goes at
//! once: it cannot die yet.

use blazerod_text::{Entity, HoverEvent, Text};
use blazerod_world::save::hyphenated;

use super::{ConsoleOutput, Source};
use crate::command::Selector;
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
pub(super) fn mob_name(mob: &Mob) -> Text {
    let custom = mob.tag("CustomName").and_then(|tag| Text::from_nbt(tag).0);
    custom.unwrap_or_else(|| Text::translatable(mob.species.name))
}

/// `Entity.getDisplayName` of an item.
pub(super) fn item_display_name(item: &ItemEntity) -> Text {
    display_name("minecraft:item", item.uuid, item_name(item))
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
        let mut gone = Vec::new();
        for &id in &victims {
            if let Some(playing) = self.players.get(&id) {
                name = alone.then(|| decorated_name(playing));
                // `LivingEntity.kill`. It does nothing to the dead, nor to a client not
                // loaded yet.
                self.hurt(id, "minecraft:generic_kill", f32::MAX);
            } else if let Some(item) = self.items().get(id) {
                name = alone.then(|| item_display_name(item));
                gone.push(id);
            } else if let Some(mob) = self.mobs().get(id) {
                let kind = mob.species.kind.name();
                name = alone.then(|| display_name(kind, mob.uuid, mob_name(mob)));
                // `LivingEntity.kill`: it dies like from any hit.
                self.kill_mob(id);
            }
        }
        self.remove_entities(&gone);
        let message = match (victims.len(), name) {
            (1, Some(name)) => Text::translatable("commands.kill.success.single").arg(name),
            (count, _) => {
                let count = i32::try_from(count).unwrap_or(i32::MAX);
                Text::translatable("commands.kill.success.multiple").arg(count)
            }
        };
        self.reply(source, &message, output);
        if source.informs_admins {
            self.inform_ops(source, message, output);
        }
    }
}
