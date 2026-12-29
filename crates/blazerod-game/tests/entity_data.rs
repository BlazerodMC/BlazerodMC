//! `SynchedEntityData`: what is sent to those who see an entity, then to a newcomer.

use blazerod_game::entity_data::{FLAGS, HEALTH, SCORE, SyncedData};
use blazerod_protocol::play::entity::EntityValue;

#[test]
fn changes_are_sent_once_and_a_newcomer_gets_what_is_not_default() {
    let mut data = SyncedData::new(vec![(HEALTH, EntityValue::Float(20.0))]);
    let health = (HEALTH, EntityValue::Float(20.0));
    // Data given at creation remain to be sent.
    assert_eq!(data.take_changes(), std::slice::from_ref(&health));
    assert_eq!(data.take_changes(), []);
    assert_eq!(data.for_newcomer(), std::slice::from_ref(&health));

    // The same value changes nothing.
    data.set(SCORE, EntityValue::Int(0));
    assert!(!data.has_changes());
    data.set(SCORE, EntityValue::Int(3));
    let score = (SCORE, EntityValue::Int(3));
    // A newcomer has the values of the last send.
    assert_eq!(data.for_newcomer(), std::slice::from_ref(&health));
    assert_eq!(data.take_changes(), std::slice::from_ref(&score));
    assert_eq!(data.take_changes(), []);
    assert_eq!(data.for_newcomer(), [health.clone(), score.clone()]);

    // Changed then restored before sending, it is sent anyway.
    data.set(FLAGS, EntityValue::Byte(2));
    data.set(FLAGS, EntityValue::Byte(0));
    assert_eq!(data.take_changes(), [(FLAGS, EntityValue::Byte(0))]);
    assert_eq!(data.for_newcomer(), [health.clone(), score]);

    // Back to default, it no longer needs to be told to a newcomer.
    data.set(SCORE, EntityValue::Int(0));
    assert_eq!(data.take_changes(), [(SCORE, EntityValue::Int(0))]);
    assert_eq!(data.for_newcomer(), [health]);
}
