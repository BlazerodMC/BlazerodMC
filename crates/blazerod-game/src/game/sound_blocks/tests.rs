use blazerod_data::{
    Block, BlockState, Item, properties, properties::Facing, properties::Instrument,
};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::SoundHolder;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;
use blazerod_world::save::GameType;

use super::{pitch_of, sound_of};
use crate::block::{Direction, note};
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, arrive, go, packets, world};
use crate::game::place::Click;
use crate::game::{Game, Input, SHIFT};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32 + 1;
const AT: [i32; 3] = [2, Y, 0];
const ABOVE: [i32; 3] = [2, Y + 1, 0];
const UNDER: [i32; 3] = [2, Y - 1, 0];
const BESIDE: [i32; 3] = [3, Y, 0];

fn set(game: &mut Game, at: [i32; 3], state: BlockState) {
    game.chunks.change_block(at, state, UPDATE_ALL);
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

/// A player with nothing in hand and this block at [`AT`].
fn with(mode: GameType, block: Block) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    set(&mut game, AT, block.default_state());
    game.run_block_events();
    game.send_block_changes();
    game.take_out(id);
    (game, id)
}

fn hand(game: &mut Game, id: i32, slot: usize, item: Item) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, 3));
}

fn sneak(game: &mut Game, id: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
}

fn click(face: Face, offhand: bool) -> Click {
    let [x, y, z] = AT;
    Click {
        pos: BlockPos { x, y, z },
        face,
        cursor: [0.5, 0.5, 0.5],
        offhand,
    }
}

/// The notes and rings told: sound, source, volume and pitch; and the block events: action and
/// parameter.
type Heard = (Vec<(SoundHolder, i32, f32, f32)>, Vec<(u8, u8)>);

fn heard(game: &mut Game, id: i32) -> Heard {
    game.run_block_events();
    game.send_block_changes();
    let mut all = Heard::default();
    for packet in packets(game, id) {
        match packet {
            Clientbound::Sound(sound) => {
                let told = (sound.sound, sound.source.0, sound.volume, sound.pitch);
                all.0.push(told);
            }
            Clientbound::BlockEvent(event) => all.1.push((event.action, event.parameter)),
            _ => {}
        }
    }
    all
}

fn note_of(instrument: Instrument, pitch: f32) -> (SoundHolder, i32, f32, f32) {
    let sound = SoundHolder::Registered(sound_of(instrument).unwrap());
    (sound, 2, 3.0, pitch)
}

#[test]
fn every_instrument_but_the_custom_head_has_its_sound() {
    let mut ids: Vec<i32> = Instrument::ALL
        .iter()
        .filter(|&&i| i != Instrument::CustomHead)
        .map(|&i| sound_of(i).unwrap_or_else(|| panic!("{}", i.name())))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), Instrument::ALL.len() - 1);
    assert_eq!(sound_of(Instrument::CustomHead), None);
    assert_eq!(pitch_of(0), 0.5);
    assert_eq!(pitch_of(12), 1.0);
    assert_eq!(pitch_of(24), 2.0);
}

#[test]
fn a_click_raises_the_note_and_plays_it() {
    let (mut game, id) = with(GameType::Survival, Block::NOTE_BLOCK);
    assert!(game.use_sound_block(id, click(Face::North, false)));
    assert_eq!(state(&game, AT).get(properties::NOTE), Some(1));
    let instrument = state(&game, AT).get(properties::INSTRUMENT).unwrap();
    let (sounds, events) = heard(&mut game, id);
    assert_eq!(sounds, [note_of(instrument, pitch_of(1))]);
    assert_eq!(events, [(0, 0)]);
    // After the last comes the first.
    let last = state(&game, AT).set(properties::NOTE, 24).unwrap();
    set(&mut game, AT, last);
    assert!(game.use_sound_block(id, click(Face::North, false)));
    assert_eq!(state(&game, AT).get(properties::NOTE), Some(0));
}

#[test]
fn what_lies_on_it_keeps_it_quiet() {
    let (mut game, id) = with(GameType::Survival, Block::NOTE_BLOCK);
    set(&mut game, ABOVE, Block::STONE.default_state());
    game.send_block_changes();
    game.take_out(id);
    assert!(game.use_sound_block(id, click(Face::North, false)));
    assert_eq!(state(&game, AT).get(properties::NOTE), Some(1));
    assert_eq!(heard(&mut game, id), Heard::default());
}

