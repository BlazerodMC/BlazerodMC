//! Light of the flat world. The expected values are those of the vanilla 26.4.1 light engine, run
//! outside the repository on the same layers.

use blazerod_data::Block;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::light::{ChunkLight, SectionLight};

fn light(layers: &[(u16, Block)], has_sky_light: bool) -> ChunkLight {
    let layers = layers
        .iter()
        .map(|&(height, block)| Layer { height, block })
        .collect();
    let settings = FlatSettings { layers, biome: 0 };
    settings.generator(-64, 384, 1).light(has_sky_light)
}

/// The 16 levels of a section, bottom to top; `None` if it is absent.
fn levels(section: &SectionLight) -> Option<[u8; 16]> {
    match section {
        SectionLight::Absent => None,
        SectionLight::Uniform(level) => Some([*level; 16]),
        SectionLight::Data(data) | SectionLight::Waiting(data) => Some(std::array::from_fn(|y| {
            let slice = &data[y * 128..][..128];
            assert!(slice.iter().all(|&b| b == slice[0] && b >> 4 == b & 15));
            slice[0] & 15
        })),
    }
}

#[test]
fn default_flat_world() {
    let light = light(
        &[
            (1, Block::BEDROCK),
            (2, Block::DIRT),
            (1, Block::GRASS_BLOCK),
        ],
        true,
    );
    assert_eq!((light.sky.len(), light.block.len()), (26, 26));
    assert_eq!(light.sky[0], SectionLight::Uniform(0));
    let ground = std::array::from_fn(|y| if y < 4 { 0 } else { 15 });
    assert_eq!(levels(&light.sky[1]), Some(ground));
    assert_eq!(light.sky[2], SectionLight::Uniform(15));
    for section in &light.block[..3] {
        assert_eq!(*section, SectionLight::Uniform(0));
    }
    let rest = light.sky[3..].iter().chain(&light.block[3..]);
    assert!(rest.into_iter().all(|s| *s == SectionLight::Absent));
}

#[test]
fn light_crosses_transparent_layers_and_leaves_emitters() {
    let light = light(
        &[(1, Block::GLOWSTONE), (3, Block::GLASS), (2, Block::WATER)],
        true,
    );
    // Under water (y = 4 and 5) the sky loses 1 per block, then 1 per block of glass.
    let sky = levels(&light.sky[1]).unwrap();
    assert_eq!(sky[..7], [0, 10, 11, 12, 13, 14, 15]);
    let block = levels(&light.block[1]).unwrap();
    assert_eq!(block[..8], [15, 14, 13, 12, 11, 10, 9, 8]);
    // Glowstone also lights below the world.
    let below = levels(&light.block[0]).unwrap();
    assert_eq!((below[15], below[0]), (14, 0));
}

#[test]
fn partial_shapes_stop_light_on_their_full_face_only() {
    // The default bottom slab has a full bottom face and an empty top face.
    let light = light(&[(1, Block::GLOWSTONE), (1, Block::OAK_SLAB)], true);
    let block = levels(&light.block[1]).unwrap();
    assert_eq!(block[..3], [15, 0, 0]);
    let sky = levels(&light.sky[1]).unwrap();
    assert_eq!(sky[..3], [0, 15, 15]);
}

#[test]
fn no_sky_light_and_empty_world() {
    let nether = light(&[(1, Block::BEDROCK)], false);
    assert!(nether.sky.iter().all(|s| *s == SectionLight::Absent));
    assert_eq!(nether.block[1], SectionLight::Uniform(0));
    let void = light(&[], true);
    let mut all = void.sky.iter().chain(&void.block);
    assert!(all.all(|s| *s == SectionLight::Absent));
}

#[test]
fn a_slab_ceiling_stops_the_sky_by_its_shape() {
    // The slab does not dampen: only its full bottom face stops the sky.
    let light = light(&[(1, Block::AIR), (1, Block::OAK_SLAB)], true);
    let sky = levels(&light.sky[1]).unwrap();
    assert_eq!(sky[..3], [0, 15, 15]);
}

#[test]
fn no_contact_stops_the_sky_under_the_world() {
    let light = light(&[(1, Block::OAK_SLAB)], true);
    assert_eq!(light.sky[0], SectionLight::Uniform(15));
}

#[test]
fn no_contact_stops_the_sky_above_an_empty_section() {
    // The same slab stops the sky one block higher, in a section that is no longer empty.
    let low = light(&[(48, Block::AIR), (1, Block::OAK_SLAB)], true);
    assert_eq!(low.sky[3], SectionLight::Uniform(15));
    let high = light(&[(49, Block::AIR), (1, Block::OAK_SLAB)], true);
    assert_eq!(high.sky[3], SectionLight::Uniform(0));
}
