use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::collision::Bounds;
use crate::game::movement::tests::{FLOOR, advance, arrive, world};
use crate::game::place::tests::{block_at, builder, click};
use crate::game::{Game, Input, Out, posture};
use crate::mob::Mob;
use blazerod_data::Block;
use blazerod_protocol::play::entity::Pose;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// The `attribute` line, and the only thing it must say.
fn check(game: &mut Game, line: &str, key: &str, args: &[&str]) {
    let told = run(game, &format!("attribute {line}"));
    assert_eq!(told, said(key, args), "{line}");
}

fn with_cow() -> (Game, i32, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "summon cow 3 -60 3");
    let cow = game.mobs().iter().next().expect("a cow").id;
    game.tick();
    game.take_out(id);
    (game, id, cow)
}

/// The attributes packets about `entity` sent to `id`, as text.
fn updates(game: &mut Game, id: i32, entity: i32) -> Vec<String> {
    let outs = game.take_out(id);
    let packets = outs.iter().filter_map(|out| match out {
        Out::Packet(bytes) => Packet::decode(bytes).ok(),
        _ => None,
    });
    let updates = packets.filter_map(|packet| match packet {
        Packet::UpdateAttributes(update) if update.entity_id.0 == entity => {
            Some(format!("{update:?}"))
        }
        _ => None,
    });
    updates.collect()
}

const HEALTH: &str = "Max Health";

#[test]
fn the_base_of_a_player_is_read_written_and_reset() {
    let (mut game, id, _) = with_cow();
    let get = "commands.attribute.value.get.success";
    let base = "commands.attribute.base_value.get.success";
    check(&mut game, "p1 max_health get", get, &[HEALTH, "p1", "20.0"]);
    let set = "commands.attribute.base_value.set.success";
    check(
        &mut game,
        "p1 max_health base set 10",
        set,
        &[HEALTH, "p1", "10.0"],
    );
    let player = &game.players[&id].player;
    assert_eq!((player.max_health, player.health), (10.0, 10.0));
    check(
        &mut game,
        "p1 max_health base get 2",
        base,
        &[HEALTH, "p1", "10.0"],
    );
    game.tick();
    assert_eq!(updates(&mut game, id, id).len(), 1);
    let reset = "commands.attribute.base_value.reset.success";
    check(
        &mut game,
        "p1 max_health base reset",
        reset,
        &[HEALTH, "p1", "20.0"],
    );
    assert_eq!(game.players[&id].player.max_health, 20.0);
}

#[test]
fn modifiers_are_added_once_read_and_removed() {
    let (mut game, id, _) = with_cow();
    let added = "commands.attribute.modifier.add.success";
    let named = &["test:a", HEALTH, "p1"];
    check(
        &mut game,
        "p1 max_health modifier add test:a 4 add_value",
        added,
        named,
    );
    check(
        &mut game,
        "p1 max_health modifier add test:a 1 add_value",
        "commands.attribute.failed.modifier_already_present",
        named,
    );
    let base = "add test:b 0.5 add_multiplied_base";
    run(
        &mut game,
        &format!("attribute p1 max_health modifier {base}"),
    );
    let total = "add test:c 1 add_multiplied_total";
    run(
        &mut game,
        &format!("attribute p1 max_health modifier {total}"),
    );
    // (20 + 4) and half of that, then doubled.
    assert_eq!(game.players[&id].player.max_health, 72.0);
    check(
        &mut game,
        "p1 max_health modifier value get test:b",
        "commands.attribute.modifier.value.get.success",
        &["test:b", HEALTH, "p1", "0.5"],
    );
    check(
        &mut game,
        "p1 max_health modifier remove test:c",
        "commands.attribute.modifier.remove.success",
        named
            .map(|a| if a == "test:a" { "test:c" } else { a })
            .as_slice(),
    );
    assert_eq!(game.players[&id].player.max_health, 36.0);
    let none = &[HEALTH, "p1", "test:c"];
    let missing = "commands.attribute.failed.no_modifier";
    check(
        &mut game,
        "p1 max_health modifier remove test:c",
        missing,
        none,
    );
    check(
        &mut game,
        "p1 max_health modifier value get test:c",
        missing,
        none,
    );
}

