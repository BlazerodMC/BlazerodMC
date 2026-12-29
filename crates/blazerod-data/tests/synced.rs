//! Consistency of the synced data. Their bytes are compared with vanilla in `blazerod-protocol`.

use blazerod_data::{REGISTRIES, synced};

#[test]
fn entries_are_found_by_name() {
    assert_eq!(synced::REGISTRIES.len(), 34);
    for registry in synced::REGISTRIES {
        let names = &registry.registry;
        assert_eq!(names.entries.len(), registry.values.len(), "{}", names.name);
        for (id, name) in names.entries.iter().enumerate() {
            assert_eq!(names.id(name).map(usize::from), Some(id), "{name}");
        }
    }
    for (registry, name) in [
        (&synced::WORLDGEN_BIOME, "minecraft:plains"),
        (&synced::DIMENSION_TYPE, "minecraft:overworld"),
        (&synced::DAMAGE_TYPE, "minecraft:generic"),
    ] {
        assert!(registry.registry.id(name).is_some(), "{name}");
    }
}

#[test]
fn tag_ids_exist_in_their_registry() {
    assert_eq!(synced::TAGS.len(), 16);
    for tags in synced::TAGS {
        let synced = synced::REGISTRIES.iter().map(|r| &r.registry);
        let registry = synced
            .chain(REGISTRIES.iter().copied())
            .find(|r| r.name == tags.registry)
            .unwrap_or_else(|| panic!("{}", tags.registry));
        for (name, ids) in tags.tags {
            let valid = |&id: &u16| usize::from(id) < registry.entries.len();
            assert!(ids.iter().all(valid), "{name}");
        }
    }
}
