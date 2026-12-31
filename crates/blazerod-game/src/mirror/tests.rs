//! The rare cases of the mirror; long sequences are compared with vanilla outside the repository.

use blazerod_protocol::play::entity::EntityValue;

use super::*;
use crate::entity_data::{FLAGS, SHIFT, SPRINT};

const STILL: State = State {
    position: [0.0; 3],
    yaw: 0.0,
    pitch: 0.0,
    head_yaw: 0.0,
    on_ground: true,
    velocity: [0.0; 3],
    pushed: false,
    sync_position: false,
    collided: [false; 2],
    exact: false,
};

struct Entity {
    mirror: Mirror,
    data: SyncedData,
    attributes: Attributes,
}

impl Entity {
    fn new() -> Self {
        Self {
            mirror: Mirror::new(1, 2, &STILL),
            data: SyncedData::new(Vec::new()),
            attributes: Attributes::new(0.1, false),
        }
    }

    fn tick(&mut self, now: &State) -> Vec<Clientbound<'static>> {
        let mut out = Vec::new();
        self.mirror
            .announce(now, &mut self.data, &mut self.attributes, &mut out);
        out.into_iter().map(|update| update.packet).collect()
    }
}

#[test]
fn a_still_entity_is_sent_again_every_60_ticks_and_in_full_after_400_sends() {
    let mut entity = Entity::new();
    let sent: Vec<_> = (0..802).map(|_| entity.tick(&STILL)).collect();
    let ticks = |wanted: fn(&Clientbound) -> bool| -> Vec<usize> {
        let found = |tick: &usize| sent[*tick].iter().any(wanted);
        (0..sent.len()).filter(found).collect()
    };
    let moves = ticks(|p| matches!(p, Clientbound::MoveEntityPos(_)));
    assert_eq!(moves[..3], [0, 60, 120]);
    let syncs = ticks(|p| matches!(p, Clientbound::EntityPositionSync(_)));
    assert_eq!(syncs, [800]);
}

#[test]
fn a_full_position_carries_the_head_and_starts_at_once_after_a_push() {
    let mut entity = Entity::new();
    entity.tick(&STILL);
    entity.tick(&STILL);
    let jumped = State {
        position: [0.0, 0.5, 0.0],
        head_yaw: 90.0,
        on_ground: false,
        pushed: true,
        ..STILL
    };
    match entity.tick(&jumped).as_slice() {
        [Clientbound::EntityPositionSync(sync)] => assert!(matches!(
            sync.path,
            PositionPath::Stepped {
                start_immediately: true,
                ..
            }
        )),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_rotation_alone_does_not_move_the_base() {
    let mut entity = Entity::new();
    entity.tick(&STILL);
    entity.tick(&STILL);
    // Below the position threshold: only the rotation is sent.
    let mut now = State {
        position: [0.002, 0.0, 0.0],
        yaw: 90.0,
        ..STILL
    };
    assert!(matches!(
        entity.tick(&now).as_slice(),
        [Clientbound::MoveEntityRot(_)]
    ));
    entity.tick(&now);
    now.position[0] = 0.004;
    assert!(matches!(
        entity.tick(&now).as_slice(),
        [Clientbound::MoveEntityPos(_)]
    ));
}

#[test]
fn a_newcomer_gets_the_data_as_last_sent() {
    let mut entity = Entity::new();
    entity.data.set_flag(SHIFT, true);
    entity.tick(&STILL);
    // Changed since, but not yet announced.
    entity.data.set_flag(SPRINT, true);
    let kind = EntityType::from_name("minecraft:player").unwrap();
    let appearance = entity
        .mirror
        .appearance(kind, 7, &entity.data, &entity.attributes);
    let data = appearance.iter().find_map(|packet| match packet {
        Clientbound::SetEntityData(data) => Some(data.values.clone()),
        _ => None,
    });
    assert_eq!(data, Some(vec![(FLAGS, EntityValue::Byte(2))]));
}

#[test]
fn an_attribute_is_sent_when_created_and_when_sprinting_is_set_again() {
    let mut entity = Entity::new();
    let count = |packets: Vec<Clientbound>| match packets.as_slice() {
        [.., Clientbound::UpdateAttributes(update)] => update.attributes.0.len(),
        _ => 0,
    };
    entity.attributes.tick(false);
    entity.data.set_flag(SHIFT, true);
    assert_eq!(count(entity.tick(&STILL)), 2);
    for _ in 0..2 {
        entity.attributes.set_sprinting(true);
        entity.tick(&STILL);
        entity.attributes.set_sprinting(true);
        entity.data.touch(FLAGS);
        assert_eq!(count(entity.tick(&STILL)), 1);
    }
}

#[test]
fn a_step_after_a_push_starts_at_once() {
    let mut entity = Entity::new();
    entity.tick(&STILL);
    entity.tick(&STILL);
    let pushed = State {
        position: [0.5, 0.0, 0.0],
        pushed: true,
        ..STILL
    };
    match entity.tick(&pushed).as_slice() {
        [Clientbound::MoveEntityPos(packet)] => assert!(matches!(
            packet.delta,
            VecDelta::Stepped {
                start_immediately: true,
                ..
            }
        )),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_stop_is_sent_however_slow_the_entity_was() {
    // Well below the threshold of a velocity change.
    let drifting = State {
        velocity: [1.0e-4, 0.0, 0.0],
        ..STILL
    };
    let mut entity = Entity::new();
    entity.mirror = Mirror::new(1, 2, &drifting);
    let stopped = State {
        pushed: true,
        ..STILL
    };
    assert!(matches!(
        entity.tick(&stopped).first(),
        Some(Clientbound::SetEntityMotion(_))
    ));
}

#[test]
fn a_move_too_long_for_a_step_does_not_delay_the_full_position() {
    let mut entity = Entity::new();
    let far = State {
        position: [100.0, 0.0, 0.0],
        ..STILL
    };
    let syncs: Vec<usize> = (0..802)
        .filter(|&tick| {
            let now = if tick < 100 { &STILL } else { &far };
            let sent = entity.tick(now);
            matches!(sent.first(), Some(Clientbound::EntityPositionSync(_)))
        })
        .collect();
    assert_eq!(syncs, [100, 800]);
}