#[test]
fn what_has_no_attributes_or_not_that_one_is_refused() {
    let (mut game, _, _) = with_cow();
    let no = "commands.attribute.failed.no_attribute";
    check(
        &mut game,
        "p1 follow_range get",
        no,
        &["p1", "Mob Follow Range"],
    );
    let cow = "@e[type=cow,limit=1]";
    for line in ["get", "base set 1", "base reset"] {
        let line = format!("{cow} attack_damage {line}");
        check(&mut game, &line, no, &["Cow", "Attack Damage"]);
    }
    for line in ["luck get", "waypoint_receive_range get"] {
        let told = run(&mut game, &format!("attribute {cow} {line}"));
        assert!(told[0].contains("has no attribute"), "{told:?}");
    }
    // No maximum health goes under 1.
    run(&mut game, &format!("attribute {cow} max_health base set 0"));
    let health = "commands.attribute.value.get.success";
    let line = format!("{cow} max_health get");
    check(&mut game, &line, health, &[HEALTH, "Cow", "1.0"]);
    run(&mut game, "summon item 1 -60 1 {Item:{id:'stone',count:1}}");
    let item = "@e[type=item,limit=1] max_health get";
    let not = "commands.attribute.failed.entity";
    check(&mut game, item, not, &["Stone"]);
    check(
        &mut game,
        "nobody max_health get",
        "argument.entity.notfound.entity",
        &[],
    );
}

#[test]
fn a_creature_is_changed_and_those_who_see_it_are_told() {
    let (mut game, id, cow) = with_cow();
    let get = "commands.attribute.value.get.success";
    let one = "@e[type=cow,limit=1]";
    for (name, shown, value) in [
        ("max_health", HEALTH, "10.0"),
        ("tempt_range", "Mob Tempt Range", "10.0"),
    ] {
        let line = format!("{one} {name} get");
        check(&mut game, &line, get, &[shown, "Cow", value]);
    }
    // Its value has the bonus drawn when it came: the base is the plain one.
    check(
        &mut game,
        &format!("{one} follow_range base get"),
        "commands.attribute.base_value.get.success",
        &["Mob Follow Range", "Cow", "16.0"],
    );
    run(&mut game, &format!("attribute {one} max_health base set 4"));
    assert_eq!(game.mobs().get(cow).unwrap().health, 4.0);
    assert_eq!(updates(&mut game, id, cow).len(), 1);
    run(
        &mut game,
        &format!("attribute {one} movement_speed base set 0.5"),
    );
    assert_eq!(game.mobs().get(cow).unwrap().movement_speed(), 0.5);
    run(
        &mut game,
        &format!("attribute {one} movement_speed base reset"),
    );
    let speed = game.mobs().get(cow).unwrap().movement_speed();
    assert_eq!(speed, f64::from(0.2_f32));
}

#[test]
fn level_2_is_needed_and_the_other_operators_are_not_told() {
    let (mut game, id, _) = with_cow();
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    let line = || Input::ChatCommand("attribute p1 max_health base set 5".to_owned());
    game.input(id, line()).unwrap();
    game.tick();
    assert_eq!(game.players[&id].player.max_health, 20.0);
    game.set_command_rules(crate::game::commands::CommandRules {
        operators: [(1, 2), (2, 2)].into_iter().collect(),
        ..Default::default()
    });
    game.take_out(other);
    game.input(id, line()).unwrap();
    game.tick();
    assert_eq!(game.players[&id].player.max_health, 5.0);
    let outs = game.take_out(other);
    let chats = outs.iter().filter(|out| match out {
        Out::Packet(bytes) => matches!(Packet::decode(bytes), Ok(Packet::SystemChat(_))),
        _ => false,
    });
    assert_eq!(chats.count(), 0);
}

#[test]
fn a_modifier_which_equipment_gives_is_removed_too() {
    let (mut game, id, _) = with_cow();
    let item = blazerod_data::Item::from_name("minecraft:diamond_sword").unwrap();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let slot = usize::from(player.selected_slot);
    let stack = crate::crafting::stack(item, 1, None);
    player.inventory_mut().slots[slot] = crate::inventory::Slot::Stack(stack);
    game.players.get_mut(&id).unwrap().refresh_equipment();
    let armed = run(&mut game, "attribute p1 attack_damage get");
    let removed = "commands.attribute.modifier.remove.success";
    let sword = "minecraft:base_attack_damage";
    check(
        &mut game,
        &format!("p1 attack_damage modifier remove {sword}"),
        removed,
        &[sword, "Attack Damage", "p1"],
    );
    game.tick();
    let bare = run(&mut game, "attribute p1 attack_damage get");
    assert_ne!(armed, bare);
    check(
        &mut game,
        &format!("p1 attack_damage modifier value get {sword}"),
        "commands.attribute.failed.no_modifier",
        &["Attack Damage", "p1", sword],
    );
}

