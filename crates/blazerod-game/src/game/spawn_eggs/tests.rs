use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::RandomSource;

use crate::game::movement::tests::{FLOOR, packets, world, world_of};
use crate::game::place::tests::give;
use crate::game::{Game, Input};
use crate::inventory::Slot;
use crate::mob::{BABY_AGE, Mob, SPECIES};
use crate::world_change::UPDATE_ALL;
use blazerod_protocol::play::Clientbound;

const Y: i32 = FLOOR as i32;
/// The floor block the tests click, away from the player.
const UNDER: [i32; 3] = [2, Y - 1, 0];
/// The cell above it.
const CELL: [i32; 3] = [2, Y, 0];

fn components(text: &str) -> Compound {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(found), _) = snbt::parse_argument(&units, 0).unwrap() else {
        panic!("{text}");
    };
    found
}

/// Three of `item` with these components in the main hand.
fn hold(game: &mut Game, id: i32, item: &str, with: &str) {
    let with = components(with);
    let entries = with
        .iter()
        .map(|(key, value)| (key.to_string_lossy(), value.clone()));
    let entries: Vec<_> = entries.collect();
    let entries = entries.iter().map(|(k, v)| (k.as_str(), v.clone()));
    give(game, id, 0, item, 3, entries.collect());
}

/// A survival player with 3 of the egg of `kind` in hand, in a flat world with these blocks.
fn player_with(kind: &str, edits: &[([i32; 3], Block)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, edits);
    hold(&mut game, id, &format!("minecraft:{kind}_spawn_egg"), "{}");
    (game, id)
}

fn count(game: &Game, id: i32, slot: usize) -> i32 {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn click_face(game: &mut Game, id: i32, [x, y, z]: [i32; 3], face: Direction) {
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face,
        cursor: [0.5, 0.5, 0.5],
        sequence: 1,
        offhand: false,
    };
    game.input(id, input).unwrap();
}

fn click(game: &mut Game, id: i32, at: [i32; 3]) {
    click_face(game, id, at, Direction::Up);
}

fn mobs(game: &Game) -> Vec<&Mob> {
    game.mobs().iter().collect()
}

fn one(game: &Game) -> &Mob {
    let found = mobs(game);
    assert_eq!(found.len(), 1);
    found[0]
}

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn state(block: Block, property: &str, value: &str) -> BlockState {
    let state = block.default_state();
    state.with_property(property, value).expect("property")
}

#[test]
fn every_species_has_an_egg_which_spawns_it() {
    for species in SPECIES {
        let kind = species.kind.name();
        let (mut game, id) = world(GameType::Survival, &[]);
        hold(&mut game, id, &format!("{kind}_spawn_egg"), "{}");
        click(&mut game, id, UNDER);
        // `finalizeSpawn` may put somebody on the one the egg made, as on a strider: one
        // stands, and all else sits.
        let made = mobs(&game);
        let standing: Vec<_> = made.iter().filter(|mob| mob.vehicle.is_none()).collect();
        assert_eq!(standing.len(), 1, "{kind}");
        assert_eq!(standing[0].species.kind, species.kind);
        assert_eq!(count(&game, id, 0), 2);
    }
}

#[test]
fn one_stands_where_it_was_put_turned_at_random() {
    let (mut game, id) = player_with("cow", &[]);
    let mut drawn = game.entities.random.clone();
    let turn = drawn.next_float() * 360.0;
    let yaw = if turn >= 180.0 { turn - 360.0 } else { turn };
    click(&mut game, id, UNDER);
    let cow = one(&game);
    assert_eq!(cow.position, [2.5, FLOOR, 0.5]);
    assert_eq!(
        (cow.yaw, cow.head_yaw, cow.control.body_yaw),
        (yaw, yaw, yaw)
    );
    assert_eq!(count(&game, id, 0), 2);
}

