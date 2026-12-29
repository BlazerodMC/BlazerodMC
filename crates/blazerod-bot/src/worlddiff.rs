//! What two world folders say, file by file and, in region files, chunk by chunk. Palettes are
//! expanded: only the content counts, not the order in which it was written.
//!
//! Not told, besides the dark light layers which the output counts:
//! - bytes after the end of a gzip stream;
//! - the sign of a zero (`-0.0` equals `0.0`);
//! - a `.mcc` file which no region entry points to;
//! - `*.lock` files;
//! - the chunk timestamps of the region headers.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;

use blazerod_nbt::{Compound, Tag, read_named};
use blazerod_world::ChunkPos;
use blazerod_world::region::RegionStorage;
use serde_json::Value;

use crate::Result;

/// Keys which tell apart the entries of a list: their order means nothing.
const IDENTITIES: [&[&str]; 8] = [
    // A scheduled tick: two blocks may wait at one position.
    &["i", "x", "y", "z"],
    &["Y"],
    &["x", "y", "z"],
    &["UUID"],
    &["pos"],
    &["Slot"],
    &["chunk_pos"],
    &["id", "base"],
];
/// Lists which vanilla writes from a set: their order is not kept from one run to the next.
const SETS: [&str; 2] = ["recipes", "toBeDisplayed"];
/// The light of a section.
const LIGHTS: [&str; 2] = ["BlockLight", "SkyLight"];

/// The chunk which holds an entity, added to it as the entities are compared as one list.
const HOLDER: &str = "(chunk)";

/// One difference of one document: its place without indices, and what differs.
struct Difference {
    path: String,
    detail: String,
}

/// What a world holds: each file and each chunk of each region folder, and what could not be
/// read of them.
#[derive(Default)]
struct Documents {
    found: BTreeMap<String, Tag>,
    unread: Vec<String>,
}

fn documents(world: &Path) -> Result<Documents> {
    let mut documents = Documents::default();
    let mut folders = vec![world.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut regions = Vec::new();
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(world).map_err(|e| e.to_string())?;
            let name = name.to_string_lossy().replace('\\', "/");
            match path.extension().and_then(|e| e.to_str()) {
                Some("mca") => regions.push(name),
                Some("mcc" | "lock") => {}
                _ => {
                    let bytes = fs::read(&path).map_err(|e| format!("{name}: {e}"))?;
                    documents.found.insert(name, document(&bytes));
                }
            }
        }
        if !regions.is_empty() {
            chunks(world, &folder, &regions, &mut documents)?;
        }
    }
    documents.unread.sort();
    Ok(documents)
}

/// The chunks of a region folder, whose files are `regions`.
fn chunks(world: &Path, folder: &Path, regions: &[String], documents: &mut Documents) -> Result {
    let name = folder.strip_prefix(world).map_err(|e| e.to_string())?;
    let name = name.to_string_lossy().replace('\\', "/");
    let mut storage = RegionStorage::read_only(folder);
    for file in regions {
        let first = file.rsplit('/').next().and_then(|file| {
            let (x, z) = file
                .strip_prefix("r.")?
                .strip_suffix(".mca")?
                .split_once('.')?;
            let chunk = |part: &str| part.parse::<i32>().ok()?.checked_mul(32);
            Some(ChunkPos {
                x: chunk(x)?,
                z: chunk(z)?,
            })
        });
        let Some(first) = first else {
            documents
                .unread
                .push(format!("{file}: not the name of a region file"));
            continue;
        };
        // Absent from the list of chunks, without a word.
        if storage
            .check_damaged(first)
            .map_err(|e| format!("{file}: {e}"))?
        {
            documents
                .unread
                .push(format!("{file}: entries set aside as damaged"));
        }
    }
    // Entities move from a chunk to another: they are compared as one list, and the rest of
    // their chunks as any chunk.
    let mut entities = (folder.ends_with("entities")).then(Vec::new);
    for pos in storage.chunks().map_err(|e| format!("{name}: {e}"))? {
        let key = format!("{name} chunk {} {}", pos.x, pos.z);
        let bytes = storage.read(pos).map_err(|e| format!("{key}: {e}"))?;
        let Some(bytes) = bytes else {
            documents.unread.push(format!("{key}: listed, but absent"));
            continue;
        };
        let (mut root, _) = read_named(&bytes, u64::MAX).map_err(|e| format!("{key}: {e}"))?;
        if let (Some(all), Some(Tag::List(entries))) = (&mut entities, root.get("Entities")) {
            all.extend(entries.iter().cloned().map(|mut entity| {
                if let Tag::Compound(entity) = &mut entity {
                    entity.insert(HOLDER, Tag::IntArray(vec![pos.x, pos.z]));
                }
                entity
            }));
            root.insert("Entities", Tag::List(Vec::new()));
        }
        documents.found.insert(key, Tag::Compound(root));
    }
    if let Some(entities) = entities {
        let mut root = Compound::new();
        root.insert("Entities", Tag::List(entities));
        documents.found.insert(name, Tag::Compound(root));
    }
    Ok(())
}

