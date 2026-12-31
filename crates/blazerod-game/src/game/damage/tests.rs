use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::entity::SetEntityData;
use blazerod_world::save::GameType;
use blazerod_world::save::Spawn;

use super::*;
use crate::game::Input;
use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive, go, packets, world};
use crate::inventory::Inventory;
use crate::player::{ATTRIBUTES, JoinRules};

/// Damage left the player `id` with this health.
fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

/// Falls from `height` blocks above the floor, in moves the server accepts.
fn drop_from(game: &mut Game, id: i32, height: f64) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [SPAWN[0], FLOOR + height, SPAWN[2]];
    player.on_ground = false;
    let mut left = height;
    while left > 8.0 {
        left -= 8.0;
        go(game, id, [SPAWN[0], FLOOR + left, SPAWN[2]], false);
    }
    go(game, id, SPAWN, true);
}

fn land_on(game: &mut Game, id: i32, on: BlockState, distance: f64) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.damage.landing = Some(Landing {
        distance,
        on,
        climbed: None,
    });
    game.land(id);
}

fn sounds(packets: &[Clientbound]) -> Vec<i32> {
    let event = |p: &Clientbound| match p {
        Clientbound::Sound(sound) => Some(sound.sound.registered().unwrap()),
        _ => None,
    };
    packets.iter().filter_map(event).collect()
}

fn id_of(sound: SoundEvent) -> i32 {
    sound.id().into()
}

fn name(packet: &Clientbound) -> Option<&'static str> {
    Some(match packet {
        Clientbound::DamageEvent(_) => "damage_event",
        Clientbound::SetHealth(_) => "set_health",
        Clientbound::SetEntityMotion(_) => "set_entity_motion",
        Clientbound::SetEntityData(_) => "set_entity_data",
        Clientbound::Sound(_) => "sound",
        _ => return None,
    })
}

#[test]
fn a_fall_hurts_and_tells_the_player_and_those_who_see_it() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    for _ in 0..20 {
        game.input(other, Input::ChunkBatch(64.0)).unwrap();
        advance(&mut game, &[]);
    }
    // A movement has the pair judged again.
    go(&mut game, id, SPAWN, true);
    game.update_view(id);
    assert!(game.tracker.seen_by(id).any(|viewer| viewer == other));
    game.take_out(id);
    game.take_out(other);

    drop_from(&mut game, id, 10.0);
    assert_eq!(health(&game, id), 13.0);
    // At once, before the tick. The client of the player plays its own sounds.
    let own = packets(&mut game, id);
    let told: Vec<_> = own.iter().filter_map(name).collect();
    assert_eq!(told, ["damage_event"]);
    let seen = packets(&mut game, other);
    let stone = Block::STONE.fall_sound().unwrap().event;
    assert_eq!(
        sounds(&seen),
        [
            id_of(SoundEvent::ENTITY_PLAYER_BIG_FALL),
            stone,
            id_of(SoundEvent::ENTITY_PLAYER_HURT)
        ]
    );
    let event = seen.iter().find_map(|p| match p {
        Clientbound::DamageEvent(event) => Some(event.clone()),
        _ => None,
    });
    let event = event.unwrap();
    assert_eq!(event.entity_id, VarInt(id));
    let fall = DAMAGE_TYPE.registry.id("minecraft:fall").unwrap();
    assert_eq!(event.source_type, VarInt(fall.into()));
    // The number the bytes of vanilla carry.
    assert_eq!(fall, 10);

    advance(&mut game, &[]);
    let own = packets(&mut game, id);
    let told: Vec<_> = own.iter().filter_map(name).collect();
    assert_eq!(told, ["set_entity_data", "set_entity_motion", "set_health"]);
    let sent = own.iter().find_map(|p| match p {
        Clientbound::SetHealth(sent) => Some(sent.health),
        _ => None,
    });
    assert_eq!(sent, Some(13.0));
    let seen = packets(&mut game, other);
    let data = seen.iter().find_map(|p| match p {
        Clientbound::SetEntityData(SetEntityData { values, .. }) => Some(values.clone()),
        _ => None,
    });
    assert_eq!(data.unwrap(), [(HEALTH, EntityValue::Float(13.0))]);
    let told: Vec<_> = seen.iter().filter_map(name).collect();
    assert!(told.contains(&"set_entity_motion"), "{told:?}");
    assert!(!told.contains(&"set_health"), "{told:?}");

    // Nothing changed: nothing is sent again.
    advance(&mut game, &[]);
    assert_eq!(packets(&mut game, id).iter().filter_map(name).count(), 0);
}

