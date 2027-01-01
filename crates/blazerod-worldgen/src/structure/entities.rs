//! The entities of the templates of jigsaw pieces (`StructureTemplate.placeEntities`):
//! whoever lives in a village, written into its chunk as it was saved in the template, at
//! its new place, with a new UUID and finished as a creature of a structure is. Vanilla
//! makes the entity and then saves it: it reads this and writes its own back.

mod finalize;

pub use finalize::{hoglin_young, sheep_color};

use blazerod_data::Template;
use blazerod_nbt::{Compound, Tag};

use super::{BoundingBox, pool::turned_place, template::Rotation};
use crate::biome::hash_seed;
use crate::random::{LegacyRandom, PositionalFactory, RandomSource, position_seed};
use crate::region::Region;

/// The most an entity of one of vanilla's templates takes.
const QUOTA: u64 = 1 << 20;

/// Those of `template`, its corner at `position` and turned, whose block is in `bounds`.
pub(super) fn place(
    region: &mut Region<'_>,
    template: &Template,
    position: [i32; 3],
    rotation: Rotation,
    bounds: BoundingBox,
    seed: i64,
    level_random: &PositionalFactory,
) {
    let zoom_seed = hash_seed(seed);
    for (index, entity) in template.entities.iter().enumerate() {
        let block = turned_place(entity.block, rotation);
        let block = [0, 1, 2].map(|a| position[a].wrapping_add(block[a]));
        if !bounds.contains(block) {
            continue;
        }
        let Ok((mut saved, _)) = blazerod_nbt::read_named(entity.nbt, QUOTA) else {
            continue;
        };
        let turned = turned_point(entity.pos, rotation);
        let pos = [0, 1, 2].map(|a| f64::from(position[a]) + turned[a]);
        saved.insert("Pos", Tag::List(pos.map(Tag::Double).to_vec()));
        turn_yaw(&mut saved, rotation);
        // Vanilla draws it from a generator of no seed: any unlike the others will do.
        let at = position_seed(block[0], block[1], block[2]) ^ seed;
        let uuid = uuid(&mut LegacyRandom::new(at.wrapping_add(index as i64)));
        saved.insert("UUID", Tag::IntArray(uuid));
        finalize::upgrade(&mut saved);
        finalize::finalize(&mut saved, region, level_random, zoom_seed, pos);
        region.add_entity(block, saved);
    }
}

/// `StructureTemplate.transform` of a point within its block, without pivot nor mirror.
fn turned_point([x, y, z]: [f64; 3], rotation: Rotation) -> [f64; 3] {
    let [x, z] = match rotation {
        Rotation::None => [x, z],
        Rotation::Quarter => [1.0 - z, x],
        Rotation::Half => [1.0 - x, 1.0 - z],
        Rotation::ThreeQuarters => [z, 1.0 - x],
    };
    [x, y, z]
}

/// `Entity.rotate`: the yaw between -180 and 180, then turned. One saved without any faces
/// zero, as `Entity.load` reads it (the camel of the desert).
fn turn_yaw(saved: &mut Compound, rotation: Rotation) {
    let angles = match saved.get("Rotation") {
        Some(Tag::List(angles)) => angles.as_slice(),
        _ => &[],
    };
    let (yaw, pitch) = match angles {
        [Tag::Float(yaw), Tag::Float(pitch)] => (*yaw, *pitch),
        _ => (0.0, 0.0),
    };
    let wrapped = (yaw + 180.0).rem_euclid(360.0) - 180.0;
    let quarters = match rotation {
        Rotation::None => 0.0,
        Rotation::Quarter => 90.0,
        Rotation::Half => 180.0,
        Rotation::ThreeQuarters => 270.0,
    };
    let angles = vec![Tag::Float(wrapped + quarters), Tag::Float(pitch)];
    saved.insert("Rotation", Tag::List(angles));
}