#[test]
fn a_new_creature_is_heard_with_the_others_at_the_end_of_the_tick() {
    for kind in ["cow", "zombie"] {
        let (mut game, id) = player_with(kind, &[]);
        // By day a zombie may catch fire at once, and cry out.
        game.set_day_time(18_000);
        click(&mut game, id, UNDER);
        let mob = one(&game);
        let [said] = mob.noises[..] else {
            panic!("{kind}: {:?}", mob.noises);
        };
        // The creature's own two draws, higher for a young one.
        let base = if mob.baby() { 1.5 } else { 1.0 };
        let voice = mob.voice().and_then(|voice| voice.ambient).expect("voice");
        assert_eq!((said.sound, said.at), (voice, mob.position), "{kind}");
        assert_eq!(said.volume, mob.species.volume, "{kind}");
        assert!((said.pitch - base).abs() < 0.2, "{kind}: {}", said.pitch);
        game.take_out(id);
        game.tick();
        let told = packets(&mut game, id);
        let heard = told.iter().filter(|p| matches!(p, Clientbound::Sound(_)));
        assert_eq!(heard.count(), 1, "{kind}: {told:?}");
    }
}

#[test]
fn creative_keeps_the_egg_and_the_last_one_leaves_the_hand_empty() {
    let (mut game, id) = world(GameType::Creative, &[]);
    hold(&mut game, id, "minecraft:cow_spawn_egg", "{}");
    click(&mut game, id, UNDER);
    assert_eq!((mobs(&game).len(), count(&game, id, 0)), (1, 3));

    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, 0, "minecraft:cow_spawn_egg", 1, Vec::new());
    click(&mut game, id, UNDER);
    click(&mut game, id, UNDER);
    assert_eq!((mobs(&game).len(), count(&game, id, 0)), (1, 0));
}

#[test]
fn a_side_or_the_underside_spawns_in_the_cell_beside() {
    let block = [2, Y + 2, 0];
    let cells = [
        (Direction::North, [2.5, -58.0, -0.5]),
        (Direction::South, [2.5, -58.0, 1.5]),
        (Direction::West, [1.5, -58.0, 0.5]),
        (Direction::East, [3.5, -58.0, 0.5]),
        (Direction::Down, [2.5, -59.0, 0.5]),
    ];
    for (face, expected) in cells {
        let (mut game, id) = player_with("cow", &[(block, Block::STONE)]);
        click_face(&mut game, id, block, face);
        assert_eq!(one(&game).position, expected, "{face:?}");
    }
}

#[test]
fn it_is_let_down_onto_what_is_below() {
    let bottom = state(Block::STONE_SLAB, "type", "bottom");
    // The top of a slab, of a fence, a torch, and the side of a block over a slab.
    for (at, block, face, expected) in [
        (CELL, bottom, Direction::Up, [2.5, -59.5, 0.5]),
        (
            CELL,
            Block::OAK_FENCE.default_state(),
            Direction::Up,
            [2.5, -58.5, 0.5],
        ),
        (
            CELL,
            Block::TORCH.default_state(),
            Direction::Up,
            [2.5, -60.0, 0.5],
        ),
    ] {
        let (mut game, id) = world_of(GameType::Survival, &[(at, block)]);
        hold(&mut game, id, "minecraft:cow_spawn_egg", "{}");
        click_face(&mut game, id, at, face);
        assert_eq!(one(&game).position, expected, "{block:?}");
    }
    // Beside: down onto the slab in the cell, or to its floor.
    for (slab, expected) in [(true, -59.5), (false, -60.0)] {
        let (mut game, id) = player_with("cow", &[(CELL, Block::STONE)]);
        if slab {
            set(&mut game, [3, Y, 0], bottom);
        }
        click_face(&mut game, id, CELL, Direction::East);
        assert_eq!(one(&game).position, [3.5, expected, 0.5]);
    }
    // Never below its cell, but through the top of a block.
    let block = [2, Y + 1, 0];
    let (mut game, id) = player_with("cow", &[(block, Block::STONE)]);
    set(&mut game, [3, Y, 0], bottom);
    click_face(&mut game, id, block, Direction::East);
    assert_eq!(one(&game).position, [3.5, -59.0, 0.5]);
}

