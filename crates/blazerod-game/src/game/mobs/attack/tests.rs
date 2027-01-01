use blazerod_data::Item;
use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::game::breaking::tests::hold;
use crate::game::tests::{advance, game, join};
use crate::game::{Input, Out};
use crate::inventory::{Slot, Stack};

mod bow;
mod creeper;
mod villager;

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A game at midnight with a loaded player, who is in survival.
fn ready() -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, "time set midnight");
    run(&mut game, "gamemode survival @a");
    game.take_out(player);
    (game, player)
}

/// A zombie of `data` at `east`, `up` and `south` blocks from the player.
fn summon(game: &mut Game, player: i32, [east, up, south]: [f64; 3], data: &str) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let line = format!("summon zombie {} {} {} {data}", x + east, y + up, z + south);
    run(game, &line);
    game.mobs().iter().last().unwrap().id
}

fn mob(game: &Game, id: i32) -> Mob {
    game.mobs().get(id).unwrap().clone()
}

fn change(game: &mut Game, id: i32, change: impl FnOnce(&mut Mob)) {
    change(game.entities.store.get_mut::<Mob>(id).unwrap());
}

fn packets(game: &mut Game, player: i32) -> Vec<String> {
    let out = game.take_out(player);
    let packets = out.iter().filter_map(|out| match out {
        Out::Packet(body) => Packet::decode(body).ok(),
        _ => None,
    });
    packets.map(|packet| format!("{packet:?}")).collect()
}

/// The health left after one blow of a zombie, by the difficulty.
fn struck(difficulty: &str) -> f32 {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, [0.0, 0.0, 3.0], "{NoAI:1b}");
    run(&mut game, &format!("difficulty {difficulty}"));
    change(&mut game, id, |mob| mob.hunt.blow = Some(player));
    game.mob_attacks();
    game.players[&player].player.health
}

#[test]
fn a_blow_hurts_by_the_difficulty() {
    assert_eq!(struck("easy"), 17.5);
    assert_eq!(struck("normal"), 17.0);
    assert_eq!(struck("hard"), 15.5);
}

#[test]
fn the_arm_swings_and_the_player_is_told_who_struck() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, [0.0, 0.0, 3.0], "{NoAI:1b}");
    game.take_out(player);
    change(&mut game, id, |mob| mob.hunt.blow = Some(player));
    game.mob_attacks();
    let sent = packets(&mut game, player);
    let swing = format!("SwingAnimation(SwingAnimation {{ entity_id: VarInt({id})");
    let swung = sent.iter().find(|one| one.starts_with(&swing));
    assert!(
        swung.is_some_and(|one| one.contains("duration: VarInt(6)")),
        "{sent:?}"
    );
    let cause = format!("source_cause: VarInt({}),", id + 1);
    let damage = sent
        .iter()
        .find(|one| one.starts_with("DamageEvent") && one.contains(&cause));
    // A blow by hand has no place of its own.
    assert!(
        damage.is_some_and(|one| one.contains("source_position: None")),
        "{sent:?}"
    );
    // Once: the blow is not landed again.
    game.mob_attacks();
    assert!(
        packets(&mut game, player)
            .iter()
            .all(|one| !one.starts_with("Swing"))
    );
}

/// The arms of one at its target are raised for those who see it.
#[test]
fn the_raised_arms_are_told() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, [0.0, 0.0, 3.0], "{NoAI:1b}");
    let flags = |game: &Game| {
        let data = crate::game::mobs::data(&mob(game, id));
        let found = data.into_iter().find(|field| field.0 == 15);
        found.map(|field| format!("{:?}", field.1))
    };
    assert_eq!(flags(&game), Some("Byte(1)".to_owned()));
    change(&mut game, id, |mob| mob.hunt.aggressive = true);
    assert_eq!(flags(&game), Some("Byte(5)".to_owned()));
}