#[test]
fn who_clicks_and_how_says_whether_it_is_tuned() {
    let note = |game: &Game| state(game, AT).get(properties::NOTE).unwrap();
    for (mode, sneaks, holds, offhand, tunes) in [
        (GameType::Survival, false, true, false, true),
        (GameType::Adventure, false, false, false, true),
        (GameType::Survival, true, false, false, true),
        (GameType::Survival, true, true, false, false),
        (GameType::Survival, false, false, true, false),
        (GameType::Spectator, false, false, false, false),
    ] {
        let (mut game, id) = with(mode, Block::NOTE_BLOCK);
        if sneaks {
            sneak(&mut game, id);
        }
        if holds {
            hand(&mut game, id, OFFHAND, Item::STICK);
        }
        assert_eq!(game.use_sound_block(id, click(Face::North, offhand)), tunes);
        assert_eq!(note(&game), u8::from(tunes));
    }
}

/// A head goes on top of it, and tunes it from a side.
#[test]
fn a_head_clicked_on_its_top_is_placed() {
    let (mut game, id) = with(GameType::Survival, Block::NOTE_BLOCK);
    hand(&mut game, id, 0, Item::SKELETON_SKULL);
    assert!(game.use_sound_block(id, click(Face::North, false)));
    assert!(!game.use_sound_block(id, click(Face::Up, false)));
    let [x, y, z] = AT;
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
    assert_eq!(state(&game, ABOVE).block(), Block::SKELETON_SKULL);
    assert_eq!(state(&game, AT).get(properties::NOTE), Some(1));
    let instrument = state(&game, AT).get(properties::INSTRUMENT);
    assert_eq!(instrument, Some(Instrument::Skeleton));
}

#[test]
fn the_instrument_is_that_of_the_head_above_or_of_the_block_below() {
    let (mut game, id) = with(GameType::Survival, Block::NOTE_BLOCK);
    let instrument = |game: &Game| state(game, AT).get(properties::INSTRUMENT).unwrap();
    set(&mut game, UNDER, Block::STONE.default_state());
    assert_eq!(instrument(&game), Instrument::Basedrum);
    set(&mut game, UNDER, Block::GLASS.default_state());
    assert_eq!(instrument(&game), Instrument::Hat);
    // A head below is as nothing.
    set(&mut game, UNDER, Block::ZOMBIE_HEAD.default_state());
    assert_eq!(instrument(&game), Instrument::Harp);
    set(&mut game, UNDER, Block::GOLD_BLOCK.default_state());
    set(&mut game, ABOVE, Block::CREEPER_HEAD.default_state());
    assert_eq!(instrument(&game), Instrument::Creeper);
    game.send_block_changes();
    game.take_out(id);
    // A head is heard whatever lies on the note block, at one pitch.
    assert!(game.use_sound_block(id, click(Face::North, false)));
    let (sounds, events) = heard(&mut game, id);
    assert_eq!(sounds, [note_of(Instrument::Creeper, 1.0)]);
    assert_eq!(events, [(0, 0)]);
    set(&mut game, ABOVE, Block::AIR.default_state());
    assert_eq!(instrument(&game), Instrument::Bell);
}

#[test]
fn a_custom_head_is_heard_as_its_entry_names_it() {
    let (mut game, id) = with(GameType::Survival, Block::NOTE_BLOCK);
    set(&mut game, ABOVE, Block::PLAYER_HEAD.default_state());
    game.send_block_changes();
    game.take_out(id);
    // It names none: nothing, not even the block event.
    assert!(game.use_sound_block(id, click(Face::North, false)));
    assert_eq!(heard(&mut game, id), Heard::default());
    let mut fields = Compound::new();
    fields.insert("note_block_sound", Tag::String("my:horn".into()));
    game.chunks.fill_container(ABOVE, fields);
    assert!(game.use_sound_block(id, click(Face::North, false)));
    let (sounds, events) = heard(&mut game, id);
    let name = blazerod_protocol::Identifier::parse("my:horn").unwrap();
    assert_eq!(sounds, [(SoundHolder::Named(name, None), 2, 3.0, 1.0)]);
    assert_eq!(events, [(0, 0)]);
}

