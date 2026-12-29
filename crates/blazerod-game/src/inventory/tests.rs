//! `vectors.txt` comes from the classes of vanilla 26.4.1, called by a small Java program without a
//! server. `V <network NBT entry> <network stack>`: `ItemStack.CODEC` then
//! `ItemStack.OPTIONAL_STREAM_CODEC`. `P <body>`: `ClientboundContainerSetContentPacket`, window
//! 0, state 1, a sword in slot 5 and on the cursor, a book in slot 36.

use blazerod_nbt::read_network;
use blazerod_protocol::{Decode, Reader};

use blazerod_protocol::play::item::Component;

use super::*;

mod save;

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn nbt(text: &str) -> Tag {
    read_network(&hex(text), u64::MAX).unwrap().0.unwrap()
}

fn lines(kind: &str) -> impl Iterator<Item = &'static str> {
    include_str!("vectors.txt")
        .lines()
        .filter_map(move |line| line.strip_prefix(kind))
}

/// The order of components comes from a hash table in vanilla: no effect.
fn sorted(mut stack: ItemStack) -> ItemStack {
    stack.added.sort_by_key(Component::kind);
    for component in &mut stack.added {
        if let Component::Enchantments(levels) | Component::StoredEnchantments(levels) = component {
            levels.0.sort_by_key(|level| level.0.0);
        }
    }
    stack.removed.sort();
    stack
}

#[test]
fn stacks_match_vanilla() {
    let mut count = 0;
    for line in lines("V ") {
        let (input, expected) = line.split_once(' ').unwrap();
        let expected = hex(expected);
        let mut reader = Reader::new(&expected);
        let vanilla = ItemStack::decode(&mut reader).unwrap();
        assert_eq!(reader.remaining(), 0, "{line}");
        let mut again = Vec::new();
        vanilla.encode(&mut again).unwrap();
        assert_eq!(again, expected, "{line}");
        let ours = wire(&read_slot(&nbt(input)));
        assert_eq!(sorted(ours), sorted(vanilla), "{:?}", nbt(input));
        count += 1;
    }
    assert_eq!(count, 32);
}

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn entry(slot: Option<i8>, id: &str, count: i32) -> Tag {
    let mut data = compound([("id", Tag::String(id.into())), ("count", Tag::Int(count))]);
    if let Some(slot) = slot {
        data.insert("Slot", Tag::Byte(slot));
    }
    Tag::Compound(data)
}

fn shown(slot: &Slot) -> Option<(&'static str, i32)> {
    match slot {
        Slot::Stack(stack) => Some((stack.kind.item.name(), stack.count)),
        _ => None,
    }
}

#[test]
fn the_container_packet_matches_vanilla() {
    let body = lines("P ").next().unwrap();
    let body = [&[0x13][..], &hex(body)].concat();
    let Ok(Clientbound::ContainerSetContent(vanilla)) = Clientbound::decode(&body) else {
        panic!("not the content");
    };
    let mut again = Vec::new();
    Clientbound::ContainerSetContent(vanilla.clone())
        .encode(&mut again)
        .unwrap();
    assert_eq!(again, body);
    let sword = compound([
        ("id", Tag::String("minecraft:diamond_sword".into())),
        (
            "components",
            Tag::Compound(compound([("minecraft:damage", Tag::Int(17))])),
        ),
    ]);
    let book = compound([
        ("Slot", Tag::Byte(0)),
        ("id", Tag::String("minecraft:enchanted_book".into())),
        (
            "components",
            Tag::Compound(compound([(
                "minecraft:stored_enchantments",
                Tag::Compound(compound([("minecraft:mending", Tag::Int(1))])),
            )])),
        ),
    ]);
    let file = compound([
        ("Inventory", Tag::List(vec![Tag::Compound(book)])),
        (
            "equipment",
            Tag::Compound(compound([("head", Tag::Compound(sword))])),
        ),
    ]);
    assert_eq!(vanilla.items.0, Inventory::read(&file).menu());
}

#[test]
fn every_slot_of_the_file_has_its_place_in_the_menu() {
    // The count of each stack states its `Inventory` slot, plus 1.
    let list = (0..36)
        .map(|slot| entry(Some(slot), "minecraft:stone", i32::from(slot) + 1))
        .collect();
    let worn = EQUIPMENT
        .iter()
        .zip(37..)
        .map(|(&key, count)| (key.to_owned(), entry(None, "minecraft:dirt", count)));
    let mut equipment = compound([("mainhand", entry(None, "minecraft:sand", 1))]);
    for (key, value) in worn {
        equipment.insert(key.as_str(), value);
    }
    let file = compound([
        ("Inventory", Tag::List(list)),
        ("equipment", Tag::Compound(equipment)),
    ]);
    let counts: Vec<i32> = Inventory::read(&file)
        .menu()
        .iter()
        .map(|stack| stack.count)
        .collect();
    let expected: Vec<i32> = [vec![0; 5], vec![40, 39, 38, 37]]
        .into_iter()
        .chain([(10..=36).collect(), (1..=9).collect(), vec![41]])
        .flatten()
        .collect();
    assert_eq!(counts, expected);
}

