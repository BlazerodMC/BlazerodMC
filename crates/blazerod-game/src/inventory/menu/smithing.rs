//! The window of a smithing table (`SmithingMenu`, `ItemCombinerMenu`): the template, the base,
//! the addition, the result, the storage and the hotbar.

use std::sync::{Arc, Weak};

use blazerod_data::recipes::{SMITHING, SmithingOutput, SmithingRecipe};
use blazerod_data::{DataComponentType, Item, synced};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::{Identifier, List, VarInt};

use super::super::stack::Kind;
use super::crafting::{GRIDS, SMITHY};
use super::{Bench, Inventory, Slot, Stack};
use crate::crafting::stack;

/// Its slots: the three inputs in the order of [`SmithingRecipe`], the result, then the storage
/// and the hotbar.
pub(super) const RESULT: usize = 3;
pub(super) const STORAGE: usize = 4;
pub(super) const HOTBAR: usize = 31;
pub(super) const SLOTS: usize = 40;

/// The `recipe_property_set` of each input.
const SETS: [&str; 3] = [
    "minecraft:smithing_template",
    "minecraft:smithing_base",
    "minecraft:smithing_addition",
];

/// The last result built and what it came from: the same stacks give it again without copying
/// the components of the base.
#[derive(Debug, Clone, Default)]
pub(in crate::inventory) struct Smithed(Option<Built>);

#[derive(Debug, Clone)]
struct Built {
    template: Item,
    base: Weak<Kind>,
    addition: Weak<Kind>,
    result: Arc<Kind>,
}

/// A cache does not count in the equality of two inventories.
impl PartialEq for Smithed {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(super) fn index(menu: usize) -> Option<usize> {
    match menu {
        0..RESULT => Some(GRIDS[SMITHY].cells.start + menu),
        RESULT => Some(GRIDS[SMITHY].result),
        STORAGE..HOTBAR => Some(menu - STORAGE + 9),
        HOTBAR..SLOTS => Some(menu - HOTBAR),
        _ => None,
    }
}

fn ingredients(recipe: &SmithingRecipe) -> [&'static [Item]; 3] {
    [recipe.template, recipe.base, recipe.addition]
}

/// Whether input `place` takes `item`: some recipe has it there.
pub(super) fn takes(place: usize, item: Item) -> bool {
    let has = |recipe| ingredients(recipe)[place].binary_search(&item).is_ok();
    SMITHING.iter().any(has)
}

/// The sets of accepted items, as the client gets them on entry.
pub(crate) fn property_sets() -> List<(Identifier, List<VarInt>)> {
    let sets = SETS.iter().enumerate().filter_map(|(place, name)| {
        let items = SMITHING.iter().flat_map(|r| ingredients(r)[place]);
        let mut ids: Vec<i32> = items.map(|item| item.id().into()).collect();
        ids.sort_unstable();
        ids.dedup();
        let ids = List(ids.into_iter().map(VarInt).collect());
        Some((Identifier::parse(name).ok()?, ids))
    });
    List(sets.collect())
}

/// The id of a `trim_material` a tag names.
fn material_id(name: &str) -> Option<String> {
    let id = Identifier::parse(name).ok()?;
    let known = synced::TRIM_MATERIAL.registry.id(id.as_str()).is_some();
    known.then(|| id.as_str().to_owned())
}

/// The `provides_trim_material` of a stack: its own, else its item's. An inline material is not
/// understood.
fn material(stack: &Stack) -> Option<String> {
    if let Some(patch) = stack.patch("provides_trim_material") {
        return match patch? {
            Tag::String(name) => material_id(&name.to_string_lossy()),
            _ => None,
        };
    }
    let mut plain = stack.kind.item.defaults().plain.iter();
    let (_, snbt) = plain.find(|(kind, _)| *kind == DataComponentType::PROVIDES_TRIM_MATERIAL)?;
    material_id(snbt.trim_matches(['"', '\'']))
}

/// The material and the pattern of the `trim` the stack has.
fn trim_of(stack: &Stack) -> Option<[String; 2]> {
    let Some(Tag::Compound(trim)) = stack.component("trim") else {
        return None;
    };
    let name = |key| Some(Identifier::from_nbt(trim.get(key)?)?.as_str().to_owned());
    Some([name("material")?, name("pattern")?])
}

/// `SmithingTrimRecipe.applyTrim`: `None` without a material, or if the base already has this
/// trim.
fn trimmed(base: &Stack, addition: &Stack, pattern: &str) -> Option<Stack> {
    let material = material(addition)?;
    let new = [material, pattern.to_owned()];
    if trim_of(base).as_ref() == Some(&new) {
        return None;
    }
    let mut trim = Compound::new();
    for (key, value) in ["material", "pattern"].into_iter().zip(&new) {
        trim.insert(key, Tag::String(value.as_str().into()));
    }
    Some(
        base.with_component("trim", Some(Tag::Compound(trim)))
            .with_count(1),
    )
}

impl Inventory {
    fn inputs(&self) -> Option<[&Stack; 3]> {
        let at = GRIDS[SMITHY].cells.start;
        match &self.slots[at..at + 3] {
            [
                Slot::Stack(template),
                Slot::Stack(base),
                Slot::Stack(addition),
            ] => Some([template, base, addition]),
            _ => None,
        }
    }

