//! The block entities, containers, signs and spawners apart, of the blocks which the client
//! draws from theirs: without one in the chunk's packet they do not show.

use blazerod_data::{Block, BlockEntityType};
use blazerod_nbt::{Compound, Tag};

/// The block entity of such a block, `None` for any other.
pub(crate) fn kind(block: Block) -> Option<BlockEntityType> {
    let name = match block.class() {
        "SkullBlock"
        | "WallSkullBlock"
        | "PlayerHeadBlock"
        | "PlayerWallHeadBlock"
        | "WitherSkullBlock"
        | "WitherWallSkullBlock"
        | "PiglinWallSkullBlock" => "minecraft:skull",
        "CampfireBlock" => "minecraft:campfire",
        "DecoratedPotBlock" => "minecraft:decorated_pot",
        "ConduitBlock" => "minecraft:conduit",
        "CopperGolemStatueBlock" | "WeatheringCopperGolemStatueBlock" => {
            "minecraft:copper_golem_statue"
        }
        _ => return None,
    };
    BlockEntityType::from_name(name)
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

/// What a client is sent of `entity` (`getUpdateTag`), `None` for nothing.
pub(crate) fn update_tag(kind: BlockEntityType, entity: &Compound) -> Option<Tag> {
    let mut sent = Compound::new();
    match kind.name() {
        // What lies on it, and nothing of how long it has cooked.
        "minecraft:campfire" => {
            let items = entity.get("Items").cloned();
            sent.insert("Items", items.unwrap_or_else(|| Tag::List(Vec::new())));
        }
        "minecraft:copper_golem_statue" => {}
        // All it saves of its own (`saveCustomOnly`).
        _ => {
            for (key, value) in entity.iter() {
                let name = key.to_string_lossy();
                if !["id", "x", "y", "z", "keepPacked", "components"].contains(&&*name) {
                    sent.insert(key.clone(), value.clone());
                }
            }
        }
    }
    (!sent.is_empty()).then_some(Tag::Compound(sent))
}
