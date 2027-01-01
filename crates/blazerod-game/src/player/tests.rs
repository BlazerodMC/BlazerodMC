//! Values returned by vanilla 26.4.1: files run through `PrepareSpawnTask`, `ServerPlayer.load`
//! then `saveWithoutId`.

use blazerod_world::save::{DATA_VERSION, WorldDir};

use blazerod_data::MobEffect;

use super::*;
use crate::effect::Instance;

const UUID: u128 = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210;
const DIMENSIONS: [&str; 3] = [
    "minecraft:overworld",
    "minecraft:the_nether",
    "minecraft:the_end",
];

fn spawn() -> Spawn {
    Spawn {
        pos: [8, -60, 8],
        yaw: 30.0,
        pitch: 10.0,
        ..Spawn::default()
    }
}

fn join_in(
    data: Compound,
    default: GameType,
    forced: Option<GameType>,
) -> Result<Player, InvalidPlayer> {
    let spawn = spawn();
    let rules = JoinRules {
        default_game_mode: default,
        forced_game_mode: forced,
        dimensions: &DIMENSIONS,
        spawn: &spawn,
        random_yaw: 725.0,
    };
    Player::join(Some(data), &rules, |_, [x, y, z]| {
        [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
    })
}

fn join(data: Compound) -> Result<Player, InvalidPlayer> {
    join_in(data, GameType::Survival, None)
}

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut data = Compound::new();
    for (key, value) in entries {
        data.insert(key, value);
    }
    data
}

fn one(key: &str, value: Tag) -> Player {
    join(compound([(key, value)])).unwrap()
}

fn text(value: &str) -> Tag {
    Tag::String(value.into())
}

fn doubles<const N: usize>(values: [f64; N]) -> Tag {
    Tag::List(values.map(Tag::Double).to_vec())
}

fn floats<const N: usize>(values: [f32; N]) -> Tag {
    Tag::List(values.map(Tag::Float).to_vec())
}

#[test]
fn what_is_frozen_is_read_from_the_file() {
    let player = join(compound([("TicksFrozen", Tag::Int(57))])).unwrap();
    assert_eq!(player.ticks_frozen, 57);
    assert_eq!(join(compound([])).unwrap().ticks_frozen, 0);
}

#[test]
fn new_player() {
    let spawn = spawn();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &DIMENSIONS,
        spawn: &spawn,
        random_yaw: 725.0,
    };
    let player = Player::join(None, &rules, |dimension, around| {
        assert_eq!(dimension.as_str(), "minecraft:overworld");
        assert_eq!(around, [8, -60, 8]);
        [8.5, -60.0, 8.5]
    })
    .unwrap();
    let mut abilities = Compound::new();
    for key in ["invulnerable", "flying", "mayfly", "instabuild"] {
        abilities.insert(key, Tag::Byte(0));
    }
    abilities.insert("mayBuild", Tag::Byte(1));
    abilities.insert("flySpeed", Tag::Float(0.05));
    abilities.insert("walkSpeed", Tag::Float(0.1));
    let words = vec![19_088_743, -1_985_229_329, -19_088_744, 1_985_229_328];
    let mut book = Compound::new();
    book.insert("recipes", Tag::List(Vec::new()));
    book.insert("toBeDisplayed", Tag::List(Vec::new()));
    let expected = compound([
        ("Pos", doubles([8.5, -60.0, 8.5])),
        ("Rotation", floats([30.0, 10.0])),
        ("OnGround", Tag::Byte(0)),
        ("Motion", doubles([0.0; 3])),
        ("fall_distance", Tag::Double(0.0)),
        ("current_impulse_context_reset_grace_time", Tag::Int(0)),
        ("PortalCooldown", Tag::Int(0)),
        ("UUID", Tag::IntArray(words)),
        ("Health", Tag::Float(20.0)),
        ("DeathTime", Tag::Short(0)),
        ("Dimension", text("minecraft:overworld")),
        ("playerGameType", Tag::Int(0)),
        ("abilities", Tag::Compound(abilities)),
        ("Fire", Tag::Short(0)),
        ("Air", Tag::Short(300)),
        ("foodLevel", Tag::Int(20)),
        ("foodSaturationLevel", Tag::Float(5.0)),
        ("foodExhaustionLevel", Tag::Float(0.0)),
        ("foodTickTimer", Tag::Int(0)),
        ("XpP", Tag::Float(0.0)),
        ("XpLevel", Tag::Int(0)),
        ("XpTotal", Tag::Int(0)),
        ("XpSeed", Tag::Int(0)),
        ("SelectedItemSlot", Tag::Int(0)),
        ("Score", Tag::Int(0)),
        ("SleepTimer", Tag::Short(0)),
        // Vanilla writes a setting of the book only when it is on.
        ("recipeBook", Tag::Compound(book)),
    ]);
    assert_eq!(player.save(UUID), expected);
}

