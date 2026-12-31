//! The command tree and `/help` against vanilla's, one file a command in `../vanilla_tree/`
//! so that two new commands touch no line in common.
//!
//! The files were written by vanilla's own classes, called by a Java program outside the
//! repository: its command tree pruned to our commands, in its order, in the packet it sends
//! to each permission level. A file holds `help`, its `/help` line of the console, then one
//! line a node: the lowest level which is sent it, its path, what it does and its parser.
//! `roots.txt` names every command of vanilla in the order it has them.
//!
//! The rules of `/gamerule` alone have no order in vanilla, which reads them from a map by
//! identity, so that it changes at each start: they are written by name, and compared as a set
//! (`by_name`).
//!
//! `execute.txt` holds the part of the command which is served: the lines of vanilla's for
//! `run`, `if` and `unless` on blocks, entities and scores, `store` in a score, `as`, `at`, `positioned` without `over`,
//! `rotated`, `facing`, `align`, `anchored`, `in`,
//! and a `help` line cut to the same.
//!
//! One difference is written into them: the targets of `ban-ip` and `pardon-ip` can hold an
//! IPv6 address here (`docs/ARCHITECTURE.md`).

use std::fmt::Write as _;
use std::path::PathBuf;

use super::*;

const LEVELS: [u8; 4] = [0, 2, 3, 4];

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/game/commands/vanilla_tree")
}

/// The commands which have a file, in vanilla's order, with what it holds.
fn files() -> Vec<(String, String)> {
    let folder = folder();
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
    let all = read("roots.txt").unwrap();
    let found: Vec<(String, String)> = all
        .lines()
        .filter_map(|name| Some((name.to_owned(), read(&format!("{name}.txt"))?)))
        .collect();
    // A file under a name which vanilla does not have would be read by nobody.
    let count = std::fs::read_dir(&folder).unwrap().count();
    assert_eq!(
        found.len() + 1,
        count,
        "a file without a command of vanilla"
    );
    found
}

fn packet(body: &str) -> blazerod_protocol::commands::Commands<'static> {
    let bytes: Vec<u8> = (0..body.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&body[at..at + 2], 16).unwrap())
        .collect();
    let Ok(Packet::Commands(commands)) = Packet::decode(bytes.leak()) else {
        panic!("not a command tree");
    };
    commands
}

/// A line for `node` and each node below it, depth first.
fn lines(nodes: &[Node], at: i32, path: &str, into: &mut Vec<String>) {
    let node = &nodes[at as usize];
    let name = match &node.kind {
        NodeKind::Root => String::new(),
        NodeKind::Literal(name) => name.0.to_string(),
        NodeKind::Argument { name, .. } => format!("<{}>", name.0),
    };
    let path = format!("{path} {name}").trim_start().to_owned();
    let mut line = path.clone();
    if node.executable {
        line.push_str(" run");
    }
    if node.restricted {
        line.push_str(" restricted");
    }
    if let Some(target) = node.redirect {
        let target = literal(&nodes[target as usize]).unwrap_or_default();
        write!(line, " -> {target}").unwrap();
    }
    if let NodeKind::Argument {
        parser,
        suggestions,
        ..
    } = &node.kind
    {
        write!(line, " {parser:?}").unwrap();
        if let Some(suggestions) = suggestions {
            write!(line, " {suggestions:?}").unwrap();
        }
    }
    into.push(line);
    for &child in &node.children {
        lines(nodes, child, &path, into);
    }
}

#[test]
fn each_level_is_sent_the_tree_of_vanilla() {
    let files = files();
    for level in LEVELS {
        let mut game = game();
        operators(&mut game, &[(1, level)]);
        let id = join(&mut game, 1);
        let sent = sent(&mut game, id);
        let tree = bodies(&sent)
            .into_iter()
            .map(|body| {
                (0..body.len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&body[at..at + 2], 16).unwrap())
                    .collect::<Vec<u8>>()
            })
            .find_map(|bytes| match Packet::decode(bytes.leak()) {
                Ok(Packet::Commands(commands)) => Some(commands),
                _ => None,
            })
            .expect("a command tree");
        let roots = &tree.nodes[tree.root as usize].children;
        let names: Vec<String> = roots
            .iter()
            .filter_map(|&at| literal(&tree.nodes[at as usize]))
            .collect();

        let expected: Vec<(&str, Vec<&str>)> = files
            .iter()
            .map(|(name, file)| {
                let nodes = file.lines().skip(1).filter_map(|line| {
                    let (lowest, node) = line.split_once(' ').unwrap();
                    (lowest.parse::<u8>().unwrap() <= level).then_some(node)
                });
                (name.as_str(), nodes.collect::<Vec<_>>())
            })
            .filter(|(_, nodes)| !nodes.is_empty())
            .collect();
        let wanted: Vec<&str> = expected.iter().map(|&(name, _)| name).collect();
        assert_eq!(names, wanted, "the commands of level {level}");
        for (&at, (name, wanted)) in roots.iter().zip(&expected) {
            let mut ours = Vec::new();
            lines(&tree.nodes, at, "", &mut ours);
            sort_rules(name, &mut ours);
            assert_eq!(ours, *wanted, "/{name} at level {level}");
        }
    }
}

