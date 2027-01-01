use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::LegacyRandom;

use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::tests::give;
use crate::game::{Game, Input};
use crate::mob::{Mob, SPECIES};
use crate::spawner::Spawner;
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
const AT: [i32; 3] = [6, Y, 0];
/// Zombies in any light.
const LIT: &str = r#"SpawnData:{entity:{id:"minecraft:zombie"},custom_spawn_rules:{}}"#;

fn compound(text: &str) -> Compound {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(found), _) = snbt::parse_argument(&units, 0).unwrap() else {
        panic!("{text}");
    };
    found
}

/// A player on a floor of stone, with a spawner of these fields 6 blocks away.
fn dungeon(fields: &str) -> (Game, i32) {
    let (mut game, player) = world(GameType::Creative, &[]);
    game.chunks
        .change_block(AT, Block::SPAWNER.default_state(), UPDATE_ALL);
    let mut entry = compound(&format!("{{id:\"minecraft:mob_spawner\",{fields}}}"));
    for (key, value) in ["x", "y", "z"].into_iter().zip(AT) {
        entry.insert(key, Tag::Int(value));
    }
    game.chunks.keep_block_entity(AT, entry);
    game.chunks.hold_spawner(AT);
    for _ in 0..2 {
        game.tick();
    }
    packets(&mut game, player);
    (game, player)
}

fn zombies(game: &Game) -> Vec<&Mob> {
    let all = game.mobs().iter();
    all.filter(|mob| mob.species.kind.name() == "minecraft:zombie")
        .collect()
}

fn held(game: &Game) -> &Spawner {
    &game.chunks.spawners()[0].spawner
}

/// The places of a batch are drawn: now and then all of them are in the floor or too far, and it
/// is tried again at the next tick. This many ticks in a row are not all like that.
const BATCH_TRIES: usize = 40;

/// Ticks until there is a zombie, `most` at most.
fn until_made(game: &mut Game, most: usize) -> bool {
    (0..most).any(|_| {
        game.tick();
        !zombies(game).is_empty()
    })
}