/// A vanilla player file: everything not managed survives the login.
#[test]
fn unmanaged_data_is_kept_through_the_files() {
    let item = compound([("id", text("minecraft:dirt")), ("Slot", Tag::Byte(8))]);
    let inventory = Tag::List(vec![Tag::Compound(item)]);
    let kept = [
        ("Inventory", inventory.clone()),
        ("EnderItems", inventory.clone()),
        (
            "equipment",
            Tag::Compound(compound([("head", inventory.clone())])),
        ),
        ("XpSeed", Tag::Int(-559_038_737)),
        ("foodExhaustionLevel", Tag::Float(3.25)),
        ("Paper.Origin", doubles([1.0, 2.0, 3.0])),
        ("unknown", Tag::LongArray(vec![1, 2])),
    ];
    let abilities = compound([("extra", Tag::Int(3))]);
    let mut data = compound(kept.clone());
    data.insert("abilities", Tag::Compound(abilities));
    data.insert("Health", Tag::Float(7.5));
    data.insert("DataVersion", Tag::Int(DATA_VERSION));

    let folder = std::env::temp_dir().join(format!("blazerod-player-{}", std::process::id()));
    let world = WorldDir::open(&folder).unwrap();
    world.save_player(UUID, data).unwrap();
    let mut player = join(world.load_player(UUID).unwrap().value.unwrap()).unwrap();
    player.health = 3.0;
    world.save_player(UUID, player.save(UUID)).unwrap();
    let saved = world.load_player(UUID).unwrap().value.unwrap();
    drop(world);
    std::fs::remove_dir_all(folder).unwrap();

    for (key, value) in kept {
        assert_eq!(saved.get(key), Some(&value), "{key}");
    }
    assert_eq!(saved.get("Health"), Some(&Tag::Float(3.0)));
    let Some(Tag::Compound(abilities)) = saved.get("abilities") else {
        panic!("abilities");
    };
    assert_eq!(abilities.get("extra"), Some(&Tag::Int(3)));
}

/// No number in the file comes back to its starting value.
#[test]
fn managed_numbers_are_read_then_written_back() {
    let fields = [
        ("PortalCooldown", Tag::Int(17)),
        ("Health", Tag::Float(7.5)),
        ("foodLevel", Tag::Int(11)),
        ("foodSaturationLevel", Tag::Float(2.5)),
        ("XpP", Tag::Float(0.75)),
        ("XpLevel", Tag::Int(30)),
        ("XpTotal", Tag::Int(1395)),
        ("SelectedItemSlot", Tag::Int(4)),
        ("Score", Tag::Int(42)),
    ];
    let speeds = [
        ("flySpeed", Tag::Float(0.125)),
        ("walkSpeed", Tag::Float(0.25)),
    ];
    let mut data = compound(fields.clone());
    data.insert("abilities", Tag::Compound(compound(speeds.clone())));
    let saved = join(data).unwrap().save(UUID);
    for (key, value) in fields {
        assert_eq!(saved.get(key), Some(&value), "{key}");
    }
    let Some(Tag::Compound(abilities)) = saved.get("abilities") else {
        panic!("abilities");
    };
    for (key, value) in speeds {
        assert_eq!(abilities.get(key), Some(&value), "{key}");
    }
}

