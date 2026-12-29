//! What a held stack does to a block (`component/Tool`): the `tool` component of the stack, or the
//! one its item has by default.

use blazerod_data::synced::{ENCHANTMENT, TAGS};
use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use crate::inventory::Stack;
use crate::player::{codec_int, number};

/// The `tool` component, as far as one block is concerned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Against {
    /// `Tool.getMiningSpeed`: of the first rule that matches and gives a speed.
    pub speed: f32,
    /// `Tool.isCorrectForDrops`: of the first rule that matches and says so.
    pub correct: bool,
    pub damage_per_block: i32,
    /// `can_destroy_blocks_in_creative`.
    pub destroys_in_creative: bool,
    /// The stack has a `tool` component.
    pub is_tool: bool,
}

const BARE: Against = Against {
    speed: 1.0,
    correct: false,
    damage_per_block: 0,
    destroys_in_creative: true,
    is_tool: false,
};

/// The components of a stack, as its file writes them.
pub(crate) fn components(stack: Option<&Stack>) -> Option<&Compound> {
    match stack?.kind.raw.get("components") {
        Some(Tag::Compound(components)) => Some(components),
        _ => None,
    }
}

/// The level of the enchantment `name` on a stack, 0 without it.
pub(crate) fn enchantment(stack: Option<&Stack>, name: &str) -> i32 {
    let list = components(stack).and_then(|c| c.get("minecraft:enchantments"));
    let Some(Tag::Compound(levels)) = list else {
        return 0;
    };
    levels
        .iter()
        .find(|(key, _)| {
            Identifier::parse(&key.to_string_lossy()).is_ok_and(|id| id.as_str() == name)
        })
        .and_then(|(_, level)| codec_int(level))
        .filter(|level| (1..=255).contains(level))
        .unwrap_or(0)
}

/// Each enchantment of a stack with its level.
pub(crate) fn enchantments(stack: Option<&Stack>) -> Vec<(&'static str, i32)> {
    let names = ENCHANTMENT.registry.entries.iter().copied();
    names
        .map(|name| (name, enchantment(stack, name)))
        .filter(|&(_, level)| level > 0)
        .collect()
}

/// `item` is that of `stack`, air for an empty hand.
#[must_use]
pub fn against(stack: Option<&Stack>, item: Item, block: Block) -> Against {
    if let Some(components) = components(stack) {
        if components.get("!minecraft:tool").is_some() {
            return BARE;
        }
        // Vanilla does not load a stack with a component that cannot be read: here the item's one
        // then applies.
        if let Some(Tag::Compound(tool)) = components.get("minecraft:tool")
            && let Some(read) = written(tool, block)
        {
            return read;
        }
    }
    of_item(item, block)
}

/// The default `tool` component of `item`.
#[must_use]
pub fn of_item(item: Item, block: Block) -> Against {
    let Some(tool) = item.defaults().tool else {
        return BARE;
    };
    let matching = || {
        let rules = tool.rules.iter();
        rules.filter(move |rule| rule.blocks.iter().any(|set| contains(set, block)))
    };
    Against {
        speed: matching()
            .find_map(|rule| rule.speed)
            .unwrap_or(tool.default_mining_speed),
        correct: matching().find_map(|rule| rule.correct).unwrap_or(false),
        damage_per_block: tool.damage_per_block,
        destroys_in_creative: tool.destroys_in_creative,
        is_tool: true,
    }
}

/// `Tool.CODEC` from the file.
fn written(tool: &Compound, block: Block) -> Option<Against> {
    let Some(Tag::List(rules)) = tool.get("rules") else {
        return None;
    };
    let (mut speed, mut correct) = (None, None);
    for rule in rules {
        let Tag::Compound(rule) = rule else {
            return None;
        };
        let matches = match rule.get("blocks")? {
            Tag::String(set) => contains(&set.to_string_lossy(), block),
            Tag::List(sets) => sets
                .iter()
                .any(|set| matches!(set, Tag::String(s) if contains(&s.to_string_lossy(), block))),
            _ => return None,
        };
        if matches {
            speed = speed.or_else(|| rule.get("speed").and_then(number).map(|s| s as f32));
            correct = correct.or_else(|| {
                let written = rule.get("correct_for_drops").and_then(number);
                written.map(|value| value != 0.0)
            });
        }
    }
    let default = tool.get("default_mining_speed").and_then(number);
    let damage = tool.get("damage_per_block").and_then(codec_int);
    let creative = tool.get("can_destroy_blocks_in_creative").and_then(number);
    Some(Against {
        speed: speed.unwrap_or_else(|| default.map_or(1.0, |d| d as f32)),
        correct: correct.unwrap_or(false),
        damage_per_block: damage.filter(|&d| d >= 0).unwrap_or(1),
        destroys_in_creative: creative.is_none_or(|value| value != 0.0),
        is_tool: true,
    })
}