#[test]
fn only_a_fall_of_four_blocks_or_more_hurts() {
    let (mut game, id) = world(GameType::Survival, &[]);
    drop_from(&mut game, id, 3.0);
    assert_eq!(health(&game, id), 20.0);
    drop_from(&mut game, id, 4.0);
    assert_eq!(health(&game, id), 19.0);
}

#[test]
fn flight_invulnerability_and_loading_spare() {
    for mode in [GameType::Creative, GameType::Spectator] {
        let (mut game, id) = world(mode, &[]);
        drop_from(&mut game, id, 10.0);
        assert_eq!(health(&game, id), 20.0);
    }
    let (mut game, id) = world(GameType::Survival, &[]);
    game.players.get_mut(&id).unwrap().player.abilities.may_fly = true;
    drop_from(&mut game, id, 10.0);
    assert_eq!(health(&game, id), 20.0);
    for spare in [
        |game: &mut Game, id| game.players.get_mut(&id).unwrap().player.invulnerable = true,
        |game: &mut Game, id| {
            let player = &mut game.players.get_mut(&id).unwrap().player;
            player.abilities.invulnerable = true;
        },
        |game: &mut Game, id| game.players.get_mut(&id).unwrap().loading = 1,
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        spare(&mut game, id);
        assert!(!game.hurt(id, "minecraft:fall", 5.0));
        assert!(game.hurt(id, "minecraft:generic_kill", 5.0) || game.players[&id].loading > 0);
    }
    let (mut game, id) = world(GameType::Survival, &[]);
    game.input(id, Input::Loaded).unwrap();
    assert!(game.hurt(id, "minecraft:fall", 5.0));
}

#[test]
fn a_stronger_hit_only_adds_its_excess_during_the_cooldown() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let file = include_str!("hits.txt");
    let mut checked = 0;
    for line in file.lines().filter(|line| !line.starts_with('#')) {
        if line == "new" {
            let playing = game.players.get_mut(&id).unwrap();
            playing.player.health = 20.0;
            playing.damage = Damage::default();
            playing.death = Default::default();
            continue;
        }
        let mut fields = line.split(' ');
        let mut next = || fields.next().unwrap();
        let ticks: u32 = next().parse().unwrap();
        let amount: f32 = next().parse().unwrap();
        let hurt: bool = next().parse().unwrap();
        let left: f32 = next().parse().unwrap();
        let cooldown = &mut game.players.get_mut(&id).unwrap().damage.cooldown;
        *cooldown = cooldown.saturating_sub(ticks);
        assert_eq!(game.hurt(id, "minecraft:fall", amount), hurt, "{line}");
        assert_eq!(health(&game, id), left, "{line}");
        checked += 1;
    }
    assert_eq!(checked, 800);
}

#[test]
fn the_cooldown_passes_with_the_ticks() {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.hurt(id, "minecraft:fall", 5.0));
    // No healing in between.
    game.set_natural_regeneration(false);
    game.take_out(id);
    assert!(!game.hurt(id, "minecraft:fall", 5.0));
    assert!(game.hurt(id, "minecraft:fall", 6.0));
    assert_eq!(health(&game, id), 14.0);
    // Only the excess: no second damage event.
    assert_eq!(packets(&mut game, id).iter().filter_map(name).count(), 0);
    for _ in 0..10 {
        advance(&mut game, &[]);
    }
    assert!(game.hurt(id, "minecraft:fall", 1.0));
    assert_eq!(health(&game, id), 13.0);
}