/// A zombie of a survival world comes and hits; not one in creative or in spectator mode.
#[test]
fn a_zombie_comes_for_a_player_who_can_be_hurt() {
    let health = |mode: &str| {
        let (mut game, player) = ready();
        run(&mut game, &format!("gamemode {mode} @a"));
        summon(&mut game, player, [6.0, 0.0, 0.0], "{}");
        // Until the first blow. It looks for a player one time in five, asks to attack once a
        // second and may have strolled away meanwhile: the bound is far past all of that.
        for _ in 0..600 {
            game.tick();
            if game.players[&player].player.health < 20.0 {
                break;
            }
        }
        let hunted = game.mobs().iter().next().unwrap().hunt.target;
        (hunted, game.players[&player].player.health)
    };
    let (hunted, left) = health("survival");
    assert!(hunted.is_some() && left < 20.0, "{hunted:?} {left}");
    assert_eq!(health("creative"), (None, 20.0));
    assert_eq!(health("spectator"), (None, 20.0));
}

/// The others of its kind within its follow range and ten blocks up or down, who have no
/// target, take whoever hurt it; cows do not.
#[test]
fn a_hurt_zombie_calls_the_others() {
    let (mut game, player) = ready();
    let first = summon(&mut game, player, [0.0, 0.0, 5.0], "{NoGravity:1b}");
    let still = "{NoAI:1b}";
    let near = summon(&mut game, player, [30.0, 0.0, 5.0], still);
    let west = summon(&mut game, player, [-30.0, 0.0, 5.0], still);
    let far = summon(&mut game, player, [0.0, 0.0, 45.0], still);
    let above = summon(&mut game, player, [0.0, 14.0, 5.0], still);
    let dying = summon(&mut game, player, [4.0, 0.0, 5.0], still);
    change(&mut game, dying, |mob| mob.health = 0.0);
    let busy = summon(&mut game, player, [2.0, 0.0, 5.0], still);
    change(&mut game, busy, |mob| mob.hunt.target = Some(9999));
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, &format!("summon cow {x} {y} {}", z + 8.0));
    change(&mut game, first, |mob| mob.hurt_by(player));
    for _ in 0..4 {
        game.tick();
    }
    assert_eq!(mob(&game, first).hunt.target, Some(player));
    let target = |id| mob(&game, id).hunt.target;
    assert_eq!([target(near), target(west)], [Some(player); 2]);
    assert_eq!([target(far), target(above)], [None; 2]);
    assert_eq!(target(busy), Some(9999));
    assert_eq!(target(dying), None);
    let others = game.mobs().iter().filter(|mob| !mob.hunts());
    let cows: Vec<Option<i32>> = others.map(|cow| cow.hunt.target).collect();
    assert_eq!(cows, [None]);
}

/// A hit by a player is what a zombie answers.
#[test]
fn the_hit_of_a_player_is_remembered() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, [0.0, 0.0, 3.0], "{NoAI:1b}");
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    game.hurt_mob(id, kind, 1.0, Some(player));
    change(&mut game, id, |mob| mob.no_ai = false);
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(mob(&game, id).hunt.target, Some(player));
}

/// A game generator whose next number is just under `chance`, or just over it.
fn drawing(chance: f32, under: bool) -> LegacyRandom {
    let range = if under {
        chance - 0.01..chance
    } else {
        chance..chance + 0.01
    };
    let spread = |n: i64| n.wrapping_mul(0x5851_f42d_4c95_7f2d);
    let seeds = (0..).map(spread);
    let seed = seeds
        .into_iter()
        .find(|&seed| range.contains(&LegacyRandom::new(seed).next_float()));
    LegacyRandom::new(seed.unwrap())
}

/// A burning zombie with nothing in its hand may set on fire whom it strikes, the more the
/// harder: three chances in ten for each point of the difficulty where it is.
#[test]
fn a_burning_zombie_passes_its_fire_on() {
    // The ticks the player burns after one blow of a zombie, with the draw at this number.
    let lit = |difficulty: &str, data: &str, fire: i32, (chance, under): (f32, bool)| {
        let (mut game, player) = ready();
        let id = summon(&mut game, player, [0.0, 0.0, 3.0], data);
        run(&mut game, &format!("difficulty {difficulty}"));
        change(&mut game, id, |mob| {
            mob.fire = fire;
            mob.hunt.blow = Some(player);
        });
        game.entities.random = drawing(chance, under);
        game.mob_attacks();
        let playing = &game.players[&player].player;
        assert!(playing.health < 20.0);
        // One who does not burn counts up from below zero.
        playing.fire_ticks.max(0)
    };
    let still = "{NoAI:1b}";
    // Hard: 2.25 of difficulty, twice its whole part in seconds.
    assert_eq!(lit("hard", still, 100, (0.675, true)), 80);
    assert_eq!(lit("hard", still, 100, (0.675, false)), 0);
    // Normal: 1.5.
    assert_eq!(lit("normal", still, 100, (0.45, true)), 40);
    assert_eq!(lit("normal", still, 100, (0.45, false)), 0);
    assert_eq!(lit("hard", still, 0, (0.675, true)), 0);
    let armed = r#"{NoAI:1b,equipment:{mainhand:{id:"minecraft:stick"}}}"#;
    assert_eq!(lit("hard", armed, 100, (0.675, true)), 0);
}

