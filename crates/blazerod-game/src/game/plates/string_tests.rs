//! Tripwire: two hooks on their posts with string between them, and what walks into it.

use blazerod_data::{Block, BlockState, Item, SoundEvent, properties};
use blazerod_nbt::Compound;
use blazerod_world::save::GameType;

use super::Felt;
use crate::block::Direction;
use crate::collision::{BlockView, Bounds};
use crate::fluid::tests::chunks_to;
use crate::game::Game;
use crate::game::breaking::tests::{dig, hold};
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::{builder, click_face, give};
use crate::inventory::Stack;
use crate::world_change::{UPDATE_ALL, UPDATE_KNOWN_SHAPE};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::ChunkPos;

const Y: i32 = FLOOR as i32;
/// Where the first post stands: the string goes `along` from it.
const POST: [i32; 3] = [8, Y, 8];
/// Near enough to hear the hooks, in no string.
const AWAY: [f64; 3] = [14.5, FLOOR, 14.5];

struct Line {
    game: Game,
    id: i32,
    along: Direction,
    /// The blocks of string.
    long: usize,
}

impl Line {
    fn at(&self, steps: usize) -> [i32; 3] {
        (0..steps).fold(POST, |pos, _| self.along.from(pos))
    }

    fn state(&self, [x, y, z]: [i32; 3]) -> BlockState {
        self.game.chunks.block_state(x, y, z).expect("a chunk")
    }

    fn set(&mut self, at: [i32; 3], state: BlockState) {
        self.game.chunks.change_block(at, state, UPDATE_ALL);
    }

    fn hook(&self, towards: Direction) -> BlockState {
        let hook = Block::TRIPWIRE_HOOK.default_state();
        let name = match towards {
            Direction::East => "east",
            Direction::West => "west",
            Direction::South => "south",
            _ => "north",
        };
        hook.with_property("facing", name).expect("hook")
    }

    /// The posts and hooks, `long` blocks of string between them, a lamp behind the first post.
    fn new(along: Direction, long: usize) -> Self {
        let (game, id) = world(GameType::Creative, &[]);
        let mut line = Self {
            game,
            id,
            along,
            long,
        };
        let stone = Block::STONE.default_state();
        line.set(POST, stone);
        line.set(line.lamp(), Block::REDSTONE_LAMP.default_state());
        line.set(line.at(long + 3), stone);
        line.set(line.at(1), line.hook(along));
        line.set(line.at(long + 2), line.hook(along.opposite()));
        for steps in 0..long {
            line.set(line.at(steps + 2), Block::TRIPWIRE.default_state());
        }
        line.stand(AWAY);
        line.run(1);
        line
    }

    fn lamp(&self) -> [i32; 3] {
        self.along.opposite().from(POST)
    }

    fn stand(&mut self, position: [f64; 3]) {
        let playing = self.game.players.get_mut(&self.id).expect("there");
        playing.player.position = position;
    }

    /// In the middle of the string's block `steps` from the first post.
    fn in_string(&self, steps: usize) -> [f64; 3] {
        let [x, _, z] = self.at(steps);
        [f64::from(x) + 0.5, FLOOR, f64::from(z) + 0.5]
    }

    fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.game.tick();
        }
    }

    /// Whether the hooks, both of them, are strung and feel something.
    fn hooks(&self) -> [[bool; 2]; 2] {
        [1, self.long + 2].map(|steps| {
            let state = self.state(self.at(steps));
            [properties::ATTACHED, properties::POWERED].map(|p| state.get(p) == Some(true))
        })
    }

    fn lit(&self) -> bool {
        self.state(self.lamp()).get(properties::LIT) == Some(true)
    }

    /// The sounds the player has been told of since the last look.
    fn heard(&mut self) -> Vec<(i32, f32, f32)> {
        let told = packets(&mut self.game, self.id);
        let sounds = told.iter().filter_map(|packet| match packet {
            Clientbound::Sound(sound) => {
                Some((sound.sound.registered()?, sound.volume, sound.pitch))
            }
            _ => None,
        });
        sounds.collect()
    }

    fn strung(&self) -> bool {
        (0..self.long)
            .all(|steps| self.state(self.at(steps + 2)).get(properties::ATTACHED) == Some(true))
    }
}

const STRUNG: [[bool; 2]; 2] = [[true, false]; 2];
const PRESSED: [[bool; 2]; 2] = [[true, true]; 2];
const LOOSE: [[bool; 2]; 2] = [[false, false]; 2];

