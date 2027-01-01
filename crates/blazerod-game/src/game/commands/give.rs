//! `GiveCommand`: stacks into the inventory, what does not fit at the player's feet.

use blazerod_data::{DataComponentType, Item, SoundEvent};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::play::item::{Component, Value};
use blazerod_text::{Color, HoverEvent, Item as ShownItem, Text};
use blazerod_worldgen::random::RandomSource;

use super::{ConsoleOutput, Source};
use crate::command::{ItemInput, Selector};
use crate::game::{Game, decorated_name};
use crate::inventory::Stack;

/// `SoundSource.PLAYERS`.
const PLAYERS_SOURCE: i32 = 7;
/// `MAX_ALLOWED_ITEMSTACKS`.
const MAX_STACKS: i32 = 100;

/// An item as `/give` creates it.
struct Given {
    item: Item,
    /// The components which differ from those of the item.
    added: Vec<Component>,
    /// The removals which change the item: `PatchedDataComponentMap` forgets the others.
    removed: Vec<DataComponentType>,
}

impl Given {
    fn new(input: &ItemInput) -> Self {
        let held = input.item.defaults().components;
        let mut removed = input.removed.clone();
        removed.retain(|component| held.contains(component));
        removed.sort_unstable();
        let mut added = input.added.clone();
        added.retain(|component| !is_default(input.item, component));
        added.sort_by_key(|component| component.kind().id());
        Self {
            item: input.item,
            added,
            removed,
        }
    }

    fn added(&self, kind: DataComponentType) -> Option<&Component> {
        self.added.iter().find(|component| component.kind() == kind)
    }

    /// Whether the stack has a component of this type.
    fn has(&self, kind: DataComponentType) -> bool {
        let held = self.item.defaults().components;
        self.added(kind).is_some() || held.contains(&kind) && !self.removed.contains(&kind)
    }

    /// `ItemStack.validateStrict`, of what can be given.
    fn refusal(&self) -> Option<String> {
        let defaults = self.item.defaults();
        if self.item == Item::AIR || !self.has(DataComponentType::MAX_DAMAGE) {
            return None;
        }
        let max_damage = match self.added(DataComponentType::MAX_DAMAGE) {
            Some(Component::MaxDamage(value)) => value.0,
            _ => defaults.max_damage.into(),
        };
        let stack = match self.added(DataComponentType::MAX_STACK_SIZE) {
            Some(Component::MaxStackSize(value)) => value.0,
            _ if self.has(DataComponentType::MAX_STACK_SIZE) => defaults.max_stack_size.into(),
            _ => 1,
        };
        if stack > 1 {
            return Some("Item cannot be both damageable and stackable".to_owned());
        }
        // `isBroken`.
        let damageable =
            self.has(DataComponentType::DAMAGE) && !self.has(DataComponentType::UNBREAKABLE);
        let damage = match self.added(DataComponentType::DAMAGE) {
            Some(Component::Damage(value)) => value.0,
            _ => 0,
        };
        (damageable && damage >= max_damage).then(|| {
            // `getDamageValue` caps it.
            let damage = damage.min(max_damage);
            format!("Item stack damage {damage} was equal to or greater than maximum: {max_damage}")
        })
    }

    fn keeps(&self, component: &str) -> bool {
        self.removed.iter().all(|gone| gone.name() != component)
    }

    /// The components given, as they are written.
    fn written(&self) -> impl Iterator<Item = (&'static str, Tag)> {
        // What a command reads can be written.
        let added = self.added.iter();
        added.filter_map(|one| Some((one.kind().name(), one.to_nbt()?)))
    }

    fn stack(&self, count: i32) -> Stack {
        let mut patch = Compound::new();
        for (name, value) in self.written() {
            patch.insert(name, value);
        }
        for component in &self.removed {
            let key = format!("!{}", component.name());
            patch.insert(key.as_str(), Tag::Compound(Compound::new()));
        }
        crate::crafting::stack(self.item, count, Some(&Tag::Compound(patch)))
    }

    /// `ItemStack.getHoverName` of a stack without a custom name: `Item.getName`.
    fn name(&self) -> Text {
        let item = self.item.name();
        let key = self.item.defaults().name;
        // The empty stack has no component, and `AirItem` asks its type.
        if self.item == Item::AIR {
            return Text::translatable(key);
        }
        // `PotionItem` and `TippedArrowItem` name their potion, whatever `item_name` says.
        let holds_potion = matches!(
            item,
            "minecraft:potion"
                | "minecraft:splash_potion"
                | "minecraft:lingering_potion"
                | "minecraft:tipped_arrow"
        );
        if holds_potion && self.has(DataComponentType::POTION_CONTENTS) {
            return Text::translatable(format!("{key}.effect.{}", self.potion()));
        }
        // `ShieldItem` names the colour of its banner.
        if item == "minecraft:shield"
            && let Some(Tag::String(colour)) = self.value(DataComponentType::BASE_COLOR)
        {
            return Text::translatable(format!("{key}.{}", colour.to_string_lossy()));
        }
        match self.keeps("minecraft:item_name") {
            true => Text::translatable(key),
            false => Text::literal(""),
        }
    }

