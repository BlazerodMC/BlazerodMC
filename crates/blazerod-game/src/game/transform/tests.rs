use blazerod_data::{Block, BlockState, Item, ParticleType, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use crate::collision::BlockView;
use crate::entity_data::SHIFT;
use crate::game::movement::tests::{FLOOR, arrive, packets, world_of};
use crate::game::place::tests::give;
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::particle::Particle;

const Y: i32 = FLOOR as i32;
const AT: [i32; 3] = [2, Y, 0];
/// Its partners: the player looks south, so the chest faces north, and its left half joins to
/// the east.
const EAST: [i32; 3] = [3, Y, 0];
const WEST: [i32; 3] = [1, Y, 0];

fn chest(name: &str, kind: &str) -> BlockState {
    let block = Block::from_name(&format!("minecraft:{name}")).expect("block");
    let state = block.default_state();
    let state = state.with_property("facing", "north").expect("facing");
    state.with_property("type", kind).expect("type")
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("chunk")
}

fn name(game: &Game, at: [i32; 3]) -> &'static str {
    state(game, at)
        .block()
        .name()
        .trim_start_matches("minecraft:")
}

fn kind(game: &Game, at: [i32; 3]) -> properties::Type {
    state(game, at).get(properties::TYPE).expect("type")
}

fn held(game: &Game, id: i32) -> Option<Stack> {
    match &game.players[&id].player.inventory().slots[0] {
        Slot::Stack(stack) => Some(stack.clone()),
        _ => None,
    }
}

fn click_at(game: &mut Game, id: i32, [x, y, z]: [i32; 3], face: Direction) {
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
    click_at(game, id, at, Direction::Up);
}

/// A survival player looking south with 3 of `item`, in a world with these chests.
fn player(item: &str, chests: &[([i32; 3], BlockState)]) -> (Game, i32) {
    let (mut game, id) = world_of(GameType::Survival, chests);
    give(&mut game, id, 0, item, 3, Vec::new());
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.yaw = 0.0;
    game.take_out(id);
    (game, id)
}

fn sneak(game: &mut Game, id: i32) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
}

fn fill(game: &mut Game, at: [i32; 3], item: Item) {
    let mut slots = game.chunks.container(at).expect("container").to_vec();
    slots[3] = Slot::Stack(Stack::plain(item, 7));
    game.chunks.set_container(at, &slots);
}

