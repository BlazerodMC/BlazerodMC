//! What a creature holds and wears: what a new one is given (`populateDefaultEquipmentSlots`
//! and `populateDefaultEquipmentEnchantments`), and what it leaves when it dies
//! (`dropCustomDeathLoot`).

use std::sync::LazyLock;

use blazerod_data::Item;
use blazerod_data::synced::TAGS;
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Mob;
use crate::enchantment::{self, Selectable};
use crate::inventory::{Slot, Stack, read_slot};

/// The slots in the order vanilla goes through them (`EquipmentSlot.VALUES`).
const SLOTS: [&str; 8] = [
    "mainhand", "offhand", "feet", "legs", "chest", "head", "body", "saddle",
];
/// `DropChances.DEFAULT_EQUIPMENT_DROP_CHANCE`.
const USUAL: f32 = 0.085;
/// The pieces of armour of each kind, from the head down.
const ARMOR: [[Item; 4]; 6] = [
    [
        Item::LEATHER_HELMET,
        Item::LEATHER_CHESTPLATE,
        Item::LEATHER_LEGGINGS,
        Item::LEATHER_BOOTS,
    ],
    [
        Item::COPPER_HELMET,
        Item::COPPER_CHESTPLATE,
        Item::COPPER_LEGGINGS,
        Item::COPPER_BOOTS,
    ],
    [
        Item::GOLDEN_HELMET,
        Item::GOLDEN_CHESTPLATE,
        Item::GOLDEN_LEGGINGS,
        Item::GOLDEN_BOOTS,
    ],
    [
        Item::CHAINMAIL_HELMET,
        Item::CHAINMAIL_CHESTPLATE,
        Item::CHAINMAIL_LEGGINGS,
        Item::CHAINMAIL_BOOTS,
    ],
    [
        Item::IRON_HELMET,
        Item::IRON_CHESTPLATE,
        Item::IRON_LEGGINGS,
        Item::IRON_BOOTS,
    ],
    [
        Item::DIAMOND_HELMET,
        Item::DIAMOND_CHESTPLATE,
        Item::DIAMOND_LEGGINGS,
        Item::DIAMOND_BOOTS,
    ],
];
/// `#on_mob_spawn_equipment`, in the order of the tag.
pub(crate) static SPAWN_ENCHANTMENTS: LazyLock<Vec<&'static Selectable>> = LazyLock::new(|| {
    TAGS.iter()
        .filter(|registry| registry.registry == "minecraft:enchantment")
        .flat_map(|registry| registry.tags)
        .filter(|(name, _)| *name == "minecraft:on_mob_spawn_equipment")
        .flat_map(|(_, ids)| ids.iter().filter_map(|&id| enchantment::selectable(id)))
        .collect()
});

impl Mob {
    fn worn(&self) -> Compound {
        match self.tag("equipment") {
            Some(Tag::Compound(worn)) => worn.clone(),
            _ => Compound::new(),
        }
    }

    /// The stack in the slot `slot`.
    pub(crate) fn equipped(&self, slot: &str) -> Option<Stack> {
        let Some(Tag::Compound(worn)) = self.tag("equipment") else {
            return None;
        };
        match read_slot(worn.get(slot)?) {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        }
    }

    /// Puts one of `item` in the slot `slot`.
    pub(crate) fn equip(&mut self, slot: &'static str, item: Item) {
        let mut stack = Compound::new();
        stack.insert("id", Tag::String(item.name().into()));
        stack.insert("count", Tag::Int(1));
        let mut worn = self.worn();
        worn.insert(slot, Tag::Compound(stack));
        self.set_tag("equipment", Tag::Compound(worn));
    }

    /// `setItemSlot`: the entry of a stack in `slot`, or nothing.
    pub(crate) fn set_equipped(&mut self, slot: &str, entry: Option<Compound>) {
        let mut worn = Compound::new();
        for (key, value) in self.worn().iter() {
            if key.to_string_lossy() != slot {
                worn.insert(key.clone(), value.clone());
            }
        }
        if let Some(entry) = entry {
            worn.insert(slot, Tag::Compound(entry));
        }
        self.set_tag("equipment", Tag::Compound(worn));
    }

    /// `Mob.populateDefaultEquipmentSlots`: now and then armour, more often where it is harder.
    pub(super) fn armor_up(&mut self, random: &mut LegacyRandom, special: f32, hard: bool) {
        if random.next_float() >= 0.15 * special {
            return;
        }
        let mut kind = random.next_int_bounded(3) as usize;
        for _ in 0..3 {
            if random.next_float() < 0.1087 {
                kind += 1;
            }
        }
        let stops = if hard { 0.1 } else { 0.25 };
        for (place, slot) in ["head", "chest", "legs", "feet"].into_iter().enumerate() {
            if place > 0 && random.next_float() < stops {
                break;
            }
            if self.equipped(slot).is_none() {
                self.equip(slot, ARMOR[kind.min(5)][place]);
            }
        }
    }