/// `set` is a block name or a `#` tag.
pub(crate) fn contains(set: &str, block: Block) -> bool {
    let Some(tag) = set.strip_prefix('#') else {
        return Block::from_name(set) == Some(block);
    };
    let tags = TAGS.iter().find(|t| t.registry == "minecraft:block");
    let ids = tags.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
    ids.is_some_and(|t| t.1.contains(&block.id()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::block::cases;

    /// `ItemStack.getDestroySpeed` of vanilla 26.4.1 for every item on the default state of every
    /// block, where it is not 1, is pinned by its digests: a small Java program outside the
    /// repository gave it, without a server. A line is an item, the bits of a speed, the blocks.
    #[test]
    fn every_item_mines_every_block_as_fast_as_vanilla_says() {
        let blocks: Vec<Block> = (0..).map_while(Block::from_id).collect();
        let mut lines = Vec::new();
        for item in (0..).map_while(Item::from_id) {
            let mut speeds: BTreeMap<u32, Vec<String>> = BTreeMap::new();
            for &block in &blocks {
                let speed = of_item(item, block).speed;
                if speed != 1.0 {
                    let with = speeds.entry(speed.to_bits()).or_default();
                    with.push(block.id().to_string());
                }
            }
            for (bits, blocks) in speeds {
                lines.push(format!("{} {bits} {}", item.id(), blocks.join(",")));
            }
        }
        for (item, block, speed) in [
            ("wooden_pickaxe", "stone", 2.0),
            ("wooden_pickaxe", "oak_planks", 1.0),
            ("stone_sword", "oak_leaves", 1.5),
            ("iron_sword", "cobweb", 15.0),
            ("copper_sword", "bamboo_sapling", f32::MAX),
            ("golden_shovel", "grass_block", 12.0),
            ("netherite_axe", "oak_planks", 9.0),
            ("diamond_hoe", "oak_leaves", 8.0),
            ("shears", "vine", 2.0),
            ("shears", "white_wool", 5.0),
        ] {
            let ours = of_item(
                Item::from_name(&format!("minecraft:{item}")).unwrap(),
                Block::from_name(&format!("minecraft:{block}")).unwrap(),
            );
            assert_eq!(ours.speed, speed, "{item} on {block}");
        }
        cases::check(
            "speeds",
            &lines,
            10,
            &[
                0xe1ca01353433647a,
                0xdaac180d4ccd90b4,
                0x33423c614b755ccb,
                0x8cd6dc31856df78c,
                0x042f1ab244807c9d,
                0x70d9b78abc7382a2,
            ],
        );
    }

    #[test]
    fn a_tool_component_of_the_stack_replaces_that_of_the_item() {
        let stack = |components: Compound| {
            let mut raw = Compound::new();
            raw.insert("id", Tag::String("minecraft:stick".into()));
            raw.insert("components", Tag::Compound(components));
            let mut file = Compound::new();
            raw.insert("Slot", Tag::Byte(0));
            file.insert("Inventory", Tag::List(vec![Tag::Compound(raw)]));
            match &crate::inventory::Inventory::read(&file).slots[0] {
                crate::inventory::Slot::Stack(stack) => stack.clone(),
                other => panic!("{other:?}"),
            }
        };
        let mut rule = Compound::new();
        rule.insert("blocks", Tag::String("#minecraft:logs".into()));
        rule.insert("speed", Tag::Float(7.0));
        rule.insert("correct_for_drops", Tag::Byte(1));
        let mut tool = Compound::new();
        // The first rule that gives a value wins.
        let mut after = Compound::new();
        after.insert("blocks", Tag::String("minecraft:oak_log".into()));
        after.insert("speed", Tag::Float(3.0));
        let rules = vec![Tag::Compound(rule), Tag::Compound(after)];
        tool.insert("rules", Tag::List(rules));
        tool.insert("default_mining_speed", Tag::Float(2.0));
        tool.insert("can_destroy_blocks_in_creative", Tag::Byte(0));
        let mut components = Compound::new();
        components.insert("minecraft:tool", Tag::Compound(tool));
        let mut levels = Compound::new();
        for (name, level) in [("efficiency", 255), ("unbreaking", 256), ("mending", 0)] {
            levels.insert(format!("minecraft:{name}").as_str(), Tag::Int(level));
        }
        components.insert("minecraft:enchantments", Tag::Compound(levels));
        let written = stack(components);
        let level = |name| enchantment(Some(&written), name);
        assert_eq!(level("minecraft:efficiency"), 255);
        assert_eq!(level("minecraft:unbreaking"), 0);
        assert_eq!(level("minecraft:mending"), 0);
        let item = written.kind.item;
        let log = against(Some(&written), item, Block::OAK_LOG);
        assert_eq!((log.speed, log.correct), (7.0, true));
        let stone = against(Some(&written), item, Block::STONE);
        assert_eq!((stone.speed, stone.correct), (2.0, false));
        assert_eq!(
            (stone.damage_per_block, stone.destroys_in_creative),
            (1, false)
        );

        let mut removed = Compound::new();
        removed.insert("!minecraft:tool", Tag::Compound(Compound::new()));
        let pickaxe = Item::from_name("minecraft:iron_pickaxe").unwrap();
        let bare = against(Some(&stack(removed)), pickaxe, Block::STONE);
        assert_eq!(bare, BARE);
    }
}