#[test]
fn the_difficulty_scales_the_types_that_always_do() {
    for (difficulty, left) in [
        (Difficulty::Peaceful, 20.0),
        (Difficulty::Easy, 16.0),
        (Difficulty::Normal, 14.0),
        (Difficulty::Hard, 11.0),
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        game.rules.difficulty = difficulty;
        game.hurt(id, "minecraft:bad_respawn_point", 6.0);
        assert_eq!(health(&game, id), left, "{difficulty:?}");
    }
}

/// What a state passes on from a fall of 10 blocks: distance, modifier and type, or `-`.
fn passed_on(state: BlockState) -> String {
    fall_on(state, 10.0).map_or("-".into(), |(kind, distance, modifier)| {
        format!("{distance:?} {modifier:?} {kind}")
    })
}

/// Every state, against the digests of what vanilla 26.4.1 `Block.fallOn` passes to
/// `causeFallDamage`.
#[test]
fn blocks_pass_a_fall_on_as_vanilla_does() {
    for (block, call) in [
        (Block::STONE, "10.0 1.0 minecraft:fall"),
        (Block::HAY_BLOCK, "10.0 0.2 minecraft:fall"),
        (Block::SLIME_BLOCK, "10.0 0.0 minecraft:fall"),
        (Block::RED_BED, "5.0 1.0 minecraft:fall"),
        (Block::POWDER_SNOW, "-"),
    ] {
        assert_eq!(passed_on(block.default_state()), call, "{block:?}");
    }
    let lines: Vec<String> = (0..=u16::MAX)
        .map_while(BlockState::from_id)
        .map(|state| format!("{} {}", state.id(), passed_on(state)))
        .collect();
    crate::block::cases::check(
        "fall_on",
        &lines,
        2048,
        &[
            0x422b_9076_0c83_8913,
            0xd164_375d_8114_5f2d,
            0xdb35_6342_c587_5e9d,
            0xce1f_faf9_f9ad_2443,
            0xa0cd_1cae_79ca_962d,
            0xc18c_d756_58a5_a85d,
            0x7c61_80c6_c1e4_ee95,
            0x08a9_aa19_a07a_4b2f,
            0x60f0_8946_e0a4_2415,
            0x3576_9e0e_753e_c62d,
            0x93b5_a034_5634_6af9,
            0x3d1a_445d_bd6b_efe5,
            0xd018_1d8d_65f3_3064,
            0xc6b6_6202_c928_d279,
            0xce06_686c_8d92_fe51,
            0xa2e8_0d97_1503_549c,
            0xe569_27c1_799b_1e95,
            0x1218_c94f_37c9_259d,
            0x1607_36e8_72e1_db95,
        ],
    );
}

#[test]
fn the_damage_of_a_height_is_vanillas() {
    let lines = include_str!("fall_damage.txt").lines();
    let mut checked = 0;
    for line in lines.filter(|line| !line.starts_with('#')) {
        let mut fields = line.split(' ');
        let mut next = || fields.next().unwrap();
        let distance: f64 = next().parse().unwrap();
        let modifier: f32 = next().parse().unwrap();
        let damage: i32 = next().parse().unwrap();
        assert_eq!(fall_amount(distance, modifier, 3.0, 1.0), damage, "{line}");
        checked += 1;
    }
    assert_eq!(checked, 248);
}