#[test]
fn a_hit_in_survival_plays_it() {
    for (mode, played) in [(GameType::Survival, 1), (GameType::Creative, 0)] {
        let (mut game, id) = with(mode, Block::NOTE_BLOCK);
        let [x, y, z] = AT;
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.position = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 2.0];
        let input = Input::Action {
            action: Kind::StartDestroyBlock,
            position: BlockPos { x, y, z },
            face: 2,
            sequence: 1,
        };
        game.input(id, input).unwrap();
        assert_eq!(heard(&mut game, id).1.len(), played, "{mode:?}");
    }
}

#[test]
fn a_signal_which_comes_plays_it_once() {
    let (mut game, id) = with(GameType::Survival, Block::NOTE_BLOCK);
    set(&mut game, BESIDE, Block::REDSTONE_BLOCK.default_state());
    assert_eq!(state(&game, AT).get(properties::POWERED), Some(true));
    assert_eq!(heard(&mut game, id).1, [(0, 0)]);
    set(&mut game, BESIDE, Block::REDSTONE_BLOCK.default_state());
    set(&mut game, [1, Y, 0], Block::STONE.default_state());
    assert!(heard(&mut game, id).1.is_empty());
    set(&mut game, BESIDE, Block::AIR.default_state());
    assert_eq!(state(&game, AT).get(properties::POWERED), Some(false));
    assert!(heard(&mut game, id).1.is_empty());
    assert_eq!(state(&game, AT).get(properties::NOTE), Some(0));
}

fn bell(facing: Facing, attachment: properties::Attachment) -> BlockState {
    let state = Block::BELL.default_state();
    let state = state.set(properties::FACING, facing).unwrap();
    state.set(properties::ATTACHMENT, attachment).unwrap()
}

fn ring(parameter: u8) -> Heard {
    let sound = i32::from(blazerod_data::SoundEvent::BLOCK_BELL_USE.id());
    let told = (SoundHolder::Registered(sound), 4, 2.0, 1.0);
    (vec![told], vec![(1, parameter)])
}

#[test]
fn a_bell_rings_by_hand_from_the_side_hit() {
    let (mut game, id) = with(GameType::Survival, Block::BELL);
    // On the floor, facing north: its north and south.
    for (face, parameter) in [(Face::North, 2), (Face::South, 3)] {
        assert!(game.use_sound_block(id, click(face, false)));
        assert_eq!(heard(&mut game, id), ring(parameter));
    }
    for face in [Face::West, Face::East, Face::Up, Face::Down] {
        assert!(!game.use_sound_block(id, click(face, false)), "{face:?}");
        assert_eq!(heard(&mut game, id), Heard::default());
    }
}

