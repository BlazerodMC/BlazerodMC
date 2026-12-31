use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{VillagerProfession, VillagerType};
use blazerod_nbt::{Compound, Tag};

use super::*;
use crate::mob::species::VILLAGER;

fn type_id(name: &str) -> i32 {
    VillagerType::from_name(name).unwrap().id().into()
}

fn job_id(name: &str) -> i32 {
    VillagerProfession::from_name(name).unwrap().id().into()
}

fn villager() -> Mob {
    Mob::new(&VILLAGER, 1, 2, [0.5, 0.0, 0.5])
}

/// Every biome of the lists exists, and each makes its own look; the others make plains.
#[test]
fn the_biome_says_the_look() {
    let biome = |name: &str| WORLDGEN_BIOME.registry.id(name);
    for (kind, biomes) in BY_BIOME {
        for path in biomes {
            let id = biome(&format!("minecraft:{path}"));
            assert!(id.is_some(), "{path}");
            let mut mob = villager();
            mob.born_in(id);
            assert_eq!(mob.villager_data(), [type_id(kind), 0, 1], "{path}");
        }
    }
    assert_eq!(BY_BIOME.map(|one| one.1.len()).iter().sum::<usize>(), 30);
    for other in [biome("minecraft:forest"), None] {
        assert_eq!(type_of(other), "minecraft:plains");
    }
}

#[test]
fn what_is_defined_is_a_jobless_villager_of_the_plains() {
    let plain = [type_id("minecraft:plains"), job_id("minecraft:none"), 1];
    assert_eq!(Mob::UNSETTLED, plain);
    assert_eq!(villager().villager_data(), plain);
}

#[test]
fn what_its_data_says_is_read_and_what_is_unknown_is_not() {
    let mut data = Compound::new();
    data.insert("type", Tag::String("minecraft:snow".into()));
    data.insert("profession", Tag::String("minecraft:farmer".into()));
    data.insert("level", Tag::Int(3));
    let mut mob = villager();
    mob.set_tag("VillagerData", Tag::Compound(data.clone()));
    let farmer = [type_id("minecraft:snow"), job_id("minecraft:farmer"), 3];
    assert_eq!(mob.villager_data(), farmer);
    assert!(!mob.jobless());
    data.insert("type", Tag::String("mod:moon".into()));
    data.insert("profession", Tag::String("mod:pilot".into()));
    data.insert("level", Tag::Int(-4));
    mob.set_tag("VillagerData", Tag::Compound(data));
    assert_eq!(mob.villager_data(), Mob::UNSETTLED);
    assert!(mob.jobless());
}

#[test]
fn a_nitwit_is_jobless_too() {
    let mut data = Compound::new();
    data.insert("profession", Tag::String("minecraft:nitwit".into()));
    let mut mob = villager();
    mob.set_tag("VillagerData", Tag::Compound(data));
    assert!(mob.jobless());
}

#[test]
fn what_a_villager_is() {
    assert_eq!(VILLAGER.max_health, 20.0);
    assert!(VILLAGER.peaceful && !VILLAGER.despawns_far);
    assert_eq!(VILLAGER.size[0], [0.6, 1.95, 1.62]);
    let voice = villager().voice().unwrap();
    assert_eq!(voice.hurt, blazerod_data::SoundEvent::ENTITY_VILLAGER_HURT);
    assert_eq!(
        voice.death,
        blazerod_data::SoundEvent::ENTITY_VILLAGER_DEATH
    );
}

/// All that a file of a vanilla world holds comes back as it was.
#[test]
fn a_saved_villager_is_written_back_with_nothing_lost() {
    let text = |name: &str| Tag::String(name.into());
    let mut recipe = Compound::new();
    recipe.insert("uses", Tag::Int(3));
    let mut offers = Compound::new();
    offers.insert("Recipes", Tag::List(vec![Tag::Compound(recipe)]));
    let mut gossip = Compound::new();
    gossip.insert("Type", text("major_positive"));
    gossip.insert("Value", Tag::Int(20));
    let mut memories = Compound::new();
    memories.insert("minecraft:last_slept", Tag::Long(42));
    let mut brain = Compound::new();
    brain.insert("memories", Tag::Compound(memories));
    let mut data = Compound::new();
    data.insert("type", text("minecraft:taiga"));
    data.insert("profession", text("minecraft:librarian"));
    data.insert("level", Tag::Int(2));
    let kept = [
        ("Offers", Tag::Compound(offers)),
        ("Gossips", Tag::List(vec![Tag::Compound(gossip)])),
        ("Brain", Tag::Compound(brain)),
        ("VillagerData", Tag::Compound(data)),
        ("VillagerDataFinalized", Tag::Byte(1)),
        ("Inventory", Tag::List(vec![])),
        ("FoodLevel", Tag::Byte(7)),
        ("Xp", Tag::Int(70)),
        ("LastRestock", Tag::Long(123)),
        ("LastGossipDecay", Tag::Long(456)),
        ("RestocksToday", Tag::Int(2)),
    ];
    let mut file = Compound::new();
    file.insert("id", text("minecraft:villager"));
    for (key, value) in &kept {
        file.insert(*key, value.clone());
    }
    let mob = Mob::load(1, &file, 9).unwrap();
    let saved = mob.save();
    for (key, value) in &kept {
        assert_eq!(saved.get(key), Some(value), "{key}");
    }
}

/// `VillagerData` is serializer 18: type, profession and level, each a VarInt.
#[test]
fn villager_data_goes_over_the_wire() {
    use blazerod_protocol::play::entity::EntityValue;
    use blazerod_protocol::{Decode, Encode, Reader};
    let data = EntityValue::VillagerData {
        kind: 2,
        profession: 5,
        level: 200,
    };
    let mut bytes = Vec::new();
    data.encode(&mut bytes).unwrap();
    assert_eq!(bytes, [18, 2, 5, 200, 1]);
    assert_eq!(EntityValue::decode(&mut Reader::new(&bytes)).unwrap(), data);
}

/// A villager whose data names this type and this job.
fn said(kind: &str, job: &str) -> Mob {
    let mut data = Compound::new();
    data.insert("type", Tag::String(kind.into()));
    data.insert("profession", Tag::String(job.into()));
    let mut mob = villager();
    mob.set_tag("VillagerData", Tag::Compound(data));
    mob
}

#[test]
fn a_name_without_its_namespace_is_one_of_the_game() {
    let full = said("minecraft:snow", "minecraft:farmer");
    assert_ne!(full.villager_data(), Mob::UNSETTLED);
    let typed = said("snow", "farmer");
    assert_eq!(typed.villager_data(), full.villager_data());
    let other = said("mine:snow", "mine:farmer");
    assert_eq!(other.villager_data(), Mob::UNSETTLED);
}

#[test]
fn a_young_one_has_the_look_of_the_place_or_of_its_parent() {
    let parent = said("minecraft:desert", "minecraft:farmer");
    let jungle = WORLDGEN_BIOME.registry.id("minecraft:jungle");
    let born = |draw| {
        let mut young = villager();
        young.born_to(&parent, jungle, draw);
        young.villager_data()
    };
    let none = job_id("minecraft:none");
    let place = [type_id("minecraft:jungle"), none, 1];
    let of_it = [type_id("minecraft:desert"), none, 1];
    assert_eq!(born(0.0), place);
    assert_eq!(born(0.499), place);
    assert_eq!(born(0.5), of_it);
    assert_eq!(born(0.999), of_it);
}