#[test]
fn blocks_change_what_a_fall_costs() {
    let tip = [("vertical_direction", "up"), ("thickness", "tip")];
    let spike = Block::POINTED_DRIPSTONE.states().find(|state| {
        tip.iter()
            .all(|&(name, value)| state.properties().any(|p| p == (name, value)))
    });
    for (on, left) in [
        (Block::STONE.default_state(), 13.0),
        (Block::HAY_BLOCK.default_state(), 19.0),
        (Block::HONEY_BLOCK.default_state(), 19.0),
        (Block::SLIME_BLOCK.default_state(), 20.0),
        (Block::POWDER_SNOW.default_state(), 20.0),
        (spike.unwrap(), 1.0),
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        land_on(&mut game, id, on, 10.0);
        assert_eq!(health(&game, id), left, "{:?}", on.block());
    }
}

#[test]
fn a_damage_of_five_is_the_first_to_sound_big() {
    for (height, sound) in [
        (7.0, SoundEvent::ENTITY_PLAYER_SMALL_FALL),
        (8.0, SoundEvent::ENTITY_PLAYER_BIG_FALL),
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        let other = arrive(&mut game, GameType::Survival, 2);
        game.take_out(other);
        land_on(&mut game, id, Block::STONE.default_state(), height);
        assert_eq!(sounds(&packets(&mut game, other))[0], id_of(sound));
    }
}

/// Moves down from `height` blocks above the floor to it, at the speed of a slide, one move a tick.
fn slide_down(game: &mut Game, id: i32, x: f64, height: f64) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [x, FLOOR + height, 0.5];
    player.on_ground = false;
    advance(game, &[]);
    let mut left = height;
    while left > 0.127 {
        left -= 0.127;
        go(game, id, [x, FLOOR + left, 0.5], false);
        advance(game, &[]);
    }
    go(game, id, [x, FLOOR, 0.5], true);
}

#[test]
fn a_slide_against_honey_ends_the_fall() {
    let wall: Vec<_> = (0..22)
        .map(|y| ([1, FLOOR as i32 + y, 0], Block::HONEY_BLOCK))
        .collect();
    // Against the wall, then a hair away from its cells.
    for (x, left) in [(0.7625, 20.0), (0.5, 3.0)] {
        let (mut game, id) = world(GameType::Survival, &wall);
        slide_down(&mut game, id, x, 20.0);
        assert_eq!(health(&game, id), left, "at {x}");
    }
}

#[test]
fn a_block_that_holds_ends_the_fall_as_soon_as_the_box_is_in_it() {
    let beside = [1, FLOOR as i32 + 5, 0];
    for block in [Block::COBWEB, Block::SWEET_BERRY_BUSH] {
        // The middle of the box stays out of the block.
        let (mut game, id) = world(GameType::Survival, &[(beside, block)]);
        slide_down(&mut game, id, 0.8, 10.0);
        assert_eq!(health(&game, id), 20.0, "{block:?}");
    }
    // Powder snow only holds who has their feet in it: the fall starts again below it.
    for (x, left) in [(0.8, 13.0), (1.2, 17.0)] {
        let (mut game, id) = world(GameType::Survival, &[(beside, Block::POWDER_SNOW)]);
        slide_down(&mut game, id, x, 10.0);
        assert_eq!(health(&game, id), left, "at {x}");
    }
    let (mut game, id) = world(GameType::Survival, &[]);
    slide_down(&mut game, id, 0.5, 10.0);
    assert_eq!(health(&game, id), 13.0);
}

/// Puts a stack of `item` with these enchantments in the slot `slot`.
fn wear(game: &mut Game, id: i32, slot: usize, enchantments: &[(&str, i32)]) {
    let mut levels = Compound::new();
    for &(name, level) in enchantments {
        levels.insert(name, Tag::Int(level));
    }
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(0));
    entry.insert("id", Tag::String("minecraft:iron_boots".into()));
    entry.insert("count", Tag::Int(1));
    entry.insert("components", Tag::Compound(components));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let read = Inventory::read(&file).slots[0].clone();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = read;
}