#[test]
fn position_and_rotation() {
    let pos = |value| one("Pos", value).position;
    let far = [1.0e12, -1.0e9, -3.5e7];
    assert_eq!(pos(doubles(far)), far);
    let inf = [f64::INFINITY, f64::NEG_INFINITY, 0.0];
    assert_eq!(pos(doubles(inf)), inf);
    assert_eq!(pos(doubles([1.0, 2.0, 3.0, f64::NAN])), [1.0, 2.0, 3.0]);
    assert_eq!(pos(Tag::IntArray(vec![1, 2, 3])), [1.0, 2.0, 3.0]);
    let mixed = vec![Tag::Int(1), text("a"), Tag::Int(2), Tag::Int(3)];
    assert_eq!(pos(Tag::List(mixed)), [1.0, 2.0, 3.0]);
    // Unreadable: search for a spawn point.
    assert_eq!(pos(doubles([1.0, 2.0])), [8.5, -60.0, 8.5]);
    for axis in 0..3 {
        let mut nan = [0.0; 3];
        nan[axis] = f64::NAN;
        let error = join(compound([("Pos", doubles(nan))])).unwrap_err();
        assert_eq!(error, InvalidPlayer::Position);
    }

    let look = |value| {
        let player = one("Rotation", value);
        (player.yaw, player.pitch)
    };
    assert_eq!(look(floats([1000.5, 100.0])), (1000.5, 90.0));
    assert_eq!(look(floats([-721.5, -100.0])), (-721.5, -90.0));
    assert_eq!(look(floats([0.0, 400.0])), (0.0, 40.0));
    assert_eq!(look(floats([0.0, 350.0])), (0.0, 90.0));
    assert_eq!(look(floats([f32::NAN, 5.0])), (5.0, 5.0));
    assert_eq!(look(floats([5.0, f32::INFINITY])), (5.0, 0.0));
    assert_eq!(look(floats([1.0])), (30.0, 10.0));
}

#[test]
fn dimension_and_death() {
    let dimension = |value| one("Dimension", value).dimension.as_str().to_owned();
    assert_eq!(dimension(text("the_nether")), "minecraft:the_nether");
    assert_eq!(dimension(text(":the_end")), "minecraft:the_end");
    for bad in [text("x:y"), text("Bad Id"), Tag::Int(5)] {
        assert_eq!(dimension(bad), "minecraft:overworld");
    }
    // The position of an unknown dimension is kept.
    let data = compound([
        ("Dimension", text("x:y")),
        ("Pos", doubles([1.0, 2.0, 3.0])),
    ]);
    assert_eq!(join(data).unwrap().position, [1.0, 2.0, 3.0]);

    let death = |pos| {
        let data = compound([("dimension", text("the_nether")), ("pos", pos)]);
        let player = one("LastDeathLocation", Tag::Compound(data));
        player
            .last_death
            .map(|d| (d.position.x, d.position.y, d.position.z))
    };
    assert_eq!(death(Tag::IntArray(vec![1, 2, 3, 4])), Some((1, 2, 3)));
    assert_eq!(death(doubles([1.7, -2.7, 3.0])), Some((1, -2, 3)));
    assert_eq!(
        death(Tag::LongArray(vec![4_294_967_301, 2, 3])),
        Some((5, 2, 3))
    );
    let mixed = vec![Tag::Int(1), text("a"), Tag::Int(2), Tag::Int(3)];
    assert_eq!(death(Tag::List(mixed)), None);
    assert_eq!(death(Tag::IntArray(vec![1, 2])), None);
    // Without a value, the optional fields disappear from the file.
    let data = compound([
        ("LastDeathLocation", Tag::Int(1)),
        ("previousPlayerGameType", text("x")),
    ]);
    let saved = join(data).unwrap().save(UUID);
    assert_eq!(saved.get("LastDeathLocation"), None);
    assert_eq!(saved.get("previousPlayerGameType"), None);
}

