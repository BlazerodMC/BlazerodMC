//! Sky light on hand-written cases. The comparison with vanilla is in `light_vectors.rs`.

use std::sync::Arc;

use blazerod_data::Block;
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::{ChunkLight, LightArea, LightEngine, SectionLight, SkySources};
use blazerod_world::section::Section;

/// Three sections from 0, with a stone floor at `y = 3`.
fn floor(x: i32) -> (Chunk, ChunkLight, SkySources) {
    let empty = Arc::new(Section::new(0, 1));
    let mut chunk = Chunk::new(ChunkPos { x, z: 0 }, 0, vec![empty; 3]);
    for (dx, z) in (0..256).map(|i| (i % 16, i / 16)) {
        chunk.set_block(x * 16 + dx, 3, z, Block::STONE.default_state());
    }
    let sources = SkySources::new(&chunk);
    (chunk, ChunkLight::absent(3), sources)
}

/// The chunks of `chunks`, the only ones loaded.
fn area(chunks: &mut [(Chunk, ChunkLight, SkySources)]) -> LightArea<'_> {
    let loaded: Vec<ChunkPos> = chunks.iter().map(|c| c.0.pos()).collect();
    let chunks = chunks.iter_mut().map(|(c, l, s)| (&*c, l, &*s));
    LightArea::sky(chunks, move |pos| loaded.contains(&pos))
}

fn lit(chunks: &mut [(Chunk, ChunkLight, SkySources)]) {
    let all: Vec<ChunkPos> = chunks.iter().map(|c| c.0.pos()).collect();
    let mut engine = LightEngine::default();
    engine.initialize(&mut area(chunks), &all);
    engine.light(&mut area(chunks), &all);
}

fn array(light: &SectionLight) -> &Arc<[u8; 2048]> {
    match light {
        SectionLight::Data(data) | SectionLight::Waiting(data) => data,
        other => panic!("no array: {other:?}"),
    }
}

#[test]
fn uniform_arrays_are_shared_and_the_block_layer_is_untouched() {
    let mut chunks = [floor(0), floor(1)];
    lit(&mut chunks);
    let (first, second) = (&chunks[0].1, &chunks[1].1);
    // Above the floor, everything is 15, in a single array.
    assert!(array(&first.sky[2]).iter().all(|&byte| byte == 0xff));
    assert!(Arc::ptr_eq(array(&first.sky[2]), array(&second.sky[2])));
    // Below the floor nothing is written: no array at all.
    assert_eq!(first.sky[0], SectionLight::Uniform(0));
    // Without a call for blocks, their layer stays empty: a dimension without sky does the opposite
    // and never asks for [`LightArea::sky`].
    assert!(first.block.iter().all(|s| *s == SectionLight::Absent));
}

#[test]
fn a_change_reported_after_its_chunk_left_is_ignored() {
    let mut chunks = [floor(1), floor(2)];
    lit(&mut chunks);
    let before = chunks[0].1.clone();
    // Chunk 0 is gone: the window, built on chunk 1 only, does not cover everything loaded around
    // it.
    let chunks_loaded = |pos: ChunkPos| pos.x == 1 || pos.x == 2;
    let view = chunks[..1].iter_mut().map(|(c, l, s)| (&*c, l, &*s));
    let mut area = LightArea::sky(view, chunks_loaded);
    let changed = LightEngine::default()
        .update(&mut area, &[[5, 3, 5]], &[[0, 0, 0]])
        .to_vec();
    drop(area);
    assert_eq!(changed, []);
    assert_eq!(chunks[0].1, before);
}

#[test]
fn saved_light_is_kept_without_being_computed_again() {
    let mut chunks = [floor(0)];
    let saved = SectionLight::Data(Arc::new([0x77; 2048]));
    chunks[0].1.sky[1] = saved.clone();
    let pos = chunks[0].0.pos();
    LightEngine::default().load(&mut area(&mut chunks), &[pos]);
    let sky = &chunks[0].1.sky;
    assert_eq!(sky[1], saved);
    // Without data: 15 above the sources, and nothing beyond the kept sections.
    assert_eq!(sky[2], SectionLight::Uniform(15));
    assert_eq!(sky[3], SectionLight::Absent);
}

