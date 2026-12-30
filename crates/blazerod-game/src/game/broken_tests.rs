//! A block with something in it, however it goes: nothing of what it holds is lost, and
//! nothing is there twice.

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::breaking::tests::dig;
use crate::game::movement::tests::world;
use crate::game::{Game, Interaction};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const AT: [i32; 3] = [2, -60, 0];
/// How many are put in, where the block takes more than one.
const PUT: i32 = 5;

/// How a block with something in it takes it.
#[derive(Debug, Clone, Copy)]
enum Holds {
    /// The slots of a container, held in memory and written later.
    Slots,
    /// The food of a campfire, held too.
    Food,
    /// A field of its entry with one stack, or a list of them.
    Field(&'static str),
    List(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    Hand(GameType),
    Command,
    Piston,
    /// What water and whatever else destroys does: the drops, then the block gives way.
    Destroyed,
    /// A blast from beside it, whose drops do not decay.
    Exploded,
}

const BLOCKS: [(&str, Holds, Item); 19] = [
    ("chest", Holds::Slots, Item::DIAMOND),
    ("trapped_chest", Holds::Slots, Item::DIAMOND),
    ("copper_chest", Holds::Slots, Item::DIAMOND),
    ("barrel", Holds::Slots, Item::DIAMOND),
    ("hopper", Holds::Slots, Item::DIAMOND),
    ("dropper", Holds::Slots, Item::DIAMOND),
    ("dispenser", Holds::Slots, Item::DIAMOND),
    ("furnace", Holds::Slots, Item::DIAMOND),
    ("blast_furnace", Holds::Slots, Item::DIAMOND),
    ("smoker", Holds::Slots, Item::DIAMOND),
    ("brewing_stand", Holds::Slots, Item::DIAMOND),
    ("shulker_box", Holds::Slots, Item::DIAMOND),
    ("red_shulker_box", Holds::Slots, Item::DIAMOND),
    ("campfire", Holds::Food, Item::BEEF),
    ("soul_campfire", Holds::Food, Item::BEEF),
    ("decorated_pot", Holds::Field("item"), Item::DIAMOND),
    ("jukebox", Holds::Field("RecordItem"), Item::MUSIC_DISC_CAT),
    ("lectern", Holds::Field("Book"), Item::WRITTEN_BOOK),
    ("chiseled_bookshelf", Holds::List("Items"), Item::BOOK),
];

fn put(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, UPDATE_ALL);
}

fn state_at(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("loaded")
}

/// Writes a block elsewhere in the chunk, which has what is held written in the entries.
fn write_elsewhere(game: &mut Game) {
    put(game, [8, -50, 8], Block::STONE.default_state());
}

/// Puts `item` in the block at [`AT`], and returns how many.
fn fill(game: &mut Game, holds: Holds, item: Item) -> i32 {
    match holds {
        Holds::Slots => {
            let mut slots = game.chunks.container(AT).unwrap().to_vec();
            slots[0] = Slot::Stack(Stack::plain(item, PUT));
            game.chunks.set_container(AT, &slots);
            PUT
        }
        Holds::Food => {
            let food = Stack::plain(item, 1);
            assert!(game.chunks.place_food(AT, &food));
            assert!(game.chunks.place_food(AT, &food));
            2
        }
        Holds::Field(key) | Holds::List(key) => {
            let mut stack = Compound::new();
            stack.insert("id", Tag::String(item.name().into()));
            stack.insert("count", Tag::Int(1));
            let value = match holds {
                Holds::List(_) => {
                    stack.insert("Slot", Tag::Byte(0));
                    Tag::List(vec![Tag::Compound(stack)])
                }
                _ => Tag::Compound(stack),
            };
            let mut entity = game.chunks.block_entity(AT).cloned().unwrap_or_default();
            entity.insert(key, value);
            for (key, value) in ["x", "y", "z"].into_iter().zip(AT) {
                entity.insert(key, Tag::Int(value));
            }
            game.chunks.keep_block_entity(AT, entity);
            1
        }
    }
}

/// Every `item` which lies on the ground, those inside a dropped box counted too.
pub(in crate::game) fn lying(game: &Game, item: Item) -> i32 {
    let inside = |stack: &Stack| -> i32 {
        let Some(Tag::Compound(components)) = stack.kind.raw.get("components") else {
            return 0;
        };
        let Some(Tag::List(entries)) = components.get("minecraft:container") else {
            return 0;
        };
        let held = entries.iter().filter_map(|entry| match entry {
            Tag::Compound(entry) => match entry.get("item")? {
                Tag::Compound(held) => Some(held),
                _ => None,
            },
            _ => None,
        });
        held.filter(|held| held.get("id") == Some(&Tag::String(item.name().into())))
            .map(|held| held.get("count").and_then(Tag::as_int).unwrap_or(1))
            .sum()
    };
    let stacks = game.items().iter().map(|entity| &entity.stack);
    stacks
        .map(|stack| {
            let own = if stack.kind.item == item {
                stack.count
            } else {
                0
            };
            own + inside(stack)
        })
        .sum()
}

/// A world with `block` at [`AT`] and a player two blocks away.
fn standing(block: Block, way: Way) -> (Game, i32) {
    let mode = match way {
        Way::Hand(mode) => mode,
        _ => GameType::Spectator,
    };
    let (mut game, id) = world(mode, &[]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [0.5, f64::from(AT[1]), 0.5];
    player.on_ground = true;
    put(&mut game, AT, block.default_state());
    (game, id)
}

/// Takes the block at [`AT`] away.
fn go(game: &mut Game, id: i32, way: Way, then: impl FnOnce(&mut Game)) {
    let [x, y, z] = AT;
    let at = BlockPos { x, y, z };
    let before = state_at(game, AT).block();
    match way {
        Way::Hand(_) => {
            then(game);
            dig(game, id, Kind::StartDestroyBlock, at, 1);
            dig(game, id, Kind::StopDestroyBlock, at, 2);
            for _ in 0..600 {
                if state_at(game, AT).block() != before {
                    break;
                }
                game.tick();
            }
        }
        Way::Command => {
            then(game);
            game.run_console(&format!("setblock {x} {y} {z} air destroy"), true);
        }
        Way::Destroyed => {
            then(game);
            game.chunks.destroy(AT, state_at(game, AT));
            put(game, AT, Block::AIR.default_state());
            game.tick();
        }
        Way::Exploded => {
            then(game);
            let [x, y, z] = AT.map(f64::from);
            game.explode([x + 1.5, y + 0.5, z + 0.5], 4.0, Interaction::Tnt);
            game.tick();
        }
        Way::Piston => {
            let piston = Block::PISTON.default_state();
            let piston = piston.with_property("facing", "east").unwrap();
            put(game, [x - 1, y, z], piston);
            put(game, [x - 2, y, z], Block::REDSTONE_BLOCK.default_state());
            // The piston moves later in the tick: the last block has been written.
            then(game);
            // Block events come late in a tick: what drops is there after the next.
            game.tick();
            game.tick();
        }
    }
    assert_ne!(state_at(game, AT).block(), before, "{way:?}");
}

#[test]
fn what_a_block_holds_drops_once_however_it_goes() {
    let ways = [
        Way::Hand(GameType::Survival),
        Way::Hand(GameType::Creative),
        Way::Command,
        Way::Destroyed,
        Way::Piston,
        Way::Exploded,
    ];
    let mut wrong = Vec::new();
    for (name, holds, item) in BLOCKS {
        let block = Block::from_name(&format!("minecraft:{name}")).unwrap();
        let pushed = name.ends_with("shulker_box") || name == "decorated_pot";
        for way in ways {
            if way == Way::Piston && !pushed {
                continue;
            }
            // What is held is written in the entry, or not yet; or it has been taken out
            // again since the entry was written.
            for (filled_written, emptied) in [(false, false), (true, false), (true, true)] {
                if emptied && !matches!(holds, Holds::Slots) {
                    continue;
                }
                let (mut game, id) = standing(block, way);
                let mut expected = 0;
                go(&mut game, id, way, |game| {
                    expected = fill(game, holds, item);
                    if filled_written {
                        write_elsewhere(game);
                    }
                    if emptied {
                        let slots = game.chunks.container(AT).unwrap().len();
                        game.chunks.set_container(AT, &vec![Slot::Empty; slots]);
                        expected = 0;
                    }
                });
                let found = lying(&game, item);
                if found != expected {
                    let case = format!("{name} {way:?} written {filled_written}");
                    wrong.push(format!("{case} emptied {emptied}: {found} for {expected}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
