//! The components of a player file reach the client through the inventory menu.

use blazerod_data::DataComponentType;
use blazerod_game::inventory::Inventory;
use blazerod_nbt::{Compound, JavaString, Tag};

fn text(value: &str) -> Tag {
    Tag::String(JavaString::from_units(value.encode_utf16()))
}

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

#[test]
fn a_described_component_of_a_saved_stack_is_sent_and_a_refused_one_is_left_out() {
    let components = compound([
        ("minecraft:rarity", text("epic")),
        (
            "food",
            Tag::Compound(compound([("nutrition", Tag::Int(-1))])),
        ),
    ]);
    let stack = compound([
        ("Slot", Tag::Byte(0)),
        ("id", text("minecraft:stone")),
        ("components", Tag::Compound(components)),
    ]);
    let file = compound([("Inventory", Tag::List(vec![Tag::Compound(stack)]))]);

    let menu = Inventory::read(&file).menu();
    // Menu slot 36 is the first slot of the hotbar.
    let kinds: Vec<_> = menu[36].added.iter().map(|added| added.kind()).collect();
    assert_eq!(kinds, [DataComponentType::RARITY]);
}