#[test]
fn a_string_between_two_hooks_is_strung_and_gives_a_signal_while_walked_through() {
    for along in [
        Direction::East,
        Direction::West,
        Direction::South,
        Direction::North,
    ] {
        let mut line = Line::new(along, 3);
        assert_eq!(line.hooks(), STRUNG, "{along:?}");
        assert!(line.strung() && !line.lit());
        line.heard();
        line.stand(line.in_string(3));
        line.run(1);
        assert_eq!(line.hooks(), PRESSED, "{along:?}");
        assert!(line.lit());
        let on = i32::from(SoundEvent::BLOCK_TRIPWIRE_CLICK_ON.id());
        let clicks = line.heard().into_iter().filter(|s| s.0 == on);
        assert_eq!(
            clicks.map(|s| (s.1, s.2)).collect::<Vec<_>>(),
            [(0.4, 0.6); 2]
        );
        // Still pressed while they stay, well past the 10 ticks between two looks.
        line.run(25);
        assert_eq!(line.hooks(), PRESSED);
        line.stand(AWAY);
        line.run(25);
        assert_eq!(line.hooks(), STRUNG, "{along:?}");
        assert!(!line.lit());
        let off = i32::from(SoundEvent::BLOCK_TRIPWIRE_CLICK_OFF.id());
        let clicks = line.heard().into_iter().filter(|s| s.0 == off);
        assert_eq!(
            clicks.map(|s| (s.1, s.2)).collect::<Vec<_>>(),
            [(0.4, 0.5); 2]
        );
    }
}

#[test]
fn an_item_is_felt_and_a_spectator_is_not() {
    let mut line = Line::new(Direction::East, 2);
    let sword = Item::from_name("minecraft:iron_sword").expect("item");
    let stack = Stack::new(sword, 1, Compound::new());
    let at = line.in_string(2);
    let mut item = line.game.new_item(at, stack);
    item.velocity = [0.0; 3];
    line.game.add_item(item);
    line.run(2);
    assert_eq!(line.hooks(), PRESSED);

    let mut line = Line::new(Direction::East, 2);
    line.game
        .players
        .get_mut(&line.id)
        .expect("there")
        .player
        .game_mode = GameType::Spectator;
    line.stand(line.in_string(2));
    line.run(2);
    assert_eq!(line.hooks(), STRUNG);
}

#[test]
fn a_strung_string_is_a_thin_line() {
    let mut line = Line::new(Direction::East, 2);
    let [x, _, z] = line.in_string(2);
    for (above, pressed) in [(0.2, false), (0.15, true)] {
        line.stand([x, FLOOR + above, z]);
        line.run(1);
        assert_eq!(line.hooks() == PRESSED, pressed, "{above}");
    }
    // Lifted out of the thin line, still within half a block: it lets go.
    line.stand([x, FLOOR + 0.3, z]);
    line.run(25);
    assert_eq!(line.hooks(), STRUNG);
}

#[test]
fn a_cut_string_gives_a_pulse_but_not_one_disarmed_by_shears() {
    let mut line = Line::new(Direction::East, 3);
    line.set(line.at(3), Block::AIR.default_state());
    // The hooks are told of a string in use, and see that it is gone 10 ticks later.
    assert_eq!(line.hooks(), PRESSED);
    assert!(line.lit());
    line.run(30);
    assert_eq!(line.hooks(), LOOSE);
    assert!(!line.lit());

    let mut line = Line::new(Direction::East, 3);
    let at = line.at(3);
    let state = line.state(at);
    line.game.chunks.disarm_string(at, state);
    line.set(at, Block::AIR.default_state());
    assert!(!line.lit());
    assert_eq!(line.hooks(), LOOSE);
}

#[test]
fn a_hook_which_goes_lets_the_other_go_but_not_the_string() {
    let mut line = Line::new(Direction::East, 3);
    line.set(line.at(1), Block::AIR.default_state());
    let other = line.state(line.at(5));
    assert_eq!(other.get(properties::ATTACHED), Some(false));
    // Vanilla stops as it finds the hook gone, before it comes to the string.
    assert!(line.strung());
}

#[test]
fn hooks_reach_across_forty_blocks_of_string_and_need_at_least_one() {
    for (long, hooks) in [(40, STRUNG), (41, LOOSE), (1, STRUNG), (0, LOOSE)] {
        let line = Line::new(Direction::South, long);
        assert_eq!(line.hooks(), hooks, "{long}");
    }
}

