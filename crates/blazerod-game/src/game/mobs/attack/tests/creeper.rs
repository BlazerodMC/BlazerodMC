use blazerod_data::{Block, SoundEvent};
use blazerod_nbt::Tag;

use super::*;
use crate::collision::BlockView;

/// A creeper `east` and `south` of the player, which stands still.
fn creeper(game: &mut Game, player: i32, [east, south]: [f64; 2], data: &str) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let line = format!("summon creeper {} {y} {} {data}", x + east, z + south);
    run(game, line.trim_end());
    let id = game.mobs().iter().last().unwrap().id;
    change(game, id, |mob| mob.no_ai = true);
    id
}

fn ticks(game: &mut Game, n: u32) {
    for _ in 0..n {
        game.tick();
    }
}

fn sound(event: SoundEvent) -> String {
    format!("Registered({})", i32::from(event.id()))
}

/// The block under the creature `id`.
fn floor(game: &Game, id: i32) -> ([i32; 3], Block) {
    let [x, y, z] = mob(game, id).position.map(|c| c.floor() as i32);
    let under = [x, y - 1, z];
    let state = game.chunks.block_state(x, y - 1, z).expect("loaded");
    (under, state.block())
}

/// Lit, it hisses, swells and is gone with what was around it, leaving nothing of itself.
#[test]
fn a_lit_creeper_blows_up() {
    let (mut game, player) = ready();
    let id = creeper(&mut game, player, [12.0, 0.0], "{ignited:1b}");
    let (under, before) = floor(&game, id);
    assert_ne!(before, Block::AIR);
    game.take_out(player);
    ticks(&mut game, 29);
    let sent = packets(&mut game, player).join("\n");
    assert!(
        sent.contains(&sound(SoundEvent::ENTITY_CREEPER_PRIMED)),
        "{sent}"
    );
    assert!(game.mobs().get(id).is_some());
    ticks(&mut game, 2);
    assert!(game.mobs().get(id).is_none());
    let [x, y, z] = under;
    let left = game.chunks.block_state(x, y, z).expect("loaded").block();
    assert_eq!(left, Block::AIR);
    let dropped = game.items().iter().map(|item| item.stack.kind.item);
    assert!(dropped.into_iter().all(|item| item != Item::GUNPOWDER));
}

#[test]
fn mob_griefing_off_keeps_the_blocks() {
    let (mut game, player) = ready();
    run(&mut game, "gamerule mob_griefing false");
    let id = creeper(&mut game, player, [12.0, 0.0], "{ignited:1b}");
    let (under, before) = floor(&game, id);
    ticks(&mut game, 32);
    assert!(game.mobs().get(id).is_none());
    let [x, y, z] = under;
    assert_eq!(game.chunks.block_state(x, y, z).unwrap().block(), before);
}

#[test]
fn a_silent_creeper_does_not_hiss() {
    let (mut game, player) = ready();
    creeper(&mut game, player, [12.0, 0.0], "{ignited:1b,Silent:1b}");
    game.take_out(player);
    ticks(&mut game, 3);
    let sent = packets(&mut game, player).join("\n");
    assert!(
        !sent.contains(&sound(SoundEvent::ENTITY_CREEPER_PRIMED)),
        "{sent}"
    );
}

/// Those who see it are told that it swells, is charged and is lit.
#[test]
fn what_a_creeper_shows_is_told() {
    let (mut game, player) = ready();
    let id = creeper(&mut game, player, [0.0, 8.0], "");
    change(&mut game, id, |mob| mob.left_handed = false);
    advance(&mut game);
    game.take_out(player);
    let data = format!("SetEntityData(SetEntityData {{ entity_id: {id},");
    let told = |game: &mut Game| {
        game.tick();
        let sent = packets(game, player);
        sent.into_iter()
            .filter(|one| one.starts_with(&data))
            .collect::<String>()
    };
    change(&mut game, id, |mob| mob.set_tag("powered", Tag::Byte(1)));
    let sent = told(&mut game);
    assert!(sent.contains("(17, Boolean(true))"), "{sent}");
    change(&mut game, id, |mob| mob.set_tag("ignited", Tag::Byte(1)));
    let sent = told(&mut game);
    assert!(sent.contains("(18, Boolean(true))"), "{sent}");
    assert!(sent.contains("(16, Int(1))"), "{sent}");
}

#[test]
fn lightning_charges_it() {
    let (mut game, player) = ready();
    let id = creeper(&mut game, player, [0.0, 12.0], "");
    let [x, y, z] = mob(&game, id).position;
    run(&mut game, &format!("summon lightning_bolt {x} {y} {z}"));
    ticks(&mut game, 5);
    assert!(mob(&game, id).powered());
}

