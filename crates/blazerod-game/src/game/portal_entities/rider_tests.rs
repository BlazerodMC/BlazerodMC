use super::tests::{drop_items, held, serve, serve_for, standing_by};
use crate::entities::Entity;
use crate::game::movement::tests::FLOOR;

#[test]
fn who_dies_in_the_tick_their_cart_crosses_stays() {
    let (mut game, id) = standing_by();
    // The other side is made and loaded.
    drop_items(&mut game, 1);
    serve_for(&mut game, 20);
    game.run_console(&format!("summon minecart 2.5 {FLOOR} 2.0"), true);
    let cart = {
        let store = &mut game.entities.store;
        store.live_mut().next().unwrap().entity.id()
    };
    game.players.get_mut(&id).unwrap().player.position = [2.5, FLOOR, 2.5];
    game.board_cart(id, cart);
    let store = &mut game.entities.store;
    let moving = store.live_mut().find(|entry| entry.entity.id() == cart);
    moving.unwrap().entity.body_mut().position = [2.5, FLOOR, 0.5];
    // Held, and its search answered; then death before it is looked at again.
    serve(&mut game);
    assert_eq!(game.players.get(&id).and_then(|p| p.riding()), Some(cart));
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    game.tick_portal_entities();
    let carts = |e: &Entity| matches!(e, Entity::Minecart(_));
    assert_eq!(held(&mut game, carts), [0, 1]);
    assert!(game.players.contains_key(&id));
}