#[test]
fn a_reloaded_chunk_fills_only_above_its_sources() {
    let pos = ChunkPos { x: 0, z: 0 };
    let mut chunks = [floor(0)];
    LightEngine::default().load(&mut area(&mut chunks), &[pos]);
    // The floor section contains blocks under the source: it is not filled.
    assert_eq!(chunks[0].1.sky[1], SectionLight::Uniform(0));
    assert_eq!(chunks[0].1.sky[2], SectionLight::Uniform(15));

    // A chunk without any contact, kept for its neighbor: vanilla fills nothing in it.
    let empty = Arc::new(Section::new(0, 1));
    let chunk = Chunk::new(pos, 0, vec![empty; 3]);
    let sources = SkySources::new(&chunk);
    let mut chunks = [(chunk, ChunkLight::absent(3), sources), floor(1)];
    LightEngine::default().load(&mut area(&mut chunks), &[pos]);
    let sky = &chunks[0].1.sky;
    assert_eq!(sky[1], SectionLight::Uniform(0));
    assert_eq!(sky[2], SectionLight::Uniform(0));
}

/// The sky level at `x, y, z`, in chunk `0, 0` of a world starting at 0.
fn level(light: &ChunkLight, [x, y, z]: [i32; 3]) -> u8 {
    let cell = ((y & 15) << 8 | z << 4 | x) as usize;
    match &light.sky[(y >> 4) as usize + 1] {
        SectionLight::Data(data) | SectionLight::Waiting(data) => {
            data[cell >> 1] >> (4 * (cell & 1)) & 15
        }
        SectionLight::Uniform(level) => *level,
        SectionLight::Absent => panic!("absent section"),
    }
}

#[test]
fn a_changed_source_gives_its_light_again() {
    let mut chunks = [floor(0)];
    let (chunk, _, sources) = &mut chunks[0];
    let stone = Block::STONE.default_state();
    // A one-block pocket, open only toward a stair that is a sky source.
    for [x, y, z] in [
        [4, 10, 5],
        [5, 9, 5],
        [5, 11, 5],
        [5, 10, 4],
        [5, 10, 6],
        [6, 9, 5],
    ] {
        chunk.set_block(x, y, z, stone);
    }
    let stairs = |facing| {
        let stairs = Block::OAK_STAIRS.default_state();
        stairs.with_property("facing", facing).expect("a direction")
    };
    // The full face of the stair is turned toward the pocket, then it is flipped.
    chunk.set_block(6, 10, 5, stairs("west"));
    *sources = SkySources::new(chunk);
    lit(&mut chunks);
    assert_eq!(level(&chunks[0].1, [5, 10, 5]), 0);

    let (chunk, _, sources) = &mut chunks[0];
    chunk.set_block(6, 10, 5, stairs("east"));
    sources.update(chunk, 6, 10, 5);
    LightEngine::default().update(&mut area(&mut chunks), &[[6, 10, 5]], &[]);
    assert_eq!(level(&chunks[0].1, [5, 10, 5]), 14);
}

#[test]
fn updating_sources_only_looks_at_the_contacts_of_the_block() {
    let empty = Arc::new(Section::new(0, 1));
    let mut chunk = Chunk::new(ChunkPos { x: 0, z: 0 }, 0, vec![empty; 3]);
    // A bottom slab above an empty section: [`SkySources::new`] skips this contact.
    let slab = Block::OAK_SLAB.default_state();
    let slab = slab.with_property("type", "bottom").expect("a slab");
    chunk.set_block(5, 16, 5, slab);
    let mut sources = SkySources::new(&chunk);
    assert_eq!(sources.lowest(5, 5), i32::MIN);
    // A torch much higher: vanilla does not go back down to look for the skipped contact.
    chunk.set_block(5, 40, 5, Block::TORCH.default_state());
    sources.update(&chunk, 5, 40, 5);
    assert_eq!(sources.lowest(5, 5), i32::MIN);
}

/// What saving a chunk then reading it back gives: one array per section that is not empty.
fn resaved(light: &ChunkLight) -> ChunkLight {
    let layer = |sections: &[SectionLight]| {
        let sections = sections.iter().map(|section| match section {
            SectionLight::Absent | SectionLight::Uniform(0) => SectionLight::Absent,
            SectionLight::Uniform(level) => SectionLight::Data(Arc::new([level * 0x11; 2048])),
            SectionLight::Data(data) | SectionLight::Waiting(data) => {
                SectionLight::Data(data.clone())
            }
        });
        sections.collect()
    };
    ChunkLight {
        sky: layer(&light.sky),
        block: layer(&light.block),
    }
}