#[test]
fn a_burning_husk_passes_its_fire_on_as_a_zombie_does() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    let south = z + 3.0;
    run(
        &mut game,
        &format!("summon husk {x} {y} {south} {{NoAI:1b}}"),
    );
    let id = game.mobs().iter().last().unwrap().id;
    run(&mut game, "difficulty hard");
    change(&mut game, id, |mob| {
        mob.fire = 100;
        mob.hunt.blow = Some(player);
    });
    game.entities.random = drawing(0.675, true);
    game.mob_attacks();
    assert_eq!(game.players[&player].player.fire_ticks, 80);
}

#[test]
fn a_burning_drowned_passes_its_fire_on_as_a_zombie_does() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    let south = z + 3.0;
    run(
        &mut game,
        &format!("summon drowned {x} {y} {south} {{NoAI:1b}}"),
    );
    let id = game.mobs().iter().last().unwrap().id;
    run(&mut game, "difficulty hard");
    change(&mut game, id, |mob| {
        mob.fire = 100;
        mob.hunt.blow = Some(player);
    });
    game.entities.random = drawing(0.675, true);
    game.mob_attacks();
    assert_eq!(game.players[&player].player.fire_ticks, 80);
}

/// The fire of a blow is a rule of zombies, not of whatever burns with an empty hand.
#[test]
fn a_burning_spider_or_slime_passes_no_fire_on() {
    for kind in ["spider", "cave_spider", "slime"] {
        let (mut game, player) = ready();
        let [x, y, z] = game.players[&player].player.position;
        run(
            &mut game,
            &format!("summon {kind} {x} {y} {} {{NoAI:1b}}", z + 3.0),
        );
        let id = game.mobs().iter().last().unwrap().id;
        run(&mut game, "difficulty hard");
        change(&mut game, id, |mob| {
            mob.fire = 100;
            mob.hunt.blow = Some(player);
        });
        game.entities.random = drawing(0.675, true);
        game.mob_attacks();
        let playing = &game.players[&player].player;
        assert!(playing.health < 20.0, "{kind}");
        assert!(playing.fire_ticks <= 0, "{kind}");
    }
}

/// The blow throws the player back.
#[test]
fn a_blow_throws_the_player_back() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, [0.0, 0.0, 3.0], "{NoAI:1b}");
    game.take_out(player);
    change(&mut game, id, |mob| mob.hunt.blow = Some(player));
    game.mob_attacks();
    for _ in 0..2 {
        game.tick();
    }
    let out = game.take_out(player);
    let thrown = out.iter().any(|out| match out {
        Out::Packet(body) => matches!(
            Packet::decode(body),
            Ok(Packet::SetEntityMotion(motion)) if motion.entity_id.0 == player
        ),
        _ => false,
    });
    assert!(thrown);
}

