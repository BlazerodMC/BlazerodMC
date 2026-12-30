//! What a hand does to doors, trapdoors, fence gates, levers and buttons, pinned by digests of
//! the answers of vanilla 26.4.1 `useWithoutItem`, called without a server. An answer is `-`, or
//! the state's change, the flags, the sound, volume, pitch (`r`: drawn between 0.9 and 1),
//! whether the clicker hears it, and the ticks a button asks for. `held` is a button which
//! answers and does nothing.

use blazerod_data::{Block, BlockState, properties};

use super::{held_down, used};

fn answer(state: BlockState, yaw: f32) -> String {
    if held_down(state) {
        return "held".into();
    }
    let Some(used) = used(state, yaw) else {
        return "-".into();
    };
    let ticks = used
        .press_ticks
        .map_or(String::new(), |ticks| format!(" t{ticks}"));
    let pitch = used.pitch.map_or("r".into(), |pitch| format!("{pitch:?}"));
    format!(
        "{} {} {} {:?} {pitch} {}{ticks}",
        i32::from(used.state.id()) - i32::from(state.id()),
        used.flags,
        used.sound,
        used.volume,
        u8::from(used.echoed)
    )
}

/// The turns of the player: each quarter, and both sides of the limits between them.
const YAWS: [f32; 15] = [
    0.0, 90.0, 180.0, -90.0, 44.9, 45.0, -45.0, -45.1, 135.0, 224.9, 225.0, 314.9, 315.0, 404.0,
    -630.0,
];

/// The states of the blocks which a hand opens or presses, in id order.
fn states() -> impl Iterator<Item = BlockState> {
    let states = (0..BlockState::COUNT).filter_map(BlockState::from_id);
    // A plate answers no hand.
    states.filter(|state| state.block().opening().is_some_and(|o| o.plate.is_none()))
}

fn line(state: BlockState, yaw: f32, answer: &str) -> String {
    format!("{} {yaw:?} {answer}", state.id())
}

fn lines() -> Vec<String> {
    states()
        .flat_map(|state| YAWS.map(|yaw| line(state, yaw, &answer(state, yaw))))
        .collect()
}

#[test]
fn a_hand_opens_wood_and_presses_buttons() {
    let flip = |block: Block, property| {
        let state = block.default_state();
        let used = used(state, 0.0).expect("an answer");
        assert_eq!(state.get(property), Some(false), "{block:?}");
        assert_eq!(used.state.get(property), Some(true), "{block:?}");
        used.press_ticks
    };
    assert_eq!(flip(Block::OAK_DOOR, properties::OPEN), None);
    assert_eq!(flip(Block::OAK_TRAPDOOR, properties::OPEN), None);
    assert_eq!(flip(Block::OAK_FENCE_GATE, properties::OPEN), None);
    assert_eq!(flip(Block::LEVER, properties::POWERED), None);
    assert_eq!(flip(Block::OAK_BUTTON, properties::POWERED), Some(30));
    assert_eq!(flip(Block::STONE_BUTTON, properties::POWERED), Some(20));
    // Iron does not give way to a hand.
    assert_eq!(answer(Block::IRON_DOOR.default_state(), 0.0), "-");
    assert_eq!(answer(Block::IRON_TRAPDOOR.default_state(), 0.0), "-");
}

/// Every state of every door, trapdoor, fence gate, lever and button, by a player turned each
/// way, against the digests of vanilla 26.4.1 `useWithoutItem`.
#[test]
fn every_state_answers_a_hand_as_vanilla_does() {
    crate::block::cases::check(
        "used",
        &lines(),
        8192,
        &[
            0x6b74_0780_a1c6_4b1b,
            0x6105_5d34_d839_1420,
            0xe148_d1cc_9780_df81,
            0x1765_04e4_cd29_9fb5,
            0xdd20_2a5f_4378_a37c,
            0xd582_dfb2_60a2_7f7c,
            0x805e_53fb_9407_8bfa,
        ],
    );
}
