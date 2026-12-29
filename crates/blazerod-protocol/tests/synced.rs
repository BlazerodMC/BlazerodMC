//! The synchronization packets built from `blazerod-data`, compared with those of
//! `SynchronizeRegistriesTask` (vanilla 26.4.1, run outside the repository, registries and tags of
//! `update_tags` sorted by name).

use blazerod_data::synced;
use blazerod_protocol::configuration::{Clientbound as C, KnownPack, synchronization};
use blazerod_protocol::*;
use sha2::{Digest, Sha256};

/// `select_known_packs`, `update_enabled_features`, the `registry_data`, then `update_tags`.
fn packets(client_knows_packs: bool) -> Vec<C<'static>> {
    let mut packets = vec![
        C::SelectKnownPacks(synchronization::select_known_packs()),
        C::UpdateEnabledFeatures(synchronization::enabled_features().unwrap()),
    ];
    let registries = synced::REGISTRIES.iter();
    packets.extend(registries.map(|registry| {
        C::RegistryData(synchronization::registry_data(registry, client_knows_packs).unwrap())
    }));
    packets.push(C::UpdateTags(synchronization::update_tags().unwrap()));
    packets
}

#[test]
fn only_the_exact_list_of_packs_omits_data() {
    let asked = synchronization::select_known_packs().known_packs.0;
    assert!(!asked.is_empty());
    assert!(synchronization::knows_packs(&asked));
    let other = KnownPack {
        namespace: McString("minecraft".into()),
        id: McString("other".into()),
        version: McString(VERSION_NAME.into()),
    };
    let mut another_version = asked.clone();
    another_version[0].version = McString("26.4".into());
    for reply in [
        Vec::new(),
        another_version,
        [asked.clone(), vec![other]].concat(),
        [asked.clone(), asked].concat(),
    ] {
        assert!(!synchronization::knows_packs(&reply), "{reply:?}");
    }
}

#[test]
fn packets_match_vanilla() {
    for (client_knows_packs, expected) in [
        (
            false,
            "2c090b06108e1e3fd057f0f2f203b9885c2a3aa462f03e8fe03eb6bb9fefb19c",
        ),
        (
            true,
            "6326b80fe48d64faa69f051978587b0efd1c8cf80d562d6ebc7bdd621bab40f4",
        ),
    ] {
        let mut hash = Sha256::new();
        for packet in packets(client_knows_packs) {
            let mut bytes = Vec::new();
            packet.encode(&mut bytes).unwrap();
            hash.update(&bytes);
        }
        let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, expected, "known packs: {client_knows_packs}");
    }
}