#[test]
fn nothing_comes_of_an_egg_which_may_not_be_used() {
    let refused = |change: &dyn Fn(&mut Game, i32), item: &str| {
        let (mut game, id) = world(GameType::Survival, &[]);
        hold(&mut game, id, item, "{}");
        change(&mut game, id);
        click(&mut game, id, UNDER);
        assert_eq!(mobs(&game).len(), 0, "{item}");
        assert_eq!(count(&game, id, 0), 3, "{item}");
    };
    // A creature we lack, a zombie in peaceful, a spectator, one who may not build.
    refused(&|_, _| {}, "minecraft:bat_spawn_egg");
    refused(
        &|game, _| game.rules.difficulty = Difficulty::Peaceful,
        "minecraft:zombie_spawn_egg",
    );
    refused(
        &|game, id| {
            let playing = game.players.get_mut(&id).unwrap();
            playing.player.game_mode = GameType::Spectator;
        },
        "minecraft:cow_spawn_egg",
    );
    refused(
        &|game, id| {
            let playing = game.players.get_mut(&id).unwrap();
            playing.player.abilities.may_build = false;
        },
        "minecraft:cow_spawn_egg",
    );
    // A cow is at home in peaceful.
    let (mut game, id) = player_with("cow", &[]);
    game.rules.difficulty = Difficulty::Peaceful;
    click(&mut game, id, UNDER);
    assert_eq!(mobs(&game).len(), 1);
}

#[test]
fn what_the_egg_carries_is_given_to_the_creature() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let with = r#"{"minecraft:custom_name":"Bess","minecraft:custom_data":{a:1,b:{c:1}},
        "minecraft:cow/variant":"minecraft:warm","minecraft:cow/sound_variant":"minecraft:moody",
        "minecraft:entity_data":{id:"cow",NoAI:1b,Health:5f,data:{b:{d:2}}}}"#;
    hold(&mut game, id, "minecraft:cow_spawn_egg", with);
    click(&mut game, id, UNDER);
    let cow = one(&game);
    let saved = cow.save();
    assert_eq!(saved.get("CustomName"), Some(&Tag::String("Bess".into())));
    let data = components("{a:1,b:{c:1,d:2}}");
    assert_eq!(saved.get("data"), Some(&Tag::Compound(data)));
    for (key, name) in [("variant", "warm"), ("sound_variant", "moody")] {
        let name = format!("minecraft:{name}");
        assert_eq!(saved.get(key), Some(&Tag::String(name.as_str().into())));
    }
    assert!(cow.no_ai);
    assert_eq!(cow.health, 5.0);
    assert_eq!(cow.position, [2.5, FLOOR, 0.5]);
}

#[test]
fn the_kind_is_that_of_the_data_and_the_identifier_stays_its_own() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let with = r#"{"minecraft:entity_data":{id:"zombie",UUID:[I;1,2,3,4]}}"#;
    hold(&mut game, id, "minecraft:cow_spawn_egg", with);
    click(&mut game, id, UNDER);
    let zombie = one(&game);
    assert_eq!(zombie.species.kind.name(), "minecraft:zombie");
    assert_ne!(zombie.uuid, 0x0000_0001_0000_0002_0000_0003_0000_0004);

    let (mut game, id) = world(GameType::Survival, &[]);
    hold(
        &mut game,
        id,
        "minecraft:cow_spawn_egg",
        r#"{"!minecraft:entity_data":{}}"#,
    );
    click(&mut game, id, UNDER);
    assert_eq!((mobs(&game).len(), count(&game, id, 0)), (0, 3));
}