    /// What `PotionContents.getName` ends the key with.
    fn potion(&self) -> String {
        let Some(Tag::Compound(potion)) = self.value(DataComponentType::POTION_CONTENTS) else {
            return "empty".to_owned();
        };
        let text = |field: &str| match potion.get(field) {
            Some(Tag::String(text)) => Some(text.to_string_lossy()),
            _ => None,
        };
        let name = text("custom_name").or_else(|| {
            // `Potion.name`: the long and the strong potions share that of the plain one.
            let id = text("potion")?;
            let path = id.strip_prefix("minecraft:").unwrap_or(&id);
            let plain = path.strip_prefix("long_");
            let plain = plain.or_else(|| path.strip_prefix("strong_"));
            Some(plain.unwrap_or(path).to_owned())
        });
        name.unwrap_or_else(|| "empty".to_owned())
    }

    /// The value given to a component, as it is written.
    fn value(&self, kind: DataComponentType) -> Option<Tag> {
        self.added(kind)?.to_nbt()
    }

    /// `ItemStack.getMaxStackSize`: 1 for the empty stack, which air is.
    fn max_stack_size(&self) -> i32 {
        match self.item == Item::AIR {
            true => 1,
            false => self.stack(1).kind.max,
        }
    }

    /// `ItemStack.getRarity`: enchantments raise it.
    fn rarity(&self) -> &'static str {
        const NAMES: [&str; 4] = ["common", "uncommon", "rare", "epic"];
        let base = match self.added(DataComponentType::RARITY) {
            Some(Component::Data(_, Value::Int(rank))) => {
                let rank = usize::try_from(*rank).ok();
                rank.and_then(|rank| NAMES.get(rank).copied())
            }
            _ => self
                .keeps("minecraft:rarity")
                .then(|| self.item.defaults().rarity),
        };
        let base = base.unwrap_or("common");
        let enchanted = matches!(
            self.added(DataComponentType::ENCHANTMENTS),
            Some(Component::Enchantments(levels)) if !levels.0.is_empty()
        );
        match base {
            "common" | "uncommon" if enchanted => "rare",
            "rare" if enchanted => "epic",
            base => base,
        }
    }

    /// `ItemStack.getDisplayName`.
    fn display_name(&self) -> Text {
        let inner = Text::literal("").append(self.name());
        let mut shown = Text::translatable("chat.square_brackets").arg(inner);
        if self.item == Item::AIR {
            return shown;
        }
        let rarity = self.rarity();
        shown = shown.color(match rarity {
            "uncommon" => Color::YELLOW,
            "rare" => Color::AQUA,
            "epic" => Color::LIGHT_PURPLE,
            _ => Color::WHITE,
        });
        let removed = self.removed.iter().map(|gone| gone.name().to_owned());
        shown.style_mut().hover = Some(HoverEvent::ShowItem(Box::new(ShownItem {
            id: self.item.name().to_owned(),
            added: self
                .written()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
            removed: removed.collect(),
        })));
        shown
    }
}

/// Whether the component is that of the item, which `PatchedDataComponentMap` then forgets.
fn is_default(item: Item, component: &Component) -> bool {
    let defaults = item.defaults().plain.iter();
    defaults
        .filter(|(kind, _)| *kind == component.kind())
        .any(|(kind, snbt)| {
            let units: Vec<u16> = snbt.encode_utf16().collect();
            let value = snbt::parse_argument(&units, 0).ok();
            value.and_then(|(tag, _)| Component::parse(*kind, &tag).ok()) == Some(component.clone())
        })
}