    /// `populateDefaultEquipmentEnchantments`: what it holds, then each piece it wears.
    pub(super) fn enchant_equipment(&mut self, random: &mut LegacyRandom, special: f32) {
        for (slot, chance) in [
            ("mainhand", 0.25),
            ("feet", 0.5),
            ("legs", 0.5),
            ("chest", 0.5),
            ("head", 0.5),
        ] {
            let Some(stack) = self.equipped(slot) else {
                continue;
            };
            if random.next_float() >= chance * special {
                continue;
            }
            // `mob_spawn_equipment`: by a cost of 5, and up to 17 more where it is harder.
            let cost = 5 + random.next_int_bounded((special * 17.0) as i32 + 1);
            let item = stack.kind.item;
            let Some(enchantability) = item.defaults().enchantability else {
                continue;
            };
            let drawn =
                enchantment::select(random, item, enchantability, cost, &SPAWN_ENCHANTMENTS);
            if drawn.is_empty() {
                continue;
            }
            let mut levels = Compound::new();
            for (one, level) in drawn {
                levels.insert(one.name, Tag::Int(level));
            }
            let mut components = Compound::new();
            components.insert("minecraft:enchantments", Tag::Compound(levels));
            let mut entry = stack.entry();
            entry.insert("components", Tag::Compound(components));
            let mut worn = self.worn();
            worn.insert(slot, Tag::Compound(entry));
            self.set_tag("equipment", Tag::Compound(worn));
        }
    }

    /// The chance that what is in `slot` drops, as `drop_chances` says.
    fn drop_chance(&self, slot: &str) -> f32 {
        let said = match self.tag("drop_chances") {
            Some(Tag::Compound(chances)) => chances.get(slot).and_then(Tag::as_double),
            _ => None,
        };
        said.map_or(USUAL, |chance| chance as f32)
    }

    /// `Mob.getBaseExperienceReward`: one to three more for each piece still worn which is
    /// not one it keeps for good.
    pub(crate) fn worn_experience(&mut self) -> i32 {
        let mut points = 0;
        // Not the saddle (`EquipmentSlot.canIncreaseExperience`).
        for slot in SLOTS.into_iter().filter(|&slot| slot != "saddle") {
            if self.equipped(slot).is_some() && self.drop_chance(slot) <= 1.0 {
                points += 1 + self.ai.random.next_int_bounded(3);
            }
        }
        points
    }

    /// `dropCustomDeathLoot`: takes off what falls from the body of one which died, by a
    /// player's doing or not, with `looting` levels in that player's hand.
    pub(crate) fn fallen_equipment(&mut self, by_player: bool, looting: i32) -> Vec<Stack> {
        let mut fallen = Vec::new();
        for slot in SLOTS {
            let mut chance = self.drop_chance(slot);
            if chance == 0.0 {
                continue;
            }
            // `isPreserved`: what was picked up or given to stay whole.
            let preserved = chance > 1.0;
            if looting > 0 {
                chance += 0.01 * looting as f32;
            }
            let Some(stack) = self.equipped(slot) else {
                continue;
            };
            let vanishes = crate::tool::enchantments(Some(&stack))
                .iter()
                .any(|(name, _)| *name == "minecraft:vanishing_curse");
            if vanishes || !(by_player || preserved) || self.ai.random.next_float() >= chance {
                continue;
            }
            let most = i32::from(stack.kind.item.defaults().max_damage);
            let components = stack.entry();
            let unbreakable = matches!(components.get("components"),
                Some(Tag::Compound(set)) if set.get("minecraft:unbreakable").is_some());
            fallen.push(if preserved || most == 0 || unbreakable {
                stack
            } else {
                let random = &mut self.ai.random;
                let spread = random.next_int_bounded((most - 3).max(1));
                let left = random.next_int_bounded(1 + spread);
                worn_down(&stack, most - left)
            });
            let mut worn = self.worn();
            let mut kept = Compound::new();
            for (name, value) in worn.iter() {
                if name.as_bytes() != slot.as_bytes() {
                    kept.insert(name.clone(), value.clone());
                }
            }
            worn = kept;
            self.set_tag("equipment", Tag::Compound(worn));
        }
        fallen
    }
}

/// `stack` with `damage` points of wear.
fn worn_down(stack: &Stack, damage: i32) -> Stack {
    let mut entry = stack.entry();
    let mut components = match entry.get("components") {
        Some(Tag::Compound(components)) => components.clone(),
        _ => Compound::new(),
    };
    components.insert("minecraft:damage", Tag::Int(damage));
    entry.insert("components", Tag::Compound(components));
    match read_slot(&Tag::Compound(entry)) {
        Slot::Stack(worn) => worn,
        _ => stack.clone(),
    }
}