/// Hit where it does not ring, a block in hand is placed against it.
#[test]
fn a_bell_hit_on_its_yoke_lets_the_block_be_placed() {
    let (mut game, id) = with(GameType::Survival, Block::BELL);
    hand(&mut game, id, 0, Item::STONE);
    let [x, y, z] = AT;
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Face::East,
        cursor: [1.0, 0.5, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
    assert_eq!(state(&game, BESIDE).block(), Block::STONE);
}

#[test]
fn a_signal_and_a_projectile_ring_a_bell() {
    let (mut game, id) = with(GameType::Survival, Block::BELL);
    set(&mut game, BESIDE, Block::REDSTONE_BLOCK.default_state());
    assert_eq!(state(&game, AT).get(properties::POWERED), Some(true));
    // From where it faces.
    assert_eq!(heard(&mut game, id), ring(2));
    set(&mut game, BESIDE, Block::AIR.default_state());
    assert_eq!(state(&game, AT).get(properties::POWERED), Some(false));
    assert_eq!(heard(&mut game, id), Heard::default());
    let at = |height: f64| [f64::from(AT[0]) + 0.5, f64::from(AT[1]) + height, 0.0];
    game.chunks
        .projectile_hit_bell(AT, at(0.9), Direction::North);
    game.chunks
        .projectile_hit_bell(AT, at(0.5), Direction::East);
    assert_eq!(heard(&mut game, id), Heard::default());
    game.chunks
        .projectile_hit_bell(AT, at(0.5), Direction::South);
    assert_eq!(heard(&mut game, id), ring(3));
    set(&mut game, AT, Block::STONE.default_state());
    game.send_block_changes();
    game.take_out(id);
    game.chunks.ring_bell(AT, None);
    assert_eq!(heard(&mut game, id), Heard::default());
}

#[test]
fn a_bell_goes_with_its_support_and_hangs_between_two_walls() {
    use properties::Attachment::{Ceiling, DoubleWall, Floor, SingleWall};
    let stone = Block::STONE.default_state();
    let air = Block::AIR.default_state();
    for (attachment, support) in [(Floor, UNDER), (Ceiling, ABOVE)] {
        let (mut game, _) = with(GameType::Survival, Block::AIR);
        set(&mut game, support, stone);
        set(&mut game, AT, bell(Facing::North, attachment));
        set(&mut game, BESIDE, stone);
        assert_eq!(state(&game, AT).block(), Block::BELL);
        set(&mut game, support, air);
        assert_eq!(state(&game, AT).block(), Block::AIR, "{attachment:?}");
    }
    // Facing east, against the wall on its east; then one on its west, too.
    let west = [1, Y, 0];
    let (mut game, _) = with(GameType::Survival, Block::AIR);
    set(&mut game, BESIDE, stone);
    set(&mut game, AT, bell(Facing::East, SingleWall));
    set(&mut game, west, stone);
    let attachment = |game: &Game| state(game, AT).get(properties::ATTACHMENT);
    let facing = |game: &Game| state(game, AT).get(properties::FACING);
    assert_eq!(attachment(&game), Some(DoubleWall));
    // The wall it faced goes: it turns to the other.
    set(&mut game, BESIDE, air);
    assert_eq!(attachment(&game), Some(SingleWall));
    assert_eq!(facing(&game), Some(Facing::West));
    set(&mut game, west, air);
    assert_eq!(state(&game, AT).block(), Block::AIR);
}

#[test]
fn a_tuned_state_keeps_the_rest() {
    let state = Block::NOTE_BLOCK.default_state();
    let powered = state.set(properties::POWERED, true).unwrap();
    let next = note::tuned(powered).unwrap();
    assert_eq!(next.get(properties::POWERED), Some(true));
}

#[test]
fn how_a_bell_hangs_says_which_hits_ring_it() {
    use properties::Attachment::{Ceiling, DoubleWall, Floor, SingleWall};
    let sides = [
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ];
    let [north, south, west, east] = sides;
    for (attachment, rung) in [
        (Floor, [north, south].as_slice()),
        (Ceiling, &sides),
        (SingleWall, &[west, east]),
        (DoubleWall, &[west, east]),
    ] {
        let state = bell(Facing::North, attachment);
        for face in Direction::ALL {
            let rings = crate::block::bell::proper_hit(state, face, 0.5);
            assert_eq!(rings, rung.contains(&face), "{attachment:?} {face:?}");
        }
        // Up to the yoke, which starts above 0.8124.
        let at = |height: f32| f64::from(height);
        assert!(crate::block::bell::proper_hit(state, rung[0], at(0.8124)));
        assert!(!crate::block::bell::proper_hit(state, rung[0], at(0.8125)));
    }
}

#[test]
fn a_head_below_is_as_nothing_and_one_above_is_heard() {
    let (mut game, _) = with(GameType::Survival, Block::NOTE_BLOCK);
    let instrument = |game: &Game| state(game, AT).get(properties::INSTRUMENT).unwrap();
    for (head, heard) in [
        (Block::ZOMBIE_HEAD, Instrument::Zombie),
        (Block::SKELETON_SKULL, Instrument::Skeleton),
        (Block::CREEPER_HEAD, Instrument::Creeper),
        (Block::DRAGON_HEAD, Instrument::Dragon),
        (Block::WITHER_SKELETON_SKULL, Instrument::WitherSkeleton),
        (Block::PIGLIN_HEAD, Instrument::Piglin),
        (Block::PLAYER_HEAD, Instrument::CustomHead),
    ] {
        set(&mut game, UNDER, head.default_state());
        assert_eq!(instrument(&game), Instrument::Harp, "{heard:?}");
        set(&mut game, ABOVE, head.default_state());
        assert_eq!(instrument(&game), heard);
        set(&mut game, ABOVE, Block::AIR.default_state());
    }
}

#[test]
fn a_click_which_plays_swings_the_arm_for_the_others() {
    for block in [Block::NOTE_BLOCK, Block::BELL] {
        let (mut game, id) = with(GameType::Survival, block);
        let other = arrive(&mut game, GameType::Survival, 2);
        // A step each, so that who sees whom is examined.
        for _ in 0..4 {
            for player in [id, other] {
                game.input(player, Input::ChunkBatch(64.0)).unwrap();
                go(
                    &mut game,
                    player,
                    [0.5 + f64::from(player) / 100.0, FLOOR, 0.5],
                    true,
                );
                game.update_view(player);
            }
            game.tick();
        }
        packets(&mut game, other);
        assert!(game.use_sound_block(id, click(Face::North, false)));
        let swung = |packet: &Clientbound| matches!(packet, Clientbound::SwingAnimation(_));
        assert!(packets(&mut game, other).iter().any(swung));
    }
}

#[test]
fn an_arrow_and_a_snowball_shot_at_its_side_ring_a_bell() {
    let sound = i32::from(blazerod_data::SoundEvent::BLOCK_BELL_USE.id());
    for what in ["arrow", "snowball"] {
        let (mut game, id) = with(GameType::Creative, Block::BELL);
        let [x, y, z] = AT.map(f64::from);
        let line = format!(
            "summon {what} {} {} {} {{Motion:[0.0d,0.0d,-1.0d]}}",
            x + 0.5,
            y + 0.5,
            z + 3.0
        );
        game.run_console(&line, true);
        for _ in 0..10 {
            game.tick();
        }
        let rings = heard(&mut game, id).0;
        let rings = rings
            .iter()
            .filter(|(told, ..)| *told == SoundHolder::Registered(sound));
        assert_eq!(rings.count(), 1, "{what}");
    }
}

#[test]
fn a_bell_placed_between_two_walls_hangs_from_both() {
    let (mut game, id) = with(GameType::Survival, Block::AIR);
    hand(&mut game, id, 0, Item::BELL);
    for at in [[1, Y, 0], BESIDE] {
        set(&mut game, at, Block::STONE.default_state());
    }
    let input = Input::UseItemOn {
        position: BlockPos { x: 1, y: Y, z: 0 },
        face: Face::East,
        cursor: [1.0, 0.5, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
    let placed = state(&game, AT);
    assert_eq!(placed.block(), Block::BELL);
    let attachment = placed.get(properties::ATTACHMENT);
    assert_eq!(attachment, Some(properties::Attachment::DoubleWall));
}

#[test]
fn a_ceiling_bell_asks_for_the_middle_only_and_a_wall_bell_for_its_own_wall() {
    use properties::Attachment::{Ceiling, SingleWall};
    let stone = Block::STONE.default_state();
    let (mut game, _) = with(GameType::Survival, Block::AIR);
    set(&mut game, ABOVE, stone);
    set(&mut game, AT, bell(Facing::North, Ceiling));
    // The end of a post is enough.
    set(&mut game, ABOVE, Block::OAK_FENCE.default_state());
    assert_eq!(state(&game, AT).block(), Block::BELL);

    // Its own wall changing does not make two.
    let (mut game, _) = with(GameType::Survival, Block::AIR);
    set(&mut game, BESIDE, stone);
    set(&mut game, AT, bell(Facing::East, SingleWall));
    set(&mut game, BESIDE, Block::GLASS.default_state());
    let attachment = state(&game, AT).get(properties::ATTACHMENT);
    assert_eq!(attachment, Some(SingleWall));
}

#[test]
fn a_bell_between_two_walls_asks_each_for_its_far_face() {
    use properties::Attachment::{DoubleWall, SingleWall};
    let stone = Block::STONE.default_state();
    // The full side of the stairs east of the bell: towards it, then away from it.
    for (faced, kept) in [(Facing::West, SingleWall), (Facing::East, DoubleWall)] {
        let (mut game, _) = with(GameType::Survival, Block::AIR);
        set(&mut game, [1, Y, 0], stone);
        set(&mut game, BESIDE, stone);
        set(&mut game, AT, bell(Facing::East, DoubleWall));
        let stairs = Block::OAK_STAIRS.default_state();
        set(
            &mut game,
            BESIDE,
            stairs.set(properties::FACING, faced).unwrap(),
        );
        let placed = state(&game, AT);
        assert_eq!(placed.get(properties::ATTACHMENT), Some(kept), "{faced:?}");
    }
}

#[test]
fn a_right_click_with_an_empty_hand_tunes_it() {
    let (mut game, id) = with(GameType::Survival, Block::NOTE_BLOCK);
    let [x, y, z] = AT;
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Face::North,
        cursor: [0.5, 0.5, 0.0],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
    assert_eq!(state(&game, AT).get(properties::NOTE), Some(1));
}
