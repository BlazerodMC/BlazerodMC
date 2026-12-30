//! The described components, compared with vanilla. Each line of `vectors.txt` comes from
//! `DataComponentPatch.CODEC` and `STREAM_CODEC` called outside the repository: an input, the
//! NBT of a file (`N`) or the bytes of a packet (`W`), then the network bytes and the NBT
//! vanilla rewrites from it, `-` if it refuses to write it, or `err`.

use std::collections::BTreeSet;

use blazerod_data::{DataComponentType, Item};
use blazerod_nbt::{Compound, JavaString, Tag};
use blazerod_protocol::play::item::{Component, ItemStack, MAX_STACK_VALUES, Value};
use blazerod_protocol::{Decode, Encode, Error, Reader, VarInt};

fn text(value: &str) -> Tag {
    Tag::String(JavaString::from_units(value.encode_utf16()))
}

fn unhex(hex: &str) -> Vec<u8> {
    let byte = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
    (0..hex.len()).step_by(2).map(byte).collect()
}

fn tag(hex: &str) -> Tag {
    let (tag, _) = blazerod_nbt::read_network(&unhex(hex), u64::MAX).unwrap();
    tag.unwrap()
}

/// Floats are compared bit for bit. The `hidden_components` sets are compared without order:
/// vanilla rewrites that of an equal set it has already seen (`ENCODER_CACHE`).
fn same(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Float(a), Tag::Float(b)) => a.to_bits() == b.to_bits(),
        (Tag::List(a), Tag::List(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Tag::Compound(a), Tag::Compound(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, value)| {
                    let key = key.to_string_lossy();
                    let found = b.get(&key);
                    found.is_some_and(|other| match (&*key, value, other) {
                        ("hidden_components", Tag::List(a), Tag::List(b)) => {
                            a.len() == b.len() && a.iter().all(|x| b.contains(x))
                        }
                        _ => same(value, other),
                    })
                })
        }
        _ => a == b,
    }
}

/// The patch of a single component: its network bytes.
fn patch(component: &Component) -> Vec<u8> {
    let mut net = vec![1, 0];
    component.encode(&mut net).unwrap();
    net
}

/// Reads a patch of a single added component, in full.
fn decode(bytes: &[u8]) -> Option<Component> {
    let mut reader = Reader::new(&bytes[2..]);
    let component = Component::decode(&mut reader).ok()?;
    // A string may be readable and not writable.
    let mut out = Vec::new();
    component.encode(&mut out).ok()?;
    (reader.remaining() == 0).then_some(component)
}

/// The patches of held stacks by type id: vanilla writes them in the order of a hash map.
fn sorted(value: &mut Value) {
    match value {
        Value::Stack(Some(stack)) => {
            stack.added.sort_by_key(|c| c.kind().id());
            stack.removed.sort_by_key(|kind| kind.id());
            for component in &mut stack.added {
                if let Component::Data(_, value) = component {
                    sorted(value);
                }
            }
        }
        Value::List(values) => values.iter_mut().for_each(sorted),
        _ => {}
    }
}

/// Whether the network bytes are those of `component`, the order of held patches aside.
fn written(component: &Component, net: &[u8]) -> bool {
    patch(component) == net
        || decode(net).is_some_and(|mut read| {
            if let Component::Data(_, value) = &mut read {
                sorted(value);
            }
            read == *component && patch(component).len() == net.len()
        })
}

