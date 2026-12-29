//! What configuration sends to each client (`SynchronizeRegistriesTask`): synced registries, tags,
//! known packs and features of the vanilla datapack. The ID of an entry is its rank in its
//! registry: `synced::WORLDGEN_BIOME.registry.id("minecraft:plains")`.
//!
//! Vanilla only omits the content of `from_known_pack` entries if the client answers exactly the
//! [`KNOWN_PACKS`] list; otherwise it sends everything.

use crate::Registry;

/// `KnownPack`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownPack {
    pub namespace: &'static str,
    pub id: &'static str,
    pub version: &'static str,
}

/// A synced registry.
#[derive(Debug)]
pub struct SyncedRegistry {
    /// Name of the registry and of its entries.
    pub registry: Registry,
    /// Content of the entries, in the order of `registry.entries`.
    pub values: &'static [SyncedEntry],
}

/// Content of an entry.
#[derive(Debug)]
pub struct SyncedEntry {
    /// Network NBT, without a root name.
    pub nbt: &'static [u8],
    /// The entry comes from one of the [`KNOWN_PACKS`].
    pub from_known_pack: bool,
}

/// The tags of a registry, synced or built-in.
#[derive(Debug)]
pub struct RegistryTags {
    pub registry: &'static str,
    /// Tag name and IDs of its elements.
    pub tags: &'static [(&'static str, &'static [u16])],
}

include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/generated/run cargo xtask vanilla/synced.rs"
));
