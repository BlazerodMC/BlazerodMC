//! Every block item, clicked into each situation of `every_block.txt` as a player clicks, and
//! compared with what vanilla writes there. `xtask/java/Placements.java` makes the file.

use std::collections::{BTreeMap, BTreeSet};

use blazerod_data::{Block, BlockState, Item};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::GameType;

use super::tests::give;
use crate::collision::BlockView;
use crate::game::movement::tests::world;
use crate::game::{Game, Input};
use crate::world_change::UPDATE_KNOWN_SHAPE;

/// The cell aimed at, as in the file.
const AIMED: [i32; 3] = [2, -58, 0];

/// The items which a right click places nowhere, with why (#892). The list only shrinks: a rule
/// which is written takes its names out, and a new refusal fails the test.
const REFUSED: &[(&str, &str)] = &[
    (
        "a placement rule not written yet",
        "cake spore_blossom pale_hanging_moss hanging_roots barrier heavy_core mangrove_roots \
         conduit jukebox end_rod sculk_sensor calibrated_sculk_sensor sculk_shrieker \
         creaking_heart dried_ghast decorated_pot campfire soul_campfire turtle_egg snow \
         brown_mushroom_block red_mushroom_block mushroom_stem farmland dirt_path",
    ),
    (
        "a placement rule not written yet: statues",
        "copper_golem_statue exposed_copper_golem_statue weathered_copper_golem_statue \
         oxidized_copper_golem_statue waxed_copper_golem_statue \
         waxed_exposed_copper_golem_statue waxed_weathered_copper_golem_statue \
         waxed_oxidized_copper_golem_statue",
    ),
    (
        "a placement rule not written yet: heads",
        "skeleton_skull wither_skeleton_skull zombie_head creeper_head piglin_head dragon_head \
         player_head",
    ),
    (
        "a placement rule not written yet: candles",
        "candle white_candle orange_candle magenta_candle light_blue_candle yellow_candle \
         lime_candle pink_candle gray_candle light_gray_candle cyan_candle purple_candle \
         blue_candle brown_candle green_candle red_candle black_candle",
    ),
    (
        "signs have no editor (#866)",
        "oak_sign oak_hanging_sign spruce_sign spruce_hanging_sign birch_sign \
         birch_hanging_sign jungle_sign jungle_hanging_sign acacia_sign acacia_hanging_sign \
         cherry_sign cherry_hanging_sign dark_oak_sign dark_oak_hanging_sign pale_oak_sign \
         pale_oak_hanging_sign mangrove_sign mangrove_hanging_sign bamboo_sign \
         bamboo_hanging_sign crimson_sign crimson_hanging_sign warped_sign warped_hanging_sign \
         poplar_sign poplar_hanging_sign",
    ),
    (
        "rails have no shapes",
        "rail powered_rail detector_rail activator_rail",
    ),
    (
        "concrete powder does not harden",
        "white_concrete_powder orange_concrete_powder magenta_concrete_powder \
         light_blue_concrete_powder yellow_concrete_powder lime_concrete_powder \
         pink_concrete_powder gray_concrete_powder light_gray_concrete_powder \
         cyan_concrete_powder purple_concrete_powder blue_concrete_powder brown_concrete_powder \
         green_concrete_powder red_concrete_powder black_concrete_powder",
    ),
    (
        "banners keep no pattern once placed",
        "white_banner orange_banner magenta_banner light_blue_banner yellow_banner lime_banner \
         pink_banner gray_banner light_gray_banner cyan_banner purple_banner blue_banner \
         brown_banner green_banner red_banner black_banner",
    ),
    (
        "plants which grow, hang, climb or float are not written",
        "kelp lily_pad frogspawn twisting_vines weeping_vines glow_berries big_dripleaf \
         glow_lichen sculk_vein resin_clump pale_moss_carpet shelf_mushroom",
    ),
    (
        "corals do not die",
        "tube_coral tube_coral_fan brain_coral brain_coral_fan bubble_coral bubble_coral_fan \
         fire_coral fire_coral_fan horn_coral horn_coral_fan dead_tube_coral \
         dead_tube_coral_fan dead_brain_coral dead_brain_coral_fan dead_bubble_coral \
         dead_bubble_coral_fan dead_fire_coral dead_fire_coral_fan dead_horn_coral \
         dead_horn_coral_fan tube_coral_block brain_coral_block bubble_coral_block \
         fire_coral_block horn_coral_block",
    ),
    ("note blocks and bells are not written", "note_block bell"),
    ("tripwire is not written", "string tripwire_hook"),
    ("scaffolding is not written", "scaffolding"),
    (
        "shelves are not written",
        "oak_shelf spruce_shelf birch_shelf jungle_shelf acacia_shelf cherry_shelf \
         dark_oak_shelf pale_oak_shelf mangrove_shelf bamboo_shelf crimson_shelf warped_shelf \
         poplar_shelf",
    ),
    (
        "copper chests are not written",
        "copper_chest exposed_copper_chest weathered_copper_chest oxidized_copper_chest \
         waxed_copper_chest waxed_exposed_copper_chest waxed_weathered_copper_chest \
         waxed_oxidized_copper_chest",
    ),
    (
        "its behaviour is not written",
        "crafter vault potent_sulfur powder_snow_bucket",
    ),
    (
        "operator blocks",
        "command_block chain_command_block repeating_command_block jigsaw structure_block \
         test_block test_instance_block",
    ),
];