#[test]
fn every_vector_reads_writes_and_rewrites_like_vanilla() {
    let mut kinds = BTreeSet::new();
    let (mut checked, mut wrong) = (0, Vec::new());
    for line in include_str!("components/vectors.txt").lines() {
        let (input, expected) = line.split_once(" = ").unwrap();
        let (form, hex) = input.split_once(' ').unwrap();
        let (kind, component) = if form == "N" {
            let Tag::Compound(patch) = tag(hex) else {
                panic!("{line}")
            };
            let (key, value) = patch.iter().next().unwrap();
            let kind = DataComponentType::from_name(&{
                let key = key.to_string_lossy();
                if key.contains(':') {
                    key.to_owned()
                } else {
                    format!("minecraft:{key}")
                }
            })
            .unwrap();
            let value = Value::from_nbt(kind, value);
            (kind, value.map(|value| Component::Data(kind, value)))
        } else {
            let bytes = unhex(hex);
            let id = Reader::new(&bytes[2..]).var_int().unwrap();
            let kind = DataComponentType::from_id(id.try_into().unwrap()).unwrap();
            (kind, decode(&bytes))
        };
        kinds.insert(kind);
        checked += 1;

        let right = match (expected.strip_prefix("ok "), &component) {
            (None, component) => component.is_none(),
            (Some(expected), component) => {
                let (net, nbt) = expected.split_once(' ').unwrap();
                // A component dropped from a file leaves an empty patch.
                let (mine, rewritten) = match component {
                    Some(component @ Component::Data(_, value)) => {
                        let rewritten = value.to_nbt(kind).map(|tag| {
                            let mut patch = Compound::new();
                            patch.insert(kind.name(), tag);
                            Tag::Compound(patch)
                        });
                        (written(component, &unhex(net)), rewritten)
                    }
                    _ => (unhex(net) == [0, 0], Some(Tag::Compound(Compound::new()))),
                };
                let nbt = (nbt != "-").then(|| tag(nbt));
                let rewrite = match (&nbt, &rewritten) {
                    (Some(a), Some(b)) => same(a, b),
                    (None, None) => true,
                    _ => false,
                };
                // The bytes vanilla writes read back to the same bytes.
                let back = component.as_ref().is_none_or(|_| {
                    decode(&unhex(net)).is_some_and(|read| patch(&read) == unhex(net))
                });
                (form == "N" || component.is_some()) && mine && rewrite && back
            }
        };
        if !right {
            wrong.push(line);
        }
    }
    assert!(wrong.is_empty(), "{} mismatches: {wrong:#?}", wrong.len());
    assert_eq!((checked, kinds.len()), (621, 74));
}

#[test]
fn a_lying_count_is_refused_before_anything_is_read() {
    let huge = |kind: DataComponentType, before: &[u8]| {
        let mut bytes = Vec::new();
        VarInt(kind.id().into()).encode(&mut bytes).unwrap();
        bytes.extend_from_slice(before);
        VarInt(i32::MAX).encode(&mut bytes).unwrap();
        bytes.extend([0; 64]);
        Component::decode(&mut Reader::new(&bytes))
    };
    for (kind, before) in [
        (DataComponentType::CUSTOM_MODEL_DATA, &[][..]),
        (DataComponentType::TOOL, &[]),
        (DataComponentType::TOOLTIP_DISPLAY, &[0, 0]),
        (DataComponentType::REPAIRABLE, &[]),
        (DataComponentType::PROVIDES_BANNER_PATTERNS, &[]),
    ] {
        let error = huge(kind, before).unwrap_err();
        assert!(matches!(error, Error::TooLong { .. }), "{kind:?} {error:?}");
    }
}

#[test]
fn a_value_of_another_shape_is_an_error_not_a_panic() {
    for component in [
        Component::Data(DataComponentType::FOOD, Value::Int(1)),
        Component::Data(DataComponentType::FOOD, Value::Record(vec![None])),
        Component::Data(DataComponentType::DAMAGE, Value::Int(1)),
    ] {
        assert!(component.encode(&mut Vec::new()).is_err());
    }
    assert_eq!(Value::Int(1).to_nbt(DataComponentType::FOOD), None);
}

/// A component: its type, then a list of `count` times the same element between two parts.
fn repeated(
    kind: DataComponentType,
    before: &[u8],
    count: usize,
    element: &[u8],
    after: &[u8],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(kind.id().into()).encode(&mut bytes).unwrap();
    bytes.extend_from_slice(before);
    VarInt(count as i32).encode(&mut bytes).unwrap();
    bytes.extend(element.repeat(count));
    bytes.extend_from_slice(after);
    bytes
}

