use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::{Interaction, Source};
use crate::game::Game;
use crate::game::movement::tests::{packets, world};
use crate::inventory::Stack;
use crate::mob::Mob;
use crate::tnt::Tnt;
use crate::world_change::UPDATE_ALL;

/// The floor of the flat world of the tests is at -60.
const Y: f64 = -60.0;
const CENTER: [f64; 3] = [0.5, -59.0, 0.5];

/// A player five blocks east of [`CENTER`], in `mode`.
fn beside(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    game.players.get_mut(&id).unwrap().player.position = [5.5, Y, 0.5];
    packets(&mut game, id);
    (game, id)
}

fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

/// The push the player is told of.
fn push(game: &mut Game, id: i32) -> Option<[f64; 3]> {
    packets(game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::AddEntityMotion(motion) => {
                let by = motion.impulse;
                Some([by.x, by.y, by.z])
            }
            _ => None,
        })
}

fn wall(game: &mut Game) {
    for y in -60..=-55 {
        for z in -4..=4 {
            let state = Block::OBSIDIAN.default_state();
            game.chunks.change_block([3, y, z], state, UPDATE_ALL);
        }
    }
}

#[test]
fn a_player_in_the_open_is_hurt_and_thrown() {
    let (mut game, id) = beside(GameType::Survival);
    game.explode(CENTER, 4.0, Interaction::None);
    // 5.099 blocks of 8, all of it seen: 14.83 points, 8.42 on easy.
    assert!(
        (health(&game, id) - 11.58).abs() < 0.05,
        "{}",
        health(&game, id)
    );
    // From the middle to the eyes, 5 across and 0.62 up, by what is left of the distance.
    let [x, y, z] = push(&mut game, id).expect("told");
    assert!((x - 0.3598).abs() < 1.0e-3, "{x}");
    assert!((y - 0.0446).abs() < 1.0e-3, "{y}");
    assert_eq!(z, 0.0);
}

/// Behind a wall one is hurt by 1, and thrown by nothing.
#[test]
fn a_wall_shelters() {
    let (mut game, id) = beside(GameType::Survival);
    wall(&mut game);
    game.explode(CENTER, 4.0, Interaction::None);
    assert_eq!(health(&game, id), 19.0);
    assert_eq!(push(&mut game, id), Some([0.0; 3]));
}

#[test]
fn who_is_thrown_and_who_is_not() {
    for (mode, flying, thrown) in [
        (GameType::Creative, false, true),
        (GameType::Creative, true, false),
        (GameType::Spectator, true, false),
    ] {
        let (mut game, id) = beside(mode);
        game.players.get_mut(&id).unwrap().player.abilities.flying = flying;
        game.explode(CENTER, 4.0, Interaction::None);
        assert_eq!(push(&mut game, id).is_some(), thrown, "{mode:?} {flying}");
        assert_eq!(health(&game, id), 20.0, "{mode:?}");
    }
}

#[test]
fn out_of_reach_nothing_happens() {
    let (mut game, id) = beside(GameType::Survival);
    game.players.get_mut(&id).unwrap().player.position[0] = 8.7;
    game.explode(CENTER, 4.0, Interaction::None);
    assert_eq!(health(&game, id), 20.0);
    assert_eq!(push(&mut game, id), None);
}