#[test]
fn saved_light_of_an_unkept_section_outlives_a_neighbour_leaving() {
    let empty = Arc::new(Section::new(0, 1));
    let mut chunks = [0, 1, 2].map(|x| {
        let chunk = Chunk::new(ChunkPos { x, z: 1 }, 0, vec![empty.clone(); 4]);
        let sources = SkySources::new(&chunk);
        (chunk, ChunkLight::absent(4), sources)
    });
    let glowstone = Block::GLOWSTONE.default_state();
    chunks[2].0.set_block(32, 40, 24, glowstone);
    chunks[2].2 = SkySources::new(&chunks[2].0);
    let [west, middle, east] = chunks.each_ref().map(|c| c.0.pos());
    let mut engine = LightEngine::default();
    let all = [west, middle, east];
    let view = chunks.iter_mut().map(|(c, l, _)| (&*c, l));
    let mut view = LightArea::new(view, |p| all.contains(&p));
    engine.initialize(&mut view, &all);
    engine.light(&mut view, &all);
    drop(view);
    lit(&mut chunks);
    let saved = chunks.each_ref().map(|c| resaved(&c.1));
    for (chunk, saved) in chunks.iter_mut().zip(&saved) {
        chunk.1 = saved.clone();
    }

    let mut loaded: Vec<ChunkPos> = Vec::new();
    let steps = [(middle, true), (west, true), (west, false), (east, true)];
    for (pos, arrives) in steps {
        if arrives {
            loaded.push(pos);
        } else {
            loaded.retain(|&p| p != pos);
        }
        for sky in [false, true] {
            let is_loaded = |p: ChunkPos| loaded.contains(&p);
            let view = chunks.iter_mut().filter(|c| loaded.contains(&c.0.pos()));
            let mut area = if sky {
                LightArea::sky(view.map(|(c, l, s)| (&*c, l, &*s)), is_loaded)
            } else {
                LightArea::new(view.map(|(c, l, _)| (&*c, l)), is_loaded)
            };
            if arrives {
                engine.load(&mut area, &[pos]);
            } else {
                engine.remove(&mut area, &[pos]);
            }
        }
    }
    // Nothing changed in the middle chunk: it would be saved as it was read.
    assert_eq!(resaved(&chunks[1].1), saved[1]);
}

/// A floored chunk at `y = 20`, lit, whose saved sky light is retouched before being read back,
/// then a block placed.
fn edited_after_reload(
    before: &[[i32; 3]],
    edit: impl Fn(&mut [SectionLight]),
    placed: [i32; 3],
    state: Block,
) -> ChunkLight {
    let empty = Arc::new(Section::new(0, 1));
    let mut chunk = Chunk::new(ChunkPos { x: 0, z: 0 }, 0, vec![empty; 3]);
    let stone = Block::STONE.default_state();
    for (x, z) in (0..256).map(|i| (i % 16, i / 16)) {
        chunk.set_block(x, 20, z, stone);
    }
    for &[x, y, z] in before {
        chunk.set_block(x, y, z, stone);
    }
    let sources = SkySources::new(&chunk);
    let mut chunks = [(chunk, ChunkLight::absent(3), sources)];
    lit(&mut chunks);
    let mut light = resaved(&chunks[0].1);
    edit(&mut light.sky);
    chunks[0].1 = light;
    let pos = chunks[0].0.pos();
    let mut engine = LightEngine::default();
    engine.load(&mut area(&mut chunks), &[pos]);
    let (chunk, _, sources) = &mut chunks[0];
    let [x, y, z] = placed;
    chunk.set_block(x, y, z, state.default_state());
    sources.update(chunk, x, y, z);
    engine.update(&mut area(&mut chunks), &[placed], &[]);
    let [(_, light, _)] = chunks;
    light
}

#[test]
fn turning_sources_off_stops_at_the_first_block_that_was_not_one() {
    // A 15 saved below the floor is not turned off by a block placed above.
    let full = SectionLight::Data(Arc::new([0xff; 2048]));
    let light = edited_after_reload(&[], |sky| sky[1] = full.clone(), [5, 40, 5], Block::STONE);
    assert_eq!(level(&light, [5, 39, 5]), 14);
    assert_eq!(level(&light, [5, 10, 5]), 15);
}

#[test]
fn turning_sources_on_stops_at_the_first_one() {
    // The block on the new source is already 15: nothing is rewritten higher.
    let dim = SectionLight::Data(Arc::new([0x33; 2048]));
    let light = edited_after_reload(
        &[[0, 40, 0]],
        |sky| sky[3] = dim.clone(),
        [5, 25, 5],
        Block::STONE,
    );
    assert_eq!(level(&light, [5, 26, 5]), 15);
    assert_eq!(level(&light, [5, 40, 5]), 3);
}

