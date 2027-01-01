use super::tests::{held, portal, serve_for};
use crate::entities::Entity;
use crate::game::movement::tests::FLOOR;

/// `WitherBoss.canUsePortal`.
#[test]
fn a_wither_in_a_portal_stays_where_it_is() {
    let mut game = portal();
    game.run_console(&format!("summon wither 2.5 {FLOOR} 0.5"), true);
    let mobs = |e: &Entity| matches!(e, Entity::Mob(_));
    assert_eq!(held(&mut game, mobs), [1, 0]);
    serve_for(&mut game, 20);
    assert_eq!(held(&mut game, mobs), [1, 0]);
}
