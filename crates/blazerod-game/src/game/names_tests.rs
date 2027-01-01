//! A name given to a stack is seen by its owner, by who sees it held, on the ground and in a
//! window.

use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::item::Component;

use crate::game::movement::tests::packets;
use crate::game::tests::{advance, game, join};
use crate::game::{Game, Input};

const NAMED: &str = "give p1 stick[custom_name=\"Excalibur\"]";

/// How the name stands in the debug text of a packet which holds it.
fn name() -> String {
    let mut bytes = Vec::new();
    blazerod_nbt::write_network(Some(&Tag::String("Excalibur".into())), &mut bytes).unwrap();
    format!("{:?}", Component::CustomName(bytes))
}

fn told(game: &mut Game, id: i32) -> String {
    format!("{:?}", packets(game, id))
}

#[test]
fn a_name_reaches_its_owner_the_others_and_the_ground() {
    let mut game = game();
    let owner = join(&mut game, 1);
    let other = join(&mut game, 2);
    for id in [owner, other] {
        game.input(id, Input::Loaded).unwrap();
    }
    advance(&mut game);
    for _ in 0..3 {
        game.tick();
    }
    packets(&mut game, owner);
    packets(&mut game, other);
    game.run_console(NAMED, true);
    game.tick();
    game.tick();
    assert!(told(&mut game, owner).contains(&name()), "the owner");
    assert!(told(&mut game, other).contains(&name()), "who sees it held");

    // Thrown on the ground, its entity shows the name.
    game.input(
        owner,
        Input::Action {
            action: blazerod_protocol::play::serverbound::PlayerActionKind::DropAllItems,
            position: blazerod_protocol::BlockPos { x: 0, y: 0, z: 0 },
            face: 0,
            sequence: 1,
        },
    )
    .unwrap();
    for _ in 0..3 {
        game.tick();
    }
    assert!(told(&mut game, other).contains(&name()), "on the ground");
}

/// A written book used from a hand opens on its reader's screen; another item does not.
#[test]
fn a_written_book_is_opened() {
    let mut game = game();
    let id = join(&mut game, 1);
    game.input(id, Input::Loaded).unwrap();
    advance(&mut game);
    let used = |game: &mut Game| {
        let input = Input::UseItem {
            sequence: 1,
            offhand: false,
            rotation: [0.0; 2],
        };
        game.input(id, input).unwrap();
        let sent = packets(game, id);
        sent.iter()
            .filter(|packet| matches!(packet, Clientbound::OpenBook(open) if open.hand.0 == 0))
            .count()
    };
    game.tick();
    packets(&mut game, id);
    assert_eq!(used(&mut game), 0);
    let slot = game.players[&id].player.selected_slot;
    assert_eq!(slot, 0);
    let said = game.run_console(
        "give p1 written_book[written_book_content={title:\"T\",author:\"A\",pages:[\"p\"]}]",
        true,
    );
    game.tick();
    game.tick();
    let sent = told(&mut game, id);
    assert!(
        sent.contains("WrittenBook"),
        "the pages are sent: {:?}",
        said.lines
    );
    assert_eq!(used(&mut game), 1);
}
