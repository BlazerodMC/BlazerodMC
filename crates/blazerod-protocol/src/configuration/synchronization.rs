//! The packets of `SynchronizeRegistriesTask`, built from `blazerod-data`. They are the same for
//! all players.

use blazerod_data::synced::{self, SyncedRegistry};

use super::KnownPack;
use super::clientbound::{RegistryData, RegistryEntry, SelectKnownPacks, UpdateEnabledFeatures};
use crate::common::clientbound::{RegistryTags, UpdateTags};
use crate::{Error, Identifier, List, McString, RawNbt, VarInt};

/// The packs the server offers the client.
#[must_use]
pub fn select_known_packs() -> SelectKnownPacks<'static> {
    let packs = synced::KNOWN_PACKS.iter().map(|pack| KnownPack {
        namespace: McString(pack.namespace.into()),
        id: McString(pack.id.into()),
        version: McString(pack.version.into()),
    });
    SelectKnownPacks {
        known_packs: List(packs.collect()),
    }
}

/// `SynchronizeRegistriesTask.handleResponse`: the content of the entries is only omitted if the
/// response is exactly the offered list.
#[must_use]
pub fn knows_packs(reply: &[KnownPack]) -> bool {
    reply == select_known_packs().known_packs.0
}

/// The enabled features of the vanilla datapack.
pub fn enabled_features() -> Result<UpdateEnabledFeatures, Error> {
    let features = synced::FEATURES.iter().map(|name| Identifier::parse(name));
    Ok(UpdateEnabledFeatures {
        features: List(features.collect::<Result<_, _>>()?),
    })
}

/// A registry, without the content the client already has if `knows_packs`.
pub fn registry_data(
    synced: &SyncedRegistry,
    knows_packs: bool,
) -> Result<RegistryData<'static>, Error> {
    let entries = synced.registry.entries.iter().zip(synced.values);
    let entries = entries.map(|(name, value)| {
        Ok(RegistryEntry {
            id: Identifier::parse(name)?,
            data: (!(knows_packs && value.from_known_pack)).then_some(RawNbt(value.nbt)),
        })
    });
    Ok(RegistryData {
        registry: Identifier::parse(synced.registry.name)?,
        entries: List(entries.collect::<Result<_, Error>>()?),
    })
}

/// The tags of all registries.
pub fn update_tags() -> Result<UpdateTags, Error> {
    let registries = synced::TAGS.iter().map(|registry| {
        let tags = registry.tags.iter().map(|&(name, ids)| {
            let ids = ids.iter().map(|&id| VarInt(i32::from(id)));
            Ok((Identifier::parse(name)?, List(ids.collect())))
        });
        Ok(RegistryTags {
            registry: Identifier::parse(registry.registry)?,
            tags: List(tags.collect::<Result<_, Error>>()?),
        })
    });
    Ok(UpdateTags {
        registries: List(registries.collect::<Result<_, Error>>()?),
    })
}
