//! The fields of the player file that reading replaces with their default value, which vanilla
//! reports (`ProblemReporter.ScopedCollector`, problems of `TagValueInput`).
//!
//! Only the fields read here are checked; the inventory is not.

use blazerod_nbt::{Compound, Tag};

use super::{global_pos, identifier, number};

/// Read by `getIntOr`, `getFloatOr`, `getBooleanOr` and `getDoubleOr`.
const NUMBERS: [&str; 12] = [
    "OnGround",
    "fall_distance",
    "current_impulse_context_reset_grace_time",
    "PortalCooldown",
    "Health",
    "SelectedItemSlot",
    "foodLevel",
    "foodSaturationLevel",
    "XpP",
    "XpLevel",
    "XpTotal",
    "Score",
];

/// A list or an array of exactly `length` numbers.
fn numbers(tag: &Tag, length: usize) -> bool {
    match tag {
        Tag::List(list) => list.len() == length && list.iter().all(|t| number(t).is_some()),
        Tag::ByteArray(a) => a.len() == length,
        Tag::IntArray(a) => a.len() == length,
        Tag::LongArray(a) => a.len() == length,
        _ => false,
    }
}

/// `Abilities.Packed.CODEC`: a compound whose known fields are numbers.
fn abilities(tag: &Tag) -> bool {
    let Tag::Compound(saved) = tag else {
        return false;
    };
    [
        "invulnerable",
        "flying",
        "mayfly",
        "instabuild",
        "mayBuild",
        "flySpeed",
        "walkSpeed",
    ]
    .iter()
    .all(|key| saved.get(key).is_none_or(|t| number(t).is_some()))
}

fn valid(key: &str, tag: &Tag) -> bool {
    match key {
        "Pos" | "Motion" | "current_explosion_impact_pos" => numbers(tag, 3),
        "Rotation" => numbers(tag, 2),
        "Dimension" => identifier(tag).is_some(),
        "abilities" => abilities(tag),
        "LastDeathLocation" => global_pos(tag).is_some(),
        "attributes" => {
            matches!(tag, Tag::List(list) if list.iter().all(|t| matches!(t, Tag::Compound(_))))
        }
        _ => number(tag).is_some(),
    }
}

/// The present and invalid fields, in a fixed order.
pub(super) fn fields(file: &Compound) -> Vec<&'static str> {
    [
        "Pos",
        "Motion",
        "current_explosion_impact_pos",
        "Rotation",
        "Dimension",
        "playerGameType",
        "previousPlayerGameType",
        "abilities",
        "attributes",
        "LastDeathLocation",
    ]
    .into_iter()
    .chain(NUMBERS)
    .filter(|key| file.get(key).is_some_and(|tag| !valid(key, tag)))
    .collect()
}
