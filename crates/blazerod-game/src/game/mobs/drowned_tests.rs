//! Drowned: what comes of a zombie under water, whom it goes for, what a new one holds and
//! where one appears.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;

use super::husk_tests::{beside, conversions, last, pit_of, ready, run, set, summon};
use super::*;
use crate::game::spawning::slime::tests::world;
use crate::mob::DROWNED;

/// The item in the hand `slot` of a creature.
fn held(mob: &Mob, slot: &str) -> Option<String> {
    let Some(Tag::Compound(worn)) = mob.tag("equipment") else {
        return None;
    };
    let Some(Tag::Compound(stack)) = worn.get(slot) else {
        return None;
    };
    match stack.get("id") {
        Some(Tag::String(id)) => Some(id.to_string_lossy()),
        _ => None,
    }
}

#[test]
fn a_zombie_long_under_water_is_a_drowned() {
    let (mut game, _, _) = pit_of("zombie", Block::WATER, "{InWaterTime:599}");
    game.tick();
    assert_eq!(conversions(&game)[0].left, Some(300));
    for _ in 0..299 {
        game.tick();
        assert_eq!(last(&game).species.kind, EntityType::ZOMBIE);
    }
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(last(&game).species.kind, EntityType::DROWNED);
    assert!(last(&game).in_water);
}

#[test]
fn a_drowned_long_in_powder_snow_is_a_zombie_again() {
    let (mut game, _, _) = pit_of("drowned", Block::POWDER_SNOW, "{FreezingTime:139}");
    for _ in 0..302 {
        game.tick();
    }
    assert_eq!(last(&game).species.kind, EntityType::ZOMBIE);
}

#[test]
fn a_drowned_by_day_goes_only_for_who_is_in_water() {
    for (time, wet, hunted) in [
        ("noon", false, false),
        ("noon", true, true),
        ("midnight", false, true),
    ] {
        let (mut game, player) = ready(time, "survival");
        let there = beside(&game, player, 0, 6);
        if wet {
            let at = beside(&game, player, 0, 0);
            set(&mut game, at, Block::WATER);
        }
        // Under a roof, out of the sun which would burn it.
        set(&mut game, [there[0], there[1] + 3, there[2]], Block::STONE);
        let id = summon(&mut game, "drowned", there, "");
        // One asking in five finds: a hundred of them.
        let found = (0..200).any(|_| {
            game.tick();
            game.mobs().get(id).and_then(|mob| mob.hunt.target) == Some(player)
        });
        assert_eq!(found, hunted, "{time} {wet}");
    }
}

#[test]
fn a_drowned_in_water_speaks_as_one() {
    let (mut game, _, _) = pit_of("drowned", Block::WATER, "{NoAI:1b}");
    game.tick();
    let voice = last(&game).voice().unwrap();
    assert_eq!(voice.hurt, SoundEvent::ENTITY_DROWNED_HURT_WATER);
    let (mut game, _, _) = pit_of("drowned", Block::AIR, "{NoAI:1b}");
    game.tick();
    let voice = last(&game).voice().unwrap();
    assert_eq!(voice.hurt, SoundEvent::ENTITY_DROWNED_HURT);
}

#[test]
fn a_new_drowned_holds_a_trident_or_a_rod_now_and_then_and_rarely_a_shell() {
    let (mut game, _) = ready("midnight", "spectator");
    let mut counts = [0; 3];
    for _ in 0..4000 {
        let mob = game.new_mob(&DROWNED, [0.5, -60.0, 0.5]);
        match held(&mob, "mainhand").as_deref() {
            Some("minecraft:trident") => counts[0] += 1,
            Some("minecraft:fishing_rod") => counts[1] += 1,
            None => {}
            other => panic!("{other:?}"),
        }
        if held(&mob, "offhand").is_some() {
            assert_eq!(held(&mob, "offhand").unwrap(), "minecraft:nautilus_shell");
            assert!(mob.tag("drop_chances").is_some());
            counts[2] += 1;
        }
    }
    // One in ten holds something, ten times in sixteen a trident; three in a hundred a shell.
    // The bounds are wide: two draws in a row of this generator are not quite free of each other.
    let [tridents, rods, shells] = counts;
    assert!((170..=330).contains(&tridents), "{tridents}");
    assert!((80..=220).contains(&rods), "{rods}");
    assert!((60..=200).contains(&shells), "{shells}");
}

