//! `KillCommand`: `Entity.kill` of players and of items on the ground, the only entities.

use blazerod_text::{Entity, HoverEvent, Text};
use blazerod_world::save::hyphenated;

use super::{ConsoleOutput, Source};
use crate::command::Selector;
use crate::game::{Game, decorated_name};
use crate::item_entity::ItemEntity;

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

/// `Entity.getDisplayName` of an item.
pub(super) fn item_display_name(item: &ItemEntity) -> Text {
    let name = item_name(item);
    let mut shown = name.clone();
    let style = shown.style_mut();
    style.hover = Some(HoverEvent::ShowEntity(Box::new(Entity {
        id: "minecraft:item".to_owned(),
        uuid: item.uuid,
        name: Some(name),
    })));
    style.insertion = Some(hyphenated(item.uuid));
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
                source.player.into_iter().collect(),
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
        let mut items = Vec::new();
        for &id in &victims {
            if let Some(playing) = self.players.get(&id) {
                name = alone.then(|| decorated_name(playing));
                // `LivingEntity.kill`. It does nothing to the dead, nor to a client not
                // loaded yet.
                self.hurt(id, "minecraft:generic_kill", f32::MAX);
            } else if let Some(item) = self.items().get(id) {
                name = alone.then(|| item_display_name(item));
                items.push(id);
            }
        }
        self.remove_entities(&items);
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