impl Game {
    /// `give <targets> <item> [<count>]`.
    pub(super) fn give_command(
        &mut self,
        source: &Source,
        targets: &Selector,
        input: &ItemInput,
        count: i32,
        output: &mut ConsoleOutput,
    ) {
        let players = self.find_players(source, targets);
        if players.is_empty() {
            let missing = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, missing, output);
        }
        let given = Given::new(input);
        if let Some(refusal) = given.refusal() {
            let error = Text::translatable("arguments.item.malformed").arg(refusal);
            return self.fail(source, error, output);
        }
        let max = given.max_stack_size();
        let allowed = max * MAX_STACKS;
        if count > allowed {
            let error = Text::translatable("commands.give.failed.toomanyitems")
                .arg(allowed)
                .arg(given.display_name());
            return self.fail(source, error, output);
        }
        // Only a single receiver is named.
        let alone = players.len() == 1;
        let mut name = None;
        for &id in &players {
            // Air is given as nothing at all.
            let mut remaining = match given.item.name() {
                "minecraft:air" => 0,
                _ => count,
            };
            self.at_player(id, |game| {
                while remaining > 0 {
                    let size = remaining.min(max);
                    remaining -= size;
                    game.give_stack(id, &given, size);
                }
            });
            name = self.player(id).filter(|_| alone).map(decorated_name);
        }
        let message = match (players.len(), name) {
            (1, Some(name)) => Text::translatable("commands.give.success.single")
                .arg(count)
                .arg(given.display_name())
                .arg(name),
            (players, _) => Text::translatable("commands.give.success.multiple")
                .arg(count)
                .arg(given.display_name())
                .arg(i32::try_from(players).unwrap_or(i32::MAX)),
        };
        self.succeed(
            source,
            message,
            true,
            super::admin::count(players.len()),
            output,
        );
    }

    fn give_stack(&mut self, id: i32, given: &Given, size: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let infinite = playing.player.abilities.instabuild;
        let selected = playing.player.selected_slot.into();
        let at = playing.player.position;
        let inventory = playing.player.inventory_mut();
        let mut stack = given.stack(size);
        inventory.adopt(&mut stack);
        let changed = inventory.add(&mut stack, selected, infinite);
        let taken = changed.is_some() && stack.count == 0;
        for slot in changed.into_iter().flatten() {
            let slots = &playing.player.inventory_mut().slots;
            let out = &mut playing.out;
            playing.body.equipment.send_changed(slot, &slots[slot], out);
        }
        if !taken {
            return self.drop_given(id, stack);
        }
        self.show_given(id, given.stack(1));
        let random = &mut self.entities.random;
        let spread = random.next_float() - random.next_float();
        let pitch = (spread * 0.7 + 1.0) * 2.0;
        let pickup = i32::from(SoundEvent::ENTITY_ITEM_PICKUP.id());
        self.play_sound(None, at, pickup, PLAYERS_SOURCE, 0.2, pitch);
    }
}

#[cfg(test)]
mod tests {
    use blazerod_nbt::write_network;

    use super::*;

    /// What vanilla's `ComponentSerialization` writes for the same names, called by a Java
    /// program outside the repository.
    #[test]
    fn the_item_shown_is_written_as_vanilla_writes_it() {
        let stick = "0a090004776974680a0000000109000565787472610a000000010800097472616e736c61746500146974656d2e6d696e6563726166742e737469636b0008000474657874000000080005636f6c6f72000577686974650a000b686f7665725f6576656e74080006616374696f6e000973686f775f6974656d0800026964000f6d696e6563726166743a737469636b000800097472616e736c6174650014636861742e7371756172655f627261636b65747300";
        let sword = "0a090004776974680a0000000109000565787472610a000000010800097472616e736c617465001c6974656d2e6d696e6563726166742e6469616d6f6e645f73776f72640008000474657874000000080005636f6c6f72000577686974650a000b686f7665725f6576656e740a000a636f6d706f6e656e74730a0015216d696e6563726166743a6d61785f64616d616765000a0011216d696e6563726166743a64616d6167650000080006616374696f6e000973686f775f6974656d080002696400176d696e6563726166743a6469616d6f6e645f73776f7264000800097472616e736c6174650014636861742e7371756172655f627261636b65747300";
        for (name, removed, expected) in [
            ("minecraft:stick", vec![], stick),
            (
                "minecraft:diamond_sword",
                vec![DataComponentType::DAMAGE, DataComponentType::MAX_DAMAGE],
                sword,
            ),
        ] {
            let item = Item::from_name(name).unwrap();
            let added = Vec::new();
            let given = Given::new(&ItemInput {
                item,
                added,
                removed,
            });
            let mut bytes = Vec::new();
            write_network(Some(&given.display_name().to_nbt()), &mut bytes).unwrap();
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(hex, expected, "{name}");
        }
    }

    /// `give_values.tsv` holds what vanilla answers of `ItemInput.createItemStack(1)`,
    /// called by a Java program outside the repository: the line, then `ok`, the maximum
    /// stack size and `getDisplayName` as SNBT, or `err` and the error.
    #[test]
    fn a_stack_with_components_is_given_as_vanilla_gives_it() {
        let mut cases = 0;
        for row in include_str!("give_values.tsv").lines() {
            let (line, expected) = row.split_once('\t').unwrap();
            let units: Vec<u16> = line.encode_utf16().collect();
            cases += 1;
            let input = match crate::command::parse_item(&units) {
                Ok(input) => input,
                // The parser's errors have their own test.
                Err(_) => {
                    assert!(expected.contains("component.repeated"), "{row}");
                    continue;
                }
            };
            let given = Given::new(&input);
            let answer = match given.refusal() {
                Some(refusal) => format!("err\t-1\targuments.item.malformed\t{refusal}"),
                None => {
                    let shown = snbt::to_string(&given.display_name().to_nbt());
                    format!("ok\t{}\t{shown}", given.max_stack_size())
                }
            };
            assert_eq!(answer, expected, "{row}");
        }
        assert_eq!(cases, 70);
    }
}