#[test]
fn a_drowned_drops_rotten_flesh() {
    let (mut game, player) = ready("midnight", "creative");
    let there = beside(&game, player, 0, 6);
    let dropped = (0..20).any(|_| {
        let id = summon(&mut game, "drowned", there, "{NoAI:1b}");
        let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
        game.hurt_mob(id, kind, 100.0, Some(player));
        let mut items = game.items().iter();
        items.any(|item| item.stack.kind.item == Item::ROTTEN_FLESH)
    });
    assert!(dropped);
}

/// A column of water from the ground up to `depth` blocks, beside the player.
#[test]
fn a_drowned_appears_in_the_dark_in_water_over_water() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 3, 3);
    for dy in 0..2 {
        set(&mut game, [at[0], at[1] + dy, at[2]], Block::WATER);
    }
    // A roof, so that no light of the night comes in.
    set(&mut game, [at[0], at[1] + 3, at[2]], Block::STONE);
    for _ in 0..40 {
        game.tick();
    }
    let holds = |game: &mut Game, dy: i32| {
        let pos = [at[0], at[1] + dy, at[2]];
        (0..3000).filter(|_| game.rule_holds(&DROWNED, pos)).count()
    };
    // No water under it.
    assert_eq!(holds(&mut game, 0), 0);
    // The sea of a flat world is at the bottom of it: nothing is below it.
    assert_eq!(holds(&mut game, 1), 0);
    game.set_noise_terrain(63);
    // Not a river, and far below a sea at 63: one time in forty.
    let biome = game.biome_at(at).unwrap();
    assert!(!biome_tagged(
        biome,
        "minecraft:more_frequent_drowned_spawns"
    ));
    let deep = holds(&mut game, 1);
    assert!(deep > 0 && deep <= 120, "{deep}");
}

/// Near the level of the sea, only rivers have them.
#[test]
fn a_river_has_drowned_at_any_depth() {
    for (biome, some) in [("minecraft:river", true), ("minecraft:swamp", false)] {
        let mut game = world(biome);
        game.set_day_time(18_000);
        for y in [69, 70] {
            set(&mut game, [8, y, 8], Block::WATER);
        }
        let holds = (0..3000).filter(|_| game.rule_holds(&DROWNED, [8, 70, 8]));
        assert_eq!(holds.count() > 0, some, "{biome}");
    }
}

/// From its first tick under water, with nothing set ahead: the zombie lives to be a drowned,
/// and the drowned lives on.
#[test]
fn a_zombie_under_water_lives_to_be_a_drowned_which_lives_there() {
    let (mut game, _, _) = pit_of("zombie", Block::WATER, "{PersistenceRequired:1b}");
    for _ in 0..600 + 300 + 5 {
        game.tick();
    }
    let drowned = last(&game);
    assert_eq!(drowned.species.kind, EntityType::DROWNED);
    assert!(
        !drowned.dead() && drowned.health > 0.0,
        "{}",
        drowned.health
    );
    // Longer than a creature without the tag would last: air for 300 ticks, then ten losses.
    for _ in 0..600 {
        game.tick();
    }
    let later = last(&game);
    assert_eq!((later.health, later.air), (drowned.health, 300));
}

/// A pool of stone walls `deep` blocks deep, three across, its middle `south` of the player.
/// Its floor is the ground.
fn pool(game: &mut Game, player: i32, south: i32, deep: i32) -> [i32; 3] {
    let [x, y, z] = beside(game, player, 0, south);
    for (east, over, block) in [(2, deep - 1, "stone"), (1, deep - 1, "water")] {
        let line = format!(
            "fill {} {y} {} {} {} {} {block}",
            x - east,
            z - east,
            x + east,
            y + over,
            z + east
        );
        run(game, &line);
    }
    [x, y, z]
}

