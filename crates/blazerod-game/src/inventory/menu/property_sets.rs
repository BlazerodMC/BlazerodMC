//! The item sets of `update_recipes` (`RecipePropertySet`): what the client needs to know of the
//! recipes to predict a click or a use.

use blazerod_data::Item;
use blazerod_data::recipes::{
    BLASTING, BREWING, CAMPFIRE_COOKING, CookingRecipe, SMELTING, SMITHING, SMOKING,
};
use blazerod_protocol::{Identifier, List, VarInt};

use super::smithing::ingredients;

/// The nine sets of `RecipeManager`, as the client gets them on entry. Their order, and that of
/// their items, means nothing: vanilla's changes from one run to the next.
pub(crate) fn property_sets() -> List<(Identifier, List<VarInt>)> {
    let smithing = |place| {
        SMITHING
            .iter()
            .flat_map(move |r| ingredients(r)[place])
            .copied()
    };
    let cooking =
        |recipes: &'static [CookingRecipe]| recipes.iter().flat_map(|r| r.ingredient).copied();
    let sets = [
        set("minecraft:smithing_template", smithing(0)),
        set("minecraft:smithing_base", smithing(1)),
        set("minecraft:smithing_addition", smithing(2)),
        set("minecraft:furnace_input", cooking(SMELTING)),
        set("minecraft:blast_furnace_input", cooking(BLASTING)),
        set("minecraft:smoker_input", cooking(SMOKING)),
        set("minecraft:campfire_input", cooking(CAMPFIRE_COOKING)),
        // The ingredients of the recipes, without the tag `brewing_potion_inputs`.
        set("minecraft:brewing_input", BREWING.iter().map(|r| r.input)),
        set(
            "minecraft:brewing_reagent",
            BREWING.iter().map(|r| r.reagent),
        ),
    ];
    List(sets.into_iter().flatten().collect())
}

fn set(name: &str, items: impl Iterator<Item = Item>) -> Option<(Identifier, List<VarInt>)> {
    let mut ids: Vec<i32> = items.map(|item| item.id().into()).collect();
    ids.sort_unstable();
    ids.dedup();
    let ids = List(ids.into_iter().map(VarInt).collect());
    Some((Identifier::parse(name).ok()?, ids))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fnv(lines: &[String]) -> u64 {
        let bytes = lines.iter().flat_map(|line| line.bytes().chain(*b"\n"));
        bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        })
    }

    /// Of each set, the size and the digest of its sorted ids in the `update_recipes` which
    /// vanilla 26.4.1 sent to a player who joined a world with its own datapack alone.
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
            ("minecraft:furnace_input", 163, 0xb8a5_27d9_ed1b_81f1),
            ("minecraft:blast_furnace_input", 62, 0x93c5_50fd_35de_2b0c),
            ("minecraft:smoker_input", 9, 0x385e_346b_acb2_d897),
            ("minecraft:campfire_input", 9, 0x385e_346b_acb2_d897),
            ("minecraft:brewing_input", 3, 0xce3a_c7fb_d044_b8d6),
            ("minecraft:brewing_reagent", 22, 0x74dd_0876_b224_81a0),
        ];
        assert_eq!(
            sets,
            expected.map(|(name, size, hash)| (name.to_owned(), size, hash))
        );
    }
}