/// `Inventory.load`: the entries in order, the last readable one of a slot wins.
#[test]
fn entries_out_of_the_slots_are_ignored_and_unknown_items_hold_theirs() {
    let file = compound([(
        "Inventory",
        Tag::List(vec![
            entry(Some(0), "minecraft:stone", 1),
            entry(Some(0), "minecraft:dirt", 2),
            entry(Some(0), "mod:thing", 1),
            entry(Some(1), "mod:thing", 1),
            entry(Some(2), "minecraft:stone", 5),
            entry(Some(2), "mod:thing", 1),
            entry(Some(36), "minecraft:stone", 1),
            entry(Some(-1), "minecraft:stone", 1),
            entry(None, "minecraft:sand", 3),
            Tag::Int(4),
        ]),
    )]);
    let inventory = Inventory::read(&file);
    // Without `Slot`, slot 0.
    assert_eq!(shown(&inventory.slots[0]), Some(("minecraft:sand", 3)));
    assert_eq!(
        inventory.slots[1],
        Slot::Unreadable(Arc::new(entry(Some(1), "mod:thing", 1)))
    );
    assert_eq!(shown(&inventory.slots[2]), Some(("minecraft:stone", 5)));
    assert!(inventory.slots[3..].iter().all(|slot| *slot == Slot::Empty));
}

fn stone(components: Compound) -> Slot {
    read_slot(&Tag::Compound(compound([
        ("id", Tag::String("minecraft:stone".into())),
        ("components", Tag::Compound(components)),
    ])))
}

/// Strings that weigh `bytes` bytes all together.
fn heavy(bytes: usize) -> Compound {
    let text = "a".repeat(1000);
    let list = vec![Tag::String(text.as_str().into()); bytes / 1000];
    compound([("list", Tag::List(list))])
}

fn custom(bytes: usize) -> Slot {
    stone(compound([(
        "minecraft:custom_data",
        Tag::Compound(heavy(bytes)),
    )]))
}

#[test]
fn custom_data_the_client_cannot_read_is_left_out() {
    assert_eq!(wire(&custom(100_000)).added.len(), 1);
    assert!(wire(&custom(1_100_000)).added.is_empty());
}

#[test]
fn a_huge_inventory_is_sent_without_the_largest_components() {
    let mut inventory = Inventory::read(&Compound::new());
    // The file's hotbar occupies menu slots 36 to 44, main storage slots 9 to 35.
    for slot in &mut inventory.slots[..9] {
        *slot = custom(150_000);
    }
    for slot in &mut inventory.slots[9..36] {
        *slot = custom(50_000);
    }
    let Out::Packet(body) = inventory.content().unwrap().0 else {
        panic!("not a packet");
    };
    assert!(body.len() <= MAX_FRAME_LENGTH - 1000, "{}", body.len());
    let Ok(Clientbound::ContainerSetContent(content)) = Clientbound::decode(&body) else {
        panic!("not the content");
    };
    assert_eq!((content.container_id.0, content.state_id.0), (0, 1));
    let stacks = content.items.0;
    assert_eq!(stacks.iter().filter(|stack| stack.count == 1).count(), 36);
    // 2.7 MB in total: enough large stacks removed, and no small one.
    assert!(stacks[9..36].iter().all(|stack| stack.added.len() == 1));
    let kept = stacks[36..45]
        .iter()
        .filter(|stack| !stack.added.is_empty());
    assert!((1..9).contains(&kept.count()));
}

#[test]
fn the_content_stays_under_a_frame() {
    let mut inventory = Inventory::read(&Compound::new());
    // A stack that would fit in a frame, but not with the margin kept for zlib. In three: the
    // client would not read that much from a single one.
    for (slot, bytes) in inventory.slots.iter_mut().zip([698_000, 697_000, 697_000]) {
        *slot = custom(bytes);
    }
    let Out::Packet(body) = inventory.content().unwrap().0 else {
        panic!("not a packet");
    };
    assert!(body.len() <= MAX_FRAME_LENGTH - 1000, "{}", body.len());
}

#[test]
fn an_unreadable_piece_of_equipment_holds_its_slot() {
    let hat = entry(None, "mod:hat", 1);
    let file = compound([(
        "equipment",
        Tag::Compound(compound([("head", hat.clone())])),
    )]);
    assert_eq!(
        Inventory::read(&file).slots[39],
        Slot::Unreadable(Arc::new(hat))
    );
}

#[test]
fn values_at_the_edge_of_their_codec() {
    let added = |key: &str, value: Tag| wire(&stone(compound([(key, value)]))).added;
    assert_eq!(added("damage", Tag::Int(0)), [Component::Damage(VarInt(0))]);
    assert_eq!(
        added("enchantment_glint_override", Tag::Int(-1)),
        [Component::EnchantmentGlintOverride(true)]
    );
    // "minecraft:" counts toward the 32,767 characters of a sent identifier.
    let model = |length: usize| Tag::String("a".repeat(length - 10).as_str().into());
    assert_eq!(added("item_model", model(32767)).len(), 1);
    assert_eq!(added("item_model", model(32768)), []);
}

#[test]
fn what_is_left_out_of_a_table_window_is_told_by_the_slots_of_the_inventory() {
    let mut inventory = Inventory::read(&Compound::new());
    for slot in &mut inventory.slots[..36] {
        *slot = custom(100_000);
    }
    let (_, _, own) = inventory.fitted_menu().unwrap();
    inventory.bench = Some(Bench::Table);
    let (items, _, table) = inventory.fitted_menu().unwrap();
    assert!(own != 0);
    assert_eq!(table.count_ones(), own.count_ones());
    // Slot 10 of the table's window is slot 9 of the inventory's.
    let left_out = (10..46).filter(|&menu| items[menu].added.is_empty());
    let expected = left_out.fold(0_u64, |mask, menu| mask | 1 << (menu - 1));
    assert_eq!(table, expected);
}