/// `ServerPlayer.RespawnConfig.CODEC`.
#[test]
fn the_respawn_point_of_a_file_is_read_and_written_back() {
    let entry = |yaw: f32, forced| {
        let mut data = compound([
            ("dimension", text("minecraft:overworld")),
            ("pos", Tag::IntArray(vec![1, -60, 2])),
            ("yaw", Tag::Float(yaw)),
            ("pitch", Tag::Float(10.0)),
        ]);
        if forced {
            data.insert("forced", Tag::Byte(1));
        }
        Tag::Compound(data)
    };
    for forced in [false, true] {
        let mut player = one("respawn", entry(90.0, forced));
        let point = player.respawn.clone().unwrap();
        assert_eq!(
            (point.position.y, point.yaw, point.forced),
            (-60, 90.0, forced)
        );
        assert_eq!(player.save(UUID).get("respawn"), Some(&entry(90.0, forced)));
        player.respawn = None;
        assert_eq!(player.save(UUID).get("respawn"), None);
    }
    // Refused by the codec, and gone from the file as written.
    let player = one("respawn", entry(181.0, false));
    assert_eq!(player.respawn, None);
    assert_eq!(player.save(UUID).get("respawn"), None);
}

#[test]
fn numbers_convert_as_vanilla() {
    let food = |value| one("foodLevel", value).food;
    assert_eq!(food(Tag::Float(-1.7)), -2);
    assert_eq!(food(Tag::Long(4_294_967_297)), 1);
    assert_eq!(food(text("x")), 20);
    let ground = |value| one("OnGround", value).on_ground;
    assert!(!ground(Tag::Double(0.5)));
    assert!(!ground(Tag::Int(256)));
    assert!(ground(Tag::Double(-0.5)));
    assert!(ground(Tag::Float(300.0)));
    let slot = |value| join(compound([("SelectedItemSlot", value)])).map(|p| p.selected_slot);
    assert_eq!(slot(Tag::Float(1.7)), Ok(1));
    assert_eq!(slot(Tag::Int(8)), Ok(8));
    for bad in [Tag::Int(9), Tag::Int(-1), Tag::Double(-0.5)] {
        assert_eq!(slot(bad), Err(InvalidPlayer::SelectedSlot));
    }
}

#[test]
fn game_modes() {
    use GameType::{Adventure, Creative, Spectator, Survival};
    let mode = |value| one("playerGameType", value).game_mode;
    // Codecs truncate toward zero, and an out-of-bounds number means survival.
    assert_eq!(mode(Tag::Float(1.7)), Creative);
    assert_eq!(mode(Tag::Float(-1.7)), Survival);
    assert_eq!(mode(Tag::Int(7)), Survival);
    let data = |mode| {
        compound([
            ("playerGameType", mode),
            ("previousPlayerGameType", Tag::Int(3)),
        ])
    };
    let player = join_in(data(Tag::Int(2)), Creative, None).unwrap();
    assert_eq!(
        (player.game_mode, player.previous_game_mode),
        (Adventure, Some(Spectator))
    );
    let player = join_in(data(text("x")), Creative, None).unwrap();
    assert_eq!(player.game_mode, Creative);
    let player = join_in(data(Tag::Int(2)), Survival, Some(Spectator)).unwrap();
    assert_eq!(
        (player.game_mode, player.previous_game_mode),
        (Spectator, Some(Spectator))
    );
}

#[test]
fn abilities_follow_the_game_mode() {
    let saved = compound([
        ("invulnerable", Tag::Int(256)),
        ("flying", Tag::Byte(1)),
        ("mayfly", Tag::Byte(1)),
        ("instabuild", Tag::Byte(1)),
        ("mayBuild", Tag::Byte(0)),
        ("flySpeed", Tag::Float(0.2)),
        ("walkSpeed", text("x")),
    ]);
    let after = |mode: GameType| {
        let data = compound([
            ("playerGameType", Tag::Int(mode as i32)),
            ("abilities", Tag::Compound(saved.clone())),
        ]);
        let a = join(data).unwrap().abilities;
        assert_eq!((a.flying_speed, a.walking_speed), (0.2, 0.1));
        [
            a.invulnerable,
            a.flying,
            a.may_fly,
            a.instabuild,
            a.may_build,
        ]
    };
    assert_eq!(
        after(GameType::Survival),
        [false, false, false, false, true]
    );
    assert_eq!(after(GameType::Creative), [true, true, true, true, true]);
    assert_eq!(after(GameType::Adventure), [false; 5]);
    assert_eq!(after(GameType::Spectator), [true, true, true, false, false]);
    // Without an `abilities` field, the flight of the constructor's mode stays in creative.
    let data = compound([("playerGameType", Tag::Int(1))]);
    assert!(
        join_in(data.clone(), GameType::Spectator, None)
            .unwrap()
            .abilities
            .flying
    );
    assert!(!join(data).unwrap().abilities.flying);
}