/// `Mth.createInsecureUUID`, in the four ints of its saved form.
pub(super) fn uuid(random: &mut impl RandomSource) -> Vec<i32> {
    let most = random.next_long() & -61441 | 16384;
    let least = random.next_long() & 0x3FFF_FFFF_FFFF_FFFF | i64::MIN;
    let ints = [most >> 32, most, least >> 32, least];
    ints.iter().map(|&int| int as i32).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_data::{Block, BlockState, TEMPLATES};
    use blazerod_world::{
        ChunkPos,
        chunk::Chunk,
        section::{Biomes, Blocks, Section},
    };

    use super::*;
    use crate::region::ProtoChunk;

    const FACTORY: PositionalFactory = PositionalFactory::Legacy { seed: 3 };

    fn air() -> [ProtoChunk; 9] {
        biomes(0)
    }

    fn biomes(biome: u16) -> [ProtoChunk; 9] {
        let count = blazerod_data::synced::WORLDGEN_BIOME.registry.entries.len() as u16;
        std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let sections = (0..24).map(|_| {
                let air = Block::AIR.default_state().id();
                let blocks = Blocks::new(air, BlockState::COUNT);
                Arc::new(Section::from_parts(blocks, Biomes::new(biome, count)))
            });
            ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
        })
    }

    fn doubles(tag: Option<&Tag>) -> Vec<f64> {
        let Some(Tag::List(list)) = tag else {
            panic!("{tag:?}")
        };
        let double = |tag: &Tag| match tag {
            Tag::Double(value) => *value,
            Tag::Float(value) => f64::from(*value),
            other => panic!("{other:?}"),
        };
        list.iter().map(double).collect()
    }

    /// The cows of a pen, in each of its four turns: where `StructureTemplate.transform`
    /// has them, their yaw turned with them, the rest as the template saved it.
    #[test]
    fn the_cows_of_a_pen_turn_with_it() {
        let name = "minecraft:village/common/animals/cows_1";
        let (_, template) = TEMPLATES.iter().find(|t| t.0 == name).unwrap();
        assert_eq!(template.entities.len(), 2);
        let [x, y, z] = template.entities[0].pos;
        let turns = [
            (Rotation::None, [x, z], 0.0),
            (Rotation::Quarter, [1.0 - z, x], 90.0),
            (Rotation::Half, [1.0 - x, 1.0 - z], 180.0),
            (Rotation::ThreeQuarters, [z, 1.0 - x], 270.0),
        ];
        let (saved, _) = blazerod_nbt::read_named(template.entities[0].nbt, QUOTA).unwrap();
        let before = doubles(saved.get("Rotation"));
        for (rotation, [turned_x, turned_z], quarters) in turns {
            let mut protos = air();
            let bounds = BoundingBox {
                min: [0, -64, 0],
                max: [15, 319, 15],
            };
            let region = &mut Region::new(&mut protos);
            place(region, template, [8, 64, 8], rotation, bounds, 7, &FACTORY);
            let cows = &protos[4].entities;
            assert_eq!(cows.len(), 2, "{rotation:?}");
            let pos = [8.0 + turned_x, 64.0 + y, 8.0 + turned_z];
            assert_eq!(doubles(cows[0].get("Pos")), pos, "{rotation:?}");
            let wrapped = (before[0] + 180.0).rem_euclid(360.0) - 180.0;
            let yaw = doubles(cows[0].get("Rotation"));
            assert!((yaw[0] - wrapped - quarters).abs() < 1e-4, "{yaw:?}");
            assert_eq!(yaw[1], before[1]);
            assert_eq!(cows[0].get("id"), saved.get("id"));
            assert_eq!(cows[0].get("Health"), saved.get("Health"));
            let uuid = |cow: &Compound| match cow.get("UUID") {
                Some(Tag::IntArray(ints)) => ints.clone(),
                other => panic!("{other:?}"),
            };
            assert_ne!(uuid(&cows[0]), uuid(&cows[1]));
            assert_ne!(Some(&Tag::IntArray(uuid(&cows[0]))), saved.get("UUID"));
            // Version 4, variant 2.
            assert_eq!(uuid(&cows[0])[1] as u32 >> 12 & 15, 4);
            assert_eq!(uuid(&cows[0])[2] as u32 >> 30, 2);
        }
    }

    /// The zoom is that of the hashed seed (`BiomeManager.obfuscateSeed`): a cow just east of
    /// a desert is warm where that zoom gives its block a quart of the desert.
    #[test]
    fn a_cow_by_a_border_is_of_the_biome_the_hashed_seed_zooms_to() {
        let name = "minecraft:village/common/animals/cows_1";
        let (_, template) = TEMPLATES.iter().find(|t| t.0 == name).unwrap();
        let [x, y, z] = template.entities[0].block;
        let at = [0, 64 + y, 8 + z];
        let id = |name| {
            let biomes = &blazerod_data::synced::WORLDGEN_BIOME.registry;
            biomes.id(name).unwrap()
        };
        let [plains, desert] = [id("minecraft:plains"), id("minecraft:desert")];
        for seed in 0..64 {
            let mut protos = biomes(plains);
            protos[3] = biomes(desert)[3].clone();
            let bounds = BoundingBox {
                min: [0, -64, 0],
                max: [15, 319, 15],
            };
            let region = &mut Region::new(&mut protos);
            let position = [-x, 64, 8];
            place(
                region,
                template,
                position,
                Rotation::None,
                bounds,
                seed,
                &FACTORY,
            );
            let [qx, ..] = crate::biome::zoom(hash_seed(seed), at[0], at[1], at[2]);
            let variant = protos[4].entities[0].get("variant");
            let warm = Tag::String("minecraft:warm".into());
            assert_eq!(variant == Some(&warm), qx < 0, "{seed}");
        }
    }

    #[test]
    fn a_camel_saved_without_a_rotation_is_turned_from_zero() {
        let name = "minecraft:village/desert/camel_spawn";
        let (_, template) = TEMPLATES.iter().find(|t| t.0 == name).unwrap();
        let mut protos = air();
        let bounds = BoundingBox {
            min: [0, -64, 0],
            max: [15, 319, 15],
        };
        let region = &mut Region::new(&mut protos);
        let turn = Rotation::ThreeQuarters;
        place(region, template, [8, 64, 8], turn, bounds, 7, &FACTORY);
        let turned = protos[4].entities[0].get("Rotation");
        let angles = [270.0, 0.0].map(Tag::Float).to_vec();
        assert_eq!(turned, Some(&Tag::List(angles)));
    }

    /// Only those whose block is in the part being written, whichever side they are out.
    #[test]
    fn an_entity_out_of_the_chunk_is_left_to_another() {
        let name = "minecraft:village/common/animals/cows_1";
        let (_, template) = TEMPLATES.iter().find(|t| t.0 == name).unwrap();
        let [x, y, z] = template.entities[0].block;
        let at = [8 + x, 64 + y, 8 + z];
        let count = |min: [i32; 3], max: [i32; 3]| {
            let mut protos = air();
            let bounds = BoundingBox { min, max };
            let region = &mut Region::new(&mut protos);
            place(
                region,
                template,
                [8, 64, 8],
                Rotation::None,
                bounds,
                7,
                &FACTORY,
            );
            protos[4].entities.len()
        };
        // Both cows of this pen may stand in one block.
        let there = template
            .entities
            .iter()
            .filter(|e| e.block == [x, y, z])
            .count();
        assert_eq!(count(at, at), there);
        for axis in 0..3 {
            let mut over = at;
            over[axis] += 1;
            let mut under = at;
            under[axis] -= 1;
            assert_eq!(count(over, over), 0, "{axis}");
            assert_eq!(count(under, under), 0, "{axis}");
        }
    }
}
