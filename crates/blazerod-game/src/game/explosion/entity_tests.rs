use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_text::Text;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use super::{Interaction, Source};
use crate::experience_orb::ExperienceOrb;
use crate::game::Game;
use crate::game::movement::tests::{packets, world};
use crate::game::place::Click;
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;
use crate::player::FEET_SLOT;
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
        ..Source::default()
    };
    game.explode_from(CENTER, 4.0, Interaction::None, &source);
    death_key(&mut game, id)
}

/// The key of the death message `id` has been sent.
fn death_key(game: &mut Game, id: i32) -> String {
    let message = packets(game, id)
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

/// From the flint and steel, through the TNT which the first one sets off, to the message.
#[test]
fn who_lit_the_first_tnt_is_blamed_for_the_last_one() {
    let (mut game, id) = world(GameType::Survival, &[]);
    for x in [2, 4] {
        let tnt = Block::TNT.default_state();
        game.chunks.change_block([x, -60, 0], tnt, UPDATE_ALL);
    }
    let stack = crate::crafting::stack(Item::FLINT_AND_STEEL, 1, None);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[0] = Slot::Stack(stack);
    playing.player.selected_slot = 0;
    playing.player.position = [2.5, Y, 2.5];
    let click = Click {
        pos: BlockPos { x: 2, y: -60, z: 0 },
        face: Face::Up,
        cursor: [0.5, 1.0, 0.5],
        offhand: false,
    };
    game.place(id, click);
    assert_eq!(game.entities.store.of::<Tnt>().len(), 1);
    // Out of the reach of the first one.
    game.players.get_mut(&id).unwrap().player.position = [20.5, Y, 0.5];
    for _ in 0..80 {
        game.tick();
    }
    assert_eq!(game.entities.store.of::<Tnt>().len(), 1);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.position, player.health) = ([5.5, Y, 0.5], 1.0);
    packets(&mut game, id);
    for _ in 0..30 {
        if game.players[&id].player.health <= 0.0 {
            break;
        }
        game.tick();
    }
    assert_eq!(death_key(&mut game, id), "death.attack.explosion.player");
}

/// Blast Protection IV holds back 0.6 of the push.
#[test]
fn blast_protection_holds_a_player_back() {
    let pushed = |level: i32| {
        let (mut game, id) = beside(GameType::Survival);
        let mut levels = Compound::new();
        levels.insert("minecraft:blast_protection", Tag::Int(level));
        let mut components = Compound::new();
        components.insert("minecraft:enchantments", Tag::Compound(levels));
        let mut raw = Compound::new();
        raw.insert("id", Tag::String("minecraft:iron_boots".into()));
        raw.insert("components", Tag::Compound(components));
        let boots = Item::from_name("minecraft:iron_boots").unwrap();
        let player = &mut game.players.get_mut(&id).unwrap().player;
        let feet = player.equipment_slot(FEET_SLOT);
        player.inventory_mut().slots[feet] = Slot::Stack(Stack::new(boots, 1, raw));
        player.refresh_equipment();
        game.explode(CENTER, 4.0, Interaction::None);
        push(&mut game, id).expect("told")[0]
    };
    let (bare, protected) = (pushed(0), pushed(4));
    assert!((protected / bare - 0.4).abs() < 0.01, "{protected} {bare}");
}

#[test]
fn a_creature_which_resists_is_not_thrown() {
    let (mut game, _) = beside(GameType::Spectator);
    let data = "{NoAI:1b,attributes:[{id:\"minecraft:explosion_knockback_resistance\",base:1.0d}]}";
    summon(&mut game, &format!("cow 3.5 -60 0.5 {data}"));
    let cow = game.mobs().iter().next().unwrap().id;
    let before = game.entities.store.get_mut::<Mob>(cow).unwrap().velocity;
    game.explode(CENTER, 2.0, Interaction::None);
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    assert_eq!(mob.velocity, before);
}