/// Flint and steel wears, a fire charge is used up, and each lights it with its own sound;
/// anything else does nothing.
#[test]
fn flint_and_steel_and_fire_charges_light_it() {
    for (item, heard) in [
        (
            Item::FLINT_AND_STEEL,
            Some(SoundEvent::ITEM_FLINTANDSTEEL_USE),
        ),
        (Item::FIRE_CHARGE, Some(SoundEvent::ITEM_FIRECHARGE_USE)),
        (Item::STICK, None),
    ] {
        let (mut game, player) = ready();
        let id = creeper(&mut game, player, [0.0, 2.0], "");
        let slot = game.players[&player].hand_slot(false);
        let playing = game.players.get_mut(&player).unwrap();
        playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, 1));
        game.take_out(player);
        game.input(
            player,
            Input::Interact {
                target: id,
                offhand: false,
                location: [0.0; 3],
            },
        )
        .unwrap();
        game.tick();
        assert_eq!(mob(&game, id).ignited(), heard.is_some(), "{item:?}");
        // The one who lights it is left to play the sound itself.
        let sent = packets(&mut game, player).join("\n");
        if let Some(heard) = heard {
            assert!(!sent.contains(&sound(heard)), "{sent}");
        }
        let after = &game.players[&player].player.inventory().slots[slot];
        match item {
            Item::FIRE_CHARGE => assert!(matches!(after, Slot::Empty)),
            Item::FLINT_AND_STEEL => {
                let Slot::Stack(stack) = after else {
                    panic!("{after:?}");
                };
                assert!(format!("{stack:?}") != format!("{:?}", Stack::plain(item, 1)));
            }
            _ => assert!(matches!(after, Slot::Stack(_))),
        }
    }
}

/// Its blow only swings: it is there to come close.
#[test]
fn its_blow_hurts_nobody() {
    let (mut game, player) = ready();
    let id = creeper(&mut game, player, [0.0, 2.0], "");
    game.take_out(player);
    change(&mut game, id, |mob| mob.hunt.blow = Some(player));
    game.mob_attacks();
    assert_eq!(game.players[&player].player.health, 20.0);
    let sent = packets(&mut game, player);
    assert!(
        sent.iter().any(|one| one.starts_with("SwingAnimation")),
        "{sent:?}"
    );
}

/// One left to itself comes to a player, swells and blows up.
#[test]
fn a_creeper_comes_and_blows_up() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, &format!("summon creeper {x} {y} {}", z + 8.0));
    for _ in 0..900 {
        game.tick();
        if game.mobs().iter().next().is_none() {
            break;
        }
    }
    assert!(game.mobs().iter().next().is_none());
}

/// A creeper shot down by a skeleton drops a music disc; not one which a player kills.
#[test]
fn a_skeleton_gets_a_music_disc_out_of_it() {
    let discs = |by_skeleton: bool| {
        let (mut game, player) = ready();
        let id = creeper(&mut game, player, [0.0, 8.0], "{Health:1f}");
        let [x, y, z] = game.players[&player].player.position;
        run(&mut game, &format!("summon skeleton {x} {y} {}", z + 10.0));
        let archer = game.mobs().iter().last().unwrap().id;
        change(&mut game, archer, |mob| mob.no_ai = true);
        if by_skeleton {
            game.entities.random = LegacyRandom::new(7);
            change(&mut game, archer, |mob| mob.bow.shot = Some(player));
            game.mob_attacks();
            ticks(&mut game, 10);
        } else {
            game.hurt_mob(id, kind("minecraft:player_attack"), 40.0, Some(player));
        }
        assert!(mob(&game, id).health <= 0.0);
        let items = game.items();
        items
            .iter()
            .filter(|item| item.stack.kind.item.name().contains("music_disc"))
            .count()
    };
    assert_eq!(discs(true), 1);
    assert_eq!(discs(false), 0);
}

/// Nor one which another creature kills.
#[test]
fn a_zombie_gets_no_music_disc_out_of_it() {
    let (mut game, player) = ready();
    creeper(&mut game, player, [0.0, 8.0], "{Health:1f}");
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon zombie {x} {y} {} {{NoAI:1b}}", z + 10.0),
    );
    let line = "damage @e[type=creeper,limit=1] 40 minecraft:mob_attack by @e[type=zombie,limit=1]";
    run(&mut game, line);
    let items = game.items();
    let mut names = items.iter().map(|item| item.stack.kind.item.name());
    assert!(names.all(|name| !name.contains("music_disc")));
}

#[test]
fn only_a_creeper_is_lit() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon cow {x} {y} {} {{NoAI:1b}}", z + 2.0),
    );
    let id = game.mobs().iter().next().unwrap().id;
    let slot = game.players[&player].hand_slot(false);
    let playing = game.players.get_mut(&player).unwrap();
    let flint = Stack::plain(Item::FLINT_AND_STEEL, 1);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(flint.clone());
    let click = Input::Interact {
        target: id,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, click).unwrap();
    assert!(!mob(&game, id).ignited());
    let Slot::Stack(stack) = &game.players[&player].player.inventory().slots[slot] else {
        panic!("gone");
    };
    assert_eq!(format!("{stack:?}"), format!("{flint:?}"));
}