/// Puts the rules of `/gamerule` by name, after the command itself.
fn sort_rules<T: Ord>(command: &str, nodes: &mut [T]) {
    if command == "gamerule" && !nodes.is_empty() {
        nodes[1..].sort();
    }
}

/// A `/help` line, the rules of `/gamerule` by name.
pub(super) fn by_name(line: &str) -> String {
    let Some((start, rules)) = line.split_once("gamerule (") else {
        return line.to_owned();
    };
    let Some((rules, end)) = rules.split_once(')') else {
        return line.to_owned();
    };
    let mut rules: Vec<&str> = rules.split('|').collect();
    rules.sort_unstable();
    format!("{start}gamerule ({}){end}", rules.join("|"))
}

/// The `/help` line of each command, as the console is told them.
pub(super) fn help_lines() -> Vec<String> {
    let usage = |file: &String| {
        let first = file.lines().next().unwrap();
        format!("/{}", first.strip_prefix("help ").expect("a help line"))
    };
    files().iter().map(|(_, file)| usage(file)).collect()
}

/// Writes the files from what the Java program prints, in the folder `VANILLA_TREE` names:
/// `vanilla.txt`, a level and a packet in hexadecimal a line, `usage.txt`, a command and its
/// usage, and `roots.txt`.
#[test]
#[ignore = "writes the files of vanilla_tree from vanilla's packets"]
fn write_the_files() {
    let from = PathBuf::from(std::env::var("VANILLA_TREE").expect("VANILLA_TREE"));
    let read = |name: &str| std::fs::read_to_string(from.join(name)).unwrap();
    let mut found: Vec<(String, Vec<(u8, String)>)> = Vec::new();
    for level_line in read("vanilla.txt").lines() {
        let (level, body) = level_line.split_once(' ').unwrap();
        let level: u8 = level.parse().unwrap();
        let mut tree = packet(body);
        with_our_addresses(&mut tree.nodes);
        for &at in &tree.nodes[tree.root as usize].children {
            let name = literal(&tree.nodes[at as usize]).unwrap();
            let mut nodes = Vec::new();
            lines(&tree.nodes, at, "", &mut nodes);
            let index = found.iter().position(|(other, _)| *other == name);
            let index = index.unwrap_or_else(|| {
                found.push((name, Vec::new()));
                found.len() - 1
            });
            let seen = &mut found[index].1;
            // A level has all of the one before, in the same order: what is new goes where
            // it stands.
            for (place, node) in nodes.into_iter().enumerate() {
                if seen.get(place).is_none_or(|(_, there)| *there != node) {
                    seen.insert(place, (level, node));
                }
            }
        }
    }
    let usage = read("usage.txt");
    for (name, nodes) in found {
        let help = usage
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{name}\t")))
            .unwrap();
        let mut file = format!("help {}\n", by_name(help));
        let mut nodes: Vec<(String, u8)> = nodes.into_iter().map(|(at, node)| (node, at)).collect();
        sort_rules(&name, &mut nodes);
        for (node, level) in nodes {
            writeln!(file, "{level} {node}").unwrap();
        }
        std::fs::write(folder().join(format!("{name}.txt")), file).unwrap();
    }
    std::fs::write(folder().join("roots.txt"), read("roots.txt")).unwrap();
}

/// The targets of `ban-ip` and `pardon-ip` can hold an IPv6 address here.
fn with_our_addresses(nodes: &mut [Node]) {
    let targets: Vec<i32> = nodes
        .iter()
        .filter(|node| matches!(literal(node).as_deref(), Some("ban-ip" | "pardon-ip")))
        .flat_map(|node| node.children.clone())
        .collect();
    for target in targets {
        let NodeKind::Argument { parser, .. } = &mut nodes[target as usize].kind else {
            panic!("not an argument");
        };
        *parser = Argument::Plain(CommandArgumentType::GAME_PROFILE);
    }
}