#[test]
fn a_component_holds_at_most_the_values_of_a_stack() {
    let decodes = |bytes: Vec<u8>| Component::decode(&mut Reader::new(&bytes));
    let refused = |bytes| matches!(decodes(bytes), Err(Error::TooLong { .. }));
    // 8 MiB of values of 32 bytes.
    assert_eq!(MAX_STACK_VALUES, 262_144);
    // Flags: the record has four fields.
    let flags = |n| repeated(DataComponentType::CUSTOM_MODEL_DATA, &[0], n, &[1], &[0, 0]);
    assert!(decodes(flags(MAX_STACK_VALUES - 4)).is_ok());
    assert!(refused(flags(MAX_STACK_VALUES - 3)));
    // Tool rules: four fields for the tool, then each rule and its three fields.
    let after = [0x3f, 0x80, 0, 0, 1, 1];
    let rules = |n| repeated(DataComponentType::TOOL, &[], n, &[1, 0, 0], &after);
    let fit = (MAX_STACK_VALUES - 4) / 4;
    assert!(decodes(rules(fit)).is_ok());
    assert!(refused(rules(fit + 1)));
    // A set of items, written as its size plus one; the record has one field.
    let items = |n: usize| {
        let mut bytes = Vec::new();
        VarInt(DataComponentType::REPAIRABLE.id().into())
            .encode(&mut bytes)
            .unwrap();
        VarInt(n as i32 + 1).encode(&mut bytes).unwrap();
        bytes.extend(vec![1; n]);
        bytes
    };
    assert!(decodes(items(MAX_STACK_VALUES - 1)).is_ok());
    assert!(refused(items(MAX_STACK_VALUES)));
    let levels = |n| repeated(DataComponentType::ENCHANTMENTS, &[], n, &[1, 1], &[]);
    assert!(decodes(levels(MAX_STACK_VALUES)).is_ok());
    assert!(refused(levels(MAX_STACK_VALUES + 1)));
}

/// A stack of one stone with these components added, then these types removed.
fn stack(added: &[Vec<u8>], removed: &[DataComponentType]) -> Result<ItemStack, Error> {
    let mut bytes = Vec::new();
    for value in [1, 1, added.len() as i32, removed.len() as i32] {
        VarInt(value).encode(&mut bytes).unwrap();
    }
    bytes.extend(added.concat());
    for kind in removed {
        VarInt(kind.id().into()).encode(&mut bytes).unwrap();
    }
    ItemStack::decode(&mut Reader::new(&bytes))
}

#[test]
fn the_components_of_a_stack_share_the_budget() {
    let levels = |kind, n| repeated(kind, &[], n, &[1, 1], &[]);
    let half = MAX_STACK_VALUES / 2;
    let one = levels(DataComponentType::ENCHANTMENTS, half);
    let other = levels(DataComponentType::STORED_ENCHANTMENTS, half);
    assert!(stack(&[one.clone(), other], &[]).is_ok());
    let over = levels(DataComponentType::STORED_ENCHANTMENTS, half + 1);
    assert!(matches!(
        stack(&[one, over], &[]),
        Err(Error::TooLong { .. })
    ));
}

#[test]
fn a_repeated_component_replaces_the_previous_one_as_in_vanilla() {
    use DataComponentType as Kind;
    let number = |kind: Kind, value: u8| vec![kind.id() as u8, value];
    let added = [
        number(Kind::MAX_DAMAGE, 5),
        number(Kind::REPAIR_COST, 1),
        number(Kind::MAX_DAMAGE, 9),
        number(Kind::DAMAGE, 1),
        number(Kind::REPAIR_COST, 2),
    ];
    let read = stack(&added, &[Kind::DAMAGE, Kind::LORE, Kind::DAMAGE]).unwrap();
    let expected = ItemStack {
        added: vec![
            Component::MaxDamage(VarInt(9)),
            Component::RepairCost(VarInt(2)),
        ],
        removed: vec![Kind::DAMAGE, Kind::LORE],
        ..ItemStack::new(Item::STONE, 1)
    };
    assert_eq!(read, expected);
}