#[test]
fn the_scale_of_a_player_changes_their_box_and_their_eyes() {
    let (mut game, id, _) = with_cow();
    let sizes = |game: &Game| {
        let playing = &game.players[&id];
        let Bounds { min, max } = playing.bounds();
        let eye = playing.size().eye;
        ([max[0] - min[0], max[1] - min[1]], eye)
    };
    let as_made = sizes(&game);
    assert_eq!(as_made.1, 1.62);
    run(&mut game, "attribute p1 scale base set 0.5");
    let (half, eye) = sizes(&game);
    assert_eq!(eye, 0.81);
    for axis in [0, 1] {
        assert!(
            (half[axis] - as_made.0[axis] / 2.0).abs() < 1.0e-6,
            "{half:?}"
        );
    }
    run(&mut game, "attribute p1 scale base reset");
    assert_eq!(sizes(&game), as_made);
    // A sleeper keeps theirs.
    run(&mut game, "attribute p1 scale base set 4");
    let asleep = posture::size(Pose::Sleeping, 4.0);
    assert_eq!((asleep.width, asleep.height, asleep.eye), (0.2, 0.2, 0.2));
}

#[test]
fn a_small_player_stays_under_a_block_and_keeps_their_size_when_they_respawn() {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "attribute p1 scale base set 0.5");
    run(&mut game, "kill p1");
    game.tick();
    game.input(id, Input::ClientCommand(0)).unwrap();
    game.tick();
    assert_eq!(game.players[&id].player.scale, 0.5);
}

#[test]
fn the_scale_of_a_creature_changes_its_box_and_its_eyes_and_stays_in_its_file() {
    let (mut game, _, cow) = with_cow();
    let size = |game: &Game| {
        let mob = game.mobs().get(cow).expect("the cow");
        let Bounds { min, max } = mob.bounds();
        (max[1] - min[1], max[0] - min[0], mob.eye_height())
    };
    let (height, width, eye) = size(&game);
    run(&mut game, "attribute @e[type=cow,limit=1] scale base set 2");
    let big = size(&game);
    assert!((big.0 - 2.0 * height).abs() < 1.0e-6 && (big.1 - 2.0 * width).abs() < 1.0e-6);
    assert_eq!(big.2, 2.0 * eye);
    let saved = game.mobs().get(cow).unwrap().save();
    let loaded = Mob::load(99, &saved, 99).expect("a cow");
    let Bounds { min, max } = loaded.bounds();
    assert!((max[1] - min[1] - big.0).abs() < 1.0e-6);
}

/// Where the player `p1` stands.
fn feet(game: &Game, id: i32) -> [i32; 3] {
    game.players[&id].player.position.map(|c| c.floor() as i32)
}

#[test]
fn a_small_player_stands_where_a_block_is_at_head_height() {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "attribute p1 scale base set 0.5");
    let [x, y, z] = feet(&game, id);
    run(&mut game, &format!("setblock {x} {} {z} stone", y + 1));
    game.tick();
    game.tick();
    assert_eq!(game.players[&id].body.pose, Pose::Standing);
    run(&mut game, "attribute p1 scale base reset");
    game.tick();
    game.tick();
    assert_ne!(game.players[&id].body.pose, Pose::Standing);
}

#[test]
fn the_eyes_of_a_large_player_are_in_the_water_which_is_that_high() {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "attribute p1 scale base set 4");
    let [x, y, z] = feet(&game, id);
    run(&mut game, &format!("setblock {x} {} {z} water", y + 6));
    let air = game.players[&id].player.air;
    game.tick();
    assert!(game.players[&id].player.air < air);
}