fn attribute_modifiers(modifiers: Vec<(&str, f64, &str)>) -> Tag {
    let modifiers = modifiers.into_iter().map(|(id, amount, operation)| {
        Tag::Compound(compound([
            ("id", text(id)),
            ("amount", Tag::Double(amount)),
            ("operation", text(operation)),
        ]))
    });
    Tag::List(modifiers.collect())
}

fn attribute(base: f64, modifiers: Vec<(&str, f64, &str)>) -> Tag {
    Tag::Compound(compound([
        ("id", text("max_health")),
        ("base", Tag::Double(base)),
        ("modifiers", attribute_modifiers(modifiers)),
    ]))
}

#[test]
fn health_is_bounded_by_the_saved_maximum() {
    let health = |attributes: Vec<Tag>, value| {
        let data = compound([("attributes", Tag::List(attributes)), ("Health", value)]);
        join(data).unwrap().health
    };
    let high = || Tag::Float(2000.0);
    assert_eq!(health(vec![], high()), 20.0);
    assert_eq!(health(vec![], Tag::Float(-0.0)).to_bits(), 0);
    assert!(health(vec![], Tag::Float(f32::NAN)).is_nan());
    assert_eq!(health(vec![attribute(5000.0, vec![])], high()), 1024.0);
    assert_eq!(health(vec![attribute(-3.0, vec![])], high()), 1.0);
    let all = vec![
        ("a", 4.0, "add_value"),
        ("b", 0.5, "add_multiplied_base"),
        ("c", 0.25, "add_multiplied_base"),
        ("d", 0.5, "add_multiplied_total"),
        ("e", -0.1, "add_multiplied_total"),
    ];
    assert_eq!(health(vec![attribute(20.0, all)], high()), 56.7);
    let repeated = vec![("a", 4.0, "add_value"), ("a", 6.0, "add_value")];
    assert_eq!(health(vec![attribute(20.0, repeated)], high()), 26.0);
    let twice = vec![attribute(30.0, vec![]), attribute(35.0, vec![])];
    assert_eq!(health(twice, high()), 35.0);
    // Without `base`, the value is zero, not the default one.
    let added = Tag::Compound(compound([
        ("id", text("max_health")),
        (
            "modifiers",
            attribute_modifiers(vec![("a", 5.0, "add_value")]),
        ),
    ]));
    assert_eq!(health(vec![added], high()), 5.0);
    let data = compound([("attributes", Tag::List(vec![attribute(30.0, vec![])]))]);
    assert_eq!(join(data).unwrap().health, 30.0);
}

#[test]
fn spawn_info_of_a_flat_world() {
    let death = compound([
        ("dimension", text("the_nether")),
        ("pos", Tag::IntArray(vec![-5, 70, 9])),
    ]);
    let data = compound([
        ("playerGameType", Tag::Int(1)),
        ("previousPlayerGameType", Tag::Int(2)),
        ("PortalCooldown", Tag::Int(12)),
        ("LastDeathLocation", Tag::Compound(death)),
    ]);
    let info = join(data).unwrap().spawn_info(3, None);
    assert_eq!(info.dimension_type, VarInt(3));
    assert_eq!(info.dimension.as_str(), "minecraft:overworld");
    assert_eq!(info.game_type, clientbound::GameType::Creative);
    assert_eq!(
        info.previous_game_type.0,
        Some(clientbound::GameType::Adventure)
    );
    assert!(info.is_flat);
    assert_eq!(info.sea_level, VarInt(-63));
    assert_eq!(info.portal_cooldown, VarInt(12));
    let death = info.last_death_location.unwrap();
    assert_eq!(death.dimension.as_str(), "minecraft:the_nether");
    assert_eq!(death.position, BlockPos { x: -5, y: 70, z: 9 });
}