/// A click on the block behind `AIMED`.
struct Case<'a> {
    name: &'a str,
    face: Direction,
    cursor: [f32; 3],
    yaw: f32,
    pitch: f32,
    blocks: Vec<([i32; 3], BlockState)>,
}

impl Case<'_> {
    fn read(line: &str) -> Case<'_> {
        let fields: Vec<&str> = line.split(' ').collect();
        let [name, face, height, yaw, pitch, blocks] = fields[..] else {
            panic!("case: {line}");
        };
        let number = |text: &str| text.parse::<f32>().expect("number");
        let (face, cursor) = match face {
            "0" => (Direction::Down, [0.5, 0.0, 0.5]),
            "1" => (Direction::Up, [0.5, 1.0, 0.5]),
            "2" => (Direction::North, [0.5, number(height), 0.0]),
            "3" => (Direction::South, [0.5, number(height), 1.0]),
            "4" => (Direction::West, [0.0, number(height), 0.5]),
            "5" => (Direction::East, [1.0, number(height), 0.5]),
            _ => panic!("face: {line}"),
        };
        let cell = |text: &str| {
            let c: Vec<i32> = text
                .split(',')
                .map(|n| n.parse().expect("number"))
                .collect();
            let state = BlockState::from_id(c[3] as u16).expect("state");
            ([c[0], c[1], c[2]], state)
        };
        Case {
            name,
            face,
            cursor,
            yaw: number(yaw),
            pitch: number(pitch),
            blocks: blocks.split(';').map(cell).collect(),
        }
    }

    fn clicked(&self) -> BlockPos {
        let [x, y, z] = AIMED;
        let [dx, dy, dz] = match self.face {
            Direction::Down => [0, -1, 0],
            Direction::Up => [0, 1, 0],
            Direction::North => [0, 0, -1],
            Direction::South => [0, 0, 1],
            Direction::West => [-1, 0, 0],
            Direction::East => [1, 0, 0],
        };
        BlockPos {
            x: x - dx,
            y: y - dy,
            z: z - dz,
        }
    }

    /// Clicks with `item` and writes what changed as the file does, then clears the cells.
    fn click(&self, game: &mut Game, id: i32, item: &str) -> String {
        let air = Block::AIR.default_state();
        for &(at, state) in &self.blocks {
            game.chunks.change_block(at, state, UPDATE_KNOWN_SHAPE);
        }
        give(game, id, 0, item, 3, Vec::new());
        let player = &mut game.players.get_mut(&id).unwrap().player;
        (player.yaw, player.pitch) = (self.yaw, self.pitch);
        let input = Input::UseItemOn {
            position: self.clicked(),
            face: self.face,
            cursor: self.cursor,
            sequence: 1,
            offhand: false,
        };
        game.input(id, input).unwrap();
        game.take_out(id);

        let [ax, ay, az] = AIMED;
        let mut changed = Vec::new();
        for x in ax - 2..=ax + 2 {
            for y in ay - 2..=ay + 2 {
                for z in az - 2..=az + 2 {
                    let now = game.chunks.block_state(x, y, z).unwrap();
                    let was = self.blocks.iter().find(|(at, _)| *at == [x, y, z]);
                    let was = was.map_or(air, |&(_, state)| state);
                    // A block of the situation which only changes its state was told of its new
                    // neighbour: vanilla's level here tells nobody.
                    let told = [x, y, z] != AIMED && now.block() == was.block();
                    if now != was && !told {
                        changed.push(([x - ax, y - ay, z - az], now.id()));
                    }
                    if now != air {
                        game.chunks.change_block([x, y, z], air, UPDATE_KNOWN_SHAPE);
                    }
                }
            }
        }
        match changed[..] {
            [] => "-".to_owned(),
            [([0, 0, 0], state)] => state.to_string(),
            _ => {
                let cell = |([x, y, z], state): &([i32; 3], u16)| format!("{x},{y},{z},{state}");
                changed.iter().map(cell).collect::<Vec<_>>().join("+")
            }
        }
    }
}