/// The key of the message of the death of the player, after a TNT which `owned` says they lit.
fn killed(owned: bool) -> String {
    let (mut game, id) = beside(GameType::Survival);
    game.players.get_mut(&id).unwrap().player.health = 2.0;
    let source = Source {
        direct: Some((999, Text::literal("boom"))),
        owner: owned.then_some(id),
        creature: false,
    };
    game.explode_from(CENTER, 4.0, Interaction::None, &source);
    let message = packets(&mut game, id)
        .into_iter()
        .find_map(|packet| match packet {
            Clientbound::PlayerCombatKill(kill) => {
                let mut bytes = Vec::new();
                blazerod_protocol::Encode::encode(&kill.message, &mut bytes).unwrap();
                let (tag, _) = blazerod_nbt::read_network(&bytes, u64::MAX).unwrap();
                tag
            }
            _ => None,
        });
    let Some(Tag::Compound(text)) = message else {
        panic!("killed");
    };
    match text.get("translate") {
        Some(Tag::String(key)) => key.to_string_lossy(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_death_says_who_lit_it() {
    assert_eq!(killed(true), "death.attack.explosion.player");
    assert_eq!(killed(false), "death.attack.explosion");
}

fn summon(game: &mut Game, what: &str) {
    game.run_console(&format!("summon {what}"), true);
    game.tick();
}

#[test]
fn a_creature_is_hurt_and_thrown_away() {
    let (mut game, _) = beside(GameType::Spectator);
    summon(&mut game, "cow 3.5 -60 0.5 {NoAI:1b}");
    let cow = game.mobs().iter().next().unwrap().id;
    let before = game.entities.store.get_mut::<Mob>(cow).unwrap().health;
    game.explode(CENTER, 2.0, Interaction::None);
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    assert!(mob.health < before, "{}", mob.health);
    assert!(mob.velocity[0] > 0.0, "{:?}", mob.velocity);
}

#[test]
fn a_tnt_is_thrown_and_keeps_its_fuse() {
    let (mut game, _) = beside(GameType::Spectator);
    game.prime_tnt([4, -60, 0]);
    let before = game
        .entities
        .store
        .of::<Tnt>()
        .iter()
        .next()
        .unwrap()
        .velocity;
    game.explode(CENTER, 4.0, Interaction::None);
    let tnt = game.entities.store.of::<Tnt>().iter().next().unwrap();
    assert!(tnt.velocity[0] > before[0] + 0.3, "{:?}", tnt.velocity);
    assert_eq!(tnt.fuse, 80);
}

fn lying(game: &Game, item: Item) -> usize {
    let items = game.items();
    items
        .iter()
        .filter(|one| one.stack.kind.item == item)
        .count()
}

/// A shulker box item holding one diamond.
fn boxed() -> Stack {
    let mut held = Compound::new();
    held.insert("id", Tag::String("minecraft:diamond".into()));
    let mut slot = Compound::new();
    slot.insert("slot", Tag::Int(0));
    slot.insert("item", Tag::Compound(held));
    let mut components = Compound::new();
    components.insert("minecraft:container", Tag::List(vec![Tag::Compound(slot)]));
    let mut raw = Compound::new();
    raw.insert("id", Tag::String("minecraft:shulker_box".into()));
    raw.insert("components", Tag::Compound(components));
    Stack::new(Item::from_name("minecraft:shulker_box").unwrap(), 1, raw)
}

#[test]
fn items_near_are_destroyed_but_the_star_and_a_box_lets_go() {
    let (mut game, _) = beside(GameType::Spectator);
    let star = Item::from_name("minecraft:nether_star").unwrap();
    game.spawn_item([2.5, Y, 0.5], Stack::plain(Item::DIAMOND, 1));
    game.spawn_item([2.5, Y, 0.5], Stack::plain(star, 1));
    game.spawn_item([1.5, Y, 0.5], boxed());
    game.spawn_item([8.0, Y, 0.5], Stack::plain(Item::BEEF, 1));
    let shulker = Item::from_name("minecraft:shulker_box").unwrap();
    game.explode(CENTER, 4.0, Interaction::None);
    assert_eq!(lying(&game, star), 1);
    assert_eq!(lying(&game, shulker), 0);
    // The one which lay there went, the one of the box came out.
    assert_eq!(lying(&game, Item::DIAMOND), 1);
    // Too far to be destroyed: 1 point and a half of 5.
    assert_eq!(lying(&game, Item::BEEF), 1);
}

#[test]
fn a_creature_which_may_not_grief_leaves_the_items() {
    let (mut game, _) = beside(GameType::Spectator);
    game.run_console("gamerule mob_griefing false", true);
    game.spawn_item([1.5, Y, 0.5], Stack::plain(Item::DIAMOND, 1));
    game.explode(CENTER, 4.0, Interaction::Mob);
    assert_eq!(lying(&game, Item::DIAMOND), 1);
}

#[test]
fn who_lights_a_tnt_is_kept_saved_and_passed_on() {
    let (mut game, _) = beside(GameType::Spectator);
    game.prime_tnt_by([0, -50, 0], Some(7));
    let tnt = game.entities.store.of::<Tnt>().iter().next().unwrap();
    let read = Tnt::load(5, &tnt.save(), 1).expect("a tnt");
    assert_eq!(read.owner, Some(7));
}

/// An arrow on fire lights the TNT it strikes; one which is not leaves it.
#[test]
fn a_burning_arrow_lights_tnt() {
    for (data, lit) in [
        ("{Fire:100s,Motion:[1.0d,0.0d,0.0d]}", 1),
        ("{Motion:[1.0d,0.0d,0.0d]}", 0),
    ] {
        let (mut game, _) = beside(GameType::Spectator);
        let tnt = Block::TNT.default_state();
        game.chunks.change_block([3, -59, 0], tnt, UPDATE_ALL);
        game.run_console(&format!("summon arrow 0.5 -58.5 0.5 {data}"), true);
        for _ in 0..5 {
            game.tick();
        }
        assert_eq!(game.entities.store.of::<Tnt>().len(), lit, "{data}");
    }
}
