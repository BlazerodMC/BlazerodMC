//! Every component of the registry is sent, or is named here as one which is not yet: none is
//! dropped without somebody knowing.

use blazerod_data::{DataComponentType, Item};
use blazerod_nbt::snbt;
use blazerod_protocol::play::clientbound::ContainerSetContent;
use blazerod_protocol::play::item::{
    Component, Filterable, ItemStack, Owner, Profile, Refusal, Value, WrittenBook,
};
use blazerod_protocol::profile::{Properties, Property};
use blazerod_protocol::{Decode, Encode, Identifier, List, McString, Reader, VarInt};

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
    "minecraft:debug_stick_state",
    "minecraft:entity_data",
    "minecraft:bucket_entity_data",
    "minecraft:instrument",
    "minecraft:provides_trim_material",
    "minecraft:jukebox_playable",
    "minecraft:recipes",
    "minecraft:lodestone_tracker",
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

fn long(length: usize) -> String {
    "a".repeat(length)
}

fn profile(name: usize, properties: usize, parts: [usize; 3]) -> Component {
    let [of, value, signature] = parts;
    let one = Property {
        name: McString(long(of).into()),
        value: McString(long(value).into()),
        signature: Some(McString(long(signature).into())),
    };
    Component::Profile(Box::new(Profile {
        owner: Owner::Part {
            name: Some(long(name)),
            id: None,
            properties: Properties(vec![one; properties]),
        },
        texture: None,
        cape: None,
        elytra: None,
        slim: None,
    }))
}

fn written(title: usize, author: usize, pages: usize) -> Component {
    let page = Filterable {
        raw: vec![8, 0, 0],
        filtered: None,
    };
    Component::WrittenBook(Box::new(WrittenBook {
        title: Filterable {
            raw: long(title),
            filtered: None,
        },
        author: long(author),
        generation: 0,
        pages: vec![page; pages],
        resolved: false,
    }))
}

fn pages(count: usize, length: usize, filtered: usize) -> Component {
    let page = Filterable {
        raw: long(length),
        filtered: Some(long(filtered)),
    };
    Component::WritableBook(vec![page; count])
}

/// The three stacks of a window as a client reads them, the middle one holding `broken` before
/// a component which is sound.
fn sent(broken: Component) -> ItemStack {
    let sound = Component::Damage(VarInt(3));
    let mut middle = ItemStack::new(Item::STONE, 1);
    middle.added = vec![broken, sound.clone()];
    let mut neighbour = ItemStack::new(Item::DIRT, 5);
    neighbour.added = vec![sound.clone()];
    let packet = ContainerSetContent {
        container_id: VarInt(0),
        state_id: VarInt(1),
        items: List(vec![neighbour.clone(), middle]),
        carried: neighbour.clone(),
    };
    let mut bytes = Vec::new();
    packet.encode(&mut bytes).expect("the packet");
    let mut reader = Reader::new(&bytes);
    let read = ContainerSetContent::decode(&mut reader).expect("read back");
    assert_eq!(reader.remaining(), 0);
    assert_eq!(read.items.0[0], neighbour);
    assert_eq!(read.carried, neighbour);
    let middle = read.items.0[1].clone();
    assert_eq!(middle.item, Item::STONE);
    assert_eq!(middle.added.last(), Some(&sound));
    middle
}

/// A value past a bound of the wire is left out of its stack, and of nothing else.
#[test]
fn a_component_past_its_bounds_never_costs_the_packet() {
    // At every bound at once, each is still written.
    for fits in [
        profile(16, 16, [64, 32767, 1024]),
        written(32, 32767, 256),
        pages(100, 1024, 1024),
        Component::Lore(vec![vec![8, 0, 0]; 256]),
    ] {
        assert_eq!(sent(fits.clone()).added.len(), 2, "{fits:?}");
    }
    let broken = [
        profile(17, 0, [0, 0, 0]),
        profile(1, 17, [1, 1, 1]),
        profile(1, 1, [65, 1, 1]),
        profile(1, 1, [1, 32768, 1]),
        profile(1, 1, [1, 1, 1025]),
        written(33, 1, 0),
        written(1, 32768, 0),
        written(1, 1, 257),
        pages(101, 1, 1),
        pages(1, 1025, 1),
        pages(1, 1, 1025),
        Component::Lore(vec![vec![8, 0, 0]; 257]),
        Component::ItemModel(Identifier::parse(&long(32768)).unwrap()),
    ];
    for broken in broken {
        assert_eq!(sent(broken.clone()).added.len(), 1, "{:?}", broken.kind());
    }
    // Every type of the registry, with a value which is not its own.
    for kind in (0..).map_while(DataComponentType::from_id) {
        let wrong = Value::Text(long(40_000).as_str().into());
        sent(Component::Data(kind, wrong));
    }
}

fn parsed(text: &str) -> Result<Component, Refusal> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (tag, _) = snbt::parse_argument(&units, 0).expect(text);
    Component::parse(DataComponentType::PROFILE, &tag)
}

/// The messages which vanilla's `ResolvableProfile.CODEC` gives.
#[test]
fn a_bad_name_of_a_head_is_refused_in_vanillas_words() {
    let characters = |name: &str| format!("Player name contained disallowed characters: '{name}'");
    let bad = characters("bad name");
    let long_name = long(17);
    let too_long = format!("String \"{long_name}\" is too long: 17, expected range [0-16]");
    for (text, message) in [
        (
            "\"bad name\"".to_owned(),
            format!("First: Not a map: \"bad name\"; Second: {bad}"),
        ),
        (
            "{name:\"bad name\"}".to_owned(),
            format!(
                "First: {bad}; {bad}; No key id in MapLike[{{name:\"bad name\"}}]; \
                 Second: Not a string"
            ),
        ),
        (
            "{name:\"bad name\",id:[I;1,2,3,4]}".to_owned(),
            format!("First: {bad}; {bad}; Second: Not a string"),
        ),
        (
            format!("\"{long_name}\""),
            format!("First: Not a map: \"{long_name}\"; Second: {too_long}"),
        ),
    ] {
        let whole = format!("Failed to parse either. {message}");
        assert_eq!(parsed(&text), Err(Refusal::Invalid(whole)), "{text}");
    }
    assert!(parsed(&format!("\"{}\"", long(16))).is_ok());
}
