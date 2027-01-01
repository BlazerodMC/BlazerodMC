//! What vanilla's worlds hold, as lines of text, and what ours hold said the same way.

use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;

fn named(compound: &Compound, key: &str) -> String {
    match compound.get(key) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        other => panic!("{key}: {other:?}"),
    }
}

/// One bastion of `bastions.txt`: the four of a world of seed 2 which vanilla 26.4.1 made
/// and saved, with the chunks they lie in, their chests and spawners, and their creatures.
pub(crate) struct Bastion {
    pub(crate) kind: &'static str,
    pub(crate) chunks: Vec<ChunkPos>,
    wanted: Vec<&'static str>,
}

impl Bastion {
    /// Without its creatures.
    pub(crate) fn chests_and_spawners(mut self) -> Self {
        self.wanted.retain(|line| line.starts_with("minecraft:"));
        self
    }

    /// Panics unless `found` is what vanilla's holds, each once.
    pub(crate) fn holds(mut self, mut found: Vec<String>) {
        found.sort();
        self.wanted.sort_unstable();
        let missing = self.wanted.iter().copied();
        let missing: Vec<_> = missing.filter(|l| !found.iter().any(|f| f == l)).collect();
        let more: Vec<_> = found
            .iter()
            .filter(|l| !self.wanted.contains(&l.as_str()))
            .collect();
        assert!(
            found == self.wanted,
            "{}: {} for {}, missing {:#?}, more {:#?}",
            self.kind,
            found.len(),
            self.wanted.len(),
            &missing[..missing.len().min(10)],
            &more[..more.len().min(10)]
        );
    }
}

pub(crate) fn bastions() -> Vec<Bastion> {
    let mut all: Vec<Bastion> = Vec::new();
    for line in include_str!("bastions.txt").lines() {
        let (first, rest) = line.split_once(' ').unwrap();
        match first {
            "rect" => {
                let words: Vec<&str> = rest.split(' ').collect();
                let number = |i: usize| words[i].parse::<i32>().unwrap();
                let chunks = (number(1)..=number(3))
                    .flat_map(|x| (number(2)..=number(4)).map(move |z| ChunkPos { x, z }))
                    .collect();
                all.push(Bastion {
                    kind: words[0],
                    chunks,
                    wanted: Vec::new(),
                });
            }
            "creature" => {
                let (kind, creature) = rest.split_once(' ').unwrap();
                let of = all.iter_mut().find(|bastion| bastion.kind == kind);
                of.unwrap().wanted.push(creature);
            }
            _ => all.last_mut().unwrap().wanted.push(rest),
        }
    }
    assert_eq!(all.len(), 4);
    all
}

/// A creature as the line of `bastions.txt` says it: kind, place, yaw, age, hand, armor and
/// home.
pub(crate) fn creature_line(entity: &Compound) -> String {
    let word = |tag: Option<&Tag>| match tag {
        Some(Tag::String(text)) => text.to_string_lossy().replace("minecraft:", ""),
        _ => "-".into(),
    };
    let compound = |of: &Compound, key: &str| match of.get(key) {
        Some(Tag::Compound(found)) => found.clone(),
        _ => Compound::new(),
    };
    let numbers = |key: &str| match entity.get(key) {
        Some(Tag::List(list)) => list.clone(),
        _ => panic!("no {key} in {entity:?}"),
    };
    let pos: Vec<f64> = numbers("Pos")
        .iter()
        .map(|tag| match tag {
            Tag::Double(value) => *value,
            _ => panic!("{tag:?}"),
        })
        .collect();
    let Some(&Tag::Float(yaw)) = numbers("Rotation").first() else {
        panic!("no yaw");
    };
    let baby = matches!(entity.get("IsBaby"), Some(Tag::Byte(1)))
        || matches!(entity.get("Age"), Some(Tag::Int(age)) if *age < 0);
    let worn = compound(entity, "equipment");
    let item = |slot: &str| word(compound(&worn, slot).get("id"));
    let mut armor: Vec<String> = ["head", "chest", "legs", "feet"]
        .map(item)
        .into_iter()
        .filter(|item| item != "-")
        .collect();
    armor.sort();
    let home = compound(
        &compound(&compound(entity, "Brain"), "memories"),
        "minecraft:home",
    );
    let home = match compound(&home, "value").get("pos") {
        Some(Tag::IntArray(at)) => format!("{},{},{}", at[0], at[1], at[2]),
        _ => "-".into(),
    };
    assert!(
        matches!(entity.get("PersistenceRequired"), Some(Tag::Byte(1))),
        "{entity:?}"
    );
    format!(
        "{} {:.2} {:.1} {:.2} {:.1} {} {} {} {home}",
        word(entity.get("id")),
        pos[0],
        pos[1],
        pos[2],
        yaw,
        if baby { "baby" } else { "adult" },
        item("mainhand"),
        if armor.is_empty() {
            "-".into()
        } else {
            armor.join(",")
        },
    )
}

/// A chest or spawner as the line of `bastions.txt` says it.
pub(crate) fn block_line(entity: &Compound) -> String {
    let number = |key: &str| match entity.get(key) {
        Some(&Tag::Int(value)) => value,
        _ => panic!("no {key} in {entity:?}"),
    };
    let mut line = format!(
        "{} {} {} {}",
        named(entity, "id"),
        number("x"),
        number("y"),
        number("z")
    );
    if let Some(Tag::String(table)) = entity.get("LootTable") {
        line += &format!(" LootTable={}", table.to_string_lossy());
    }
    if let Some(Tag::Long(seed)) = entity.get("LootTableSeed") {
        line += &format!(" LootTableSeed={seed}");
    }
    if let Some(Tag::Compound(data)) = entity.get("SpawnData")
        && let Some(Tag::Compound(mob)) = data.get("entity")
    {
        line += &format!(" mob={}", named(mob, "id"));
    }
    line
}