/// The JSON of `stats` and `advancements` as a tag, each type of value apart.
fn json(value: &Value) -> Tag {
    match value {
        Value::Object(entries) => {
            let mut compound = Compound::new();
            for (key, value) in entries {
                compound.insert(key.as_str(), json(value));
            }
            Tag::Compound(compound)
        }
        Value::Array(values) => Tag::List(values.iter().map(json).collect()),
        Value::String(text) => Tag::String(text.as_str().into()),
        Value::Bool(value) => Tag::Byte(i8::from(*value)),
        Value::Number(number) => match number.as_i64() {
            Some(number) => Tag::Long(number),
            None => Tag::Double(number.as_f64().unwrap_or(f64::NAN)),
        },
        Value::Null => Tag::IntArray(Vec::new()),
    }
}

/// Gzipped NBT or JSON when it reads as such, the bytes otherwise.
fn document(bytes: &[u8]) -> Tag {
    let mut plain = Vec::new();
    if flate2::read::GzDecoder::new(bytes)
        .read_to_end(&mut plain)
        .is_ok()
        && let Ok((root, read)) = read_named(&plain, u64::MAX)
        && read == plain.len()
    {
        return Tag::Compound(root);
    }
    match serde_json::from_slice(bytes) {
        Ok(value) => json(&value),
        Err(_) => Tag::ByteArray(bytes.iter().map(|&b| b as i8).collect()),
    }
}

/// The cells of a `{palette, data}` container: entries never cross two longs.
fn cells(container: &Compound, cells: usize, min_bits: u32) -> Option<Vec<&Tag>> {
    let Some(Tag::List(palette)) = container.get("palette") else {
        return None;
    };
    let bits = palette
        .len()
        .next_power_of_two()
        .trailing_zeros()
        .max(min_bits);
    let Some(Tag::LongArray(data)) = container.get("data") else {
        return Some(vec![palette.first()?; cells]);
    };
    // No bits for one entry: `data` is then not what vanilla writes.
    if bits == 0 {
        return None;
    }
    let per_long = (64 / bits) as usize;
    if data.len() != cells.div_ceil(per_long) {
        return None;
    }
    (0..cells)
        .map(|cell| {
            let word = *data.get(cell / per_long)? as u64;
            let index = word >> ((cell % per_long) as u32 * bits) & ((1 << bits) - 1);
            palette.get(index as usize)
        })
        .collect()
}

/// A tag on one line, as SNBT without quotes.
fn write(tag: &Tag, text: &mut String) {
    match tag {
        Tag::Byte(v) => text.push_str(&format!("{v}b")),
        Tag::Short(v) => text.push_str(&format!("{v}s")),
        Tag::Int(v) => text.push_str(&v.to_string()),
        Tag::Long(v) => text.push_str(&format!("{v}L")),
        Tag::Float(v) => text.push_str(&format!("{v}f")),
        Tag::Double(v) => text.push_str(&format!("{v}d")),
        Tag::String(v) => text.push_str(&v.to_string_lossy()),
        Tag::ByteArray(v) => {
            let nonzero = v.iter().filter(|b| **b != 0).count();
            text.push_str(&format!("{} bytes, {nonzero} not zero", v.len()));
        }
        Tag::IntArray(v) => text.push_str(&format!("{v:?}")),
        Tag::LongArray(v) => text.push_str(&format!("{} longs", v.len())),
        Tag::List(values) => {
            text.push('[');
            for value in values {
                write(value, text);
                text.push(',');
            }
            text.push(']');
        }
        Tag::Compound(entries) => {
            text.push('{');
            for (key, value) in entries.iter() {
                text.push_str(&key.to_string_lossy());
                text.push(':');
                write(value, text);
                text.push(',');
            }
            text.push('}');
        }
    }
}