/// Swelling, it stands where it is.
#[test]
fn a_swelling_creeper_stands_still() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, &format!("summon creeper {x} {y} {}", z + 8.0));
    let id = game.mobs().iter().next().unwrap().id;
    for _ in 0..900 {
        game.tick();
        if mob(&game, id).fuse.swell > 0 {
            break;
        }
    }
    // What it had of speed is lost first.
    ticks(&mut game, 6);
    let from = mob(&game, id).position;
    ticks(&mut game, 10);
    let to = mob(&game, id).position;
    let gone = (to[0] - from[0]).hypot(to[2] - from[2]);
    assert!(gone < 0.2, "{gone}");
}

fn kind(name: &str) -> u16 {
    blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id(name)
        .unwrap()
}

/// The blast harms who stands near, more so when charged, and its death message names it.
#[test]
fn the_blast_harms_and_is_named() {
    let harm = |data: &str| {
        let (mut game, player) = ready();
        creeper(&mut game, player, [0.0, 4.0], data);
        ticks(&mut game, 32);
        20.0 - game.players[&player].player.health
    };
    let (plain, charged) = (harm("{ignited:1b}"), harm("{ignited:1b,powered:1b}"));
    assert!(plain > 0.0, "{plain}");
    assert!(charged > plain, "{plain} {charged}");
    let (mut game, player) = ready();
    creeper(&mut game, player, [0.0, 1.0], "{ignited:1b}");
    game.players.get_mut(&player).unwrap().player.health = 1.0;
    game.take_out(player);
    ticks(&mut game, 32);
    let sent = packets(&mut game, player).join("\n");
    let key = |name: &str| format!("{:?}", name.as_bytes());
    let key = |name: &str| key(name).trim_matches(['[', ']']).to_owned();
    for name in ["death.attack.explosion.player", "entity.minecraft.creeper"] {
        assert!(sent.contains(&key(name)), "{name} {sent}");
    }
}

/// Of two lit side by side, the blast of the first kills the second before it blows.
#[test]
fn a_creeper_killed_by_a_blast_does_not_blow() {
    let (mut game, player) = ready();
    for south in [12.0, 12.5] {
        creeper(&mut game, player, [0.0, south], "{ignited:1b,Health:1f}");
    }
    game.take_out(player);
    ticks(&mut game, 32);
    let sent = packets(&mut game, player);
    let blasts = sent.iter().filter(|one| one.starts_with("Explode("));
    assert_eq!(blasts.count(), 1, "{sent:?}");
}

/// Those around hear it being lit.
#[test]
fn another_player_hears_it_lit() {
    for (item, lit) in [
        (Item::FLINT_AND_STEEL, SoundEvent::ITEM_FLINTANDSTEEL_USE),
        (Item::FIRE_CHARGE, SoundEvent::ITEM_FIRECHARGE_USE),
    ] {
        heard_lit(item, lit);
    }
}

fn heard_lit(item: Item, lit: SoundEvent) {
    let (mut game, player) = ready();
    let id = creeper(&mut game, player, [0.0, 2.0], "");
    let other = crate::game::tests::join(&mut game, 2);
    crate::game::tests::advance(&mut game);
    crate::game::tests::advance(&mut game);
    game.input(other, Input::Loaded).unwrap();
    let slot = game.players[&player].hand_slot(false);
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, 1));
    game.take_out(other);
    let click = Input::Interact {
        target: id,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, click).unwrap();
    game.tick();
    let sent = packets(&mut game, other).join("\n");
    let lit = sound(lit);
    assert!(sent.contains(&lit), "{sent}");
}

/// Its arms count as raised to those who see it for as long as it hunts.
#[test]
fn a_hunting_creeper_is_aggressive() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, &format!("summon creeper {x} {y} {}", z + 10.0));
    let id = game.mobs().iter().next().unwrap().id;
    // To the first tick of its chase, which makes its way.
    for _ in 0..200 {
        game.tick();
        if mob(&game, id).hunt.pathed.is_some() {
            break;
        }
    }
    assert!(mob(&game, id).hunt.pathed.is_some());
    assert!(mob(&game, id).hunt.aggressive);
}

/// The blast is told while its client still knows the creeper.
#[test]
fn the_blast_is_told_before_the_creeper_goes() {
    let (mut game, player) = ready();
    creeper(&mut game, player, [0.0, 4.0], "{ignited:1b}");
    game.take_out(player);
    ticks(&mut game, 32);
    let sent = packets(&mut game, player);
    let at = |name: &str| sent.iter().position(|one| one.starts_with(name));
    let gone = at("RemoveEntities(").expect("removed");
    assert!(at("Explode(").expect("blast") < gone, "{sent:?}");
    assert!(at("DamageEvent(").expect("harm") < gone, "{sent:?}");
}
