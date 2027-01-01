//! The block entities of the blocks which are neither containers nor signs: every one of them
//! is in the packet of its chunk, as in vanilla, and the client draws many from theirs.

use blazerod_data::{Block, BlockEntityType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

/// The block entity of such a block, `None` for any other. Those of containers
/// ([`crate::container::kind`]), of signs and of a moving piston are made elsewhere.
pub(crate) fn kind(block: Block) -> Option<BlockEntityType> {
    let name = block.name().trim_start_matches("minecraft:");
    let kind = match name {
        "ender_chest"
        | "jukebox"
        | "dispenser"
        | "dropper"
        | "creaking_heart"
        | "enchanting_table"
        | "end_portal"
        | "beacon"
        | "daylight_detector"
        | "hopper"
        | "comparator"
        | "structure_block"
        | "end_gateway"
        | "command_block"
        | "conduit"
        | "lectern"
        | "bell"
        | "jigsaw"
        | "campfire"
        | "beehive"
        | "sculk_sensor"
        | "calibrated_sculk_sensor"
        | "sculk_catalyst"
        | "sculk_shrieker"
        | "chiseled_bookshelf"
        | "decorated_pot"
        | "crafter"
        | "trial_spawner"
        | "vault"
        | "test_block"
        | "test_instance_block"
        | "potent_sulfur" => name,
        "spawner" => "mob_spawner",
        "bee_nest" => "beehive",
        "soul_campfire" => "campfire",
        "suspicious_sand" | "suspicious_gravel" => "brushable_block",
        "repeating_command_block" | "chain_command_block" => "command_block",
        "piston_head" => return None,
        _ if name.ends_with("shulker_box") => "shulker_box",
        _ if name.ends_with("_skull") || name.ends_with("_head") => "skull",
        _ if name.ends_with("_banner") => "banner",
        _ if name.ends_with("copper_golem_statue") => "copper_golem_statue",
        _ if name.ends_with("_shelf") => "shelf",
        _ => return None,
    };
    BlockEntityType::from_name(&format!("minecraft:{kind}"))
}

/// A new entry, of a block at `pos` which holds nothing yet.
pub(crate) fn entity(kind: BlockEntityType, [x, y, z]: [i32; 3]) -> Compound {
    let mut entity = Compound::new();
    entity.insert("id", Tag::String(kind.name().into()));
    for (key, value) in [("x", x), ("y", y), ("z", z)] {
        entity.insert(key, Tag::Int(value));
    }
    entity.insert("keepPacked", Tag::Byte(0));
    entity
}

/// The fields which the `components` of a placed stack give to the entry of a banner, beacon or
/// hive
/// (`applyComponentsFromItemStack`), `None` for any other block, or if some of it would be lost.
pub(crate) fn from_components(kind: BlockEntityType, components: &Compound) -> Option<Compound> {
    let hive = kind.name() == "minecraft:beehive";
    if !hive && !matches!(kind.name(), "minecraft:banner" | "minecraft:beacon") {
        return None;
    }
    let mut fields = Compound::new();
    let mut others = Compound::new();
    for (key, value) in components.iter() {
        let name = key.to_string_lossy();
        // A removed component leaves the field at its default.
        if name.starts_with('!') {
            continue;
        }
        match Identifier::parse(&name).ok()?.as_str() {
            // A hive has no name of its own: it keeps it as any other component.
            "minecraft:custom_name" if !hive => {
                fields.insert("CustomName", value.clone());
            }
            "minecraft:lock" if kind.name() == "minecraft:beacon" => {
                fields.insert("lock", value.clone());
            }
            "minecraft:bees" if hive => match value {
                Tag::List(bees) if bees.is_empty() => {}
                Tag::List(_) => {
                    fields.insert("bees", value.clone());
                }
                _ => return None,
            },
            "minecraft:banner_patterns" => match value {
                Tag::List(layers) if layers.is_empty() => {}
                Tag::List(_) => {
                    fields.insert("patterns", value.clone());
                }
                _ => return None,
            },
            // Loaded on its own (`block_data`).
            "minecraft:block_entity_data" | "minecraft:block_state" => {}
            _ => {
                others.insert(key.clone(), value.clone());
            }
        }
    }
    if !others.is_empty() {
        fields.insert("components", Tag::Compound(others));
    }
    Some(fields)
}

/// What a client is sent of `entity` (`getUpdateTag`), `None` for nothing.
pub(crate) fn update_tag(kind: BlockEntityType, entity: &Compound) -> Option<Tag> {
    let metadata = ["id", "x", "y", "z", "keepPacked"];
    let mut sent = Compound::new();
    let mut send = |wanted: &dyn Fn(&str) -> bool| {
        for (key, value) in entity.iter() {
            let name = key.to_string_lossy();
            if !metadata.contains(&&*name) && wanted(&name) {
                sent.insert(key.clone(), value.clone());
            }
        }
    };
    match kind.name().trim_start_matches("minecraft:") {
        // What lies on it, even when nothing does.
        of @ ("campfire" | "shelf") => {
            send(&|name| name == "Items" || of == "shelf" && name == "align_items_to_bottom");
            if sent.get("Items").is_none() {
                sent.insert("Items", Tag::List(Vec::new()));
            }
        }
        // All it saves of its own (`saveCustomOnly`).
        "skull"
        | "decorated_pot"
        | "conduit"
        | "creaking_heart"
        | "beacon"
        | "end_gateway"
        | "jigsaw"
        | "structure_block"
        | "test_block"
        | "test_instance_block" => {
            send(&|name| name != "components");
        }
        // The components too (`saveWithoutMetadata`).
        "banner" => send(&|_| true),
        "brushable_block" => send(&|name| name == "item" || name == "hit_direction"),
        "vault" => send(&|name| name == "shared_data"),
        _ => {}
    }
    (!sent.is_empty()).then_some(Tag::Compound(sent))
}