/// Most of what there is goes while the tick is going through it: several TNT burn down in the
/// same tick, among items and orbs.
#[test]
fn tnt_which_burns_down_destroys_what_the_tick_has_still_to_reach() {
    for seed in 0..16 {
        let (mut game, id) = beside(GameType::Spectator);
        game.entities.random = LegacyRandom::new(seed);
        game.players.get_mut(&id).unwrap().player.position = [20.5, Y, 0.5];
        for _ in 0..3 {
            game.prime_tnt([0, -60, 0]);
        }
        for x in 1..5 {
            let item = "{Item:{id:\"minecraft:diamond\",count:1}}";
            summon(&mut game, &format!("item {x}.5 -60 {x}.5 {item}"));
            summon(&mut game, &format!("experience_orb -{x}.5 -60 {x}.5"));
        }
        for _ in 0..100 {
            game.tick();
        }
        // The blocks which went have dropped items of their own.
        let diamonds = game.items();
        let mut diamonds = diamonds
            .iter()
            .filter(|one| one.stack.kind.item == Item::DIAMOND);
        assert!(diamonds.next().is_none(), "{seed}");
        assert!(game.entities.store.of::<Tnt>().is_empty(), "{seed}");
        assert!(
            game.entities.store.of::<ExperienceOrb>().is_empty(),
            "{seed}"
        );
    }
}

/// The cause and the direct entity of the hit told, each its id plus one.
fn named(game: &mut Game, id: i32) -> Vec<(i32, i32)> {
    packets(game, id)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::DamageEvent(hit) => Some((hit.source_cause.0, hit.source_direct.0)),
            _ => None,
        })
        .collect()
}

/// A TNT nobody lit is what hits, and nobody's doing; a creature which blows up is both.
#[test]
fn an_explosion_names_no_cause_but_who_stands_behind_it() {
    let cases = [(false, false, 0), (false, true, 1000), (true, false, 1000)];
    for (owned, creature, cause) in cases {
        let (mut game, id) = beside(GameType::Survival);
        summon(&mut game, "cow 3.5 -60 0.5 {NoAI:1b}");
        packets(&mut game, id);
        let source = Source {
            direct: Some((999, Text::literal("boom"))),
            owner: owned.then_some(id),
            creature,
            ..Source::default()
        };
        game.explode_from(CENTER, 4.0, Interaction::None, &source);
        let cause = if owned { id + 1 } else { cause };
        let told = named(&mut game, id);
        assert_eq!(told, [(cause, 1000); 2], "{owned} {creature}");
    }
}

/// The motion the client of `id` is left with: each packet of the tick in turn, as it applies
/// them, adds a push or sets the whole.
fn motion_left(game: &mut Game, id: i32) -> [f64; 3] {
    let mut left = [0.0; 3];
    for packet in packets(game, id) {
        match packet {
            Clientbound::AddEntityMotion(motion) if motion.entity_id.0 == id => {
                let by = motion.impulse;
                left = [left[0] + by.x, left[1] + by.y, left[2] + by.z];
            }
            Clientbound::SetEntityMotion(motion) if motion.entity_id.0 == id => {
                let to = motion.movement;
                left = [to.x, to.y, to.z];
            }
            _ => {}
        }
    }
    left
}

/// The motion of the hurt comes after the push and sets the whole: it has to hold it. Of a TNT
/// (no cause), of one a player lit and of a creature which blows up.
#[test]
fn a_player_hurt_by_an_explosion_is_left_thrown() {
    for (owned, creature) in [(false, false), (true, false), (false, true)] {
        let (mut game, id) = beside(GameType::Survival);
        let source = Source {
            direct: Some((999, Text::literal("boom"))),
            owner: owned.then_some(id),
            creature,
            ..Source::default()
        };
        game.explode_from(CENTER, 4.0, Interaction::None, &source);
        game.tick();
        // 5 across of the 8 it reaches, all of it seen, as the push alone.
        let [x, _, _] = motion_left(&mut game, id);
        assert!(x > 0.3, "{owned} {creature}: {x}");
    }
}

/// Who flies or looks on is neither told a push nor moved by the server.
#[test]
fn the_velocity_of_a_player_holds_the_push_only_when_they_are_pushed() {
    let cases = [
        (GameType::Creative, true, false),
        (GameType::Creative, false, true),
        (GameType::Spectator, true, false),
    ];
    for (mode, flying, pushed) in cases {
        let (mut game, id) = beside(mode);
        game.players.get_mut(&id).unwrap().player.abilities.flying = flying;
        game.explode(CENTER, 4.0, Interaction::None);
        let [x, _, _] = game.players[&id].body.velocity;
        assert_eq!(x > 0.3, pushed, "{mode:?} {flying}: {x}");
        assert_eq!(push(&mut game, id).is_some(), pushed, "{mode:?} {flying}");
    }
}