    /// `canMoveIntoInputSlots`: an empty input takes `item`.
    pub(super) fn wants_input(&self, item: Item) -> bool {
        let inputs = GRIDS[SMITHY].cells.clone().enumerate();
        inputs
            .into_iter()
            .any(|(place, slot)| takes(place, item) && self.slots[slot] == Slot::Empty)
    }

    /// `createResult`: the first recipe which takes the three inputs.
    pub(super) fn refresh_smithing(&mut self) {
        let open = matches!(self.bench, Some(Bench::Smithing { .. }));
        let found = self.inputs().filter(|_| open).and_then(|inputs| {
            let recipe = SMITHING.iter().find(|recipe| {
                let takes = ingredients(recipe).into_iter().zip(inputs);
                takes
                    .into_iter()
                    .all(|(accepted, stack)| accepted.binary_search(&stack.kind.item).is_ok())
            })?;
            Some((recipe.output, inputs.map(Clone::clone)))
        });
        let result = found.and_then(|(output, [template, base, addition])| {
            if let Some(built) = &self.smithed.0
                && built.template == template.kind.item
                && std::ptr::eq(built.base.as_ptr(), Arc::as_ptr(&base.kind))
                && std::ptr::eq(built.addition.as_ptr(), Arc::as_ptr(&addition.kind))
            {
                let count = match output {
                    SmithingOutput::Transform { count, .. } => count.into(),
                    SmithingOutput::Trim { .. } => 1,
                };
                let kind = built.result.clone();
                return Some(Stack { count, kind });
            }
            let mut result = match output {
                // `createWithOriginalComponents`.
                SmithingOutput::Transform { item, count } => {
                    let components = base.kind.raw.get("components");
                    stack(item, count.into(), components)
                }
                SmithingOutput::Trim { pattern } => trimmed(&base, &addition, pattern)?,
            };
            self.built += base.kind.weight;
            result.kind.charge_as(&base.kind);
            if result.kind.max > 1 {
                self.adopt(&mut result);
            }
            self.smithed.0 = Some(Built {
                template: template.kind.item,
                base: Arc::downgrade(&base.kind),
                addition: Arc::downgrade(&addition.kind),
                result: result.kind.clone(),
            });
            Some(result)
        });
        self.set(GRIDS[SMITHY].result, result);
    }

    /// `onTake` of the result: one item of each input is used up.
    pub(super) fn smith(&mut self) {
        for slot in GRIDS[SMITHY].cells.clone() {
            self.add_count(slot, -1);
        }
        if let Some(Bench::Smithing { taken }) = &mut self.bench {
            *taken = taken.saturating_add(1);
        }
        self.refresh_smithing();
    }

    /// The data slot: 1 if the three inputs are there and no recipe makes anything of them.
    pub(super) fn smithing_error(&self) -> bool {
        self.inputs().is_some() && self.slots[GRIDS[SMITHY].result] == Slot::Empty
    }

    /// How many results were taken since the last call.
    pub(crate) fn take_smithed(&mut self) -> u8 {
        match &mut self.bench {
            Some(Bench::Smithing { taken }) => std::mem::take(taken),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use blazerod_protocol::Encode;

    use super::*;
    use crate::inventory::wire;

    fn fnv(lines: &[String]) -> u64 {
        let bytes = lines.iter().flat_map(|line| line.bytes().chain(*b"\n"));
        bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        })
    }