/// The health left by a hit of 20 of this type, with these enchantments worn.
fn left_after(kind: &str, worn: &[(usize, &str, i32)]) -> f32 {
    let (mut game, id) = world(GameType::Survival, &[]);
    for &(slot, name, level) in worn {
        wear(&mut game, id, slot, &[(name, level)]);
    }
    assert!(game.hurt(id, kind, 20.0));
    health(&game, id)
}

/// The health left of 20 by a hit of 20 against `points` of protection.
fn after(points: f32) -> f32 {
    20.0 - 20.0 * (1.0 - points / 25.0)
}

#[test]
fn enchantments_protect_from_what_their_definition_says() {
    let fall = "minecraft:fall";
    let feather = "minecraft:feather_falling";
    let protection = "minecraft:protection";
    // 3 a level: 12 of the 25 points.
    assert_eq!(left_after(fall, &[(36, feather, 4)]), after(12.0));
    assert_eq!(left_after(fall, &[(39, protection, 4)]), after(4.0));
    // Capped at 20 points.
    let all = [
        (36, feather, 4),
        (37, protection, 4),
        (38, protection, 4),
        (39, protection, 4),
    ];
    assert_eq!(left_after(fall, &all), after(20.0));
    // Neither in the hand, nor against another type, nor against the void.
    assert_eq!(left_after(fall, &[(0, feather, 4)]), 0.0);
    assert_eq!(left_after(fall, &[(40, protection, 4)]), 0.0);
    assert_eq!(left_after("minecraft:cactus", &[(36, feather, 4)]), 0.0);
    assert_eq!(
        left_after("minecraft:generic_kill", &[(36, protection, 4)]),
        0.0
    );
    let fire = "minecraft:fire_protection";
    assert_eq!(left_after("minecraft:lava", &[(38, fire, 3)]), after(6.0));
}

#[test]
fn a_landing_on_honey_raises_its_particles() {
    let (mut game, id) = world(GameType::Survival, &[]);
    land_on(&mut game, id, Block::HONEY_BLOCK.default_state(), 2.0);
    let events: Vec<_> = packets(&mut game, id)
        .iter()
        .filter_map(|p| match p {
            Clientbound::EntityEvent(event) => Some(event.event),
            _ => None,
        })
        .collect();
    assert_eq!(events, [54]);
}

#[test]
fn a_slide_is_a_fast_enough_fall_beside_the_honey_and_slows_it() {
    let at = [1, FLOOR as i32 + 5, 0];
    let top = f64::from(at[1]) + 0.9375;
    let gravity = f64::from(0.98_f32);
    let slid = (-0.05 - 0.08) * gravity;
    // Feet, on ground, vertical speed; then the fall kept and the velocity.
    for (y, on_ground, speed, fall, velocity) in [
        // Faster than 0.13 a tick: the drift is slowed with the fall.
        (
            top - 0.5,
            false,
            -1.0,
            0.0,
            [-0.005 / (-1.0 / gravity + 0.08), slid],
        ),
        // Under it: only the fall is.
        (top - 0.5, false, -0.17, 0.0, [0.1, slid]),
        // Barely falling, on the ground or above the block: no slide.
        (top - 0.5, false, -0.15, 4.0, [0.1, -0.15]),
        (top - 0.5, true, -1.0, 4.0, [0.1, -1.0]),
        (top + 0.01, false, -1.0, 4.0, [0.1, -1.0]),
    ] {
        let (mut game, id) = world(GameType::Survival, &[(at, Block::HONEY_BLOCK)]);
        let chunks = &game.chunks;
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.position = [0.7625, y, 0.5];
        playing.player.on_ground = on_ground;
        playing.player.fall_distance = 4.0;
        playing.body.velocity = [0.1, speed, 0.0];
        playing.travel.seen.push(at);
        playing.settle_crossed(&View::new(chunks));
        assert_eq!(playing.player.fall_distance, fall, "{speed}");
        let [x, y, _] = playing.body.velocity;
        assert!((x - velocity[0]).abs() < 1.0e-12, "{speed}: {x}");
        assert_eq!(y, velocity[1], "{speed}");
    }
}