#[test]
fn a_string_without_its_posts_hook_breaks_with_the_post() {
    let mut line = Line::new(Direction::East, 2);
    line.set(POST, Block::AIR.default_state());
    assert!(line.state(line.at(1)).air());
}

#[test]
fn hooks_are_heard_as_they_are_strung_and_as_the_string_is_let_go() {
    let mut line = Line::new(Direction::East, 2);
    let hook = line.at(4);
    line.set(hook, Block::AIR.default_state());
    line.run(30);
    line.heard();
    let back = line.hook(Direction::West);
    line.set(hook, back);
    line.game.chunks.check_hooks(hook, back, false, false, None);
    line.run(1);
    let attach = i32::from(SoundEvent::BLOCK_TRIPWIRE_ATTACH.id());
    let said: Vec<_> = line.heard().into_iter().filter(|s| s.0 == attach).collect();
    assert_eq!(said, [(attach, 0.4, 0.7); 2]);
    // A disarmed string which breaks: no click, the sound of a string let go.
    let at = line.at(2);
    let state = line.state(at);
    line.game.chunks.disarm_string(at, state);
    line.set(at, Block::AIR.default_state());
    line.run(1);
    let detach = i32::from(SoundEvent::BLOCK_TRIPWIRE_DETACH.id());
    let said: Vec<_> = line.heard().into_iter().filter(|s| s.0 == detach).collect();
    assert_eq!(said.len(), 2);
    for (_, _, pitch) in said {
        assert!((1.2 / 1.1..=1.2 / 0.9).contains(&pitch), "{pitch}");
    }
}

#[test]
fn shears_disarm_the_string_they_cut() {
    for (item, hooks) in [("minecraft:shears", LOOSE), ("minecraft:stick", PRESSED)] {
        let mut line = Line::new(Direction::East, 3);
        hold(&mut line.game, line.id, 0, item, None);
        line.stand(line.in_string(1));
        let [x, y, z] = line.at(3);
        let position = BlockPos { x, y, z };
        dig(
            &mut line.game,
            line.id,
            Kind::StartDestroyBlock,
            position,
            1,
        );
        assert!(line.state([x, y, z]).air(), "{item}");
        assert_eq!(line.hooks(), hooks, "{item}");
    }
}

#[test]
fn a_hook_powers_its_sides_but_only_its_post_passes_the_signal_on() {
    let mut line = Line::new(Direction::East, 2);
    let [x, y, z] = line.at(1);
    let beside = [x, y, z + 1];
    // Beyond a stone on the other side of the hook.
    let beyond = [x, y, z - 2];
    line.set([x, y, z - 1], Block::STONE.default_state());
    for lamp in [beside, beyond] {
        line.set(lamp, Block::REDSTONE_LAMP.default_state());
    }
    line.stand(line.in_string(2));
    line.run(2);
    assert_eq!(line.state(beside).get(properties::LIT), Some(true));
    // Asked again, it still gets nothing through the stone beside the hook.
    line.set([x, y + 1, z - 2], Block::STONE.default_state());
    assert_eq!(line.state(beyond).get(properties::LIT), Some(false));
}

#[test]
fn a_player_strings_two_posts() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:string", &[]);
    let [post, other] = [[0, Y, 2], [4, Y, 2]];
    let stone = Block::STONE.default_state();
    for at in [post, other] {
        game.chunks.change_block(at, stone, UPDATE_ALL);
    }
    let hook = Block::TRIPWIRE_HOOK.default_state();
    let hook = hook.with_property("facing", "east").expect("hook");
    game.chunks.change_block([1, Y, 2], hook, UPDATE_ALL);
    click_face(&mut game, id, [2, Y - 1, 2], Face::Up);
    let string = |game: &Game| game.chunks.block_state(2, Y, 2).expect("a chunk");
    assert_eq!(string(&game).block(), Block::TRIPWIRE);
    assert_eq!(string(&game).get(properties::WEST), Some(true));
    assert_eq!(string(&game).get(properties::EAST), Some(false));
    give(&mut game, id, 0, "minecraft:tripwire_hook", 1, Vec::new());
    click_face(&mut game, id, other, Face::West);
    for x in [1, 2, 3] {
        let state = game.chunks.block_state(x, Y, 2).expect("a chunk");
        assert_eq!(state.get(properties::ATTACHED), Some(true), "{x}");
    }
    assert_eq!(string(&game).get(properties::EAST), Some(true));
    let placed = game.chunks.block_state(3, Y, 2).expect("a chunk");
    assert_eq!(
        placed.get(properties::FACING),
        Some(properties::Facing::West)
    );
}