fn holds(game: &mut Game, at: [i32; 3]) -> Option<(Item, i32)> {
    match &game.chunks.container(at).expect("container")[3] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

#[test]
fn a_placed_chest_and_the_one_it_joins_become_the_newer_of_the_two() {
    // The one there, the one placed, and what both are then.
    for (there, placed, both) in [
        ("copper_chest", "exposed_copper_chest", "copper_chest"),
        (
            "oxidized_copper_chest",
            "weathered_copper_chest",
            "weathered_copper_chest",
        ),
        (
            "waxed_copper_chest",
            "waxed_exposed_copper_chest",
            "waxed_copper_chest",
        ),
        ("waxed_copper_chest", "exposed_copper_chest", "copper_chest"),
        (
            "exposed_copper_chest",
            "waxed_oxidized_copper_chest",
            "exposed_copper_chest",
        ),
    ] {
        for (at, side) in [
            (EAST, properties::Type::Left),
            (WEST, properties::Type::Right),
        ] {
            let (mut game, id) = player(
                &format!("minecraft:{placed}"),
                &[(at, chest(there, "single"))],
            );
            fill(&mut game, at, Item::STICK);
            click(&mut game, id, [AT[0], AT[1] - 1, AT[2]]);
            assert_eq!(
                [name(&game, AT), name(&game, at)],
                [both, both],
                "{there} {placed}"
            );
            assert_eq!(kind(&game, AT), side);
            assert_ne!(kind(&game, at), properties::Type::Single);
            assert_eq!(holds(&mut game, at), Some((Item::STICK, 7)));
        }
    }
}

#[test]
fn a_chest_which_is_not_copper_is_not_joined_and_sneaking_joins_the_clicked_one() {
    let (mut game, id) = player(
        "minecraft:copper_chest",
        &[(EAST, chest("chest", "single"))],
    );
    click(&mut game, id, [AT[0], AT[1] - 1, AT[2]]);
    assert_eq!(kind(&game, AT), properties::Type::Single);
    assert_eq!(name(&game, EAST), "chest");

    let there = chest("oxidized_copper_chest", "single");
    let (mut game, id) = player("minecraft:copper_chest", &[(EAST, there)]);
    sneak(&mut game, id);
    click_at(&mut game, id, EAST, Direction::West);
    assert_eq!([name(&game, AT), name(&game, EAST)], ["copper_chest"; 2]);
}

/// A double copper chest of `name`, its left half at `AT`, filled on both sides.
fn double(name: &str, item: &str) -> (Game, i32) {
    let chests = [(AT, chest(name, "left")), (EAST, chest(name, "right"))];
    let (mut game, id) = player(item, &chests);
    fill(&mut game, AT, Item::STICK);
    fill(&mut game, EAST, Item::STONE);
    game.take_out(id);
    (game, id)
}

fn events(game: &mut Game, id: i32) -> Vec<String> {
    let told = packets(game, id);
    let told = told.iter().map(|packet| format!("{packet:?}"));
    told.filter(|p| p.starts_with("LevelEvent") || p.starts_with("Sound"))
        .collect()
}

/// Clicked sneaking, the half at `at`: what another player sees and hears, and the one who
/// clicked does not.
fn worked(name_before: &str, item: &str, at: [i32; 3]) -> (Game, i32, Vec<String>) {
    let (mut game, id) = double(name_before, item);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    sneak(&mut game, id);
    game.take_out(id);
    game.take_out(other);
    click(&mut game, id, at);
    let own = events(&mut game, id);
    assert!(own.is_empty(), "{own:?}");
    let seen = events(&mut game, other);
    (game, id, seen)
}

#[test]
fn honeycomb_waxes_both_halves_from_either() {
    for (at, stage) in [(AT, ""), (EAST, "oxidized_")] {
        let before = format!("{stage}copper_chest");
        let (mut game, id, seen) = worked(&before, "minecraft:honeycomb", at);
        let waxed = format!("waxed_{before}");
        assert_eq!([name(&game, AT), name(&game, EAST)], [waxed.as_str(); 2]);
        assert_eq!(held(&game, id).map(|stack| stack.count), Some(2));
        assert_eq!(holds(&mut game, AT), Some((Item::STICK, 7)));
        assert_eq!(holds(&mut game, EAST), Some((Item::STONE, 7)));
        let count = |start: &str| seen.iter().filter(|p| p.starts_with(start)).count();
        let order = seen.iter().map(|p| p.starts_with("LevelEvent"));
        assert_eq!(order.collect::<Vec<_>>(), [true, false, true, false]);
        assert_eq!((count("LevelEvent"), count("Sound")), (2, 2), "{seen:?}");
        assert!(
            seen.iter()
                .all(|p| !p.starts_with("LevelEvent") || p.contains("3003"))
        );
    }
}

#[test]
fn an_axe_takes_wax_off_and_scrapes_one_stage_at_a_time() {
    for (before, after, event) in [
        (
            "waxed_oxidized_copper_chest",
            "oxidized_copper_chest",
            "3004",
        ),
        ("waxed_copper_chest", "copper_chest", "3004"),
        ("oxidized_copper_chest", "weathered_copper_chest", "3005"),
        ("exposed_copper_chest", "copper_chest", "3005"),
    ] {
        let (mut game, id, seen) = worked(before, "minecraft:iron_axe", AT);
        assert_eq!([name(&game, AT), name(&game, EAST)], [after; 2], "{before}");
        assert_eq!(holds(&mut game, EAST), Some((Item::STONE, 7)));
        let axe = held(&game, id).expect("axe");
        assert_eq!(axe.durability().map(|d| d.0), Some(1));
        let events: Vec<_> = seen
            .iter()
            .filter(|p| p.starts_with("LevelEvent"))
            .collect();
        assert_eq!(events.len(), 2, "{seen:?}");
        assert!(events.iter().all(|p| p.contains(event)), "{events:?}");
        assert_eq!(seen.len(), 3, "one sound: {seen:?}");
    }
}

#[test]
fn nothing_is_done_where_there_is_nothing_to_do() {
    for (before, item) in [
        ("copper_chest", "minecraft:iron_axe"),
        ("waxed_copper_chest", "minecraft:honeycomb"),
        ("chest", "minecraft:honeycomb"),
    ] {
        let (mut game, id) = double(before, item);
        sneak(&mut game, id);
        game.take_out(id);
        click(&mut game, id, AT);
        assert_eq!(name(&game, AT), before);
        let left = held(&game, id).expect("held");
        assert_eq!(left.count, 3, "{before} {item}");
        assert!(left.durability().is_none_or(|d| d.0 == 0));
    }
}

#[test]
fn creative_keeps_the_comb_and_the_axe_stays_whole() {
    for item in ["minecraft:honeycomb", "minecraft:iron_axe"] {
        let (mut game, id) = double("exposed_copper_chest", item);
        let player = &mut game.players.get_mut(&id).unwrap().player;
        player.game_mode = GameType::Creative;
        player.abilities.instabuild = true;
        sneak(&mut game, id);
        click(&mut game, id, AT);
        assert_ne!(name(&game, AT), "exposed_copper_chest");
        let left = held(&game, id).expect("held");
        assert_eq!(left.count, 3);
        assert!(left.durability().is_none_or(|d| d.0 == 0));
    }
}

#[test]
fn an_open_chest_stays_open_through_the_wax() {
    let (mut game, id) = double("copper_chest", "minecraft:honeycomb");
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    click(&mut game, other, AT);
    assert_eq!(game.chunks.openers(AT).copied(), Some(1));
    sneak(&mut game, id);
    click(&mut game, id, AT);
    assert_eq!(name(&game, AT), "waxed_copper_chest");
    game.tick();
    assert_eq!(game.chunks.openers(AT).copied(), Some(1));
}

/// Gives the chest at `AT` many random ticks, each of which must weather it exactly when the
/// two numbers vanilla draws say so for `chance`, `None` for never. Returns whether it has.
fn ticked(game: &mut Game, chance: Option<f32>) -> bool {
    for _ in 0..400 {
        let before = state(game, AT);
        let mut drawn = game.loot.level.clone();
        let looks = drawn.next_float() < 0.056_888_89;
        let due = looks && chance.is_some_and(|chance| drawn.next_float() < chance);
        game.random_tick(AT, before);
        assert_eq!(state(game, AT) != before, due, "{chance:?}");
        if due {
            return true;
        }
    }
    false
}

/// A single chest of `name` at `AT` with these blocks around.
fn lonely(name: &str, around: &[([i32; 3], &str)]) -> (Game, i32) {
    let mut blocks = vec![(AT, chest(name, "single"))];
    for &(at, other) in around {
        let block = Block::from_name(&format!("minecraft:{other}")).expect("block");
        blocks.push((at, block.default_state()));
    }
    player("minecraft:stick", &blocks)
}

#[test]
fn a_chest_alone_weathers_a_stage_and_keeps_what_it_holds() {
    for (name_before, after, chance) in [
        ("copper_chest", "exposed_copper_chest", 0.75),
        ("exposed_copper_chest", "weathered_copper_chest", 1.0),
        ("weathered_copper_chest", "oxidized_copper_chest", 1.0),
    ] {
        let (mut game, _) = lonely(name_before, &[]);
        fill(&mut game, AT, Item::STICK);
        assert!(ticked(&mut game, Some(chance)));
        assert_eq!(name(&game, AT), after);
        assert_eq!(holds(&mut game, AT), Some((Item::STICK, 7)));
    }
}

#[test]
fn the_copper_within_four_steps_slows_hurries_or_stops_it() {
    let up = [AT[0], Y + 4, AT[2]];
    let far = [AT[0], Y + 5, AT[2]];
    let side = [AT[0] - 2, Y + 1, AT[2] + 1];
    let below = [AT[0], Y - 4, AT[2]];
    // One of the same age: one half, squared. One which is further: no slower for it.
    for at in [
        up,
        side,
        below,
        [AT[0] + 4, Y, AT[2]],
        [AT[0], Y, AT[2] - 4],
    ] {
        let (mut game, _) = lonely("copper_chest", &[(at, "copper_block")]);
        assert!(ticked(&mut game, Some(0.25 * 0.75)), "{at:?}");
    }
    // Five steps away, or waxed: as if alone.
    for around in [(far, "copper_block"), (up, "waxed_copper_block")] {
        let (mut game, _) = lonely("copper_chest", &[around]);
        assert!(ticked(&mut game, Some(0.75)), "{around:?}");
    }
    // Two of the same age and one further: two thirds... of four.
    let (mut game, _) = lonely(
        "exposed_copper_chest",
        &[
            (up, "exposed_copper"),
            (side, "weathered_cut_copper"),
            (below, "exposed_copper"),
        ],
    );
    assert!(ticked(&mut game, Some(0.25)));
    // Anything newer stops it.
    let (mut game, _) = lonely("exposed_copper_chest", &[(side, "copper_block")]);
    assert!(!ticked(&mut game, None));
}

#[test]
fn the_right_half_and_a_chest_looked_into_do_not_weather() {
    let chests = [
        (AT, chest("copper_chest", "right")),
        (WEST, chest("copper_chest", "left")),
    ];
    let (mut game, _) = player("minecraft:stick", &chests);
    assert!(!ticked(&mut game, None));

    let (mut game, id) = double("copper_chest", "minecraft:stick");
    click(&mut game, id, AT);
    assert_eq!(game.chunks.openers(AT).copied(), Some(1));
    assert!(!ticked(&mut game, None));
    // The left half takes the right one with it: both count, each as the same age.
    let (mut game, _) = double("copper_chest", "minecraft:stick");
    assert!(ticked(&mut game, Some(0.25 * 0.75)));
    assert_eq!(
        [name(&game, AT), name(&game, EAST)],
        ["exposed_copper_chest"; 2]
    );
    assert_eq!(holds(&mut game, EAST), Some((Item::STONE, 7)));
}

#[test]
fn a_waxed_or_oxidized_chest_takes_no_random_tick() {
    for name in [
        "waxed_copper_chest",
        "waxed_exposed_copper_chest",
        "oxidized_copper_chest",
    ] {
        assert!(!chest(name, "single").random_ticks(), "{name}");
    }
    assert!(chest("copper_chest", "single").random_ticks());
}

#[test]
fn a_half_copies_no_copper_but_its_partners() {
    let (mut game, _) = double("copper_chest", "minecraft:iron_axe");
    // In front of the left half, so it joins nothing.
    let front = [AT[0], AT[1], AT[2] - 1];
    let stranger = chest("oxidized_copper_chest", "single");
    game.chunks.change_block(front, stranger, UPDATE_ALL);
    game.tick();
    assert_eq!([name(&game, AT), name(&game, EAST)], ["copper_chest"; 2]);
}

/// An axe with these components used on an exposed double chest: what is left of it, and
/// whether the player is told that it broke.
fn scraped_with(components: Vec<(&str, Tag)>) -> (Option<Stack>, bool) {
    let (mut game, id) = double("exposed_copper_chest", "minecraft:iron_axe");
    give(&mut game, id, 0, "minecraft:iron_axe", 1, components);
    sneak(&mut game, id);
    game.take_out(id);
    click(&mut game, id, AT);
    assert_eq!(name(&game, AT), "copper_chest");
    let broke = packets(&mut game, id)
        .iter()
        .any(|packet| matches!(packet, Clientbound::EntityEvent(e) if e.entity_id == id));
    (held(&game, id), broke)
}

#[test]
fn the_axe_breaks_on_its_last_use_and_an_unbreakable_one_stays() {
    let (left, broke) = scraped_with(vec![("minecraft:damage", Tag::Int(249))]);
    assert!(left.is_none() && broke, "{left:?}");
    let unbreakable = Tag::Compound(Compound::new());
    let (left, broke) = scraped_with(vec![("minecraft:unbreakable", unbreakable)]);
    assert!(left.is_some() && !broke);
}

#[test]
fn every_transformer_of_the_datapack_is_read_whole() {
    let mut read: Vec<(&str, usize)> = super::TRANSFORMERS
        .iter()
        .map(|(name, entries)| (*name, entries.len()))
        .collect();
    read.sort_unstable();
    let expected = [
        ("minecraft:axe", 7),
        ("minecraft:hoe", 2),
        ("minecraft:honeycomb", 3),
        ("minecraft:shovel", 1),
    ];
    assert_eq!(read, expected);
}

fn block(name: &str, properties: &[(&str, &str)]) -> BlockState {
    let block = Block::from_name(&format!("minecraft:{name}")).expect("block");
    let state = block.default_state();
    properties.iter().fold(state, |state, (name, value)| {
        state.with_property(name, value).expect("property")
    })
}

/// A survival player with `item` and another, who see the block `state` set at `AT`.
fn facing(item: &str, state: BlockState) -> (Game, i32, i32) {
    let (mut game, id) = player(item, &[(AT, state)]);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    game.take_out(id);
    game.take_out(other);
    (game, id, other)
}

fn wear(game: &Game, id: i32) -> i32 {
    held(game, id)
        .and_then(|s| s.durability())
        .map_or(0, |d| d.0)
}

#[test]
fn an_axe_strips_logs_along_each_axis_and_from_either_hand() {
    for (axis, offhand) in [("x", false), ("y", true), ("z", false)] {
        let log = block("oak_log", &[("axis", axis)]);
        let (mut game, id, other) = facing("minecraft:iron_axe", log);
        if offhand {
            let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
            inventory.slots.swap(0, crate::inventory::OFFHAND);
        }
        let input = Input::UseItemOn {
            position: BlockPos {
                x: AT[0],
                y: AT[1],
                z: AT[2],
            },
            face: Direction::North,
            cursor: [0.5, 0.5, 0.5],
            sequence: 1,
            offhand,
        };
        game.input(id, input).unwrap();
        assert_eq!(
            state(&game, AT),
            block("stripped_oak_log", &[("axis", axis)])
        );
        let inventory = game.players[&id].player.inventory();
        let slot = if offhand {
            crate::inventory::OFFHAND
        } else {
            0
        };
        let Slot::Stack(axe) = &inventory.slots[slot] else {
            panic!("no axe");
        };
        assert_eq!(axe.durability().map(|d| d.0), Some(1));
        assert!(events(&mut game, id).is_empty());
        let seen = events(&mut game, other);
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert!(seen[0].starts_with("Sound"), "{seen:?}");
    }
}

#[test]
fn a_shovel_digs_a_path_under_air_from_any_face_but_below() {
    for (soil, above, face, dug) in [
        ("grass_block", "air", Direction::Up, true),
        ("dirt", "air", Direction::North, true),
        ("podzol", "air", Direction::Up, true),
        ("coarse_dirt", "air", Direction::Up, true),
        ("rooted_dirt", "air", Direction::Up, true),
        ("mycelium", "air", Direction::Up, true),
        ("grass_block", "air", Direction::Down, false),
        ("grass_block", "stone", Direction::North, false),
        ("stone", "air", Direction::Up, false),
    ] {
        let (mut game, id, _) = facing("minecraft:iron_shovel", block(soil, &[]));
        let over = [AT[0], AT[1] + 1, AT[2]];
        game.chunks
            .change_block(over, block(above, &[]), UPDATE_ALL);
        click_at(&mut game, id, AT, face);
        let now = name(&game, AT);
        assert_eq!(now == "dirt_path", dug, "{soil} {above} {face:?}");
        assert_eq!(wear(&game, id), i32::from(dug), "{soil} {above} {face:?}");
    }
}

#[test]
fn a_shield_in_the_other_hand_comes_first_unless_sneaking() {
    for (sneaking, stripped) in [(false, false), (true, true)] {
        let (mut game, id, _) = facing("minecraft:iron_axe", block("oak_log", &[]));
        give(&mut game, id, 40, "minecraft:shield", 1, Vec::new());
        if sneaking {
            sneak(&mut game, id);
        }
        click(&mut game, id, AT);
        assert_eq!(
            name(&game, AT) == "stripped_oak_log",
            stripped,
            "{sneaking}"
        );
    }
    // An axe held in the off hand is not stopped by what that hand holds.
    let (mut game, id, _) = facing("minecraft:shield", block("oak_log", &[]));
    give(&mut game, id, 40, "minecraft:iron_axe", 1, Vec::new());
    let position = BlockPos {
        x: AT[0],
        y: AT[1],
        z: AT[2],
    };
    let input = Input::UseItemOn {
        position,
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand: true,
    };
    game.input(id, input).unwrap();
    assert_eq!(name(&game, AT), "stripped_oak_log");
}

#[test]
fn the_component_says_what_a_stack_does() {
    // Any item which carries it, and one of the stack is spent.
    let (mut game, id, _) = facing("minecraft:stick", block("oak_log", &[]));
    let axe = vec![("minecraft:block_transformer", Tag::String("axe".into()))];
    give(&mut game, id, 0, "minecraft:stick", 3, axe);
    click(&mut game, id, AT);
    assert_eq!(name(&game, AT), "stripped_oak_log");
    assert_eq!(held(&game, id).map(|stack| stack.count), Some(2));

    let (mut game, id, _) = facing("minecraft:iron_axe", block("oak_log", &[]));
    let removed = vec![(
        "!minecraft:block_transformer",
        Tag::Compound(Compound::new()),
    )];
    give(&mut game, id, 0, "minecraft:iron_axe", 1, removed);
    click(&mut game, id, AT);
    assert_eq!(name(&game, AT), "oak_log");
}

#[test]
fn copper_blocks_are_waxed_and_scraped_and_keep_their_shape() {
    let stairs = [("facing", "east"), ("half", "top")];
    for (before, item, after) in [
        ("copper_block", "minecraft:honeycomb", "waxed_copper_block"),
        (
            "exposed_cut_copper_stairs",
            "minecraft:honeycomb",
            "waxed_exposed_cut_copper_stairs",
        ),
        ("waxed_copper_block", "minecraft:iron_axe", "copper_block"),
        (
            "oxidized_cut_copper_stairs",
            "minecraft:iron_axe",
            "weathered_cut_copper_stairs",
        ),
    ] {
        let shape: &[_] = if before.ends_with("stairs") {
            &stairs
        } else {
            &[]
        };
        let (mut game, id, _) = facing(item, block(before, shape));
        sneak(&mut game, id);
        click(&mut game, id, AT);
        assert_eq!(state(&game, AT), block(after, shape), "{before}");
    }
}

#[test]
fn both_halves_of_a_copper_door_follow_either() {
    let over = [AT[0], AT[1] + 1, AT[2]];
    for (at, item, after) in [
        (AT, "minecraft:honeycomb", "waxed_exposed_copper_door"),
        (over, "minecraft:honeycomb", "waxed_exposed_copper_door"),
        (AT, "minecraft:iron_axe", "copper_door"),
        (over, "minecraft:iron_axe", "copper_door"),
    ] {
        let lower = block("exposed_copper_door", &[("half", "lower")]);
        let (mut game, id, _) = facing(item, lower);
        let upper = block("exposed_copper_door", &[("half", "upper")]);
        game.chunks.change_block(over, upper, UPDATE_ALL);
        sneak(&mut game, id);
        click(&mut game, id, at);
        assert_eq!([name(&game, AT), name(&game, over)], [after; 2], "{at:?}");
    }
}

#[test]
fn a_copper_golem_statue_takes_wax_and_axe_without_sneaking() {
    for (before, item, after) in [
        (
            "copper_golem_statue",
            "minecraft:honeycomb",
            "waxed_copper_golem_statue",
        ),
        (
            "oxidized_copper_golem_statue",
            "minecraft:honeycomb",
            "waxed_oxidized_copper_golem_statue",
        ),
        (
            "waxed_copper_golem_statue",
            "minecraft:iron_axe",
            "copper_golem_statue",
        ),
        (
            "waxed_oxidized_copper_golem_statue",
            "minecraft:iron_axe",
            "oxidized_copper_golem_statue",
        ),
        (
            "exposed_copper_golem_statue",
            "minecraft:iron_axe",
            "copper_golem_statue",
        ),
        // The click stays the statue's.
        (
            "copper_golem_statue",
            "minecraft:iron_axe",
            "copper_golem_statue",
        ),
        (
            "waxed_copper_golem_statue",
            "minecraft:honeycomb",
            "waxed_copper_golem_statue",
        ),
        (
            "copper_golem_statue",
            "minecraft:iron_shovel",
            "copper_golem_statue",
        ),
    ] {
        let (mut game, id, _) = facing(item, block(before, &[]));
        click(&mut game, id, AT);
        assert_eq!(name(&game, AT), after, "{before} {item}");
    }
}

#[test]
fn a_shield_which_transforms_works_from_the_off_hand() {
    let (mut game, id, _) = facing("minecraft:stick", block("oak_log", &[]));
    let axe = vec![("minecraft:block_transformer", Tag::String("axe".into()))];
    give(&mut game, id, 40, "minecraft:shield", 1, axe);
    let [x, y, z] = AT;
    let input = Input::UseItemOn {
        position: BlockPos { x, y, z },
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.5],
        sequence: 1,
        offhand: true,
    };
    game.input(id, input).unwrap();
    assert_eq!(name(&game, AT), "stripped_oak_log");
}

