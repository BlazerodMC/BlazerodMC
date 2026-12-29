use blazerod_data::recipes::SMELTING;

use blazerod_nbt::Compound;

use super::*;
use crate::block::cases;

fn item(name: &str) -> Item {
    Item::from_name(&format!("minecraft:{name}")).unwrap()
}

fn stack(name: &str, count: &str) -> Slot {
    match name {
        "-" => Slot::Empty,
        name => Slot::Stack(Stack::plain(item(name), count.parse().unwrap())),
    }
}

/// A stack which sets the components `components`.
fn patched(name: &str, count: i32, key: &str, value: Tag) -> Slot {
    let mut components = Compound::new();
    components.insert(key, value);
    let mut raw = Stack::plain(item(name), 1).entry();
    raw.insert("components", Tag::Compound(components));
    Slot::Stack(Stack::new(item(name), count, raw))
}

fn cooking_fuel(burn: Tag, speed: Tag) -> Tag {
    let mut fuel = Compound::new();
    fuel.insert("burn_time", burn);
    fuel.insert("speed_multiplier", speed);
    Tag::Compound(fuel)
}

fn state(furnace: &Furnace, slots: &[Slot; SLOTS], lit: bool, dropped: &[Stack]) -> String {
    let path = |name: &str| name.strip_prefix("minecraft:").unwrap_or(name).to_owned();
    let mut line = format!(
        "= {} {} {} {} {:?}",
        furnace.lit_time_remaining,
        furnace.lit_total_time,
        furnace.cooking_time_spent,
        furnace.cooking_total_time,
        furnace.speed_multiplier
    );
    for slot in slots {
        match slot {
            Slot::Stack(stack) => {
                line += &format!(" {} {}", path(stack.kind.item.name()), stack.count);
            }
            _ => line += " - 0",
        }
    }
    line += &format!(" {lit}");
    for (name, count) in &furnace.recipes_used {
        line += &format!(" used:{}={count}", path(name));
    }
    for stack in dropped {
        line += &format!(" dropped:{}={}", path(stack.kind.item.name()), stack.count);
    }
    line
}

/// `AbstractFurnaceBlockEntity.serverTick` and `setItem`, as vanilla's classes run the same steps.
#[test]
fn ticks_like_vanilla() {
    let mut kind = FurnaceKind::Furnace;
    let mut furnace = Furnace::default();
    let mut slots: [Slot; SLOTS] = Default::default();
    let mut lit = false;
    let mut dropped = Vec::new();
    let mut title = "";
    for (number, line) in include_str!("tick_vectors.txt").lines().enumerate() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "#" => title = &line[2..],
            "new" => {
                kind =
                    FurnaceKind::of(Block::from_name(&format!("minecraft:{}", words[1])).unwrap())
                        .unwrap();
                furnace = Furnace::default();
                slots = Default::default();
                lit = false;
            }
            "set" | "put" => {
                let slot: usize = words[1].parse().unwrap();
                let new = stack(words[2], words[3]);
                let was = std::mem::replace(&mut slots[slot], new);
                if words[0] == "set" && slot == INPUT {
                    furnace.input_set(kind, &was, &slots[INPUT]);
                }
            }
            "fuel" => {
                let fuel = cooking_fuel(
                    Tag::Int(words[3].parse().unwrap()),
                    Tag::Float(words[4].parse().unwrap()),
                );
                let count = words[2].parse().unwrap();
                slots[FUEL] = patched(words[1], count, "minecraft:cooking_fuel", fuel);
            }
            // As loading sets them.
            "counters" => {
                let number = |at: usize| words[at].parse().unwrap();
                furnace.lit_time_remaining = number(1);
                furnace.lit_total_time = number(2);
                furnace.cooking_time_spent = number(3);
                furnace.cooking_total_time = number(4);
                lit = furnace.lit_time_remaining > 0;
            }
            "tick" => {
                for _ in 0..words[1].parse().unwrap() {
                    let ticked = furnace.tick(kind, &mut slots);
                    lit = ticked.lit.unwrap_or(lit);
                    dropped.extend(ticked.dropped);
                }
            }
            _ => {
                let ours = state(&furnace, &slots, lit, &dropped);
                assert_eq!(ours, line, "{title}, line {}", number + 1);
                dropped.clear();
            }
        }
    }
}

