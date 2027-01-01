//! Packets that show a player to others. Bytes written by the vanilla 26.4.1 codecs
//! (`GameProtocols`), run by a Java program outside the repository from the same values.

use blazerod_data::{Attribute, EntityType};
use blazerod_protocol::common::serverbound::MainHand;
use blazerod_protocol::play::clientbound::GameType;
use blazerod_protocol::play::entity::*;
use blazerod_protocol::play::{Angle, Clientbound, LpVec3, Vec3};
use blazerod_protocol::profile::{Properties, Property};
use blazerod_protocol::*;

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn bytes(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

fn check(hex: &str, packet: Clientbound) {
    let body = unhex(hex);
    assert_eq!(bytes(&packet), body, "{packet:?}");
    assert_eq!(Clientbound::decode(&body), Ok(packet));
}

/// For values the format rounds: the bytes read back are the same.
fn check_lossy(hex: &str, packet: Clientbound) {
    let body = unhex(hex);
    assert_eq!(bytes(&packet), body, "{packet:?}");
    assert_eq!(bytes(&Clientbound::decode(&body).unwrap()), body);
}

fn vec3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

const UUID: Uuid = Uuid(0x0001_0203_0405_0607_0809_0a0b_0c0d_0e0f);
const M: &[u8] = &[8, 0, 1, b'm'];
const ID: VarInt = VarInt(300);

fn player() -> PlayerInfo<'static> {
    PlayerInfo {
        name: McString("ab".into()),
        properties: Properties(vec![Property {
            name: McString("textures".into()),
            value: McString("v".into()),
            signature: Some(McString("s".into())),
        }]),
        game_mode: GameType::Adventure,
        listed: true,
        latency: 42,
        display_name: Some(RawNbt(M)),
        list_order: -1,
        show_hat: true,
        ..PlayerInfo::new(UUID)
    }
}

fn waypoint(
    operation: WaypointOperation,
    color: Option<[u8; 3]>,
    position: WaypointPosition,
) -> Clientbound<'static> {
    Clientbound::Waypoint(Waypoint {
        operation,
        id: WaypointId::Entity(UUID),
        style: Identifier::parse("default").unwrap(),
        color,
        position,
    })
}

fn steps() -> VecDelta {
    VecDelta::Stepped {
        start_immediately: true,
        steps: vec![
            DeltaStep {
                ticks: 3,
                delta: [1, 2, -32768],
            },
            DeltaStep {
                ticks: 300,
                delta: [4, 5, 6],
            },
        ],
    }
}

#[test]
fn player_list_matches_vanilla() {
    use Clientbound as C;
    check(
        "48ff01000102030405060708090a0b0c0d0e0f0261620108746578747572657301760101730002012a010800016dffffffff0f01",
        C::PlayerInfoUpdate(PlayerInfoUpdate {
            actions: 0xff,
            players: vec![player()],
        }),
    );
    // Only the action fields go through.
    check(
        "489401000102030405060708090a0b0c0d0e0f022a01",
        C::PlayerInfoUpdate(PlayerInfoUpdate {
            actions: player_info::UPDATE_GAME_MODE
                | player_info::UPDATE_LATENCY
                | player_info::UPDATE_HAT,
            players: vec![PlayerInfo {
                game_mode: GameType::Adventure,
                latency: 42,
                show_hat: true,
                ..PlayerInfo::new(UUID)
            }],
        }),
    );
    check(
        "4701000102030405060708090a0b0c0d0e0f",
        C::PlayerInfoRemove(PlayerInfoRemove {
            players: List(vec![UUID]),
        }),
    );
}