#[test]
fn a_landing_leaves_nothing_to_the_next_hit() {
    let (mut game, id) = world(GameType::Survival, &[]);
    drop_from(&mut game, id, 8.0);
    assert_eq!(health(&game, id), 15.0);
    assert!(game.players[&id].damage.falling.is_none());
}

/// The player of one line of `armor_vectors.txt`: an item a slot, as the file writes it.
fn equipped(stacks: &[&str]) -> Player {
    let tag = |stack: &str, slot: Option<i8>| {
        let units: Vec<u16> = stack.encode_utf16().collect();
        let (Tag::Compound(mut entry), _) = snbt::parse_argument(&units, 0).unwrap() else {
            panic!("{stack}");
        };
        if let Some(slot) = slot {
            entry.insert("Slot", Tag::Byte(slot));
        }
        Tag::Compound(entry)
    };
    let mut file = Compound::new();
    if stacks[0] != "-" {
        file.insert("Inventory", Tag::List(vec![tag(stacks[0], Some(0))]));
    }
    let mut equipment = Compound::new();
    for (name, stack) in EQUIPMENT.into_iter().zip(stacks).skip(1) {
        if *stack != "-" {
            equipment.insert(name, tag(stack, None));
        }
    }
    file.insert("equipment", Tag::Compound(equipment));
    let spawn = Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    let mut player = Player::join(Some(file), &rules, |_, _| SPAWN).unwrap();
    player.refresh_equipment();
    player
}

/// The attributes of the columns of `armor_vectors.txt`.
const WATCHED: [&str; 16] = [
    "armor",
    "armor_toughness",
    "knockback_resistance",
    "attack_damage",
    "attack_speed",
    "max_health",
    "movement_speed",
    "submerged_mining_speed",
    "sneaking_speed",
    "mining_efficiency",
    "oxygen_bonus",
    "sweeping_damage_ratio",
    "water_movement_efficiency",
    "explosion_knockback_resistance",
    "burning_time",
    "waypoint_transmit_range",
];

/// `armor_vectors.txt` is vanilla 26.4.1 for random equipment (`ItemStack.forEachModifier`,
/// `AttributeInstance`, `CombatRules`, the protection effects of the enchantments): six stacks,
/// the bits of the attributes, then six hits as type, damage and what is left of it. A Java program
/// outside the repository wrote it, without a server. `BLAZEROD_ARMOR_VECTORS` names a longer one.
#[test]
fn equipment_gives_the_attributes_and_the_damage_of_vanilla() {
    let long = std::env::var("BLAZEROD_ARMOR_VECTORS").ok();
    let long = long.map(|path| std::fs::read_to_string(path).unwrap());
    let vectors = long.as_deref().unwrap_or(include_str!("armor_vectors.txt"));
    let mut lines = 0;
    for line in vectors.lines() {
        lines += 1;
        let columns: Vec<&str> = line.split('\t').collect();
        let player = equipped(&columns[..6]);
        for (name, bits) in WATCHED.into_iter().zip(columns[6].split(',')) {
            let spec = format!("minecraft:{name}");
            let which = ATTRIBUTES.iter().position(|a| a.name == spec).unwrap();
            let ours = player.value(which).to_bits();
            assert_eq!(
                ours,
                u64::from_str_radix(bits, 16).unwrap(),
                "{name}: {line}"
            );
        }
        for hit in &columns[7..] {
            let mut words = hit.split(' ');
            let kind = DAMAGE_TYPE.registry.id(words.next().unwrap()).unwrap();
            let mut float = || {
                let bits = u32::from_str_radix(words.next().unwrap(), 16).unwrap();
                f32::from_bits(bits)
            };
            let (dealt, left) = (float(), float());
            let head = columns[5] != "-";
            let damage = match tagged(kind, "minecraft:damages_helmet") && head {
                true => dealt * HELMET_KEEPS,
                false => dealt,
            };
            let damage = armor_absorbed(&player, kind, damage, 0.0);
            let damage = magic_absorbed(&player, kind, damage);
            assert_eq!(damage.to_bits(), left.to_bits(), "{hit}: {line}");
        }
    }
    assert!(lines >= 80);
}