fn whole(tag: &Tag) -> String {
    let mut text = String::new();
    write(tag, &mut text);
    text
}

fn short(tag: &Tag) -> String {
    let mut text = whole(tag);
    if let Some((end, _)) = text.char_indices().nth(200) {
        text.truncate(end);
        text.push_str("...");
    }
    text
}

/// Vanilla leaves out a layer of zeros where our server writes it (`docs/ARCHITECTURE.md`): both
/// say no light. Removes them, then the sections which held nothing else, and counts them.
fn drop_dark_layers(chunk: &mut Tag) -> usize {
    let Tag::Compound(root) = chunk else {
        return 0;
    };
    let Some(Tag::List(sections)) = root.get("sections") else {
        return 0;
    };
    let mut sections = sections.clone();
    let mut dropped = 0;
    for section in &mut sections {
        let Tag::Compound(entries) = section else {
            continue;
        };
        let mut kept = Compound::new();
        let before = dropped;
        for (key, value) in entries.iter() {
            let dark = LIGHTS.iter().any(|light| key.to_string_lossy() == *light)
                && matches!(value, Tag::ByteArray(a) if a.iter().all(|b| *b == 0));
            match dark {
                true => dropped += 1,
                false => {
                    kept.insert(key.clone(), value.clone());
                }
            }
        }
        // A section which held nothing but its dark layers goes with them.
        if dropped > before && kept.len() == 1 && kept.get("Y").is_some() {
            kept = Compound::new();
        }
        *entries = kept;
    }
    sections.retain(|s| !matches!(s, Tag::Compound(c) if c.is_empty()));
    root.insert("sections", Tag::List(sections));
    dropped
}

fn array<T: PartialEq + std::fmt::Display>(a: &[T], b: &[T]) -> Option<String> {
    if a == b {
        return None;
    }
    if a.len() != b.len() {
        return Some(format!("{} values, then {}", a.len(), b.len()));
    }
    let mut differing = a.iter().zip(b).enumerate().filter(|(_, (a, b))| a != b);
    let (at, (first, second)) = differing.next()?;
    let count = differing.count() + 1;
    Some(format!(
        "{count} values, first at {at}: {first}, then {second}"
    ))
}

fn identity<'a>(entry: &'a Tag, keys: &[&str]) -> Option<Vec<&'a Tag>> {
    let Tag::Compound(entry) = entry else {
        return None;
    };
    keys.iter().map(|key| entry.get(key)).collect()
}

struct Walk {
    found: Vec<Difference>,
}

impl Walk {
    fn say(&mut self, path: &str, detail: String) {
        self.found.push(Difference {
            path: path.to_owned(),
            detail,
        });
    }

    fn tag(&mut self, path: &str, a: &Tag, b: &Tag) {
        match (a, b) {
            (Tag::Compound(a), Tag::Compound(b)) => self.compound(path, a, b),
            (Tag::List(a), Tag::List(b)) => self.list(path, a, b),
            (Tag::ByteArray(a), Tag::ByteArray(b)) => self.note(path, array(a, b)),
            (Tag::IntArray(a), Tag::IntArray(b)) => self.note(path, array(a, b)),
            (Tag::LongArray(a), Tag::LongArray(b)) => self.note(path, array(a, b)),
            _ if a == b => {}
            _ => self.say(path, format!("{}, then {}", short(a), short(b))),
        }
    }

    fn note(&mut self, path: &str, detail: Option<String>) {
        if let Some(detail) = detail {
            self.say(path, detail);
        }
    }

