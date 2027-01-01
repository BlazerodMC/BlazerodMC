//! What every animal does with its food, and what it leaves when it dies. A new one gets its
//! row here.

use blazerod_data::Item;
use blazerod_world::save::GameType;

use crate::game::mobs::tests::{ready, run};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::mob::{CHICKEN, COW, Mob, PIG, SHEEP, SPECIES, STRIDER, Species};
use blazerod_data::EntityType;

/// The kind, its food, what it always drops and what it may drop besides.
type Row = (&'static Species, Item, Item, &'static [Item]);

const ANIMALS: [Row; 5] = [
    (&CHICKEN, Item::WHEAT_SEEDS, Item::CHICKEN, &[Item::FEATHER]),
    (&COW, Item::WHEAT, Item::BEEF, &[Item::LEATHER]),
    (&PIG, Item::CARROT, Item::PORKCHOP, &[]),
    (&SHEEP, Item::WHEAT, Item::MUTTON, &[Item::WHITE_WOOL]),
    (&STRIDER, Item::WARPED_FUNGUS, Item::STRING, &[]),
];

#[test]
fn every_species_with_a_food_has_its_row() {
    for &species in SPECIES {
        let row = ANIMALS.iter().any(|row| row.0.kind == species.kind);
        // A hoglin does not follow its food: `hoglin_tests` feeds it.
        let fed = species.food.is_some() && species.kind != EntityType::HOGLIN;
        assert_eq!(row, fed, "{}", species.name);
    }
}

/// A player in survival who holds `count` of `item`, on the ground.
fn with(item: Item, count: i32) -> (Game, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(false);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, count));
    playing.player.game_mode = GameType::Survival;
    playing.player.abilities.instabuild = false;
    (game, player)
}

fn held(game: &Game, player: i32) -> i32 {
    let playing = &game.players[&player];
    match &playing.player.inventory().slots[playing.hand_slot(false)] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

#[test]
fn every_animal_follows_its_food_eats_it_and_has_young() {
    for (species, food, ..) in ANIMALS {
        let name = species.name;
        let kind = species.kind.name();
        let (mut game, player) = with(food, 4);
        let [x, y, z] = game.players[&player].player.position;
        // With data, so that nobody is drawn to ride it.
        run(
            &mut game,
            &format!("summon {kind} {x} {y} {} {{}}", z + 8.0),
        );
        for _ in 0..300 {
            game.tick();
            game.take_out(player);
        }
        let at = game.mobs().iter().next().unwrap().position;
        let away = (at[0] - x).hypot(at[2] - z);
        assert!(away < 3.5, "{name}: {away}");
        let [ex, ey, ez] = at;
        run(
            &mut game,
            &format!("summon {kind} {ex} {ey} {} {{}}", ez + 1.0),
        );
        let ids: Vec<i32> = game.mobs().iter().map(|mob| mob.id).collect();
        for target in ids {
            let offhand = false;
            game.input(
                player,
                Input::Interact {
                    target,
                    offhand,
                    location: [0.0; 3],
                },
            )
            .unwrap();
            let mob = game.entities.store.get_mut::<Mob>(target).unwrap();
            assert!(mob.love > 0, "{name}");
        }
        assert_eq!(held(&game, player), 2, "{name}");
        for _ in 0..400 {
            game.tick();
            game.take_out(player);
        }
        let young = game.mobs().iter().filter(|mob| mob.baby()).count();
        assert_eq!((game.mobs().iter().count(), young), (3, 1), "{name}");
        // Only a hoglin's young one stays for having been born so.
        let stays = game.mobs().iter().any(|mob| mob.baby() && mob.persistent);
        assert!(!stays, "{name}");
    }
}

#[test]
fn every_animal_drops_its_meat_and_nothing_foreign() {
    for (species, _, meat, besides) in ANIMALS {
        let name = species.name;
        let kind = species.kind.name();
        let (mut game, player) = with(Item::STICK, 1);
        let [x, y, z] = game.players[&player].player.position;
        run(
            &mut game,
            &format!("summon {kind} {x} {y} {} {{NoAI:1b}}", z + 6.0),
        );
        run(&mut game, &format!("kill @e[type={kind}]"));
        let items = game.items();
        let dropped: Vec<Item> = items.iter().map(|one| one.stack.kind.item).collect();
        assert!(dropped.contains(&meat), "{name}: {dropped:?}");
        let known = |item: &Item| *item == meat || besides.contains(item);
        assert!(dropped.iter().all(known), "{name}: {dropped:?}");
    }
}