/// What an axe leaves is shaped by what stands around it, whatever the old state looked like.
#[test]
fn scraped_bars_join_their_neighbours() {
    let (mut game, id, _) = facing("minecraft:iron_axe", block("waxed_copper_bars", &[]));
    let east = [AT[0] + 1, AT[1], AT[2]];
    let quiet = crate::world_change::UPDATE_CLIENTS | crate::world_change::UPDATE_KNOWN_SHAPE;
    let stone = blazerod_data::Block::STONE.default_state();
    game.chunks.change_block(east, stone, quiet);
    sneak(&mut game, id);
    click(&mut game, id, AT);
    assert_eq!(name(&game, AT), "copper_bars");
    assert_eq!(state(&game, AT).get(properties::EAST), Some(true));
}

/// A water bottle of `item`, one in the hand.
fn bottle(game: &mut Game, id: i32, item: &str, count: i32, potion: &str) {
    let mut contents = Compound::new();
    contents.insert("potion", Tag::String(potion.into()));
    let components = vec![("minecraft:potion_contents", Tag::Compound(contents))];
    give(game, id, 0, item, count, components);
}

fn named(game: &Game, id: i32, slot: usize) -> Option<(Item, i32)> {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item, stack.count)),
        _ => None,
    }
}

#[test]
fn water_from_any_potion_bottle_makes_mud_and_leaves_what_it_leaves() {
    for (soil, item, left) in [
        ("dirt", "minecraft:potion", Some((Item::GLASS_BOTTLE, 1))),
        ("coarse_dirt", "minecraft:splash_potion", None),
        ("rooted_dirt", "minecraft:lingering_potion", None),
    ] {
        let (mut game, id, other) = facing("minecraft:stick", block(soil, &[]));
        bottle(&mut game, id, item, 1, "minecraft:water");
        click_at(&mut game, id, AT, Direction::North);
        assert_eq!(name(&game, AT), "mud", "{soil}");
        assert_eq!(named(&game, id, 0), left, "{item}");
        // Both sounds and the drops are for all, the one who poured included.
        for who in [id, other] {
            let told = packets(&mut game, who);
            let drops = told.iter().filter_map(|packet| match packet {
                Clientbound::LevelParticles(drops) => Some(drops),
                _ => None,
            });
            let drops: Vec<_> = drops.collect();
            assert_eq!(drops.len(), 5, "{told:?}");
            // Each somewhere over the top of the dirt, one at a time.
            for drop in drops {
                assert_eq!(drop.particle, Particle::of(ParticleType::SPLASH, None));
                assert_eq!((drop.count.0, drop.x_speed), (1, 1.0));
                assert_eq!(drop.y, f64::from(AT[1] + 1));
                assert!((0.0..1.0).contains(&(drop.x - f64::from(AT[0]))));
                assert!((0.0..1.0).contains(&(drop.z - f64::from(AT[2]))));
            }
            let sounds = told.iter().map(|packet| format!("{packet:?}"));
            assert_eq!(sounds.filter(|p| p.starts_with("Sound")).count(), 2);
        }
    }
}