#[test]
fn an_egg_aimed_at_water_or_lava_spawns_in_it() {
    let under = [0, Y - 1, 0];
    let look_down = |game: &mut Game, id: i32| {
        let used = Input::UseItem {
            offhand: false,
            sequence: 1,
            rotation: [0.0, 90.0],
        };
        game.input(id, used).unwrap();
    };
    for liquid in [Block::WATER, Block::LAVA] {
        let (mut game, id) = player_with("cow", &[(under, liquid)]);
        look_down(&mut game, id);
        assert_eq!(one(&game).position, [0.5, -61.0, 0.5], "{liquid:?}");
        assert_eq!(count(&game, id, 0), 2);
    }
    // Stone, and a slab which holds water: neither is a liquid block.
    let wet = state(Block::STONE_SLAB, "type", "bottom");
    let wet = wet.with_property("waterlogged", "true").unwrap();
    for block in [Block::STONE.default_state(), wet] {
        let (mut game, id) = world_of(GameType::Survival, &[(under, block)]);
        hold(&mut game, id, "minecraft:cow_spawn_egg", "{}");
        look_down(&mut game, id);
        assert_eq!((mobs(&game).len(), count(&game, id, 0)), (0, 3));
    }
    // Who may not build, and one whose egg cools down.
    let (mut game, id) = player_with("cow", &[(under, Block::WATER)]);
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .abilities
        .may_build = false;
    look_down(&mut game, id);
    assert_eq!((mobs(&game).len(), count(&game, id, 0)), (0, 3));
    let (mut game, id) = world(GameType::Survival, &[(under, Block::WATER)]);
    let slow = r#"{"minecraft:use_cooldown":{seconds:5f}}"#;
    hold(&mut game, id, "minecraft:cow_spawn_egg", slow);
    let playing = game.players.get_mut(&id).unwrap();
    let held = playing.held(false).unwrap();
    playing.start_cooldown(&held);
    look_down(&mut game, id);
    assert_eq!((mobs(&game).len(), count(&game, id, 0)), (0, 3));
}

#[test]
fn creative_reaches_water_half_a_block_farther() {
    // The eye is 4.7 above the face of the water, which is 8/9 of the block.
    for (mode, spawned) in [(GameType::Survival, 0), (GameType::Creative, 1)] {
        let (mut game, id) = world(mode, &[([0, Y - 1, 0], Block::WATER)]);
        hold(&mut game, id, "minecraft:cow_spawn_egg", "{}");
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.position[1] = FLOOR - 1.0 / 9.0 + 4.7 - 1.62;
        let used = Input::UseItem {
            offhand: false,
            sequence: 1,
            rotation: [0.0, 90.0],
        };
        game.input(id, used).unwrap();
        assert_eq!(mobs(&game).len(), spawned, "{mode:?}");
    }
}