/// The dungeon of a new world says its creature and nothing else: the dark is what it wants,
/// of a ground which is stone.
#[test]
fn the_dungeon_of_a_zombie_makes_zombies_around_it_and_waits_again() {
    let (mut game, _) = dungeon(r#"SpawnData:{entity:{id:"minecraft:zombie"}}"#);
    for _ in 0..200 {
        game.tick();
    }
    assert!(zombies(&game).is_empty(), "made in the daylight");
    assert_eq!(held(&game).delay, 0);
    game.set_day_time(18_000);
    assert!(until_made(&mut game, 200));
    for zombie in zombies(&game) {
        let [x, y, z] = zombie.position;
        assert!((x - 6.5).abs() < 4.1 && (z - 0.5).abs() < 4.1, "{x} {z}");
        assert!((FLOOR..=FLOOR + 1.0).contains(&y), "{y}");
    }
    let delay = held(&game).delay;
    assert!((200..800).contains(&delay), "{delay}");
}

#[test]
fn it_counts_down_only_with_a_living_player_within_its_range() {
    let (mut game, player) = dungeon(LIT);
    let before = held(&game).delay;
    game.tick();
    assert_eq!(held(&game).delay, before - 1);
    // 16 blocks from the middle of the spawner are out.
    for (x, mode, rule) in [
        (-9.5, GameType::Creative, true),
        (0.5, GameType::Spectator, true),
        (0.5, GameType::Creative, false),
    ] {
        let playing = game.players.get_mut(&player).unwrap();
        playing.player.position = [x, FLOOR, 0.5];
        playing.player.game_mode = mode;
        game.game_rules.values.spawner_blocks_work = rule;
        let still = held(&game).delay;
        game.tick();
        assert_eq!(held(&game).delay, still, "{x} {mode:?} {rule}");
    }
}

#[test]
fn it_makes_no_more_than_may_be_nearby() {
    let fields = format!("{LIT},Delay:0s,MinSpawnDelay:1s,MaxSpawnDelay:1s,MaxNearbyEntities:3s");
    let (mut game, _) = dungeon(&fields);
    // The spawner alone: a zombie which walks out of its reach would make room for another.
    for _ in 0..40 {
        game.tick_spawners();
    }
    assert_eq!(zombies(&game).len(), 3);
}

#[test]
fn the_players_are_told_of_what_it_makes() {
    let fields = format!("{LIT},Delay:0s");
    let (mut game, player) = dungeon(r#"SpawnData:{entity:{id:"minecraft:enderman"}}"#);
    let entry = compound(&format!(
        "{{id:\"minecraft:mob_spawner\",x:6,y:{Y},z:0,{fields}}}"
    ));
    game.chunks.keep_block_entity(AT, entry);
    game.chunks.hold_spawner(AT);
    assert!(until_made(&mut game, BATCH_TRIES));
    let made = zombies(&game).len();
    // The block events of a tick have run before its block entities.
    game.tick();
    let sent = packets(&mut game, player);
    let count = |wanted: fn(&Clientbound) -> bool| sent.iter().filter(|p| wanted(p)).count();
    let flames = |p: &Clientbound| matches!(p, Clientbound::LevelEvent(e) if e.event == 2004);
    let poof = |p: &Clientbound| matches!(p, Clientbound::EntityEvent(e) if e.event == 20);
    assert_eq!([count(flames), count(poof)], [made, made]);
    assert_eq!(count(|p| matches!(p, Clientbound::BlockEvent(_))), 1);
    assert_eq!(count(|p| matches!(p, Clientbound::BlockEntityData(_))), 1);
}

#[test]
fn a_species_which_is_not_there_yet_waits_for_it() {
    assert!(
        SPECIES
            .iter()
            .all(|s| s.kind.name() != "minecraft:enderman")
    );
    let (mut game, _) = dungeon(r#"SpawnData:{entity:{id:"minecraft:enderman"}},Delay:0s"#);
    for _ in 0..40 {
        game.tick();
    }
    assert_eq!(game.mobs().len(), 0);
    let delay = held(&game).delay;
    assert!((100..800).contains(&delay), "{delay}");
}

#[test]
fn its_own_light_limits_replace_the_dark_and_peaceful_keeps_monsters_away() {
    let rules = |sky: &str| {
        format!(
            "SpawnData:{{entity:{{id:\"minecraft:zombie\"}},custom_spawn_rules:{{sky_light_limit:{sky}}}}},Delay:0s"
        )
    };
    // At noon the sky gives 15 above the floor.
    for (sky, difficulty, made) in [
        ("[0,14]", Difficulty::Easy, false),
        ("15", Difficulty::Easy, true),
        ("15", Difficulty::Peaceful, false),
    ] {
        let (mut game, _) = dungeon(r#"SpawnData:{entity:{id:"minecraft:enderman"}}"#);
        game.rules.difficulty = difficulty;
        let entry = compound(&format!(
            "{{id:\"minecraft:mob_spawner\",x:6,y:{Y},z:0,{}}}",
            rules(sky)
        ));
        game.chunks.keep_block_entity(AT, entry);
        game.chunks.hold_spawner(AT);
        let found = until_made(&mut game, BATCH_TRIES);
        assert_eq!(found, made, "{sky} {difficulty:?}");
    }
}

#[test]
fn its_count_down_is_written_and_a_removed_block_takes_it_away() {
    let (mut game, _) = dungeon(LIT);
    let delay = held(&game).delay;
    game.chunks
        .sync_spawners(blazerod_world::ChunkPos { x: 0, z: 0 });
    let entry = game.chunks.block_entity(AT).unwrap();
    assert_eq!(entry.get("Delay"), Some(&Tag::Short(delay as i16)));
    assert_eq!(entry.get("RequiredPlayerRange"), Some(&Tag::Short(16)));
    game.chunks
        .change_block(AT, Block::STONE.default_state(), UPDATE_ALL);
    assert!(game.chunks.spawners().is_empty());
}

/// What an egg writes in the entry is what the spawner holds from then on.
#[test]
fn an_entry_written_anew_is_read_anew() {
    let (mut game, _) = dungeon(r#"SpawnData:{entity:{id:"minecraft:enderman"}},Delay:0s"#);
    let lit = compound(&format!("{{{LIT}}}"));
    game.chunks.write_spawner(AT, |entry| {
        entry.insert("SpawnData", lit.get("SpawnData").unwrap().clone());
        entry.insert("Delay", Tag::Short(0));
    });
    assert!(until_made(&mut game, BATCH_TRIES));
}

/// The work of spawners which nobody is near is a look at each and at the players.
#[test]
fn a_thousand_spawners_far_from_everybody_draw_and_write_nothing() {
    let (mut game, player) = dungeon(LIT);
    for n in 0..999 {
        let at = [n % 40, Y + 5 + n / 40, 8];
        game.chunks
            .change_block(at, Block::SPAWNER.default_state(), UPDATE_ALL);
    }
    assert_eq!(game.chunks.spawners().len(), 1000);
    game.players.get_mut(&player).unwrap().player.position = [-200.0, FLOOR, 0.5];
    game.chunks
        .sync_spawners(blazerod_world::ChunkPos { x: 0, z: 0 });
    let delays = |game: &Game| {
        let all = game.chunks.spawners().iter();
        all.map(|placed| (placed.spawner.delay, placed.dirty))
            .collect::<Vec<_>>()
    };
    let before = delays(&game);
    let drawn = format!("{:?}", game.entities.random);
    for _ in 0..20 {
        game.tick_spawners();
    }
    assert_eq!(delays(&game), before);
    assert_eq!(format!("{:?}", game.entities.random), drawn);
}

/// Removes what was made, and says whether there was any.
fn cleared(game: &mut Game) -> bool {
    let made: Vec<i32> = zombies(game).iter().map(|mob| mob.id).collect();
    game.remove_entities(&made);
    !made.is_empty()
}

/// A placed spawner has an empty list: what an egg puts in it stays.
#[test]
fn an_egg_on_a_placed_spawner_lasts_past_the_first_batch() {
    let (mut game, player) = world(GameType::Creative, &[]);
    game.set_day_time(18_000);
    let at = [2, Y, 0];
    game.chunks
        .change_block(at, Block::SPAWNER.default_state(), UPDATE_ALL);
    game.tick();
    give(
        &mut game,
        player,
        0,
        "minecraft:zombie_spawn_egg",
        1,
        vec![],
    );
    let click = Input::UseItemOn {
        position: BlockPos {
            x: at[0],
            y: at[1],
            z: at[2],
        },
        face: Direction::Up,
        cursor: [0.5, 0.5, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(player, click).unwrap();
    let mut batches = 0;
    for _ in 0..4000 {
        game.tick();
        batches += u32::from(cleared(&mut game));
    }
    assert!(batches >= 3, "{batches}");
}

#[test]
fn a_list_goes_on_past_a_species_which_is_not_there() {
    let entry = |kind: &str| {
        format!("{{weight:1,data:{{entity:{{id:\"minecraft:{kind}\"}},custom_spawn_rules:{{}}}}}}")
    };
    let fields = format!(
        "SpawnPotentials:[{},{}],MinSpawnDelay:1s,MaxSpawnDelay:1s",
        entry("witch"),
        entry("zombie")
    );
    let (mut game, _) = dungeon(&fields);
    let mut batches = 0;
    for _ in 0..200 {
        game.tick();
        batches += u32::from(cleared(&mut game));
    }
    assert!(batches >= 10, "{batches}");
}

/// A count of millions draws as much as one of 256.
#[test]
fn the_attempts_of_a_time_are_bounded() {
    let drawn = |count: i32| {
        // No light of the sky is wanted at noon: every attempt comes to nothing.
        let (mut game, _) = dungeon(&format!(
            "SpawnData:{{entity:{{id:\"minecraft:zombie\"}},custom_spawn_rules:{{sky_light_limit:0}}}},Delay:2s,SpawnCount:{count}"
        ));
        game.entities.random = LegacyRandom::new(5);
        game.tick_spawners();
        format!("{:?}", game.entities.random)
    };
    assert_eq!(drawn(256), drawn(100_000));
    assert_ne!(drawn(255), drawn(256));
}

/// However many may be nearby, 256 is the most.
#[test]
fn the_creatures_nearby_are_bounded() {
    let (mut game, _) = dungeon(&format!(
        "{LIT},Delay:0s,MinSpawnDelay:1s,MaxSpawnDelay:1s,MaxNearbyEntities:30000s,SpawnCount:30000s,SpawnRange:16s"
    ));
    for _ in 0..20 {
        game.tick_spawners();
    }
    assert_eq!(zombies(&game).len(), 256);
}

/// The spawner dresses what it makes from the table of its spawn data.
#[test]
fn what_it_makes_wears_what_its_table_gives() {
    let data = r#"SpawnData:{entity:{id:"minecraft:zombie",equipment:{offhand:{id:"minecraft:stick",count:1}},drop_chances:{offhand:0.5f}},
        custom_spawn_rules:{},equipment:{loot_table:"blocks/carved_pumpkin",slot_drop_chances:0.0f}}"#;
    let (mut game, player) = dungeon(data);
    assert!(until_made(&mut game, 300));
    let zombie = zombies(&game)[0];
    let Some(Tag::Compound(equipment)) = zombie.tag("equipment") else {
        panic!("bare");
    };
    let Some(Tag::Compound(head)) = equipment.get("head") else {
        panic!("{equipment:?}");
    };
    // Over what the data of the creature had.
    assert!(equipment.get("offhand").is_some(), "{equipment:?}");
    let id = head.get("id");
    assert_eq!(id, Some(&Tag::String("minecraft:carved_pumpkin".into())));
    let Some(Tag::Compound(chances)) = zombie.tag("drop_chances") else {
        panic!("no chances");
    };
    assert_eq!(chances.get("head"), Some(&Tag::Float(0.0)));
    // Beside what the data of the creature said.
    assert_eq!(chances.get("offhand"), Some(&Tag::Float(0.5)));
    assert_eq!(chances.iter().count(), 2);
    let sent = packets(&mut game, player);
    let shown = |packet: &Clientbound| matches!(packet, Clientbound::SetEquipment(_));
    assert!(sent.iter().any(shown));
}

/// The three tables of the trial chambers dress a creature.
#[test]
fn the_tables_of_the_trial_chambers_give_something_to_wear() {
    let (mut game, _) = dungeon(LIT);
    for of in ["", "_melee", "_ranged"] {
        let table = format!("minecraft:equipment/trial_chamber{of}");
        let given: Vec<Compound> = (0..20)
            .flat_map(|_| game.reward(AT, &table, None, false))
            .map(|stack| stack.entry())
            .collect();
        assert!(!given.is_empty(), "{table}");
        // Its armour comes with its trim.
        let trimmed = |of: &Compound| {
            matches!(of.get("components"), Some(Tag::Compound(held))
                if held.get("minecraft:trim").is_some())
        };
        assert!(given.iter().any(trimmed), "{table}: {given:?}");
        // It is saved with the stack and sent with it.
        let saved = given.iter().find(|of| trimmed(of)).unwrap();
        let Some(Tag::Compound(held)) = saved.get("components") else {
            unreachable!();
        };
        let item = saved.get("id").and_then(|id| match id {
            Tag::String(name) => blazerod_data::Item::from_name(&name.to_string_lossy()),
            _ => None,
        });
        let stack = crate::crafting::stack(item.unwrap(), 1, saved.get("components"));
        let sent = crate::inventory::wire_stack(&stack)
            .write_components()
            .unwrap();
        assert_eq!(
            sent.get("minecraft:trim"),
            held.get("minecraft:trim"),
            "{table}"
        );
    }
}

/// A slime's spawner asks nothing of the place but room for four times the smallest one.
#[test]
fn the_spawner_of_a_slime_makes_slimes_where_they_have_room() {
    let made = |pillars: bool| {
        let (mut game, _) = dungeon(r#"SpawnData:{entity:{id:"minecraft:slime"}}"#);
        if pillars {
            // Every third column: a tiny one passes between them, four times one does not.
            for x in (-3..=15).step_by(3) {
                for z in (-9..=9).step_by(3) {
                    for y in Y..=Y + 2 {
                        let at = [x, y, z];
                        if at != AT {
                            let stone = Block::STONE.default_state();
                            game.chunks.change_block(at, stone, UPDATE_ALL);
                        }
                    }
                }
            }
        }
        (0..600).any(|_| {
            game.tick();
            let mut mobs = game.mobs().iter();
            mobs.any(|mob| mob.species.kind.name() == "minecraft:slime")
        })
    };
    assert!(made(false), "in the daylight, on stone");
    assert!(!made(true), "among pillars");
}