    fn compound(&mut self, path: &str, a: &Compound, b: &Compound) {
        let keys: BTreeSet<String> = a
            .iter()
            .chain(b.iter())
            .map(|(key, _)| key.to_string_lossy())
            .collect();
        for key in keys {
            let path = format!("{path}.{key}");
            match (a.get(&key), b.get(&key)) {
                (Some(Tag::Compound(a)), Some(Tag::Compound(b))) => {
                    let (count, min_bits) = match key.as_str() {
                        "block_states" => (4096, 4),
                        "biomes" => (4096, 0),
                        "noise_biomes" => (64, 0),
                        _ => {
                            self.compound(&path, a, b);
                            continue;
                        }
                    };
                    match (cells(a, count, min_bits), cells(b, count, min_bits)) {
                        (Some(a), Some(b)) => self.cells(&path, &a, &b),
                        _ => self.compound(&path, a, b),
                    }
                }
                (Some(Tag::List(a)), Some(Tag::List(b))) if SETS.contains(&key.as_str()) => {
                    let sorted = |list: &[Tag]| -> Vec<String> {
                        let mut all: Vec<String> = list.iter().map(whole).collect();
                        all.sort();
                        all
                    };
                    let (a, b) = (sorted(a), sorted(b));
                    if a != b {
                        self.say(&path, format!("{} entries, then {}", a.len(), b.len()));
                    }
                }
                (Some(a), Some(b)) => self.tag(&path, a, b),
                (Some(a), None) => self.say(&path, format!("removed: {}", short(a))),
                (None, Some(b)) => self.say(&path, format!("added: {}", short(b))),
                (None, None) => {}
            }
        }
    }

    fn cells(&mut self, path: &str, a: &[&Tag], b: &[&Tag]) {
        let mut differing = a.iter().zip(b).enumerate().filter(|(_, (a, b))| a != b);
        if let Some((at, (first, second))) = differing.next() {
            let count = differing.count() + 1;
            let detail = format!(
                "{count} cells, first at {at}: {}, then {}",
                short(first),
                short(second)
            );
            self.say(path, detail);
        }
    }

    fn list(&mut self, path: &str, a: &[Tag], b: &[Tag]) {
        let path = format!("{path}[]");
        let keys = IDENTITIES.iter().find(|keys| {
            let mut entries = a.iter().chain(b).peekable();
            entries.peek().is_some() && entries.all(|e| identity(e, keys).is_some())
        });
        let Some(keys) = keys else {
            if a.len() != b.len() {
                self.say(&path, format!("{} entries, then {}", a.len(), b.len()));
            }
            a.iter().zip(b).for_each(|(a, b)| self.tag(&path, a, b));
            return;
        };
        // Every entry: one name may be there twice, as an entity saved in two chunks.
        let by_key = |list: &'_ [Tag]| {
            let mut all = BTreeMap::<String, Vec<Tag>>::new();
            for entry in list {
                let key = format!("{:?}", identity(entry, keys));
                all.entry(key).or_default().push(entry.clone());
            }
            all
        };
        let (mut a, mut b) = (by_key(a), by_key(b));
        let names: BTreeSet<String> = a.keys().chain(b.keys()).cloned().collect();
        for name in names {
            let mut first = a.remove(&name).unwrap_or_default();
            let mut second = b.remove(&name).unwrap_or_default();
            // The equal ones are matched first.
            first.retain(
                |entry| match second.iter().position(|other| other == entry) {
                    Some(at) => {
                        second.remove(at);
                        false
                    }
                    None => true,
                },
            );
            let paired = first.len().min(second.len());
            first
                .iter()
                .zip(&second)
                .for_each(|(a, b)| self.tag(&path, a, b));
            for entry in &first[paired..] {
                self.say(&path, format!("removed: {}", short(entry)));
            }
            for entry in &second[paired..] {
                self.say(&path, format!("added: {}", short(entry)));
            }
        }
    }
}

/// The kind of a document: its name, without the position of the chunk.
fn kind(name: &str) -> &str {
    name.split_once(" chunk ")
        .map_or(name, |(folder, _)| folder)
}