/// The fuels of vanilla 26.4.1 (`ItemStack.getBurnDuration` in each furnace, through a small Java
/// program outside the repository) are pinned by their digests. A line is an item, its ticks and
/// speed in a furnace, then in a blast furnace or a smoker.
#[test]
fn every_fuel_burns_like_vanilla() {
    let mut lines = Vec::new();
    for item in (1..).map_while(Item::from_id) {
        let name = item.name().trim_start_matches("minecraft:");
        let slot = stack(name, "1");
        let (ticks, speed) = FurnaceKind::Furnace.fuel(&slot);
        let blast = FurnaceKind::BlastFurnace.fuel(&slot);
        assert_eq!(FurnaceKind::Smoker.fuel(&slot), blast, "{name}");
        if (ticks, speed) != (0, 1.0) || blast != (0, 1.0) {
            let (fast, faster) = blast;
            lines.push(format!("{name} {ticks} {speed:?} {fast} {faster:?}"));
        }
    }
    for shown in [
        "oak_planks 300 1.0 150 2.0",
        "oak_slab 150 1.0 75 2.0",
        "stick 100 1.0 50 2.0",
        "white_carpet 67 1.0 33 2.0",
        "bamboo 50 1.0 25 2.0",
        "coal 1600 1.0 800 2.0",
        "coal_block 16000 1.0 8000 2.0",
        "dried_kelp_block 4001 1.0 2000 2.0",
        "blaze_rod 2400 1.0 1200 2.0",
        "lava_bucket 20000 1.0 10000 2.0",
    ] {
        assert!(lines.iter().any(|line| line == shown), "{shown}");
    }
    cases::check(
        "fuels",
        &lines,
        50,
        &[
            0x5010b18ea64378eb,
            0xcbd8e435471cc9f1,
            0x69636bcb2c854a62,
            0x898d62cf5a51aa4f,
            0x01156be99de22784,
            0xa664628d36379ff6,
            0x25668696321b6363,
        ],
    );
}

#[test]
fn a_stack_says_what_fuel_it_is() {
    let fuel = |slot: &Slot| FurnaceKind::BlastFurnace.fuel(slot);
    let named = cooking_fuel(
        Tag::String("minecraft:cooking/time_coal".into()),
        Tag::String("cooking/speed_default".into()),
    );
    let dirt = patched("dirt", 1, "minecraft:cooking_fuel", named);
    assert_eq!(fuel(&dirt), (800, 2.0));
    let removed = patched(
        "coal",
        1,
        "!minecraft:cooking_fuel",
        Tag::Compound(Compound::new()),
    );
    assert_eq!(fuel(&removed), (0, 1.0));
    for field in ["burn_time", "speed_multiplier"] {
        let mut alone = Compound::new();
        alone.insert(field, Tag::Int(2));
        let coal = patched("coal", 1, "cooking_fuel", Tag::Compound(alone));
        assert_eq!(fuel(&coal), (0, 1.0), "{field}");
    }
    let unreadable = patched("coal", 1, "cooking_fuel", Tag::Int(5));
    assert_eq!(fuel(&unreadable), (0, 1.0));
}

#[test]
fn each_furnace_has_its_recipes() {
    let takes = |kind: FurnaceKind, name| kind.recipe(&stack(name, "1")).map(|r| r.result);
    assert_eq!(
        takes(FurnaceKind::Furnace, "beef"),
        Some(item("cooked_beef"))
    );
    assert_eq!(
        takes(FurnaceKind::Smoker, "beef"),
        Some(item("cooked_beef"))
    );
    assert_eq!(takes(FurnaceKind::BlastFurnace, "beef"), None);
    assert_eq!(takes(FurnaceKind::Smoker, "raw_iron"), None);
    assert_eq!(
        takes(FurnaceKind::BlastFurnace, "raw_iron"),
        Some(item("iron_ingot"))
    );
    assert_eq!(SMELTING.len(), 73);
    assert_eq!(recipes::BLASTING.len(), 25);
    assert_eq!(recipes::SMOKING.len(), 9);
    assert_eq!(recipes::CAMPFIRE_COOKING.len(), 9);
}

/// `createExperience`: the fraction of a point is drawn.
#[test]
fn a_fraction_of_experience_is_a_chance_of_a_point() {
    let used = |count| {
        let mut furnace = super::Furnace::default();
        let name = "minecraft:iron_ingot_from_smelting_raw_iron";
        furnace.recipes_used.insert(name.to_owned(), count);
        furnace
            .recipes_used
            .insert("minecraft:not_a_recipe".to_owned(), 5);
        furnace
    };
    // 3 at 0.7: 2 points and one chance in ten.
    for (draw, points) in [(0.05, 3), (0.5, 2)] {
        let mut furnace = used(3);
        assert_eq!(furnace.take_experience(|| draw), points);
        assert!(furnace.recipes_used.is_empty());
    }
    // A file may say anything.
    assert_eq!(used(-10).take_experience(|| 0.5), 0);
    assert!(used(i32::MAX).take_experience(|| 0.5) > 1_000_000);
}