/// A player facing one `kind` with `item` in hand, who then uses it on it.
fn used_on(kind: &str, data: &str, item: &str, with: &str) -> (Game, i32, i32) {
    let (mut game, id) = player_with("cow", &[]);
    let line = format!("summon {kind} 2.5 -60 0.5 {data}");
    game.run_console(&line, true);
    let parent = one(&game).id;
    hold(&mut game, id, item, with);
    game.take_out(id);
    game.input(id, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    game.take_out(id);
    game.input(
        id,
        Input::Interact {
            target: parent,
            offhand: false,
            location: [0.0; 3],
        },
    )
    .unwrap();
    (game, id, parent)
}

#[test]
fn an_egg_on_a_creature_of_its_kind_gives_a_young_one() {
    let with = r#"{"minecraft:custom_name":"Calf","minecraft:entity_data":{id:"cow",NoAI:1b}}"#;
    let (mut game, id, parent) = used_on(
        "cow",
        r#"{NoAI:1b,variant:"minecraft:cold"}"#,
        "minecraft:cow_spawn_egg",
        with,
    );
    let young = mobs(&game).into_iter().find(|mob| mob.id != parent);
    let young = young.expect("a calf");
    let old = game.mobs().get(parent).unwrap();
    assert_eq!((young.age, young.position), (BABY_AGE, old.position));
    assert_eq!(young.variant, old.variant);
    assert!(
        !young.no_ai,
        "the data of the egg is not given to a young one"
    );
    assert!(young.save().get("CustomName").is_some());
    assert_eq!(count(&game, id, 0), 2);
    let told = packets(&mut game, id);
    let swung = told
        .iter()
        .any(|p| format!("{p:?}").starts_with("SwingAnimation"));
    assert!(swung);
}

#[test]
fn an_egg_of_another_kind_does_nothing_to_a_creature() {
    for item in ["minecraft:zombie_spawn_egg", "minecraft:bat_spawn_egg"] {
        let (game, id, _) = used_on("cow", "{NoAI:1b}", item, "{}");
        assert_eq!((mobs(&game).len(), count(&game, id, 0)), (1, 3), "{item}");
    }
}

#[test]
fn a_young_zombie_from_an_egg_may_pick_things_up_by_the_difficulty() {
    let (mut game, id) = player_with("cow", &[]);
    game.rules.difficulty = Difficulty::Hard;
    game.run_console("summon zombie 2.5 -60 0.5 {NoAI:1b}", true);
    let parent = one(&game).id;
    hold(&mut game, id, "minecraft:zombie_spawn_egg", "{}");
    game.input(id, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let special = game.special_difficulty(one(&game).position);
    let mut drawn = game.entities.random.clone();
    // The two longs of the identifier come first.
    drawn.next_long();
    drawn.next_long();
    let picks_up = drawn.next_float() < 0.55 * special;
    let interact = Input::Interact {
        target: parent,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(id, interact).unwrap();
    let young = mobs(&game).into_iter().find(|mob| mob.id != parent);
    let young = young.expect("a baby");
    assert!(young.baby());
    assert_eq!(
        young.tag("CanPickUpLoot"),
        Some(&Tag::Byte(picks_up.into()))
    );
    assert_eq!(game.entities.random.next_float(), drawn.next_float());
}

/// What the spawner at `CELL` spawns, as its block entity says.
fn entry(game: &Game) -> Compound {
    let entity = game.chunks.block_entity(CELL).expect("block entity");
    let Some(Tag::Compound(next)) = entity.get("SpawnData") else {
        panic!("{entity:?}");
    };
    next.clone()
}

fn spawner(mode: GameType, item: &str, with: &str) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    set(&mut game, CELL, Block::SPAWNER.default_state());
    hold(&mut game, id, item, with);
    game.tick();
    game.take_out(id);
    (game, id)
}

#[test]
fn an_egg_sets_what_a_spawner_spawns() {
    let with = r#"{"minecraft:entity_data":{id:"cow",NoAI:1b}}"#;
    let (mut game, id) = spawner(GameType::Survival, "minecraft:cow_spawn_egg", with);
    click(&mut game, id, CELL);
    let expected = components(r#"{entity:{id:"minecraft:cow"}}"#);
    assert_eq!(entry(&game), expected);
    assert_eq!((mobs(&game).len(), count(&game, id, 0)), (0, 2));
    game.tick();
    let told = packets(&mut game, id);
    let told = told.iter().map(|p| format!("{p:?}"));
    let data: Vec<_> = told.filter(|p| p.starts_with("BlockEntityData")).collect();
    assert_eq!(data.len(), 1, "{data:?}");
    // What else the entry holds stays; a monster we lack is taken too.
    game.chunks.write_spawner(CELL, |entity| {
        let next = r#"{entity:{id:"minecraft:cow",a:1},custom_spawn_rules:{}}"#;
        entity.insert("SpawnData", Tag::Compound(components(next)));
    });
    hold(&mut game, id, "minecraft:bat_spawn_egg", "{}");
    click(&mut game, id, CELL);
    let expected = r#"{entity:{id:"minecraft:bat",a:1},custom_spawn_rules:{}}"#;
    assert_eq!(entry(&game), components(expected));
}

#[test]
fn an_operators_egg_gives_a_spawner_its_data() {
    let with = r#"{"minecraft:entity_data":{id:"cow",NoAI:1b}}"#;
    let (mut game, id) = spawner(GameType::Creative, "minecraft:cow_spawn_egg", with);
    let who = game.players[&id].uuid;
    game.commands.operators.insert(who, 2);
    click(&mut game, id, CELL);
    let expected = r#"{entity:{id:"minecraft:cow",NoAI:1b}}"#;
    assert_eq!(entry(&game), components(expected));
    assert_eq!(count(&game, id, 0), 3);
}

#[test]
fn peaceful_keeps_monsters_out_of_spawners() {
    let (mut game, id) = spawner(GameType::Survival, "minecraft:zombie_spawn_egg", "{}");
    game.rules.difficulty = Difficulty::Peaceful;
    click(&mut game, id, CELL);
    assert!(
        game.chunks
            .block_entity(CELL)
            .is_none_or(|e| e.get("SpawnData").is_none())
    );
    assert_eq!(count(&game, id, 0), 3);
    hold(&mut game, id, "minecraft:cow_spawn_egg", "{}");
    click(&mut game, id, CELL);
    assert_eq!(count(&game, id, 0), 2);
}

/// A dispenser facing `towards` at `AT` with three of the egg of `kind`, then its signal.
fn dispensed(towards: &str, kind: &str, difficulty: Difficulty) -> (Game, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.rules.difficulty = difficulty;
    game.take_out(id);
    fire(&mut game, towards, kind);
    (game, id)
}

/// The dispenser at `AT`, its eggs and its signal.
fn fire(game: &mut Game, towards: &str, kind: &str) {
    set(game, AT, state(Block::DISPENSER, "facing", towards));
    let item = Item::from_name(&format!("minecraft:{kind}_spawn_egg")).unwrap();
    let mut slots = game.chunks.container(AT).expect("container").to_vec();
    slots[0] = Slot::Stack(crate::inventory::Stack::plain(item, 3));
    game.chunks.set_container(AT, &slots);
    let power = [AT[0], AT[1], AT[2] + 1];
    set(game, power, Block::REDSTONE_BLOCK.default_state());
    for _ in 0..4 {
        game.tick();
    }
}

const AT: [i32; 3] = [4, Y + 2, 4];

fn eggs_left(game: &mut Game) -> i32 {
    let slots = game.chunks.container(AT).expect("container");
    slots
        .iter()
        .map(|slot| match slot {
            Slot::Stack(stack) => stack.count,
            _ => 0,
        })
        .sum()
}

#[test]
fn a_dispenser_spawns_from_every_face_but_the_powered_one() {
    for (towards, expected) in [
        ("down", [4.5, -59.0, 4.5]),
        ("up", [4.5, -57.0, 4.5]),
        ("north", [4.5, -58.0, 3.5]),
        ("west", [3.5, -58.0, 4.5]),
        ("east", [5.5, -58.0, 4.5]),
    ] {
        let (mut game, id) = dispensed(towards, "cow", Difficulty::Normal);
        assert_eq!(one(&game).position, expected, "{towards}");
        assert_eq!(eggs_left(&mut game), 2);
        let told = packets(&mut game, id);
        let told = told.iter().map(|p| format!("{p:?}"));
        let events: Vec<_> = told.filter(|p| p.starts_with("LevelEvent")).collect();
        assert!(
            events.iter().any(|e| e.contains("event: 1000")),
            "{events:?}"
        );
    }
}

#[test]
fn a_dispenser_keeps_an_egg_which_makes_nothing() {
    for (kind, difficulty) in [
        ("zombie", Difficulty::Peaceful),
        ("bat", Difficulty::Normal),
    ] {
        let (mut game, id) = dispensed("east", kind, difficulty);
        assert_eq!((mobs(&game).len(), eggs_left(&mut game)), (0, 3), "{kind}");
        assert_eq!(game.items().iter().count(), 0);
        let told = packets(&mut game, id);
        let told = told.iter().map(|p| format!("{p:?}"));
        let events: Vec<_> = told.filter(|p| p.starts_with("LevelEvent")).collect();
        assert!(
            events.iter().any(|e| e.contains("event: 1001")),
            "{events:?}"
        );
    }
}

#[test]
fn an_egg_in_the_off_hand_is_the_one_used() {
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, 40, "minecraft:cow_spawn_egg", 3, Vec::new());
    let input = Input::UseItemOn {
        position: BlockPos {
            x: UNDER[0],
            y: UNDER[1],
            z: UNDER[2],
        },
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand: true,
    };
    game.input(id, input).unwrap();
    assert_eq!((mobs(&game).len(), count(&game, id, 40)), (1, 2));
}

#[test]
fn water_is_left_alone_by_who_may_not_touch_it() {
    let under = [0, Y - 1, 0];
    let tried = |change: &dyn Fn(&mut Game, i32)| {
        let (mut game, id) = player_with("cow", &[(under, Block::WATER)]);
        change(&mut game, id);
        let used = Input::UseItem {
            offhand: false,
            sequence: 1,
            rotation: [0.0, 90.0],
        };
        game.input(id, used).unwrap();
        (mobs(&game).len(), count(&game, id, 0))
    };
    let spectator = |game: &mut Game, id| {
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.game_mode = GameType::Spectator;
    };
    assert_eq!(tried(&spectator), (0, 3));
    // Around the spawn, where only operators build once there is one.
    let protected = |game: &mut Game, _| {
        game.rules.spawn_protection = 16;
        game.commands.operators.insert(99, 4);
    };
    assert_eq!(tried(&protected), (0, 3));
    let outside = |game: &mut Game, _| {
        game.run_console("worldborder center 100 100", true);
        game.run_console("worldborder set 10", true);
    };
    assert_eq!(tried(&outside), (0, 3));
    assert_eq!(tried(&|_, _| {}), (1, 2));
}

#[test]
fn the_look_of_the_egg_is_that_of_the_creature() {
    for look in ["warm", "cold"] {
        let (mut game, id) = world(GameType::Survival, &[]);
        let with = format!(r#"{{"minecraft:cow/variant":"minecraft:{look}"}}"#);
        hold(&mut game, id, "minecraft:cow_spawn_egg", &with);
        click(&mut game, id, UNDER);
        let name = format!("minecraft:{look}");
        let saved = one(&game).save();
        assert_eq!(
            saved.get("variant"),
            Some(&Tag::String(name.as_str().into()))
        );
    }
}

#[test]
fn a_dispenser_lets_one_down_onto_what_is_in_front_but_not_upwards() {
    let bottom = state(Block::STONE_SLAB, "type", "bottom");
    // Sideways onto the slab; upwards it stays at the foot of the cell.
    for (towards, front, expected) in [
        ("east", [AT[0] + 1, AT[1], AT[2]], [5.5, -57.5, 4.5]),
        ("up", [AT[0], AT[1] + 1, AT[2]], [4.5, -57.0, 4.5]),
    ] {
        let (mut game, _) = world_of(GameType::Creative, &[(front, bottom)]);
        fire(&mut game, towards, "cow");
        assert_eq!(one(&game).position, expected, "{towards}");
    }
}

#[test]
fn a_spawner_which_does_not_work_takes_no_egg() {
    let (mut game, id) = spawner(GameType::Survival, "minecraft:cow_spawn_egg", "{}");
    game.run_console("gamerule spawner_blocks_work false", true);
    packets(&mut game, id);
    click(&mut game, id, CELL);
    let told = packets(&mut game, id);
    let why = b"advMode.notEnabled.spawner";
    let said = |packet: &Clientbound| {
        matches!(packet, Clientbound::SystemChat(chat)
            if !chat.overlay && chat.content.0.windows(why.len()).any(|at| at == why))
    };
    assert!(told.iter().any(said), "{told:?}");
    let entity = game.chunks.block_entity(CELL);
    assert!(entity.is_none_or(|e| e.get("SpawnData").is_none()));
    assert_eq!((mobs(&game).len(), count(&game, id, 0)), (0, 3));
}

#[test]
fn the_young_of_a_hoglin_from_an_egg_stays() {
    let (game, _, parent) = used_on(
        "hoglin",
        "{NoAI:1b,Age:0}",
        "minecraft:hoglin_spawn_egg",
        "{}",
    );
    let young = mobs(&game).into_iter().find(|mob| mob.id != parent);
    let young = young.expect("a young one");
    assert!(young.baby() && young.persistent);
}