#[test]
fn a_batch_of_reloaded_chunks_is_read_one_by_one() {
    let empty = Arc::new(Section::new(0, 1));
    let mut chunks = [1, 0].map(|z| {
        let chunk = Chunk::new(ChunkPos { x: 0, z }, -16, vec![empty.clone(); 7]);
        let sources = SkySources::new(&chunk);
        (chunk, ChunkLight::absent(7), sources)
    });
    let stone = Block::STONE.default_state();
    chunks[0].0.set_block(0, 95, 31, stone);
    chunks[1].0.set_block(15, 85, 11, stone);
    for chunk in &mut chunks {
        chunk.2 = SkySources::new(&chunk.0);
    }
    lit(&mut chunks);
    let mut saved = chunks.each_ref().map(|c| resaved(&c.1));
    // The section under the block of the first chunk no longer has sky data.
    saved[0].sky[6] = SectionLight::Absent;
    let load = |chunks: &mut [(Chunk, ChunkLight, SkySources); 2], batches: &[&[usize]]| {
        for (chunk, saved) in chunks.iter_mut().zip(&saved) {
            chunk.1 = saved.clone();
        }
        let mut engine = LightEngine::default();
        let positions = chunks.each_ref().map(|c| c.0.pos());
        let mut count = 0;
        for batch in batches {
            let read: Vec<ChunkPos> = batch.iter().map(|&i| positions[i]).collect();
            count += read.len();
            engine.load(&mut area(&mut chunks[..count]), &read);
        }
        chunks.each_ref().map(|c| c.1.clone())
    };
    let one_by_one = load(&mut chunks, &[&[0], &[1]]);
    assert_eq!(load(&mut chunks, &[&[0, 1]]), one_by_one);
}

#[test]
fn a_changed_source_does_not_light_the_block_above_it() {
    // The section above is saved dark; the torch is placed just below, in a column of sources. As
    // in vanilla, the source does not light back upward.
    let dark = SectionLight::Data(Arc::new([0; 2048]));
    let edit = |sky: &mut [SectionLight]| sky[3] = dark.clone();
    let light = edited_after_reload(&[], edit, [5, 31, 5], Block::TORCH);
    assert_eq!(level(&light, [5, 31, 5]), 15);
    assert_eq!(level(&light, [5, 32, 5]), 0);
    // Left at an intermediate level, it is not turned off either.
    let dim = SectionLight::Data(Arc::new([0x33; 2048]));
    let edit = |sky: &mut [SectionLight]| sky[3] = dim.clone();
    let light = edited_after_reload(&[], edit, [5, 31, 5], Block::TORCH);
    assert_eq!(level(&light, [5, 32, 5]), 3);
}

/// A neighbor that has arrived but is not yet lit is not taken as lit: its columns below the world
/// stay dark, and lighting one by one gives what lighting all at once gives.
#[test]
fn an_initialized_neighbour_is_not_mistaken_for_a_lit_one() {
    let square = || -> Vec<(Chunk, ChunkLight, SkySources)> {
        (0..25)
            .map(|i| {
                let (chunk, light, _) = floor(i % 5);
                let pos = ChunkPos { x: i % 5, z: i / 5 };
                let chunk = Chunk::new(pos, 0, chunk.sections().to_vec());
                let sources = SkySources::new(&chunk);
                (chunk, light, sources)
            })
            .collect()
    };
    let inner: Vec<ChunkPos> = (0..9)
        .map(|i| ChunkPos {
            x: 1 + i % 3,
            z: 1 + i / 3,
        })
        .collect();

    let mut together = square();
    lit(&mut together);

    let mut chunks = square();
    let all: Vec<ChunkPos> = chunks.iter().map(|c| c.0.pos()).collect();
    let mut engine = LightEngine::default();
    engine.initialize(&mut area(&mut chunks), &all);
    let mut done: Vec<ChunkPos> = Vec::new();
    for &pos in &inner {
        let mut view = area(&mut chunks).lit(|p| done.contains(&p));
        engine.light(&mut view, &[pos]);
        drop(view);
        done.push(pos);
    }

    for &pos in &inner {
        let i = (pos.z * 5 + pos.x) as usize;
        assert_eq!(chunks[i].1.sky, together[i].1.sky, "{pos:?}");
    }
}