#[test]
fn a_large_player_picks_up_from_further() {
    for (scale, taken) in [("1", false), ("4", true)] {
        let (mut game, id) = world(GameType::Survival, &[]);
        run(&mut game, &format!("attribute p1 scale base set {scale}"));
        let [x, y, z] = game.players[&id].player.position;
        let line = format!("summon item {} {y} {z}", x + 2.0);
        run(
            &mut game,
            &format!("{line} {{Item:{{id:'stone',count:1}}}}"),
        );
        for _ in 0..3 {
            game.tick();
        }
        assert_eq!(game.items().iter().next().is_none(), taken, "{scale}");
    }
}

#[test]
fn a_small_player_slides_down_honey_from_closer() {
    for (scale, slides) in [("1", false), ("0.5", true)] {
        let (mut game, id) = world(GameType::Survival, &[]);
        run(&mut game, &format!("attribute p1 scale base set {scale}"));
        let playing = game.players.get_mut(&id).unwrap();
        let [x, y, z] = feet_of(playing.player.position);
        playing.player.position = [f64::from(x) + 1.15, f64::from(y), f64::from(z) + 0.5];
        playing.player.on_ground = false;
        playing.body.velocity = [0.0, -1.0, 0.0];
        assert_eq!(playing.slides_down([x, y, z]), slides, "{scale}");
    }
}

fn feet_of(position: [f64; 3]) -> [i32; 3] {
    position.map(|c| c.floor() as i32)
}

#[test]
fn a_creature_which_grows_beside_a_wall_is_moved_out_of_it() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let y = FLOOR as i32;
    for (dy, dz) in (0..5).flat_map(|dy| (-3..4).map(move |dz| (dy, dz))) {
        run(&mut game, &format!("setblock 4 {} {dz} stone", y + dy));
    }
    run(&mut game, &format!("summon cow 3.5 {y} 0.5 {{NoAI:1b}}"));
    let cow = game.mobs().iter().next().unwrap().id;
    advance(&mut game, &[]);
    run(
        &mut game,
        "attribute @e[type=cow,limit=1] scale base set 2.5",
    );
    for _ in 0..200 {
        advance(&mut game, &[]);
    }
    let mob = game.mobs().get(cow).unwrap();
    // Half of 2.25 from the wall, on the same floor, unhurt.
    assert_eq!(mob.body.position, [2.875, FLOOR, 0.5]);
    assert_eq!(mob.health, 10.0);
}

#[test]
fn a_blow_and_a_block_meet_a_large_player_where_a_small_one_is_not() {
    for scale in ["1", "2"] {
        let large = scale == "2";
        // Seven blocks under, two to the east: only the head of a large one is in reach.
        let (mut game, id) = world(GameType::Survival, &[]);
        let other = arrive(&mut game, GameType::Survival, 2);
        for _ in 0..30 {
            advance(&mut game, &[]);
        }
        run(&mut game, &format!("attribute p2 scale base set {scale}"));
        let them = game.players.get_mut(&other).unwrap();
        them.player.position = [2.5, FLOOR - 7.0, 0.5];
        game.input(id, Input::Attack(other)).unwrap();
        assert_eq!(game.players[&other].player.health < 20.0, large, "{scale}");

        // Feet two and a half under the cell: only a large one reaches up into it.
        let (mut game, id) = builder(GameType::Creative, "minecraft:stone", &[]);
        let other = arrive(&mut game, GameType::Survival, 2);
        advance(&mut game, &[]);
        run(&mut game, &format!("attribute p2 scale base set {scale}"));
        let them = game.players.get_mut(&other).unwrap();
        them.player.position = [2.5, FLOOR - 2.5, 0.5];
        click(&mut game, id, [2, FLOOR as i32 - 1, 0], false);
        let placed = block_at(&game, [2, FLOOR as i32, 0]) == Block::STONE;
        assert_eq!(placed, !large, "{scale}");
    }
}

/// A wall east of x 4, from the floor up, and a cow without a mind summoned by `summon`.
fn cow_by_a_wall(summon: &str) -> (Game, i32) {
    let (mut game, _) = world(GameType::Creative, &[]);
    let y = FLOOR as i32;
    for (dy, dz) in (0..5).flat_map(|dy| (-3..4).map(move |dz| (dy, dz))) {
        run(&mut game, &format!("setblock 4 {} {dz} stone", y + dy));
    }
    run(&mut game, &format!("summon cow {summon}"));
    let cow = game.mobs().iter().next().unwrap().id;
    advance(&mut game, &[]);
    (game, cow)
}

