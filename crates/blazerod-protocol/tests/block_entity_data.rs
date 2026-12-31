//! The `block_entity_data` component (`TypedEntityData`), from a command, a file and the
//! network.

use blazerod_data::{BlockEntityType, DataComponentType, Item};
use blazerod_nbt::{Tag, snbt};
use blazerod_protocol::play::item::{Component, ItemStack, Refusal};
use blazerod_protocol::{Decode, Encode, Reader, VarInt};

fn parse(text: &str) -> Result<Component, Refusal> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (tag, _) = snbt::parse_argument(&units, 0).unwrap();
    Component::parse(DataComponentType::BLOCK_ENTITY_DATA, &tag)
}

fn written(component: &Component) -> String {
    snbt::to_string(&component.to_nbt().unwrap())
}

#[test]
fn the_id_names_the_type_and_the_rest_is_the_data() {
    let component = parse("{id:'chest',a:1,b:{id:'x'}}").unwrap();
    let Component::BlockEntityData(kind, _) = &component else {
        panic!("{component:?}");
    };
    let chest = BlockEntityType::from_name("minecraft:chest").unwrap();
    assert_eq!(kind.0, i32::from(chest.id()));
    let back = component.to_nbt().unwrap();
    assert_eq!(
        Component::from_nbt(DataComponentType::BLOCK_ENTITY_DATA, &back),
        Some(component)
    );
    let Tag::Compound(back) = back else {
        panic!();
    };
    assert_eq!(back.get("id"), Some(&Tag::String("minecraft:chest".into())));
    assert_eq!((back.get("a"), back.len()), (Some(&Tag::Int(1)), 3));
    // Vanilla reads a string of SNBT too.
    let text = parse("\"{id:'sign'}\"").unwrap();
    assert_eq!(written(&text), "{id:\"minecraft:sign\"}");
}

#[test]
fn a_data_without_a_known_type_is_refused() {
    for (text, message) in [
        ("{a:1}", "Expected 'id' field in {a:1}"),
        (
            "{id:'nothing'}",
            "Unknown registry key in ResourceKey[minecraft:root / minecraft:block_entity_type]: \
             minecraft:nothing",
        ),
        ("\"{a:1}\"", "Expected 'id' field in {a:1}"),
    ] {
        assert_eq!(
            parse(text),
            Err(Refusal::Invalid(message.to_owned())),
            "{text}"
        );
    }
    assert!(matches!(parse("{id:1}"), Err(Refusal::Invalid(_))));
    assert!(matches!(parse("5"), Err(Refusal::Invalid(_))));
}

/// A file may hold anything: without a type, it is not the component.
#[test]
fn a_saved_data_without_a_type_is_not_read() {
    let kind = DataComponentType::BLOCK_ENTITY_DATA;
    for text in ["{}", "{a:1}", "{id:'nothing'}"] {
        let units: Vec<u16> = text.encode_utf16().collect();
        let (tag, _) = snbt::parse_argument(&units, 0).unwrap();
        assert_eq!(Component::from_nbt(kind, &tag), None, "{text}");
    }
}

#[test]
fn it_goes_over_the_network_as_the_type_and_a_compound() {
    let mut stack = ItemStack::new(Item::from_name("minecraft:chest").unwrap(), 1);
    stack.added.push(parse("{id:'chest',a:1b}").unwrap());
    let mut bytes = Vec::new();
    stack.encode(&mut bytes).unwrap();
    // The last bytes: the type, then a compound of one byte named `a`.
    let chest = BlockEntityType::from_name("minecraft:chest").unwrap();
    let chest = u8::try_from(chest.id()).unwrap();
    assert!(
        bytes.ends_with(&[chest, 10, 1, 0, 1, b'a', 1, 0]),
        "{bytes:?}"
    );
    assert_eq!(ItemStack::decode(&mut Reader::new(&bytes)).unwrap(), stack);
    // A type which does not exist.
    let at = bytes.len() - 8;
    let mut unknown = bytes[..at].to_vec();
    VarInt(1000).encode(&mut unknown).unwrap();
    unknown.extend_from_slice(&bytes[at + 1..]);
    assert!(ItemStack::decode(&mut Reader::new(&unknown)).is_err());
}