/// A raised shield stops a blow from the front, not one from behind.
#[test]
fn a_shield_stops_the_blow_of_a_zombie_ahead() {
    let health = |yaw: f32| {
        let (mut game, player) = ready();
        let id = summon(&mut game, player, [0.0, 0.0, 1.0], "{NoAI:1b}");
        hold(&mut game, player, 0, "minecraft:shield", None);
        let input = Input::UseItem {
            sequence: 1,
            offhand: false,
            rotation: [yaw, 0.0],
        };
        game.input(player, input).unwrap();
        for _ in 0..10 {
            game.tick();
        }
        // Burning, and hard, with a draw which sets on fire whom the blow reaches.
        run(&mut game, "difficulty hard");
        change(&mut game, id, |mob| {
            mob.fire = 100;
            mob.hunt.blow = Some(player);
        });
        game.entities.random = drawing(0.675, true);
        game.mob_attacks();
        let playing = &game.players[&player].player;
        (playing.health, playing.fire_ticks.max(0))
    };
    // South is where it looks with a yaw of 0.
    assert_eq!(health(0.0), (20.0, 0));
    let (left, lit) = health(180.0);
    assert!(left < 20.0 && lit == 80, "{left} {lit}");
}

/// What the creatures are told of a player: whether it can be hunted, and from how far.
#[test]
fn sneaking_invisibility_armor_and_peaceful_are_told_to_the_creatures() {
    let (mut game, player) = ready();
    // Nobody is told of the players in a world without creatures.
    summon(&mut game, player, [0.0, 0.0, 3.0], "{NoAI:1b}");
    let told = |game: &Game| {
        let one = game.followers()[0];
        (one.attackable, one.visibility)
    };
    assert_eq!(told(&game), (true, 1.0));
    let sneak = |game: &mut Game, on| {
        let playing = game.players.get_mut(&player).unwrap();
        playing.body.data.set_flag(crate::entity_data::SHIFT, on);
    };
    sneak(&mut game, true);
    assert_eq!(told(&game), (true, 0.8));
    sneak(&mut game, false);
    run(&mut game, "effect give @a minecraft:invisibility");
    let bare = told(&game).1;
    assert!((bare - 0.07).abs() < 1.0e-9, "{bare}");
    // The chest and the head, of the four places of armor.
    for place in [4, 5] {
        let playing = game.players.get_mut(&player).unwrap();
        let at = playing.player.equipment_slot(place);
        let stack = Stack::new(Item::IRON_BOOTS, 1, Compound::new());
        playing.player.inventory_mut().slots[at] = Slot::Stack(stack);
    }
    let half = told(&game).1;
    assert!((half - 0.35).abs() < 1.0e-9, "{half}");
    run(&mut game, "difficulty peaceful");
    assert!(!told(&game).0);
}

#[test]
fn the_death_message_names_the_zombie() {
    let (mut game, player) = ready();
    let id = summon(&mut game, player, [0.0, 0.0, 3.0], "{NoAI:1b}");
    game.take_out(player);
    game.players.get_mut(&player).unwrap().player.health = 1.0;
    change(&mut game, id, |mob| mob.hunt.blow = Some(player));
    game.mob_attacks();
    let sent = packets(&mut game, player);
    // The message is an NBT tag, printed as its bytes.
    let holds = |one: &String, key: &str| {
        let bytes = format!("{:?}", key.as_bytes());
        one.contains(bytes.trim_matches(['[', ']']))
    };
    let named = sent.iter().any(|one| {
        one.starts_with("PlayerCombatKill")
            && holds(one, "death.attack.mob")
            && holds(one, "entity.minecraft.zombie")
    });
    assert!(named, "{sent:?}");
}

/// One which chases is heard walking, and groans as any other: no sound of its own for the
/// target it has or for the blow it lands.
#[test]
fn a_chase_is_heard_as_a_walk() {
    let (mut game, player) = ready();
    summon(&mut game, player, [6.0, 0.0, 0.0], "{}");
    let mut heard = std::collections::BTreeSet::new();
    for _ in 0..600 {
        game.tick();
        // Long enough to hear it at its target many times over.
        game.players.get_mut(&player).unwrap().player.health = 20.0;
        for one in packets(&mut game, player) {
            if one.starts_with("Sound(") {
                let names = blazerod_data::SoundEvent::ENTITY_ZOMBIE_AMBIENT;
                let step = blazerod_data::SoundEvent::ENTITY_ZOMBIE_STEP;
                for (name, event) in [("groan", names), ("step", step)] {
                    let holder = format!("sound: Registered({})", event.id());
                    if one.contains(&holder) {
                        heard.insert(name);
                    }
                }
            }
        }
    }
    assert_eq!(heard.into_iter().collect::<Vec<_>>(), ["groan", "step"]);
}