fn settle(game: &mut Game) {
    for _ in 0..20 {
        advance(game, &[]);
    }
}

#[test]
fn a_calf_which_grows_up_beside_a_wall_is_moved_out_of_it() {
    let (mut game, cow) = cow_by_a_wall(&format!("3.75 {FLOOR} 0.5 {{NoAI:1b,Age:-10}}"));
    settle(&mut game);
    let mob = game.mobs().get(cow).unwrap();
    assert!(!mob.baby());
    let [x, y, _] = mob.body.position;
    assert!((x - 3.55).abs() < 1e-5 && y == FLOOR, "{x} {y}");
}

#[test]
fn under_a_low_ceiling_a_creature_which_grows_is_only_moved_aside() {
    let (mut game, cow) = cow_by_a_wall(&format!("3.5 {FLOOR} 0.5 {{NoAI:1b}}"));
    for (x, z) in (0..4).flat_map(|x| (-3..4).map(move |z| (x, z))) {
        run(
            &mut game,
            &format!("setblock {x} {} {z} stone", FLOOR as i32 + 2),
        );
    }
    run(
        &mut game,
        "attribute @e[type=cow,limit=1] scale base set 2.5",
    );
    advance(&mut game, &[]);
    let [x, y, _] = game.mobs().get(cow).unwrap().body.position;
    assert!(
        (x - 2.875).abs() < 1e-5 && (y - FLOOR).abs() < 1e-5,
        "{x} {y}"
    );
}

#[test]
fn what_is_read_so_large_or_grows_past_four_blocks_stays_where_it_is() {
    let scaled = "attributes:[{id:\"minecraft:scale\",base:2.5d}]";
    let (mut game, cow) = cow_by_a_wall(&format!("3.5 {FLOOR} 0.5 {{NoAI:1b,{scaled}}}"));
    settle(&mut game);
    assert_eq!(game.mobs().get(cow).unwrap().body.position[0], 3.5);
    // 4.5 wide, then 3 high and less wide: neither is moved.
    for scale in ["5", "1"] {
        let (mut game, cow) = cow_by_a_wall(&format!("3.5 {FLOOR} 0.5 {{NoAI:1b}}"));
        run(
            &mut game,
            &format!("attribute @e[type=cow,limit=1] scale base set {scale}"),
        );
        advance(&mut game, &[]);
        assert_eq!(
            game.mobs().get(cow).unwrap().body.position[0],
            3.5,
            "{scale}"
        );
    }
}

#[test]
fn a_baby_zombie_is_its_own_size_times_the_scale() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let scaled = "attributes:[{id:\"minecraft:scale\",base:2.0d}]";
    run(&mut game, "summon zombie 3 -60 3 {IsBaby:1b}");
    run(
        &mut game,
        &format!("summon zombie 9 -60 9 {{IsBaby:1b,{scaled}}}"),
    );
    let mut sizes: Vec<([f64; 2], f64)> = game
        .mobs()
        .iter()
        .map(|mob| {
            let bounds = mob.bounds();
            let size = [0, 1].map(|a| bounds.max[a] - bounds.min[a]);
            (size, mob.eye_height())
        })
        .collect();
    sizes.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
    let [(small, eyes), (large, high)] = sizes[..] else {
        panic!("{sizes:?}");
    };
    assert!(
        (large[0] - 2.0 * small[0]).abs() < 1e-6,
        "{small:?} {large:?}"
    );
    assert!(
        (large[1] - 2.0 * small[1]).abs() < 1e-6,
        "{small:?} {large:?}"
    );
    assert!((high - 2.0 * eyes).abs() < 1e-6, "{eyes} {high}");
    // Smaller than a grown one, which is 1.95 high.
    assert!(small[1] < 1.5, "{small:?}");
}

#[test]
fn a_creature_scaled_twice_before_its_tick_is_given_room_for_both() {
    let (mut game, cow) = cow_by_a_wall(&format!("3.5 {FLOOR} 0.5 {{NoAI:1b}}"));
    for scale in ["2", "2.5"] {
        run(
            &mut game,
            &format!("attribute @e[type=cow,limit=1] scale base set {scale}"),
        );
    }
    advance(&mut game, &[]);
    let [x, ..] = game.mobs().get(cow).unwrap().body.position;
    assert!((x - 2.875).abs() < 1e-5, "{x}");
}