/// Every difference from the first world to the second, grouped by place: how many times, and the
/// first three, after what was compared and what could not be.
pub fn diff_worlds(first: &Path, second: &Path) -> Result<Vec<String>> {
    let (first, second) = (documents(first)?, documents(second)?);
    let unread: Vec<String> = [("first", first.unread), ("second", second.unread)]
        .into_iter()
        .flat_map(|(world, unread)| {
            unread
                .into_iter()
                .map(move |what| format!("in the {world} world, not compared: {what}"))
        })
        .collect();
    let (mut first, mut second) = (first.found, second.found);
    let mut dark = [0, 0];
    for (count, world) in dark.iter_mut().zip([&mut first, &mut second]) {
        *count = world.values_mut().map(drop_dark_layers).sum();
    }
    let mut groups: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    let mut add = |path: String, example: String| {
        let group = groups.entry(path).or_default();
        group.0 += 1;
        if group.1.len() < 3 {
            group.1.push(example);
        }
    };
    let mut compared = BTreeMap::<&str, usize>::new();
    for (name, a) in &first {
        let Some(b) = second.remove(name) else {
            add(format!("{}: document removed", kind(name)), name.clone());
            continue;
        };
        *compared.entry(kind(name)).or_default() += 1;
        let mut walk = Walk { found: Vec::new() };
        walk.tag("", a, &b);
        for difference in walk.found {
            let path = format!("{}: {}", kind(name), difference.path);
            add(path, format!("{name}: {}", difference.detail));
        }
    }
    for name in second.keys() {
        add(format!("{}: document added", kind(name)), name.clone());
    }
    let mut lines: Vec<String> = compared
        .iter()
        .map(|(kind, count)| format!("compared {count} of {kind}"))
        .collect();
    let [before, after] = dark;
    lines.push(format!(
        "light layers of zeros left out: {before}, then {after}"
    ));
    lines.extend(unread);
    for (path, (count, examples)) in groups {
        lines.push(format!("{count}x {path}"));
        lines.extend(examples.into_iter().map(|e| format!("    {e}")));
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use blazerod_world::ChunkPos;
    use blazerod_world::region::Compression;

    use super::*;
    use crate::server::Scratch;

    fn compound(entries: &[(&str, Tag)]) -> Tag {
        let mut compound = Compound::new();
        for (key, value) in entries {
            compound.insert(*key, value.clone());
        }
        Tag::Compound(compound)
    }

    fn found(first: &Tag, second: &Tag) -> Vec<String> {
        let mut walk = Walk { found: Vec::new() };
        walk.tag("", first, second);
        walk.found.into_iter().map(|d| d.path).collect()
    }

    fn blocks(palette: [&str; 2], data: i64) -> Tag {
        let palette = palette.map(|name| Tag::String(name.into())).to_vec();
        let container = compound(&[
            ("palette", Tag::List(palette)),
            ("data", Tag::LongArray(vec![data; 256])),
        ]);
        compound(&[("block_states", container)])
    }

    #[test]
    fn palettes_in_another_order_say_the_same_blocks() {
        // Four bits an entry: the indices swap with the palette.
        let first = blocks(["air", "stone"], 0x1111_1111_1111_1111);
        let second = blocks(["stone", "air"], 0);
        assert!(found(&first, &second).is_empty());
        let other = blocks(["stone", "air"], 1);
        assert_eq!(found(&first, &other), [".block_states"]);
    }

    #[test]
    fn entries_are_matched_by_what_names_them_and_not_by_their_place() {
        let section = |y| compound(&[("Y", Tag::Byte(y)), ("n", Tag::Byte(y))]);
        let list = |ys: [i8; 2]| Tag::List(ys.map(section).to_vec());
        assert!(found(&list([0, 1]), &list([1, 0])).is_empty());
        assert_eq!(found(&list([0, 1]), &list([0, 2])), ["[]", "[]"]);
    }

    #[test]
    fn only_layers_of_zeros_are_left_out() {
        let layer = |level| Tag::ByteArray(vec![level; 2048]);
        let section = compound(&[
            ("Y", Tag::Byte(0)),
            ("BlockLight", layer(0)),
            ("SkyLight", layer(-1)),
        ]);
        let dark = compound(&[("Y", Tag::Byte(1)), ("BlockLight", layer(0))]);
        let mut chunk = compound(&[("sections", Tag::List(vec![section, dark]))]);
        assert_eq!(drop_dark_layers(&mut chunk), 2);
        let kept = compound(&[("Y", Tag::Byte(0)), ("SkyLight", layer(-1))]);
        assert_eq!(chunk, compound(&[("sections", Tag::List(vec![kept]))]));
    }

    fn chunk(entries: &[(&str, Tag)]) -> Vec<u8> {
        let Tag::Compound(root) = compound(entries) else {
            unreachable!();
        };
        let mut nbt = Vec::new();
        blazerod_nbt::write_named(&root, &mut nbt);
        nbt
    }

    /// A world of one region folder, with these chunks.
    fn world(name: &str, folder: &str, chunks: &[(i32, Vec<u8>)]) -> Scratch {
        let world = Scratch::new(name).unwrap();
        let mut files = RegionStorage::new(world.0.join(folder), Compression::Deflate, false);
        for (x, nbt) in chunks {
            files.write(ChunkPos { x: *x, z: 0 }, nbt).unwrap();
        }
        files.close().unwrap();
        world
    }

    fn said(first: &Scratch, second: &Scratch) -> String {
        diff_worlds(&first.0, &second.0).unwrap().join("\n")
    }

    fn cow(id: i32) -> Tag {
        compound(&[("UUID", Tag::IntArray(vec![id; 4]))])
    }

    #[test]
    fn entries_of_one_name_are_all_kept() {
        let list = |entries: &[Tag]| Tag::List(entries.to_vec());
        let once = list(&[cow(1)]);
        let twice = list(&[cow(1), cow(1)]);
        assert_eq!(found(&once, &twice), ["[]"]);
        assert_eq!(found(&twice, &once), ["[]"]);
        assert!(found(&twice, &twice).is_empty());
        let tick = |i: &str| {
            let at = ["x", "y", "z"].map(|key| (key, Tag::Int(0)));
            let [x, y, z] = at;
            compound(&[x, y, z, ("i", Tag::String(i.into()))])
        };
        let both = list(&[tick("sand"), tick("observer")]);
        assert_eq!(found(&both, &list(&[tick("observer")])), ["[]"]);
    }

    #[test]
    fn what_an_entity_chunk_holds_beside_its_entities_is_compared() {
        let entities = |version, ids: &[i32]| {
            chunk(&[
                ("DataVersion", Tag::Int(version)),
                (
                    "Entities",
                    Tag::List(ids.iter().map(|&id| cow(id)).collect()),
                ),
            ])
        };
        let first = world(
            "diff-entities",
            "entities",
            &[(0, entities(1, &[1])), (1, entities(1, &[2]))],
        );
        let version = world(
            "diff-version",
            "entities",
            &[(0, entities(999, &[1])), (1, entities(1, &[2]))],
        );
        assert!(said(&first, &version).contains(".DataVersion"));
        let moved = world(
            "diff-moved",
            "entities",
            &[(0, entities(1, &[])), (1, entities(1, &[2, 1]))],
        );
        assert!(said(&first, &moved).contains(".Entities[]"));
    }

    #[test]
    fn files_which_are_neither_nbt_nor_json_are_compared_by_their_bytes() {
        let file = |name: &str, bytes: &[u8]| {
            let world = Scratch::new(name).unwrap();
            fs::write(world.0.join("icon.png"), bytes).unwrap();
            world
        };
        let first = file("diff-bytes-1", &[0x89, 0x80, 0x81]);
        let second = file("diff-bytes-2", &[0x89, 0x90, 0x91]);
        assert!(said(&first, &second).contains("1x icon.png"));
        let number = file("diff-number", b"{\"v\":5}");
        let text = file("diff-text", b"{\"v\":\"5\"}");
        assert!(said(&number, &text).contains(".v"));
    }

    /// Two worlds with the same damage are equal in what they give, but not wholly compared.
    #[test]
    fn entries_set_aside_as_damaged_are_said() {
        let damaged = |name: &str| {
            let chunk = chunk(&[("DataVersion", Tag::Int(1))]);
            let world = world(name, "region", &[(0, chunk)]);
            let file = world.0.join("region/r.0.0.mca");
            let mut bytes = fs::read(&file).unwrap();
            // The entry of chunk (5, 0) points past the end.
            bytes[20..24].copy_from_slice(&(5000_u32 << 8 | 1).to_be_bytes());
            fs::write(&file, bytes).unwrap();
            world
        };
        let said = said(&damaged("diff-damaged-1"), &damaged("diff-damaged-2"));
        assert!(
            said.contains("first world, not compared: region/r.0.0.mca"),
            "{said}"
        );
        assert!(
            said.contains("second world, not compared: region/r.0.0.mca"),
            "{said}"
        );
    }

    #[test]
    fn a_container_which_cannot_be_read_as_cells_is_compared_as_it_is() {
        let biomes = |data: Option<i64>| {
            let mut entries = vec![("palette", Tag::List(vec![Tag::String("plains".into())]))];
            if let Some(word) = data {
                entries.push(("data", Tag::LongArray(vec![word])));
            }
            compound(&[("biomes", compound(&entries))])
        };
        assert_eq!(found(&biomes(Some(0)), &biomes(None)), [".biomes.data"]);
    }
}