/// Puts `item` with these modifiers (none: its own) in the slot `slot`, then one tick.
fn put(game: &mut Game, id: i32, slot: usize, item: &str, modifiers: &[(&str, f64)]) {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(0));
    entry.insert("id", Tag::String(item.into()));
    entry.insert("count", Tag::Int(1));
    if !modifiers.is_empty() {
        let list = modifiers.iter().map(|&(attribute, amount)| {
            let mut one = Compound::new();
            one.insert("type", Tag::String(attribute.into()));
            one.insert("id", Tag::String("test:one".into()));
            one.insert("amount", Tag::Double(amount));
            one.insert("operation", Tag::String("add_value".into()));
            Tag::Compound(one)
        });
        let mut components = Compound::new();
        components.insert("minecraft:attribute_modifiers", Tag::List(list.collect()));
        entry.insert("components", Tag::Compound(components));
    }
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let read = Inventory::read(&file).slots[0].clone();
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[slot] = read;
    playing.body.equipment.touch();
    // Applied by the first tick, told by one of the next two.
    for _ in 0..3 {
        advance(game, &[]);
    }
}

#[test]
fn worn_armor_protects_until_it_is_taken_off() {
    let (mut game, id) = world(GameType::Survival, &[]);
    // The helmet in the hand gives nothing.
    put(&mut game, id, 0, "minecraft:iron_helmet", &[]);
    put(&mut game, id, 38, "minecraft:iron_chestplate", &[]);
    assert!(game.hurt(id, "minecraft:cactus", 10.0));
    let left = 20.0 - 10.0 * (1.0 - 1.2_f32 / 25.0);
    assert_eq!(health(&game, id), left);

    put(&mut game, id, 38, "minecraft:air", &[]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[38] = Default::default();
    put(&mut game, id, 37, "minecraft:air", &[]);
    game.players.get_mut(&id).unwrap().damage = Default::default();
    assert!(game.hurt(id, "minecraft:cactus", 10.0));
    assert_eq!(health(&game, id), left - 10.0);
}

#[test]
fn the_health_follows_the_maximum_which_the_equipment_gives() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let health_of = "minecraft:max_health";
    put(
        &mut game,
        id,
        36,
        "minecraft:iron_boots",
        &[(health_of, 10.0)],
    );
    let player = &mut game.players.get_mut(&id).unwrap().player;
    assert_eq!(player.max_health, 30.0);
    player.health = 25.0;
    let data = &mut game.players.get_mut(&id).unwrap().body.data;
    data.set(HEALTH, EntityValue::Float(25.0));
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    packets(&mut game, id);
    put(&mut game, id, 36, "minecraft:iron_boots", &[]);
    assert_eq!(game.players[&id].player.max_health, 20.0);
    assert_eq!(health(&game, id), 20.0);
    let sent = packets(&mut game, id);
    assert!(
        sent.iter()
            .any(|p| matches!(p, Clientbound::SetEntityData(_)))
    );
}

/// Puts the stack which the file writes as `text` in the slot `slot`, then applies it.
fn give(game: &mut Game, id: i32, slot: usize, text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(mut entry), _) = snbt::parse_argument(&units, 0).unwrap() else {
        panic!("{text}");
    };
    entry.insert("Slot", Tag::Byte(0));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let read = Inventory::read(&file).slots[0].clone();
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[slot] = read;
    playing.body.equipment.touch();
    for _ in 0..3 {
        advance(game, &[]);
    }
}