#[test]
fn entity_packets_match_vanilla() {
    use Clientbound as C;
    check("00", C::BundleDelimiter(BundleDelimiter {}));
    check_lossy(
        "01ac02000102030405060708090a0b0c0d0e0fa1013ff0000000000000c04e000000000000400400000000000029337ffeebeee0408000",
        C::AddEntity(AddEntity {
            entity_id: ID,
            uuid: UUID,
            kind: EntityKind(EntityType::from_name("minecraft:player").unwrap()),
            position: vec3(1.0, -60.0, 2.5),
            movement: LpVec3 {
                x: 0.1,
                y: -0.0784,
                z: 0.0,
            },
            x_rot: Angle::from_degrees(-45.0),
            y_rot: Angle::from_degrees(90.0),
            head_y_rot: Angle::from_degrees(180.0),
            data: VarInt(0),
        }),
    );
    use EntityValue as V;
    check(
        "66ac0200002a0101ac020206010800016d030801061405090341a000000e0b010000004000003ffe0f2a01131305141300ff",
        C::SetEntityData(SetEntityData {
            entity_id: 300,
            values: vec![
                (0, V::Byte(0x2a)),
                (1, V::Int(300)),
                (2, V::OptionalComponent(Some(RawNbt(M)))),
                (3, V::Boolean(true)),
                (6, V::Pose(Pose::Crouching)),
                (9, V::Float(20.0)),
                (
                    14,
                    V::OptionalBlockPos(Some(BlockPos { x: 1, y: -2, z: 3 })),
                ),
                (15, V::HumanoidArm(MainHand::Right)),
                (19, V::OptionalUnsignedInt(Some(4))),
                (20, V::OptionalUnsignedInt(None)),
            ],
        }),
    );
    check(
        "8701ac02011a3fb999999999999a0103613a623fd333333333333302",
        C::UpdateAttributes(UpdateAttributes {
            entity_id: ID,
            attributes: List(vec![AttributeSnapshot {
                attribute: AttributeKind(Attribute::from_name("minecraft:movement_speed").unwrap()),
                base: 0.1,
                modifiers: List(vec![Modifier {
                    id: Identifier::parse("a:b").unwrap(),
                    amount: 0.3,
                    operation: Operation::AddMultipliedTotal,
                }]),
            }]),
        }),
    );
    let sync = |path, on_ground| {
        C::EntityPositionSync(EntityPositionSync {
            entity_id: ID,
            path,
            y_rot: 90.0,
            x_rot: -45.0,
            head_y_rot: 180.0,
            on_ground,
        })
    };
    check(
        "24ac02003ff0000000000000c04e000000000000400400000000000042b40000c23400004334000001",
        sync(PositionPath::Linear(vec3(1.0, -60.0, 2.5)), true),
    );
    check(
        "24ac0201023ff0000000000000c04e0000000000004004000000000000014000000000000000c04d8000000000004004000000000000ac020142b40000c23400004334000000",
        sync(
            PositionPath::Stepped {
                steps: vec![
                    (vec3(1.0, -60.0, 2.5), VarInt(1)),
                    (vec3(2.0, -59.0, 2.5), VarInt(300)),
                ],
                start_immediately: true,
            },
            false,
        ),
    );
    let linear = VecDelta::Linear([1, -2, 32767]);
    let (y_rot, x_rot) = (Angle(64), Angle(-32));
    for (hex, delta, on_ground) in [
        ("37ac02010001fffe7fff", linear.clone(), true),
        ("37ac02040103000100028000ac02000400050006", steps(), false),
    ] {
        check(
            hex,
            C::MoveEntityPos(MoveEntityPos {
                entity_id: 300,
                delta,
                on_ground,
            }),
        );
    }
    for (hex, delta, on_ground) in [
        ("38ac02000001fffe7fff40e0", linear, false),
        (
            "38ac02050103000100028000ac0200040005000640e0",
            steps(),
            true,
        ),
    ] {
        check(
            hex,
            C::MoveEntityPosRot(MoveEntityPosRot {
                entity_id: 300,
                delta,
                y_rot,
                x_rot,
                on_ground,
            }),
        );
    }
    check(
        "3aac020140e0",
        C::MoveEntityRot(MoveEntityRot {
            entity_id: ID,
            on_ground: true,
            y_rot,
            x_rot,
        }),
    );
    check(
        "56ac0280",
        C::RotateHead(RotateHead {
            entity_id: ID,
            head_y_rot: Angle(-128),
        }),
    );
    check_lossy(
        "68ac02f5ff8664e66701",
        C::SetEntityMotion(SetEntityMotion {
            entity_id: ID,
            movement: LpVec3 {
                x: 5.0,
                y: -0.5,
                z: 0.25,
            },
        }),
    );
    check(
        "7cac02010106",
        C::SwingAnimation(SwingAnimation {
            entity_id: ID,
            hand: Hand::Off,
            kind: SwingKind::Whack,
            duration: VarInt(6),
        }),
    );
    check(
        "4f02ac0201",
        C::RemoveEntities(RemoveEntities {
            entity_ids: List(vec![ID, VarInt(1)]),
        }),
    );
}

