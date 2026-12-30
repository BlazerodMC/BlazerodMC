use blazerod_data::{Block, EntityType, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::{Difficulty, GameType};

use crate::bolt::Bolt;
use crate::collision::BlockView;
use crate::entities::Of;
use crate::game::Game;
use crate::game::breaking::tests::hold;
use crate::game::movement::tests::{FLOOR, advance, packets, world};
use crate::inventory::{Slot, Stack};

fn bolts(game: &Game) -> usize {
    let bolts: Of<'_, Bolt> = game.entities.store.of();
    bolts.len()
}

fn fires(game: &Game, [x, y, z]: [i32; 3]) -> usize {
    let near = (x - 1..=x + 1).flat_map(|x| (z - 1..=z + 1).map(move |z| [x, z]));
    let near = near.flat_map(|[x, z]| (y - 1..=y + 1).map(move |y| [x, y, z]));
    near.filter(|&[x, y, z]| {
        let state = game.chunks.block_state(x, y, z);
        state.is_some_and(|state| state.block() == Block::FIRE)
    })
    .count()
}

/// A survival player at the origin, and a bolt summoned `away` blocks to the south.
fn struck(difficulty: Difficulty, away: f64) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.rules.difficulty = difficulty;
    game.players.get_mut(&id).unwrap().loading = 0;
    packets(&mut game, id);
    game.run_console(
        &format!("summon lightning_bolt 0.5 {FLOOR} {}", 0.5 + away),
        true,
    );
    assert_eq!(bolts(&game), 1);
    (game, id)
}

#[test]
fn a_bolt_is_seen_harms_those_around_and_goes() {
    let (mut game, id) = struck(Difficulty::Easy, 2.0);
    let at = game.players[&id].player.position;
    game.run_console(&format!("summon cow 1.5 {} 3.5", at[1]), true);
    let cow = game.mobs().iter().next().unwrap().id;
    let whole = game.mobs().get(cow).unwrap().health;
    let mut seen = 0;
    for _ in 0..80 {
        advance(&mut game, &[]);
        seen += packets(&mut game, id)
            .into_iter()
            .filter(|packet| {
                matches!(packet, Clientbound::AddEntity(added)
                    if added.kind.0 == EntityType::LIGHTNING_BOLT)
            })
            .count();
    }
    assert_eq!((seen, bolts(&game)), (1, 0));
    // Five, and what it burns after that.
    assert!(game.players[&id].player.health <= 15.0);
    assert!(
        game.mobs()
            .get(cow)
            .is_none_or(|cow| cow.health <= whole - 5.0)
    );
}

#[test]
fn a_bolt_far_off_harms_nobody_and_lights_no_fire_on_easy() {
    let (mut game, id) = struck(Difficulty::Easy, 8.0);
    for _ in 0..40 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.players[&id].player.health, 20.0);
    // Easy has the fire of a new flash alone, at its spot.
    let at = [0, FLOOR as i32, 8];
    assert!(fires(&game, at) <= 1);
}

#[test]
fn a_bolt_lights_fires_on_normal_unless_the_rule_forbids() {
    for (radius, lit) in [(-1, true), (0, false)] {
        let (mut game, _) = struck(Difficulty::Normal, 8.0);
        game.set_fire_spread_radius(radius);
        advance(&mut game, &[]);
        let at = [0, FLOOR as i32, 8];
        assert_eq!(fires(&game, at) > 0, lit, "{radius}");
    }
}

/// A survival player on the ground of a thunderstorm, or of a clear day.
fn storm(thundering: bool) -> (Game, i32) {
    let (mut game, id) = struck(Difficulty::Easy, 40.0);
    game.set_weather(0, 100_000, thundering, thundering);
    for _ in 0..200 {
        advance(&mut game, &[]);
    }
    assert_eq!(bolts(&game), 0);
    packets(&mut game, id);
    (game, id)
}

fn trident(game: &mut Game, id: i32, channeling: bool) -> Stack {
    let mut components = Compound::new();
    if channeling {
        let mut levels = Compound::new();
        levels.insert("minecraft:channeling", Tag::Int(1));
        components.insert("minecraft:enchantments", Tag::Compound(levels));
    }
    hold(game, id, 0, "minecraft:trident", Some(components));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[0] {
        Slot::Stack(stack) => stack.clone(),
        _ => panic!("no trident"),
    }
}

#[test]
fn channeling_calls_a_bolt_on_who_is_hurt_under_the_sky_in_a_thunderstorm() {
    let cases = [
        (true, true, 0, 1),
        (false, true, 0, 0),
        (true, false, 0, 0),
        (true, true, 1, 0),
    ];
    for (thundering, channeling, roofed, called) in cases {
        let (mut game, id) = storm(thundering);
        let y = game.players[&id].player.position[1] as i32;
        if roofed == 1 {
            game.run_console(&format!("setblock 0 {} 0 stone", y + 3), true);
            for _ in 0..5 {
                advance(&mut game, &[]);
            }
        }
        let trident = trident(&mut game, id, channeling);
        game.channel_into_body(&trident, id);
        assert_eq!(bolts(&game), called, "{thundering} {channeling} {roofed}");
    }
}

/// And on a rod, at the spot it is struck, kept inside the block; on no other block.
#[test]
fn channeling_calls_a_bolt_on_a_lightning_rod_alone() {
    let (mut game, id) = storm(true);
    let y = game.players[&id].player.position[1] as i32;
    let spot = [3.5, f64::from(y) + 3.0, 0.5];
    let trident = trident(&mut game, id, true);
    game.run_console(&format!("setblock 3 {y} 0 stone"), true);
    advance(&mut game, &[]);
    game.channel_into_block(&trident, [3, y, 0], spot);
    assert_eq!(bolts(&game), 0);
    game.run_console(
        &format!("setblock 3 {y} 0 waxed_oxidized_lightning_rod"),
        true,
    );
    advance(&mut game, &[]);
    packets(&mut game, id);
    game.channel_into_block(&trident, [3, y, 0], spot);
    let called: Of<'_, Bolt> = game.entities.store.of();
    let at: Vec<f64> = called.iter().map(|bolt| bolt.position[1]).collect();
    assert_eq!(at, [f64::from(y) + 1.0 - f64::from(1.0e-5_f32)]);
    let sound = i32::from(SoundEvent::ITEM_TRIDENT_THUNDER.id());
    let heard = packets(&mut game, id).into_iter().any(|packet| {
        matches!(packet, Clientbound::Sound(heard) if heard.sound.registered() == Some(sound))
    });
    assert!(heard);
}