#[test]
fn a_bottle_of_a_stack_leaves_its_glass_elsewhere_and_creative_keeps_it() {
    let (mut game, id, _) = facing("minecraft:stick", block("dirt", &[]));
    bottle(&mut game, id, "minecraft:potion", 2, "minecraft:water");
    click(&mut game, id, AT);
    assert_eq!(named(&game, id, 0), Some((Item::POTION, 1)));
    let inventory = game.players[&id].player.inventory();
    let glass = inventory
        .slots
        .iter()
        .filter(|slot| matches!(slot, Slot::Stack(stack) if stack.kind.item == Item::GLASS_BOTTLE));
    assert_eq!(glass.count(), 1);

    let (mut game, id, _) = facing("minecraft:stick", block("dirt", &[]));
    bottle(&mut game, id, "minecraft:potion", 1, "minecraft:water");
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .abilities
        .instabuild = true;
    click(&mut game, id, AT);
    assert_eq!(name(&game, AT), "mud");
    assert_eq!(named(&game, id, 0), Some((Item::POTION, 1)));
}

#[test]
fn nothing_but_water_on_dirt_from_above_or_the_side_makes_mud() {
    for (soil, potion, face) in [
        ("dirt", "minecraft:water", Direction::Down),
        ("stone", "minecraft:water", Direction::Up),
        ("grass_block", "minecraft:water", Direction::Up),
        ("dirt", "minecraft:awkward", Direction::Up),
    ] {
        let (mut game, id, _) = facing("minecraft:stick", block(soil, &[]));
        bottle(&mut game, id, "minecraft:potion", 1, potion);
        click_at(&mut game, id, AT, face);
        assert_eq!(name(&game, AT), soil, "{potion} {face:?}");
        assert_eq!(named(&game, id, 0), Some((Item::POTION, 1)));
    }
}
