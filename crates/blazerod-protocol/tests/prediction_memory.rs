//! A client's stack is read without allocating anything: an 8 MiB packet, a few KB once compressed,
//! can announce millions of components.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use blazerod_data::Item;
use blazerod_data::packets::play::serverbound;
use blazerod_protocol::play::Serverbound;
use blazerod_protocol::{Encode, VarInt};

thread_local! {
    /// Bytes requested by this thread.
    static ASKED: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: everything is delegated to `System`; the counting only reads the requested size.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ASKED.set(ASKED.get() + layout.size());
        // SAFETY: the conditions are those of the caller.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: `pointer` comes from `alloc`, hence from `System`.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn a_creative_stack_allocates_nothing_however_many_entries() {
    const ENTRIES: i32 = 100_000;
    let stone = Item::from_name("minecraft:stone").unwrap();
    let mut body = Vec::new();
    VarInt(serverbound::SET_CREATIVE_MODE_SLOT)
        .encode(&mut body)
        .unwrap();
    36_i16.encode(&mut body).unwrap();
    for value in [1, stone.id().into(), ENTRIES, ENTRIES] {
        VarInt(value).encode(&mut body).unwrap();
    }
    // As many empty values, then removals, of component 0.
    body.resize(body.len() + 3 * ENTRIES as usize, 0);
    let before = ASKED.get();
    let decoded = Serverbound::decode(&body);
    assert_eq!(ASKED.get() - before, 0);
    assert!(matches!(decoded, Ok(Serverbound::SetCreativeModeSlot(_))));
}