    fn items() -> impl Iterator<Item = Item> {
        (0..u16::MAX).map_while(Item::from_id)
    }

    /// The three sets as vanilla's `RecipeManager` answers them over every item: their size and
    /// the digest of their ids.
    #[test]
    fn the_sets_of_accepted_items_are_vanillas() {
        let sets: Vec<(String, usize, u64)> = property_sets()
            .0
            .into_iter()
            .map(|(name, ids)| {
                let ids: Vec<String> = ids.0.iter().map(|id| id.0.to_string()).collect();
                (name.as_str().to_owned(), ids.len(), fnv(&ids))
            })
            .collect();
        let expected = [
            ("minecraft:smithing_template", 19, 0x6d6a_6fe0_8cbb_18a2),
            ("minecraft:smithing_base", 37, 0xa718_de9d_93ee_a44f),
            ("minecraft:smithing_addition", 11, 0xce1e_7304_166b_4361),
        ];
        assert_eq!(
            sets,
            expected.map(|(name, size, hash)| (name.to_owned(), size, hash))
        );
    }

    /// Every upgrade, and every trim of an iron chestplate, of bases worn by 3: the bytes of
    /// what vanilla's recipes assemble from the same stacks.
    #[test]
    fn every_result_is_what_vanilla_assembles() {
        let chestplate = Item::from_name("minecraft:iron_chestplate").unwrap();
        let mut inventory = Inventory::read(&Compound::new());
        inventory.open_bench(0, Bench::Smithing { taken: 0 });
        let cells = GRIDS[SMITHY].cells.start;
        let mut lines = Vec::new();
        let of = |place| items().filter(move |&item| takes(place, item));
        for template in of(0) {
            for base in of(1) {
                for addition in of(2) {
                    let mut worn = Stack::plain(base, 1);
                    if worn.durability().is_some() {
                        worn = worn.damaged(3);
                    }
                    let inputs = [Stack::plain(template, 1), worn, Stack::plain(addition, 1)];
                    for (place, stack) in inputs.into_iter().enumerate() {
                        inventory.slots[cells + place] = Slot::Stack(stack);
                    }
                    inventory.refresh_smithing();
                    let result = &inventory.slots[GRIDS[SMITHY].result];
                    let trim = matches!(result, Slot::Stack(made) if made.kind.item == base);
                    if *result == Slot::Empty || trim && base != chestplate {
                        continue;
                    }
                    let mut bytes = Vec::new();
                    wire(result).encode(&mut bytes).unwrap();
                    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
                    let ids = [template, base, addition].map(Item::id);
                    lines.push(format!("{} {} {} {hex}", ids[0], ids[1], ids[2]));
                }
            }
        }
        assert_eq!((lines.len(), fnv(&lines)), (210, 0x487a_00d1_993e_2ade));
    }

    /// `applyTrim` on a stack which sets or removes its own material, and on a base which
    /// already has another trim.
    #[test]
    fn the_addition_says_its_own_material() {
        let item = |name| Stack::plain(Item::from_name(name).unwrap(), 1);
        let ingot = item("minecraft:iron_ingot");
        let gilded = ingot.with_component(
            "provides_trim_material",
            Some(Tag::String("minecraft:gold".into())),
        );
        let mut raw = Compound::new();
        raw.insert("id", Tag::String("minecraft:iron_ingot".into()));
        let mut removed = Compound::new();
        removed.insert(
            "!minecraft:provides_trim_material",
            Tag::Compound(Compound::new()),
        );
        raw.insert("components", Tag::Compound(removed));
        let bare = Stack::new(ingot.kind.item, 1, raw);

        let chestplate = item("minecraft:iron_chestplate");
        let coast = "minecraft:coast";
        assert!(trimmed(&chestplate, &bare, coast).is_none());
        let iron = trimmed(&chestplate, &ingot, coast).unwrap();
        let gold = trimmed(&iron, &gilded, coast).unwrap();
        let trim = |stack: &Stack| trim_of(stack).unwrap();
        assert_eq!(trim(&iron), ["minecraft:iron", coast]);
        assert_eq!(trim(&gold), ["minecraft:gold", coast]);
        assert!(trimmed(&gold, &gilded, coast).is_none());
    }
}
