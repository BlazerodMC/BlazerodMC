use blazerod_data::Item;

use super::*;

fn compound(entries: &[(&str, Tag)]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(*key, value.clone());
    }
    compound
}

fn tag(entries: &[(&str, Tag)]) -> Tag {
    Tag::Compound(compound(entries))
}

fn text(text: &str) -> Tag {
    Tag::String(text.into())
}

fn item(id: &str) -> Tag {
    tag(&[("id", text(id))])
}

fn entry(slot: i8, id: &str) -> Tag {
    tag(&[("Slot", Tag::Byte(slot)), ("id", text(id))])
}

fn slotted(slot: i32, id: &str) -> Tag {
    tag(&[("slot", Tag::Int(slot)), ("item", item(id))])
}

#[test]
fn barrels_and_chests_have_a_block_entity_of_their_own() {
    let of = |name| kind(Block::from_name(name).unwrap()).map(BlockEntityType::name);
    assert_eq!(of("minecraft:barrel"), Some("minecraft:barrel"));
    assert_eq!(of("minecraft:chest"), Some("minecraft:chest"));
    assert_eq!(
        of("minecraft:trapped_chest"),
        Some("minecraft:trapped_chest")
    );
    assert_eq!(of("minecraft:copper_chest"), Some("minecraft:chest"));
    assert_eq!(
        of("minecraft:waxed_oxidized_copper_chest"),
        Some("minecraft:chest")
    );
    assert_eq!(of("minecraft:ender_chest"), None);
    assert_eq!(of("minecraft:shulker_box"), Some("minecraft:shulker_box"));
    assert_eq!(
        of("minecraft:red_shulker_box"),
        Some("minecraft:shulker_box")
    );
}

#[test]
fn writing_keeps_what_cannot_be_read_and_the_other_fields() {
    let odd = tag(&[("Slot", Tag::Byte(3)), ("id", text("mod:thing"))]);
    let mut entity = compound(&[
        ("mod:field", Tag::Int(7)),
        (
            "Items",
            Tag::List(vec![entry(1, "minecraft:dirt"), odd.clone()]),
        ),
    ]);
    let mut slots = read(Block::BARREL, &entity).unwrap();
    assert_eq!(slots.len(), SLOTS);
    assert!(matches!(slots[3], Slot::Unreadable(_)));
    slots.swap(1, 26);
    write(&mut entity, &slots);
    assert_eq!(entity.get("mod:field"), Some(&Tag::Int(7)));
    let moved = tag(&[
        ("Slot", Tag::Byte(26)),
        ("id", text("minecraft:dirt")),
        ("count", Tag::Int(1)),
    ]);
    assert_eq!(entity.get("Items"), Some(&Tag::List(vec![odd, moved])));
    assert_eq!(read(Block::BARREL, &entity).unwrap(), slots);
}

#[test]
fn a_loot_table_not_rolled_leaves_nothing_to_read() {
    let entity = compound(&[("LootTable", text("minecraft:chests/simple_dungeon"))]);
    assert!(read(Block::CHEST, &entity).is_none());
}

#[test]
fn the_components_of_a_stack_become_the_fields_of_the_entry() {
    let name = text("Mine");
    let holds = Tag::List(vec![
        slotted(2, "minecraft:dirt"),
        slotted(27, "minecraft:stick"),
        slotted(2, "minecraft:stone"),
    ]);
    let components = compound(&[
        ("custom_name", name.clone()),
        ("minecraft:lock", tag(&[])),
        ("minecraft:container", holds),
        ("!minecraft:lore", tag(&[])),
        ("minecraft:custom_data", tag(&[("a", Tag::Int(1))])),
    ]);
    let fields = from_components(Block::CHEST, &components).unwrap();
    assert_eq!(fields.get("CustomName"), Some(&name));
    assert_eq!(fields.get("lock"), Some(&tag(&[])));
    // The last of a slot, and nothing past the container.
    let stone = tag(&[("Slot", Tag::Byte(2)), ("id", text("minecraft:stone"))]);
    assert_eq!(fields.get("Items"), Some(&Tag::List(vec![stone])));
    let others = tag(&[("minecraft:custom_data", tag(&[("a", Tag::Int(1))]))]);
    assert_eq!(fields.get("components"), Some(&others));
    assert_eq!(fields.len(), 4);
    let read = read(Block::CHEST, &fields).unwrap();
    assert!(matches!(&read[2], Slot::Stack(stack) if stack.kind.item == Item::STONE));
}

#[test]
fn a_loot_table_component_keeps_its_seed() {
    let table = text("minecraft:chests/simple_dungeon");
    for (seed, kept) in [(Tag::Long(5), Some(Tag::Long(5))), (Tag::Long(0), None)] {
        let loot = tag(&[("loot_table", table.clone()), ("seed", seed)]);
        let fields = from_components(Block::CHEST, &compound(&[("container_loot", loot)])).unwrap();
        assert_eq!(fields.get("LootTable"), Some(&table));
        assert_eq!(fields.get("LootTableSeed"), kept.as_ref());
    }
}

#[test]
fn what_would_be_lost_is_not_taken() {
    let many = (0..257).map(|_| slotted(0, "minecraft:dirt")).collect();
    for (name, value) in [
        ("block_entity_data", tag(&[])),
        ("container", Tag::Int(1)),
        ("container", Tag::List(vec![Tag::Int(1)])),
        ("container", Tag::List(vec![slotted(-1, "minecraft:dirt")])),
        ("container", Tag::List(vec![slotted(256, "minecraft:dirt")])),
        ("container", Tag::List(vec![tag(&[("slot", Tag::Int(0))])])),
        ("container", Tag::List(many)),
        ("container_loot", tag(&[("seed", Tag::Long(1))])),
    ] {
        let components = compound(&[(name, value.clone())]);
        assert!(
            from_components(Block::CHEST, &components).is_none(),
            "{name} {value:?}"
        );
    }
}

/// A furnace has no field for `container_loot`: it stays a component of its entry.
#[test]
fn a_furnace_keeps_a_loot_table_as_a_component() {
    let loot = compound(&[(
        "loot_table",
        Tag::String("minecraft:chests/igloo_chest".into()),
    )]);
    let components = compound(&[("container_loot", Tag::Compound(loot.clone()))]);
    let fields = from_components(Block::FURNACE, &components).unwrap();
    assert_eq!(fields.get("LootTable"), None);
    let Some(Tag::Compound(kept)) = fields.get("components") else {
        panic!("no component");
    };
    assert_eq!(kept.get("container_loot"), Some(&Tag::Compound(loot)));
}
