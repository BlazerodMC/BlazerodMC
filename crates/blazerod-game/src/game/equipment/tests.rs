//! What the `Game` tests reach poorly: the menu counter and the size of a slot.

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::item::Component;
use blazerod_protocol::{Identifier, MAX_FRAME_LENGTH};

use super::*;

#[test]
fn the_state_id_of_the_menu_wraps_at_32768() {
    let mut equipment = Equipment::new(&Inventory::read(&Compound::new()), 0);
    let mut ids = Vec::new();
    // Two slots per resend, starting from state 1.
    for _ in 0..16_385 {
        let mut out = Vec::new();
        equipment.resend(0);
        equipment.resend(OFF);
        equipment.sync_menu(|| Inventory::read(&Compound::new()), &mut out);
        for packet in out {
            let Out::Packet(body) = packet else {
                panic!("not a packet");
            };
            let Ok(Clientbound::ContainerSetSlot(slot)) = Clientbound::decode(&body) else {
                panic!("not a slot");
            };
            ids.push(slot.state_id.0);
        }
    }
    assert_eq!(ids[32_764..32_768], [32_766, 32_767, 0, 1]);
}

#[test]
fn a_slot_too_large_for_a_frame_loses_its_components() {
    let mut data = Compound::new();
    data.insert("a", Tag::ByteArray(vec![1; 1_500_000]));
    let mut nbt = Vec::new();
    blazerod_nbt::write_network(Some(&Tag::Compound(data)), &mut nbt).unwrap();
    let mut stack = ItemStack::new(Item::from_name("minecraft:stone").unwrap(), 1);
    stack.added = vec![Component::CustomData(nbt); 2];
    let Out::Packet(body) = set_slot(0, 2, 36, &stack).unwrap() else {
        panic!("not a packet");
    };
    assert!(body.len() < MAX_FRAME_LENGTH, "{}", body.len());
}

#[test]
fn an_ordinary_stack_is_shared_with_others() {
    let mut stack = ItemStack::new(Item::from_name("minecraft:stone").unwrap(), 1);
    stack.added = vec![Component::Damage(VarInt(3))];
    let stack = Arc::new(stack);
    assert!(Arc::ptr_eq(&stack, &for_others(&stack)));
}

#[test]
fn the_components_kept_fit_together_and_custom_data_goes_first() {
    let model = Component::ItemModel(Identifier::parse(&"a".repeat(5_000)).unwrap());
    let mut stack = ItemStack::new(Item::from_name("minecraft:stone").unwrap(), 1);
    // Smaller than the model, but not seen: it is the one left out.
    let mut data = Compound::new();
    data.insert("a", Tag::ByteArray(vec![1; 4_000]));
    let mut nbt = Vec::new();
    blazerod_nbt::write_network(Some(&Tag::Compound(data)), &mut nbt).unwrap();
    let data = Component::CustomData(nbt);
    // Alone it fits.
    stack.added = vec![data.clone()];
    assert_eq!(for_others(&Arc::new(stack.clone())).added, stack.added);
    stack.added = vec![data, model.clone()];
    assert_eq!(for_others(&Arc::new(stack)).added, [model]);
}

#[test]
fn large_described_components_are_left_out_and_enchantments_stay() {
    let text = |value: &str| Tag::String(value.into());
    let compound = |key: &str, value: Tag| {
        let mut compound = Compound::new();
        compound.insert(key, value);
        Tag::Compound(compound)
    };
    let Tag::Compound(mut rule) = compound("blocks", text("minecraft:stone")) else {
        unreachable!()
    };
    rule.insert("speed", Tag::Float(2.0));
    // As many as are read (`inventory::bounds`), and past `SHOWN_LIMIT` once encoded.
    let rules = Tag::List(vec![Tag::Compound(rule); 2_000]);
    let strings = Tag::List(vec![text(&"a".repeat(9_000))]);
    let mut components = Compound::new();
    components.insert("tool", compound("rules", rules));
    components.insert("custom_model_data", compound("strings", strings));
    components.insert(
        "enchantments",
        compound("minecraft:unbreaking", Tag::Int(3)),
    );
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(0));
    entry.insert("id", text("minecraft:stone"));
    entry.insert("components", Tag::Compound(components));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));

    let equipment = Equipment::new(&Inventory::read(&file), 0);
    assert_eq!(equipment.hands[0].added.len(), 3);
    let shown = equipment.worn(0)[0].clone();
    let kinds: Vec<_> = shown.added.iter().map(Component::kind).collect();
    assert_eq!(kinds, [DataComponentType::ENCHANTMENTS]);
}
