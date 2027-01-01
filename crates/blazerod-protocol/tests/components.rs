//! Every component of the registry is sent, or is named here as one which is not yet: none is
//! dropped without somebody knowing.

use blazerod_data::DataComponentType;
use blazerod_protocol::play::item::Component;

/// What a client is not told of yet. Vanilla sends every component which an item can have.
const NOT_YET: &[&str] = &[
    "minecraft:can_place_on",
    "minecraft:can_break",
    "minecraft:attribute_modifiers",
    "minecraft:creative_slot_lock",
    "minecraft:use_remainder",
    "minecraft:additional_trade_cost",
    "minecraft:block_transformer",
    "minecraft:dispense_behavior",
    "minecraft:map_decorations",
    "minecraft:writable_book_content",
    "minecraft:written_book_content",
    "minecraft:debug_stick_state",
    "minecraft:entity_data",
    "minecraft:bucket_entity_data",
    "minecraft:instrument",
    "minecraft:provides_trim_material",
    "minecraft:jukebox_playable",
    "minecraft:recipes",
    "minecraft:lodestone_tracker",
    "minecraft:profile",
    "minecraft:block_state",
    "minecraft:bees",
    "minecraft:sulfur_cube_content",
    "minecraft:lock",
    "minecraft:container_loot",
    "minecraft:compostable",
    "minecraft:cooking_fuel",
    "minecraft:brewing_fuel",
    "minecraft:painting/variant",
    "minecraft:sign_text_front",
    "minecraft:sign_text_back",
];

#[test]
fn every_component_is_sent_or_named_as_missing() {
    let all = (0..).map_while(DataComponentType::from_id);
    let missing: Vec<&str> = all
        .filter(|&kind| !Component::readable(kind))
        .map(|kind| kind.name())
        .collect();
    assert_eq!(missing, NOT_YET);
}