#[test]
fn effects_hide_each_other_to_a_bounded_depth() {
    use DataComponentType as Kind;
    // One `apply_effects` of one effect that hides `n` others, then a probability of 1.
    let protection = |n: usize| {
        let mut bytes = vec![Kind::DEATH_PROTECTION.id() as u8, 1, 0, 1, 0];
        bytes.extend([0, 5, 0, 1, 1]);
        bytes.extend([1, 0, 5, 0, 1, 1].repeat(n));
        bytes.extend([0, 0x3f, 0x80, 0, 0]);
        bytes
    };
    let bytes = protection(256);
    let read = Component::decode(&mut Reader::new(&bytes)).unwrap();
    let mut written = Vec::new();
    read.encode(&mut written).unwrap();
    assert_eq!(written, bytes);
    let Component::Data(kind, value) = read else {
        panic!("{read:?}")
    };
    let tag = value.to_nbt(kind).unwrap();
    assert_eq!(Value::from_nbt(kind, &tag), Some(value));
    let deeper = Component::decode(&mut Reader::new(&protection(257)));
    assert!(matches!(deeper, Err(Error::TooLong { .. })), "{deeper:?}");
    // The same chain in a file, one level too deep, is not a component.
    let mut hidden = Compound::new();
    for _ in 0..257 {
        let mut outer = Compound::new();
        outer.insert("hidden_effect", Tag::Compound(hidden));
        hidden = outer;
    }
    hidden.insert("id", text("minecraft:speed"));
    let mut apply = Compound::new();
    apply.insert("type", text("apply_effects"));
    apply.insert("effects", Tag::List(vec![Tag::Compound(hidden)]));
    let mut data = Compound::new();
    data.insert("death_effects", Tag::List(vec![Tag::Compound(apply)]));
    let read = Value::from_nbt(Kind::DEATH_PROTECTION, &Tag::Compound(data)).unwrap();
    let mut written = Vec::new();
    Component::Data(Kind::DEATH_PROTECTION, read)
        .encode(&mut written)
        .unwrap();
    // The effect is dropped from its list, as any unreadable element: no effect is left.
    let kind = Kind::DEATH_PROTECTION.id() as u8;
    assert_eq!(written, [kind, 1, 0, 0, 0x3f, 0x80, 0, 0]);
}

#[test]
fn effects_and_consume_effects_take_of_the_budget() {
    use DataComponentType as Kind;
    let decodes = |bytes: Vec<u8>| Component::decode(&mut Reader::new(&bytes));
    let refused = |bytes| matches!(decodes(bytes), Err(Error::TooLong { .. }));
    // Potion contents: four fields, then for each effect its entry, its two fields, and the
    // six of its details.
    let potion = |n| {
        repeated(
            Kind::POTION_CONTENTS,
            &[0, 0],
            n,
            &[0, 0, 5, 0, 1, 1, 0],
            &[0],
        )
    };
    let fit = (MAX_STACK_VALUES - 4) / 9;
    assert!(decodes(potion(fit)).is_ok());
    assert!(refused(potion(fit + 1)));
    // Death protection: one field, then for each `clear_all_effects` its entry and its type.
    let cleared = |n| repeated(Kind::DEATH_PROTECTION, &[], n, &[2], &[]);
    let fit = (MAX_STACK_VALUES - 1) / 3;
    assert!(decodes(cleared(fit)).is_ok());
    assert!(refused(cleared(fit + 1)));
}

#[test]
fn repeating_a_component_takes_of_the_budget() {
    let unbreakable = vec![DataComponentType::UNBREAKABLE.id() as u8];
    let repeated = |n: usize| stack(&vec![unbreakable.clone(); n], &[]);
    // The first takes nothing; each of the others 64 values.
    let fit = MAX_STACK_VALUES / 64 + 1;
    assert_eq!(repeated(fit).unwrap().added, [Component::Unbreakable]);
    assert!(matches!(repeated(fit + 1), Err(Error::TooLong { .. })));
}