#[test]
fn waypoints_match_vanilla() {
    use WaypointOperation::{Track, Untrack, Update};
    use WaypointPosition as P;
    check(
        "8e010001000102030405060708090a0b0c0d0e0f116d696e6563726166743a64656661756c74000101c4ffffff0f02",
        waypoint(Track, None, P::Block { x: 1, y: -60, z: 2 }),
    );
    check(
        "8e010201000102030405060708090a0b0c0d0e0f116d696e6563726166743a64656661756c740111223302ffffffff0f05",
        waypoint(Update, Some([0x11, 0x22, 0x33]), P::Chunk { x: -1, z: 5 }),
    );
    check(
        "8e010001000102030405060708090a0b0c0d0e0f116d696e6563726166743a64656661756c7400033fc00000",
        waypoint(Track, None, P::Azimuth(1.5)),
    );
    check(
        "8e010101000102030405060708090a0b0c0d0e0f116d696e6563726166743a64656661756c740000",
        waypoint(Untrack, None, P::Empty),
    );
}

#[test]
fn entity_limits_and_refusals() {
    let refused = |hex: &str, error: Error| {
        assert_eq!(Clientbound::decode(&unhex(hex)), Err(error), "{hex}");
    };
    // Entity type, attribute and data type outside the registry.
    refused(
        &format!("01ac02{}ffff7f{}", "00".repeat(16), "00".repeat(29)),
        Error::UnknownRegistryId(2_097_151),
    );
    refused("87010101ff7f", Error::UnknownRegistryId(16_383));
    // The first serializer of the data which we do not have yet: one of ours reads from zeros.
    let missing = (0..u8::MAX)
        .find(|&number| {
            let mut data = vec![number];
            data.resize(64, 0);
            let read = EntityValue::decode(&mut Reader::new(&data));
            read == Err(Error::UnknownVariant(number.into()))
        })
        .expect("a serializer still to do");
    refused(
        &format!("660100{missing:02x}ff"),
        Error::UnknownVariant(missing.into()),
    );
    // At most 128 attributes.
    refused("8701018101", Error::TooLong { len: 129, max: 128 });
    let attribute = AttributeSnapshot {
        attribute: AttributeKind(Attribute::from_id(0).unwrap()),
        base: 0.0,
        modifiers: List(vec![]),
    };
    let update = |count| UpdateAttributes {
        entity_id: ID,
        attributes: List(vec![attribute.clone(); count]),
    };
    let body = bytes(&Clientbound::UpdateAttributes(update(128)));
    assert!(Clientbound::decode(&body).is_ok());
    assert_eq!(
        update(129).encode(&mut Vec::new()),
        Err(Error::TooLong { len: 129, max: 128 })
    );
    // A step takes at least 7 bytes: the announced count is bounded by what remains.
    let step = "01000000000000";
    let body = unhex(&format!("37010201{step}"));
    assert!(Clientbound::decode(&body).is_ok());
    refused(
        &format!("37010401{step}{}", "00".repeat(6)),
        Error::TooLong { len: 2, max: 1 },
    );
    refused(
        "3701feffffff0f00",
        Error::TooLong {
            len: 2_147_483_647,
            max: 0,
        },
    );
    // An empty trajectory has no arrival. The rest of the packet is complete: only the trajectory
    // is at fault.
    refused(
        &format!("2401010000{}", "00".repeat(13)),
        Error::UnexpectedEnd,
    );
    let empty = PositionPath::Stepped {
        steps: vec![],
        start_immediately: false,
    };
    assert!(empty.encode(&mut Vec::new()).is_err());
    let empty = MoveEntityPos {
        entity_id: 1,
        delta: VecDelta::Stepped {
            start_immediately: false,
            steps: vec![],
        },
        on_ground: false,
    };
    assert!(empty.encode(&mut Vec::new()).is_err());
    // A chat session said present, and cut short.
    refused(
        &format!("48020100{}01", "00".repeat(15)),
        Error::UnexpectedEnd,
    );
    // 255 ends the data list.
    let data = SetEntityData {
        entity_id: 1,
        values: vec![(255, EntityValue::Byte(0))],
    };
    assert!(data.encode(&mut Vec::new()).is_err());
}