/// Velocity and fall are read then rewritten; the mount is only in the file.
#[test]
fn motion_and_fall_are_written_as_they_are() {
    let data = compound([
        ("Pos", doubles([1.0, 2.0, 3.0])),
        ("Motion", doubles([0.0, -3.0, 0.0])),
        ("fall_distance", Tag::Double(50.0)),
        (
            "RootVehicle",
            Tag::Compound(compound([("Attach", Tag::Int(1))])),
        ),
    ]);
    let mut player = join(data.clone()).unwrap();
    let still = player.save(UUID);
    assert_eq!(still.get("Motion"), data.get("Motion"));
    assert_eq!(still.get("fall_distance"), data.get("fall_distance"));
    player.motion = [0.0; 3];
    player.fall_distance = 0.0;
    let moved = player.save(UUID);
    let none = Tag::List(vec![Tag::Double(0.0); 3]);
    assert_eq!(
        (moved.get("Motion"), moved.get("fall_distance")),
        (Some(&none), Some(&Tag::Double(0.0)))
    );
    assert_eq!(moved.get("RootVehicle"), data.get("RootVehicle"));
}

/// STO-0037: an invalid field is reported, takes its default value, and the others are still read.
#[test]
fn an_invalid_field_is_reported_and_the_rest_is_read() {
    // What we write for a player has nothing to report.
    let mut good = join(Compound::new()).unwrap();
    good.food = 7;
    good.score = 9;
    good.position = [1.0, 2.0, 3.0];
    let good = good.save(UUID);
    assert_eq!(invalid::fields(&good), [""; 0]);

    let mut bad = good.clone();
    let wrong = [
        "Health",
        "Rotation",
        "abilities",
        "Dimension",
        "playerGameType",
    ];
    for key in wrong {
        bad.insert(key, Tag::List(vec![text("x")]));
    }
    bad.insert("Motion", doubles([1.0, 2.0]));
    bad.insert("XpLevel", text("x"));
    assert_eq!(
        invalid::fields(&bad),
        [
            "Motion",
            "Rotation",
            "Dimension",
            "playerGameType",
            "abilities",
            "Health",
            "XpLevel"
        ]
    );
    let player = join(bad).unwrap();
    assert_eq!((player.food, player.score), (7, 9));
    assert_eq!(player.position, [1.0, 2.0, 3.0]);
    assert_eq!((player.health, player.xp_level), (20.0, 0));
    assert_eq!(player.motion, [0.0; 3]);
    assert_eq!(player.dimension.as_str(), "minecraft:overworld");
}

#[test]
fn a_velocity_of_the_file_which_is_not_finite_is_not_taken() {
    let data = compound([("Motion", doubles([1.0, f64::NAN, 1.0]))]);
    assert_eq!(join(data).unwrap().motion, [0.0; 3]);
    // Too fast an axis is zeroed, the others stay.
    let data = compound([("Motion", doubles([f64::INFINITY, 0.5, 11.0]))]);
    assert_eq!(join(data).unwrap().motion, [0.0, 0.5, 0.0]);
}

#[test]
fn what_spares_and_softens_a_fall_is_read_from_the_file() {
    let named = |name: &str, base| {
        let id = ("id", text(name));
        Tag::Compound(compound([id, ("base", Tag::Double(base))]))
    };
    let data = compound([
        (
            "attributes",
            Tag::List(vec![
                named("safe_fall_distance", 7.0),
                named("fall_damage_multiplier", 200.0),
            ]),
        ),
        ("Invulnerable", Tag::Byte(1)),
    ]);
    let player = join(data).unwrap();
    assert_eq!(player.safe_fall_distance, 7.0);
    // Bounded like every attribute.
    assert_eq!(player.fall_damage_multiplier, 100.0);
    assert!(player.invulnerable);
    let player = join(Compound::new()).unwrap();
    assert_eq!(player.safe_fall_distance, 3.0);
    assert_eq!(player.fall_damage_multiplier, 1.0);
    assert!(!player.invulnerable);
}

