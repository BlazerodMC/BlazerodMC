//! The advancements of the five tabs (`AdvancementTree`): what the screen shows of each and
//! which follows which.

use std::sync::LazyLock;

use blazerod_data::{ADVANCEMENTS, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_text::Text;
use serde_json::Value;

use crate::inventory::Stack;

#[derive(Debug)]
pub(crate) struct Display {
    /// In network NBT.
    pub title: Vec<u8>,
    pub description: Vec<u8>,
    pub icon: Stack,
    /// `AdvancementType`: task, challenge, goal.
    pub frame: i32,
    pub toast: bool,
    pub hidden: bool,
    pub background: Option<String>,
}

#[derive(Debug)]
pub(crate) struct Node {
    pub id: &'static str,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub display: Option<Display>,
    /// Done when one criterion of each group is met.
    pub requirements: Vec<Vec<String>>,
    pub telemetry: bool,
    /// Where it stands in its tab: the depth, then the row.
    pub at: [f32; 2],
}

impl Node {
    /// `AdvancementRequirements.test`: whether the criteria which `met` says are enough.
    pub(crate) fn done(&self, met: impl Fn(&str) -> bool) -> bool {
        !self.requirements.is_empty()
            && self
                .requirements
                .iter()
                .all(|group| group.iter().any(|one| met(one)))
    }
}

/// Every advancement, by name, with its place on the screen.
pub(crate) static TREE: LazyLock<Vec<Node>> = LazyLock::new(|| {
    let mut tree = read(ADVANCEMENTS);
    super::layout::place(&mut tree);
    tree
});

/// An icon's components are made of names, lists and small numbers.
fn tag(value: &Value) -> Tag {
    match value {
        Value::Bool(value) => Tag::Byte(i8::from(*value)),
        Value::Number(value) => value
            .as_i64()
            .and_then(|value| i32::try_from(value).ok())
            .map_or_else(|| Tag::Double(value.as_f64().unwrap_or(0.0)), Tag::Int),
        Value::Array(values) => Tag::List(values.iter().map(tag).collect()),
        Value::Object(values) => {
            let mut compound = Compound::new();
            for (name, value) in values {
                compound.insert(name.as_str(), tag(value));
            }
            Tag::Compound(compound)
        }
        Value::String(value) => Tag::String(value.as_str().into()),
        Value::Null => Tag::Compound(Compound::new()),
    }
}

/// A text component of the data, as the network writes it.
fn text(value: &Value) -> Option<Vec<u8>> {
    let text = Text::from_json(&value.to_string()).0?;
    let mut bytes = Vec::new();
    blazerod_nbt::write_network(Some(&text.to_nbt()), &mut bytes).ok()?;
    Some(bytes)
}

fn display(value: &Value) -> Option<Display> {
    let icon = value.get("icon")?;
    let item = Item::from_name(icon.get("id")?.as_str()?)?;
    let mut raw = Compound::new();
    if let Some(components) = icon.get("components") {
        raw.insert("components", tag(components));
    }
    let flag = |name, default| value.get(name).and_then(Value::as_bool).unwrap_or(default);
    let frame = value.get("frame").and_then(Value::as_str);
    Some(Display {
        title: text(value.get("title")?)?,
        description: text(value.get("description")?)?,
        icon: Stack::new(item, 1, raw),
        frame: match frame {
            Some("challenge") => 1,
            Some("goal") => 2,
            _ => 0,
        },
        toast: flag("show_toast", true),
        hidden: flag("hidden", false),
        background: value
            .get("background")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// The nodes of `entries`, linked to their parents; one whose parent is unknown is a root.
fn read(entries: &'static [(&'static str, &'static str)]) -> Vec<Node> {
    let mut parents = Vec::new();
    let mut tree = Vec::new();
    for &(id, json) in entries {
        let value: Value = match serde_json::from_str(json) {
            Ok(value) => value,
            Err(error) => {
                log::error!("Failed to read the advancement {id}: {error}");
                continue;
            }
        };
        let strings = |list: &Value| -> Vec<String> {
            let list = list.as_array().into_iter().flatten();
            list.filter_map(|one| one.as_str().map(str::to_owned))
                .collect()
        };
        let requirements = match value.get("requirements").and_then(Value::as_array) {
            Some(groups) => groups.iter().map(strings).collect(),
            // Every criterion is needed where none are said.
            None => {
                let criteria = value.get("criteria").and_then(Value::as_object);
                let criteria = criteria.into_iter().flatten();
                criteria.map(|(name, _)| vec![name.clone()]).collect()
            }
        };
        parents.push(
            value
                .get("parent")
                .and_then(Value::as_str)
                .map(str::to_owned),
        );
        tree.push(Node {
            id,
            parent: None,
            children: Vec::new(),
            display: value.get("display").and_then(display),
            requirements,
            telemetry: value.get("sends_telemetry_event") == Some(&Value::Bool(true)),
            at: [0.0; 2],
        });
    }
    for (at, parent) in parents.into_iter().enumerate() {
        let parent = parent.and_then(|name| tree.iter().position(|node| node.id == name));
        tree[at].parent = parent;
        if let Some(parent) = parent {
            tree[parent].children.push(at);
        }
    }
    tree
}

/// `AdvancementVisibilityEvaluator`: which nodes the screen of a player shows, for those
/// `done` says are done. A node shows when it or one below it is done, or when a done one is
/// at most two above it with nothing hidden between.
pub(crate) fn visible(tree: &[Node], done: &[bool]) -> Vec<bool> {
    let mut shown = vec![false; tree.len()];
    for (at, node) in tree.iter().enumerate() {
        if node.parent.is_none() {
            walk(tree, done, at, &mut Vec::new(), &mut shown);
        }
    }
    shown
}

/// Whether `at` or one below it is done. `above` holds, for each node from the root, whether
/// it shows (`Some(true)`), hides (`Some(false)`) or says nothing of those below it.
fn walk(
    tree: &[Node],
    done: &[bool],
    at: usize,
    above: &mut Vec<Option<bool>>,
    shown: &mut [bool],
) -> bool {
    let rule = match &tree[at].display {
        None => Some(false),
        Some(_) if done[at] => Some(true),
        Some(display) => display.hidden.then_some(false),
    };
    above.push(rule);
    let mut any = done[at];
    for &child in &tree[at].children {
        any |= walk(tree, done, child, above, shown);
    }
    let near = above.iter().rev().take(3).find_map(|rule| *rule);
    shown[at] = any || near == Some(true);
    above.pop();
    any
}