#[test]
fn angles_and_deltas_round_like_java() {
    // `Mth.packDegrees`: integer floor then truncation.
    for (degrees, byte) in [
        (0.0, 0),
        (1.0, 0),
        (-1.0, -1),
        (180.0, -128),
        (-180.0, -128),
        (359.0, -1),
        (720.0, 0),
        (f32::NAN, 0),
        (f32::INFINITY, -1),
        (f32::NEG_INFINITY, 0),
    ] {
        assert_eq!(Angle::from_degrees(degrees), Angle(byte), "{degrees}");
    }
    // `Math.round` rounds halves up, negative ones included.
    let base = vec3(0.0, 0.0, 0.0);
    let half = 0.5 / 4096.0;
    assert_eq!(
        position_delta(base, vec3(half, -half, -3.0 * half)),
        Some([1, 0, -1])
    );
    // Each position is rounded before the subtraction: 0.4 gives 0 and 0.8 gives 1.
    let x = |v: f64| vec3(v / 4096.0, 0.0, 0.0);
    assert_eq!(position_delta(x(0.4), x(0.8)), Some([1, 0, 0]));
    // Limits of a `short`.
    let edge = |v: f64| position_delta(base, vec3(v / 4096.0, 0.0, 0.0));
    assert_eq!(edge(32767.0), Some([32767, 0, 0]));
    assert_eq!(edge(32768.0), None);
    assert_eq!(edge(-32768.0), Some([-32768, 0, 0]));
    assert_eq!(edge(-32769.0), None);
    assert_eq!(position_delta(base, vec3(0.0, 8.0, 0.0)), None);
    assert_eq!(position_delta(base, vec3(0.0, 0.0, -9.0)), None);
}

/// Bytes of `LpVec3.write` for `(x, 0, 0)` at the thresholds: zero, scale on two bits or continued,
/// limit and beyond.
#[test]
fn lp_vec3_limits_match_vanilla() {
    let min = 3.051_944_088_384_301e-5_f64;
    for (x, hex) in [
        (min, "01007ffefffe"),
        (min.next_down(), "00"),
        (3.0, "f3ff7ffeffff"),
        (3.000_000_1, "f47f7ffeffff01"),
        (-4.0, "04007ffefffc01"),
        (1.717_986_918_3e10, "f7ff7ffeffffffffffff0f"),
        (1e300, "f7ff7ffeffffffffffff0f"),
        (f64::NAN, "00"),
    ] {
        assert_eq!(bytes(&LpVec3 { x, y: 0.0, z: 0.0 }), unhex(hex), "{x}");
    }
    // A scale of more than 1 multiplies the components read.
    let three = LpVec3 {
        x: 3.0,
        y: 0.0,
        z: 0.0,
    };
    let scaled = unhex("f3ff7ffeffff");
    assert_eq!(LpVec3::decode(&mut Reader::new(&scaled)), Ok(three));
    let mut reader = Reader::new(&[0]);
    assert_eq!(LpVec3::decode(&mut reader), Ok(LpVec3::default()));
    // 15 bits set to 1, one more than what `write` produces: `unpack` brings them back to 32766.
    let unit = LpVec3 {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };
    let bytes = unhex("f9ffffffffff");
    assert_eq!(LpVec3::decode(&mut Reader::new(&bytes)), Ok(unit));
}