#[test]
fn a_dry_drowned_goes_to_the_water_by_day() {
    let (mut game, player) = ready("noon", "spectator");
    let at = beside(&game, player, 0, 12);
    // Level with the ground: water to walk into.
    for dx in -2..=2 {
        for dz in -2..=2 {
            set(&mut game, [at[0] + dx, at[1] - 1, at[2] + dz], Block::WATER);
        }
    }
    let there = [at[0] - 7, at[1], at[2]];
    let id = summon(&mut game, "drowned", there, "{PersistenceRequired:1b}");
    // Out of the sun, which would burn it on the way.
    for dx in -8..=3 {
        for dz in -3..=3 {
            set(&mut game, [at[0] + dx, at[1] + 3, at[2] + dz], Block::GLASS);
        }
    }
    let wet = (0..600).any(|_| {
        game.tick();
        game.mobs().get(id).is_some_and(|mob| mob.in_water)
    });
    assert!(wet, "{:?}", game.mobs().get(id).map(|mob| mob.position));
}

#[test]
fn a_drowned_goes_ashore_by_night() {
    let (mut game, player) = ready("midnight", "spectator");
    let [x, y, z] = pool(&mut game, player, 6, 1);
    let id = summon(&mut game, "drowned", [x, y, z], "{PersistenceRequired:1b}");
    let ashore = (0..1200).any(|_| {
        game.tick();
        let mob = game.mobs().get(id).unwrap();
        !mob.in_water && mob.on_ground && mob.position[1] >= f64::from(y) + 1.0
    });
    assert!(ashore, "{:?}", game.mobs().get(id).unwrap().position);
}

#[test]
fn a_drowned_deep_down_swims_up_by_night() {
    let (mut game, player) = ready("midnight", "spectator");
    game.set_noise_terrain(63);
    let [x, y, z] = pool(&mut game, player, 6, 8);
    let id = summon(&mut game, "drowned", [x, y, z], "{PersistenceRequired:1b}");
    let up = (0..600).any(|_| {
        game.tick();
        game.mobs().get(id).unwrap().position[1] > f64::from(y) + 5.0
    });
    assert!(up, "{:?}", game.mobs().get(id).unwrap().position);
}

/// Whom it is after floats above it: it swims up to them, and its pose is told.
#[test]
fn a_drowned_swims_at_a_player_in_the_water() {
    let (mut game, player) = ready("midnight", "survival");
    let [x, y, z] = pool(&mut game, player, 0, 8);
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.position = [f64::from(x) + 0.5, f64::from(y) + 6.0, f64::from(z) + 0.5];
    let id = summon(&mut game, "drowned", [x, y, z], "{PersistenceRequired:1b}");
    let mut swam = false;
    let reached = (0..600).any(|_| {
        game.tick();
        let playing = game.players.get_mut(&player).unwrap();
        playing.player.position[1] = f64::from(y) + 6.0;
        let mob = game.mobs().get(id).unwrap();
        swam |= mob.swimming();
        mob.position[1] > f64::from(y) + 4.0
    });
    assert!(
        reached && swam,
        "{:?}",
        game.mobs().get(id).unwrap().position
    );
}

#[test]
fn water_both_at_the_place_and_under_it_is_asked() {
    let (mut game, player) = ready("midnight", "spectator");
    game.set_noise_terrain(63);
    let at = beside(&game, player, 3, 3);
    let holds = |game: &mut Game, dy: i32| {
        let pos = [at[0], at[1] + dy, at[2]];
        (0..3000).any(|_| game.rule_holds(&DROWNED, pos))
    };
    // Water under a dry place.
    set(&mut game, at, Block::WATER);
    assert!(!holds(&mut game, 1));
    // Water over dry ground.
    set(&mut game, at, Block::AIR);
    set(&mut game, [at[0], at[1] + 1, at[2]], Block::WATER);
    assert!(!holds(&mut game, 1));
    set(&mut game, at, Block::WATER);
    assert!(holds(&mut game, 1));
}
