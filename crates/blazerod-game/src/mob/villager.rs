//! What a villager is besides a creature: `VillagerData` and the shake of its head. All else
//! which its file holds (offers, gossips, memories) stays in it as it was read.

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{EntityType, VillagerProfession, VillagerType};
use blazerod_nbt::{Compound, Tag};

use super::Mob;

/// `setUnhappyCounter`: the ticks it shakes its head for.
const UNHAPPY: u8 = 40;
const PLAINS: &str = "minecraft:plains";

/// `VillagerType.BY_BIOME`: a biome which is in no list makes a villager of the plains.
const BY_BIOME: [(&str, &[&str]); 6] = [
    (
        "minecraft:desert",
        &["badlands", "desert", "eroded_badlands", "wooded_badlands"],
    ),
    (
        "minecraft:jungle",
        &["bamboo_jungle", "jungle", "sparse_jungle"],
    ),
    (
        "minecraft:savanna",
        &["savanna_plateau", "savanna", "windswept_savanna"],
    ),
    (
        "minecraft:snow",
        &[
            "deep_frozen_ocean",
            "frozen_ocean",
            "frozen_river",
            "ice_spikes",
            "snowy_beach",
            "snowy_taiga",
            "snowy_plains",
            "grove",
            "snowy_slopes",
            "frozen_peaks",
            "jagged_peaks",
            "ice_caves",
        ],
    ),
    ("minecraft:swamp", &["swamp", "mangrove_swamp"]),
    (
        "minecraft:taiga",
        &[
            "old_growth_spruce_taiga",
            "old_growth_pine_taiga",
            "windswept_gravelly_hills",
            "windswept_hills",
            "taiga",
            "windswept_forest",
        ],
    ),
];

/// The villager type of one born in the biome `id`.
fn type_of(biome: Option<u16>) -> &'static str {
    let name = biome.and_then(|id| WORLDGEN_BIOME.registry.entries.get(usize::from(id)));
    let path = name.and_then(|name| name.strip_prefix("minecraft:"));
    let found = path.and_then(|path| BY_BIOME.iter().find(|one| one.1.contains(&path)));
    found.map_or(PLAINS, |one| one.0)
}

impl Mob {
    /// What is defined: `plains`, `none` and the first level.
    pub(crate) const UNSETTLED: [i32; 3] = [2, 0, 1];

    pub(crate) fn villager(&self) -> bool {
        self.species.kind == EntityType::VILLAGER
    }

    fn said(&self, key: &str) -> Option<&Tag> {
        match self.tag("VillagerData") {
            Some(Tag::Compound(data)) => data.get(key),
            _ => None,
        }
    }

    /// The IDs of its type and of its profession, and its level: what `VillagerData` says, or a
    /// villager of the plains without a job.
    pub(crate) fn villager_data(&self) -> [i32; 3] {
        let name = |key| match self.said(key) {
            Some(Tag::String(name)) => Some(name.to_string_lossy()),
            _ => None,
        };
        // A name typed without its namespace is one of the game's.
        let full = |name: String| {
            if name.contains(':') {
                name
            } else {
                format!("minecraft:{name}")
            }
        };
        let kind = name("type").and_then(|name| VillagerType::from_name(&full(name)));
        let kind = kind.or_else(|| VillagerType::from_name(PLAINS));
        let job = name("profession").and_then(|name| VillagerProfession::from_name(&full(name)));
        let job = job.or_else(|| VillagerProfession::from_name("minecraft:none"));
        let level = self.said("level").and_then(Tag::as_int).unwrap_or(1);
        [
            kind.map_or(0, |kind| kind.id().into()),
            job.map_or(0, |job| job.id().into()),
            level.max(1),
        ]
    }

    /// `finalizeVillagerType`: a new one has the look of where it is born.
    pub(crate) fn born_in(&mut self, biome: Option<u16>) {
        self.born(type_of(biome));
    }

    /// `getBreedOffspring`: the type of where it is born on a `draw` under a half, else that of
    /// its parent; no job.
    pub(crate) fn born_to(&mut self, parent: &Mob, biome: Option<u16>, draw: f64) {
        let kind = u16::try_from(parent.villager_data()[0]).ok();
        let kind = kind.and_then(VillagerType::from_id);
        match kind {
            Some(kind) if draw >= 0.5 => self.born(kind.name()),
            _ => self.born_in(biome),
        }
    }

    /// Those of an egg pick things up (the constructor, which no saved data is loaded over).
    pub(crate) fn born_of_an_egg(&mut self) {
        if self.villager() {
            self.set_tag("CanPickUpLoot", Tag::Byte(1));
        }
    }

    fn born(&mut self, kind: &str) {
        let mut data = Compound::new();
        data.insert("type", Tag::String(kind.into()));
        data.insert("profession", Tag::String("minecraft:none".into()));
        data.insert("level", Tag::Int(1));
        self.set_tag("VillagerData", Tag::Compound(data));
        self.set_tag("VillagerDataFinalized", Tag::Byte(1));
    }

    /// The path of its profession's name, as `none` or `farmer`.
    pub(crate) fn profession(&self) -> &'static str {
        let id = u16::try_from(self.villager_data()[1]).ok();
        let name = id
            .and_then(VillagerProfession::from_id)
            .map(VillagerProfession::name);
        name.and_then(|name| name.strip_prefix("minecraft:"))
            .unwrap_or("none")
    }

    /// `setVillagerData`: at a change of profession the offers are forgotten.
    pub(crate) fn set_profession(&mut self, name: &str) {
        if VillagerProfession::from_name(name).is_none() {
            return;
        }
        if name.strip_prefix("minecraft:") != Some(self.profession()) {
            self.remove_tag("Offers");
        }
        let mut data = match self.tag("VillagerData") {
            Some(Tag::Compound(data)) => data.clone(),
            _ => Compound::new(),
        };
        data.insert("profession", Tag::String(name.into()));
        self.set_tag("VillagerData", Tag::Compound(data));
    }

    pub(crate) fn shake_head(&mut self) {
        self.unhappy = UNHAPPY;
    }
}

#[cfg(test)]
mod tests;