/// `giveExperiencePoints` and `getXpNeededForNextLevel`.
#[test]
fn points_of_experience_raise_the_levels() {
    let gained = |level: i32, points| {
        let mut player = one("XpLevel", Tag::Int(level));
        player.give_experience(points);
        (player.xp_level, player.xp_progress, player.xp_total)
    };
    assert_eq!(gained(0, 7), (1, 0.0, 7));
    // In `float`, as vanilla counts: 8 / 7 - 1, times 7, over 9.
    assert_eq!(gained(0, 8), (1, (8.0 / 7.0 - 1.0) * 7.0 / 9.0, 8));
    let (level, progress, _) = gained(0, 17);
    assert!(level == 2 && (progress - 1.0 / 11.0).abs() < 1e-5);
    assert_eq!(gained(15, 37), (16, 0.0, 37));
    assert_eq!(gained(31, 121), (32, 0.0, 121));
    // A file may say anything.
    let mut player = one("XpP", Tag::Float(f32::INFINITY));
    player.give_experience(i32::MAX);
    assert!((0.0..1.0).contains(&player.xp_progress), "{player:?}");
    gained(i32::MIN, 10);
    gained(i32::MAX, i32::MAX);
}

#[test]
fn effects_are_read_written_back_and_die_with_the_player() {
    let speed = compound([("id", text("minecraft:speed")), ("duration", Tag::Int(40))]);
    let unknown = compound([("id", text("minecraft:none"))]);
    let list = Tag::List(vec![Tag::Compound(speed), Tag::Compound(unknown)]);
    let mut player = one("active_effects", list);
    let held = player.effects.get(MobEffect::SPEED);
    assert_eq!(held, Some(&Instance::new(40, 0)));
    player.effects.tick();
    let saved = player.save(7);
    let again = join(saved).expect("the file written");
    let held = again.effects.get(MobEffect::SPEED);
    assert_eq!(held, Some(&Instance::new(39, 0)));

    // Without any, nothing of what was read is left in the file.
    player.effects.remove(MobEffect::SPEED);
    assert_eq!(player.save(7).get("active_effects"), None);

    let mut dead = again;
    dead.reborn();
    assert!(dead.effects.is_empty());
    assert_eq!(dead.save(7).get("active_effects"), None);
}

#[test]
fn a_worn_modifier_goes_by_its_attribute_and_its_identifier() {
    let mut player = join(compound([])).unwrap();
    let damage = "minecraft:attack_damage";
    let speed = "minecraft:attack_speed";
    let worn = |name, id| equipped::Modifier {
        attribute: blazerod_data::Attribute::from_name(name).unwrap(),
        id: Identifier::parse(id).unwrap(),
        operation: 0,
        amount: 1.0,
    };
    player.equipped.modifiers = vec![worn(damage, "a"), worn(damage, "b"), worn(speed, "a")];
    player.drop_worn_modifier(damage, &Identifier::parse("a").unwrap());
    let left = vec![worn(damage, "b"), worn(speed, "a")];
    assert_eq!(player.equipped.modifiers, left);
}

#[test]
fn the_scale_of_the_file_is_the_size_of_the_player_who_joins() {
    let scale = compound([("id", text("scale")), ("base", Tag::Double(0.5))]);
    let list = Tag::List(vec![Tag::Compound(scale)]);
    assert_eq!(join(compound([("attributes", list)])).unwrap().scale, 0.5);
}

/// `enteredNetherPosition`: absent once it says nothing.
#[test]
fn where_the_overworld_was_left_is_read_from_the_file_and_written_back() {
    let entry = Tag::List([1.5, -60.0, 2.5].map(Tag::Double).to_vec());
    let mut player = one("entered_nether_pos", entry.clone());
    assert_eq!(player.entered_nether, Some([1.5, -60.0, 2.5]));
    assert_eq!(player.save(UUID).get("entered_nether_pos"), Some(&entry));
    player.entered_nether = None;
    assert_eq!(player.save(UUID).get("entered_nether_pos"), None);
}
