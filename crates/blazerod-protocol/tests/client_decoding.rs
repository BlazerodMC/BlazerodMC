//! What a client reads of out-of-range numbers and compact vectors, like vanilla:
//! `ByteBufCodecs.enumCodec` returns the first value, except where it asks for `WRAP`.

use blazerod_protocol::play::LpVec3;
use blazerod_protocol::play::entity::{
    Hand, Operation, Pose, PositionPath, SwingKind, WaypointOperation,
};
use blazerod_protocol::{Decode, Encode, Reader, VarInt};

fn decode<T: for<'a> Decode<'a>>(id: i32) -> T {
    let mut bytes = Vec::new();
    VarInt(id).encode(&mut bytes).unwrap();
    T::decode(&mut Reader::new(&bytes)).unwrap()
}

#[test]
fn an_unknown_number_is_the_first_value() {
    for id in [-1, 100, i32::MAX, i32::MIN] {
        assert_eq!(decode::<Pose>(id), Pose::Standing);
        assert_eq!(decode::<Hand>(id), Hand::Main);
        assert_eq!(decode::<SwingKind>(id), SwingKind::None);
        assert_eq!(decode::<Operation>(id), Operation::AddValue);
    }
}

#[test]
fn a_waypoint_operation_wraps_around() {
    assert_eq!(decode::<WaypointOperation>(3), WaypointOperation::Track);
    assert_eq!(decode::<WaypointOperation>(4), WaypointOperation::Untrack);
    assert_eq!(decode::<WaypointOperation>(-1), WaypointOperation::Update);
}

#[test]
fn an_unknown_path_type_is_a_straight_line() {
    for id in [-1, 2, i32::MAX] {
        let mut bytes = Vec::new();
        VarInt(id).encode(&mut bytes).unwrap();
        for value in [1.0_f64, 2.0, 3.0] {
            value.encode(&mut bytes).unwrap();
        }
        let path = PositionPath::decode(&mut Reader::new(&bytes)).unwrap();
        assert!(
            matches!(path, PositionPath::Linear(end) if end.z == 3.0),
            "{id}: {path:?}"
        );
    }
}

#[test]
fn an_infinite_compact_vector_is_clamped() {
    let sent = LpVec3 {
        x: f64::INFINITY,
        y: f64::NEG_INFINITY,
        z: 0.0,
    };
    let mut bytes = Vec::new();
    sent.encode(&mut bytes).unwrap();
    let read = LpVec3::decode(&mut Reader::new(&bytes)).unwrap();
    // `LpVec3.sanitize` clamps to ±1.7179869183e10.
    let max = 1.717_986_918_3e10;
    assert_eq!((read.x, read.y), (max, -max), "{read:?}");
    assert!(read.z.abs() <= max / 32766.0, "{read:?}");
}
