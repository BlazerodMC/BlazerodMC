use blazerod_data::{Block, BlockState, properties};

use crate::block::family::with;
use crate::collision::BlockView;
use crate::command::BlockInput;
use crate::fluid::tests::{chunks_to, put};
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

const AT: [i32; 3] = [4, 80, 4];
const BESIDE: [[i32; 3]; 5] = [[4, 81, 4], [4, 80, 3], [4, 80, 5], [3, 80, 4], [5, 80, 4]];
const BELOW: [i32; 3] = [4, 79, 4];

fn block_at(chunks: &LoadedChunks, [x, y, z]: [i32; 3]) -> Block {
    chunks.block_state(x, y, z).unwrap().block()
}

fn powder() -> BlockState {
    Block::RED_CONCRETE_POWDER.default_state()
}

fn water() -> BlockState {
    Block::WATER.default_state()
}

/// The powder at [`AT`] once `next` has been put at `at`.
fn beside(at: [i32; 3], next: BlockState) -> Block {
    let mut chunks = chunks_to(2);
    put(&mut chunks, AT, powder());
    chunks.change_block(at, next, UPDATE_ALL);
    block_at(&chunks, AT)
}

fn slab(half: &str) -> BlockState {
    let slab = Block::OAK_SLAB.states().find(|state| {
        let has = |wanted| state.properties().any(|p| p == wanted);
        has(("type", half)) && has(("waterlogged", "true"))
    });
    slab.unwrap()
}

#[test]
fn water_beside_or_above_hardens_powder_and_water_below_does_not() {
    for at in BESIDE {
        assert_eq!(beside(at, water()), Block::RED_CONCRETE, "{at:?}");
        // Flowing water too.
        let flowing = with(water(), properties::LEVEL, 7).unwrap();
        assert_eq!(beside(at, flowing), Block::RED_CONCRETE, "{at:?}");
        let lava = Block::LAVA.default_state();
        assert_eq!(beside(at, lava), Block::RED_CONCRETE_POWDER, "{at:?}");
    }
    assert_eq!(beside(BELOW, water()), Block::RED_CONCRETE_POWDER);
}

/// A block which holds water hardens it unless the face towards the powder is whole.
#[test]
fn a_whole_face_keeps_the_water_of_a_block_in() {
    let above = BESIDE[0];
    assert_eq!(beside(above, slab("bottom")), Block::RED_CONCRETE_POWDER);
    assert_eq!(beside(above, slab("top")), Block::RED_CONCRETE);
    for at in &BESIDE[1..] {
        assert_eq!(beside(*at, slab("bottom")), Block::RED_CONCRETE, "{at:?}");
    }
}

#[test]
fn each_colour_hardens_into_its_own_concrete() {
    let mut colours = 0;
    for powder in (0..).map_while(Block::from_id) {
        let Some(name) = powder.name().strip_suffix("_powder") else {
            continue;
        };
        if !name.ends_with("_concrete") {
            continue;
        }
        colours += 1;
        let mut chunks = chunks_to(2);
        put(&mut chunks, AT, water());
        // As `/setblock` writes it.
        let input = BlockInput {
            state: powder.default_state(),
            properties: Vec::new(),
            data: None,
        };
        chunks.place_input(BESIDE[1], &input, UPDATE_CLIENTS, &mut None);
        assert_eq!(block_at(&chunks, BESIDE[1]).name(), name);
    }
    assert_eq!(colours, 16);
}