#[test]
fn a_string_joins_string_on_the_four_sides_and_a_hook_only_if_it_faces_back() {
    let (mut game, _) = builder(GameType::Creative, "minecraft:string", &[]);
    let at = [8, Y, 8];
    let string = Block::TRIPWIRE.default_state();
    game.chunks.change_block(at, string, UPDATE_ALL);
    for (side, name, back) in [
        (Direction::North, "north", "south"),
        (Direction::South, "south", "north"),
        (Direction::West, "west", "east"),
        (Direction::East, "east", "west"),
    ] {
        let next = side.from(at);
        let joined = |game: &Game| {
            let state = game.chunks.block_state(8, Y, 8).expect("a chunk");
            state.with_property(name, "true") == Some(state)
        };
        game.chunks.change_block(next, string, UPDATE_ALL);
        assert!(joined(&game), "{name}");
        let air = Block::AIR.default_state();
        game.chunks.change_block(next, air, UPDATE_ALL);
        assert!(!joined(&game), "{name}");
        let hook = Block::TRIPWIRE_HOOK.default_state();
        for (faces, joins) in [(back, true), (name, false)] {
            let hook = hook.with_property("facing", faces).expect("hook");
            game.chunks.change_block(next, hook, UPDATE_ALL);
            assert_eq!(joined(&game), joins, "{name}");
            game.chunks.change_block(next, air, UPDATE_ALL);
        }
    }
}

#[test]
fn hooks_side_by_side_are_not_strung() {
    let mut line = Line::new(Direction::East, 0);
    let at = line.at(1);
    let hook = line.state(at);
    line.game.chunks.check_hooks(at, hook, false, true, None);
    assert_eq!(line.hooks(), LOOSE);
}

#[test]
fn a_broken_line_gives_no_signal_though_its_string_is_walked_through() {
    let mut line = Line::new(Direction::East, 3);
    line.set(line.at(3), Block::AIR.default_state());
    line.run(30);
    let at = line.at(2);
    let pressed = line.state(at).set(properties::POWERED, true);
    let pressed = pressed.expect("string");
    line.game
        .chunks
        .change_block(at, pressed, UPDATE_KNOWN_SHAPE);
    let at = line.at(1);
    let hook = line.state(at);
    line.game.chunks.check_hooks(at, hook, false, true, None);
    assert_eq!(line.hooks(), LOOSE);
}

#[test]
fn a_string_which_is_not_strung_is_half_a_block_high() {
    for (above, pressed) in [(0.6, false), (0.4, true)] {
        let mut line = Line::new(Direction::East, 0);
        let at = [8, Y, 12];
        line.set(at, Block::TRIPWIRE.default_state());
        line.stand([8.5, FLOOR + above, 12.5]);
        line.run(1);
        let powered = line.state(at).get(properties::POWERED);
        assert_eq!(powered, Some(pressed), "{above}");
    }
}

#[test]
fn a_line_which_runs_out_of_the_loaded_chunks_is_left_as_it_is() {
    // Loaded up to 31: the line goes on at 32.
    let mut chunks = chunks_to(2);
    let at = [29, 64, 0];
    let hook = Block::TRIPWIRE_HOOK.default_state();
    let hook = hook.with_property("facing", "east").expect("hook");
    let hook = hook.with_property("attached", "true").expect("hook");
    let string = Block::TRIPWIRE.default_state();
    chunks.change_block([30, 64, 0], string, UPDATE_KNOWN_SHAPE);
    chunks.change_block([31, 64, 0], string, UPDATE_KNOWN_SHAPE);
    assert_eq!(chunks.block_state(32, 64, 0), None);
    chunks.change_block(at, hook, UPDATE_KNOWN_SHAPE);
    chunks.check_hooks(at, hook, false, true, None);
    assert_eq!(chunks.block_state(29, 64, 0), Some(hook));
    let chunk = ChunkPos { x: 1, z: 0 };
    assert!(chunks.ticks.waits(chunk, at, Block::TRIPWIRE_HOOK));
}

#[test]
fn a_creature_two_blocks_high_costs_one_entry_for_each_cell() {
    let mut felt = Felt::default();
    let body = Bounds {
        min: [8.2, f64::from(Y), 8.2],
        max: [8.8, f64::from(Y) + 1.95, 8.8],
    };
    felt.add(&body, true);
    assert_eq!(felt.cells.len(), 2);
    let feet = felt.cells[&[8, Y, 8]];
    assert_eq!((feet.all, feet.living), (1, 1));
    assert!(feet.loose && feet.strung);
}