#[test]
fn every_block_item_is_placed_as_vanilla_places_it() {
    let text = include_str!("every_block.txt");
    let cases: Vec<Case> = text
        .lines()
        .filter_map(|line| line.strip_prefix("@ "))
        .map(Case::read)
        .collect();
    let (mut game, id) = world(GameType::Survival, &[]);
    let mut seen = Vec::new();
    let (mut never, mut differs) = (BTreeMap::new(), BTreeMap::new());
    let lines = text.lines().filter(|line| !line.starts_with(['#', '@']));
    for line in lines {
        let (name, answers) = line.split_once(' ').expect("an item");
        let answers: Vec<&str> = answers.split(' ').collect();
        assert_eq!(answers.len(), cases.len(), "{name}");
        let item = format!("minecraft:{name}");
        seen.push(Item::from_name(&item).expect("item"));
        let mut placed = false;
        let mut wrong = Vec::new();
        for (case, vanilla) in cases.iter().zip(&answers) {
            let ours = case.click(&mut game, id, &item);
            placed |= ours != "-";
            if *vanilla != "?" && ours != *vanilla {
                wrong.push(format!("{}: {ours} for {vanilla}", case.name));
            }
        }
        let report = format!("{} of {}, {}", wrong.len(), cases.len(), wrong.join("; "));
        if !placed {
            never.insert(name, report);
        } else if !wrong.is_empty() {
            differs.insert(name, report);
        }
    }
    let ours = (0..).map_while(Item::from_id);
    let ours: Vec<Item> = ours.filter(|item| item.block_item().is_some()).collect();
    seen.sort_by_key(|item| item.id());
    assert_eq!(seen, ours, "the items of the file");
    for (name, report) in &differs {
        println!("{name}: {report}");
    }
    assert!(differs.is_empty(), "placed otherwise: {:?}", differs.keys());
    let refused: BTreeSet<&str> = REFUSED
        .iter()
        .flat_map(|(_, names)| names.split(' '))
        .collect();
    let found: BTreeSet<&str> = never.keys().copied().collect();
    let new: Vec<_> = found.difference(&refused).collect();
    for name in &new {
        println!("{name}: {}", never[**name]);
    }
    let gone: Vec<_> = refused.difference(&found).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "newly refused: {new:?}; placed now, to take out of the list: {gone:?}"
    );
}