/// The wear of what the `Inventory` slot `slot` holds, `None` if empty.
fn wear_of(game: &Game, id: i32, slot: usize) -> Option<i32> {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => Some(stack.durability().unwrap().0),
        _ => None,
    }
}

fn events(packets: &[Clientbound]) -> Vec<i8> {
    let event = |p: &Clientbound| match p {
        Clientbound::EntityEvent(event) => Some(event.event),
        _ => None,
    };
    packets.iter().filter_map(event).collect()
}

/// An iron chestplate one point from breaking.
const ALMOST_BROKEN: &str =
    r#"{id:"minecraft:iron_chestplate",count:1,components:{"minecraft:damage":239}}"#;

#[test]
fn a_hit_wears_the_armor_and_a_piece_which_breaks_protects_no_more() {
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, 36, r#"{id:"minecraft:iron_boots",count:1}"#);
    give(&mut game, id, 38, ALMOST_BROKEN);
    packets(&mut game, id);
    assert!(game.hurt(id, "minecraft:cactus", 10.0));
    // 2 points each: a quarter of the hit. Only the 2 of armor of the boots are left.
    assert_eq!(wear_of(&game, id, 36), Some(2));
    assert_eq!(wear_of(&game, id, 38), None);
    assert_eq!(health(&game, id), 20.0 - 10.0 * (1.0 - 0.4_f32 / 25.0));
    let sent = packets(&mut game, id);
    assert_eq!(events(&sent), [50]);
    let slots: Vec<i16> = sent
        .iter()
        .filter_map(|p| match p {
            Clientbound::ContainerSetSlot(set) => Some(set.slot),
            _ => None,
        })
        .collect();
    // The boots and the chestplate, as the menu numbers them.
    assert_eq!(slots, [8, 6]);
    let armor = ATTRIBUTES.iter().position(|a| a.name == "minecraft:armor");
    assert_eq!(game.players[&id].player.value(armor.unwrap()), 2.0);
}

#[test]
fn what_falls_wears_the_helmet_first_and_what_passes_armor_wears_none() {
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, 39, r#"{id:"minecraft:iron_helmet",count:1}"#);
    give(
        &mut game,
        id,
        38,
        r#"{id:"minecraft:iron_chestplate",count:1}"#,
    );
    assert!(game.hurt(id, "minecraft:falling_block", 20.0));
    // 5 for what lands on the helmet, then 3 of the 15 left to each piece.
    assert_eq!(wear_of(&game, id, 39), Some(8));
    assert_eq!(wear_of(&game, id, 38), Some(3));
    // A hit refused by the cooldown still lands on the helmet.
    assert!(!game.hurt(id, "minecraft:falling_block", 4.0));
    assert_eq!(wear_of(&game, id, 39), Some(9));
    assert_eq!(wear_of(&game, id, 38), Some(3));
    assert!(game.hurt(id, "minecraft:magic", 16.0));
    assert_eq!(wear_of(&game, id, 38), Some(3));
}

#[test]
fn creative_players_wear_nothing_out() {
    let (mut game, id) = world(GameType::Creative, &[]);
    give(&mut game, id, 38, ALMOST_BROKEN);
    game.damage_item(id, 38, 5);
    assert_eq!(wear_of(&game, id, 38), Some(239));
}

#[test]
fn another_held_slot_changes_what_the_hand_gives() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let health = "minecraft:max_health";
    put(&mut game, id, 0, "minecraft:stick", &[(health, 10.0)]);
    assert_eq!(game.players[&id].player.max_health, 30.0);
    for (held, maximum) in [(1, 20.0), (0, 30.0)] {
        game.input(id, Input::HeldSlot(held)).unwrap();
        advance(&mut game, &[]);
        assert_eq!(game.players[&id].player.max_health, maximum);
    }
}
