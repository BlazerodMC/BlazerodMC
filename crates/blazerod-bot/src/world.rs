//! A world made by vanilla, played on by our server, then opened by vanilla again (#26). Each
//! state of the world is kept, and compared by [`crate::diff_worlds`].

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag, read_named, write_named};
use blazerod_protocol::play::item::UntrustedStack;
use blazerod_protocol::play::serverbound::{
    Direction, InteractionHand, PlayerAction, PlayerActionKind, SetCarriedItem,
    SetCreativeModeSlot, UseItemOn,
};
use blazerod_protocol::play::{Serverbound, Vec3};
use blazerod_protocol::{BlockPos, VarInt};
use blazerod_text::{english_format, english_message};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use crate::scenario::{input, place, position, settle, tick, ticks};
use crate::server::{Scratch, Server, accepted, copy_eula};
use crate::{Bot, Result, diff_worlds};

/// The same for both servers: normal terrain from a fixed seed. Nothing spawns or grows.
const SETTINGS: &str = "\
online-mode=false
enforce-secure-profile=false
white-list=false
server-ip=127.0.0.1
level-seed=26
gamemode=survival
difficulty=easy
spawn-protection=0
allow-flight=true
view-distance=5
simulation-distance=5
pause-when-empty-seconds=-1
";

/// Where `world_gen_settings.dat` is in a world.
const GENERATOR: &str = "data/minecraft/world_gen_settings.dat";

/// Console commands which fill the world, before and after the players are there, then those
/// which leave ticks waiting.
const CREATE: &str = include_str!("world/create.txt");
const PLAYER: &str = include_str!("world/player.txt");
const TICKS: &str = include_str!("world/ticks.txt");
/// What is typed once the players are back in the world vanilla reads again.
const READ: &str = "data get entity Alice\ndata get entity Bob\ndata get block 8 151 2";

/// The worlds a run keeps under its folder, each with its log.
const WORLDS: [&str; 6] = [
    "created", "idle", "modified", "played", "reopened", "control",
];
/// What is compared: the title, which names the file of the differences, and the two worlds.
const COMPARISONS: [(&str, &str, &str); 5] = [
    (
        "the same play on vanilla and on our server",
        "played",
        "modified",
    ),
    (
        "what a start and a stop of our server change",
        "created",
        "idle",
    ),
    ("what our server changed", "created", "modified"),
    ("what vanilla changes in our world", "modified", "reopened"),
    (
        "what vanilla changes in its own world",
        "created",
        "control",
    ),
];
/// Left in the folder of a run: only such a folder, or an empty one, is written over.
const MARK: &str = "blazerod-world-run";
/// What vanilla answers to a command which did what it was asked, by its first word. A command
/// which parses and fails, on a position not loaded say, is answered otherwise.
const ANSWERS: [(&str, &str); 29] = [
    (
        "advancement",
        "commands.advancement.grant.one.to.one.success",
    ),
    ("attribute", "commands.attribute.base_value.set.success"),
    ("bossbar", "commands.bossbar.create.success"),
    ("data", "commands.data.storage.modified"),
    ("data", "commands.data.entity.query"),
    ("data", "commands.data.block.query"),
    ("effect", "commands.effect.give.success.single"),
    (
        "experience",
        "commands.experience.add.levels.success.single",
    ),
    ("fill", "commands.fill.success"),
    ("forceload", "commands.forceload.added.multiple"),
    ("gamemode", "commands.gamemode.success.other"),
    ("gamerule", "commands.gamerule.set"),
    ("item", "commands.item.entity.replace.success.single"),
    (
        "item",
        "commands.item.entity.replace.success.single.known_item",
    ),
    ("random", "commands.random.sample.success"),
    ("recipe", "commands.recipe.give.success.single"),
    ("scoreboard", "commands.scoreboard.objectives.add.success"),
    (
        "scoreboard",
        "commands.scoreboard.players.set.success.single",
    ),
    ("setblock", "commands.setblock.success"),
    ("setworldspawn", "commands.setworldspawn.success"),
    ("spawnpoint", "commands.spawnpoint.success.single"),
    ("summon", "commands.summon.success"),
    ("tag", "commands.tag.add.success.single"),
    ("team", "commands.team.add.success"),
    ("tick", "commands.tick.status.frozen"),
    ("time", "commands.time.set.absolute"),
    ("weather", "commands.weather.set.rain"),
    ("worldborder", "commands.worldborder.center.success"),
    ("worldborder", "commands.worldborder.set.immediate"),
];
/// The chunks forced by `create.txt`, on both axes.
const CHUNKS: std::ops::Range<i32> = -10..10;
/// The time vanilla runs before its ticks are frozen.
const SETTLE: Duration = Duration::from_secs(60);
/// The height of a player on the platform.
const FLOOR: f64 = 151.0;

pub struct Servers<'a> {
    pub ours: &'a Path,
    /// The folder where the user accepted the EULA.
    pub vanilla: &'a Path,
    pub jar: &'a Path,
}

fn copy(from: &Path, to: &Path) -> Result {
    let failed = |e: std::io::Error| format!("{}: {e}", from.display());
    fs::create_dir_all(to).map_err(failed)?;
    for entry in fs::read_dir(from).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let target = to.join(entry.file_name());
        if entry.file_type().map_err(failed)?.is_dir() {
            copy(&entry.path(), &target)?;
        } else if entry.file_name() != "session.lock" {
            fs::copy(entry.path(), target).map_err(failed)?;
        }
    }
    Ok(())
}

/// Sets `key` in the compound at `path`, which must be there.
fn set(tag: &mut Compound, path: &[&str], key: &str, value: Tag) -> Option<()> {
    let Some((first, rest)) = path.split_first() else {
        tag.insert(key, value);
        return Some(());
    };
    let Some(Tag::Compound(mut child)) = tag.get(first).cloned() else {
        return None;
    };
    set(&mut child, rest, key, value)?;
    tag.insert(*first, Tag::Compound(child));
    Some(())
}

/// Our server only lets players into a flat world. For the session with players, the generator of
/// the overworld says flat: the chunks on disk are vanilla's, and the players stay among them.
/// The caller puts the file back.
fn make_flat(world: &Path) -> Result {
    let path = world.join(GENERATOR);
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let bytes = fs::read(&path).map_err(|e| failed(&e))?;
    let mut plain = Vec::new();
    GzDecoder::new(&bytes[..])
        .read_to_end(&mut plain)
        .map_err(|e| failed(&e))?;
    let (mut root, _) = read_named(&plain, u64::MAX).map_err(|e| failed(&e))?;
    let mut settings = Compound::new();
    settings.insert("biome", Tag::String("minecraft:plains".into()));
    settings.insert("layers", Tag::List(Vec::new()));
    let mut generator = Compound::new();
    generator.insert("type", Tag::String("minecraft:flat".into()));
    generator.insert("settings", Tag::Compound(settings));
    set(
        &mut root,
        &["data", "dimensions", "minecraft:overworld"],
        "generator",
        Tag::Compound(generator),
    )
    .ok_or_else(|| failed(&"no overworld"))?;
    plain.clear();
    write_named(&root, &mut plain);
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&plain).map_err(|e| failed(&e))?;
    let bytes = gzip.finish().map_err(|e| failed(&e))?;
    fs::write(&path, bytes).map_err(|e| failed(&e))
}

/// A server started on a copy of `world`, played, stopped: its world and its log are kept under
/// `out/name`.
fn session(
    out: &Path,
    name: &str,
    world: Option<&Path>,
    start: impl FnOnce(&Path) -> Result<Server>,
    play: impl FnOnce(&mut Server) -> Result,
) -> Result<PathBuf> {
    let dir = Scratch::new(&format!("world-{name}"))?;
    if let Some(world) = world {
        copy(world, &dir.0.join("world"))?;
    }
    let mut server = start(&dir.0)?;
    println!("{name}: server process {}", server.id());
    let played = play(&mut server);
    let stopped = server.stop();
    let log = out.join(format!("{name}.log"));
    fs::write(&log, server.output()).map_err(|e| format!("{}: {e}", log.display()))?;
    played.map_err(|e| format!("{name}: {e}\n{}", server.last_lines()))?;
    stopped.map_err(|e| format!("{name}: {e}"))?;
    let kept = out.join(name);
    copy(&dir.0.join("world"), &kept)?;
    Ok(kept)
}

/// True if `output`, what vanilla said after `command`, says that it did it.
fn answered(command: &str, output: &str) -> bool {
    let word = command.split(' ').next().unwrap_or_default();
    ANSWERS.iter().any(|(of, key)| {
        let format = english_format(key);
        *of == word
            && output
                .lines()
                .any(|line| line.contains("System chat: ") && says(line, format))
    })
}

/// Whether `line` holds the text of `format` around its arguments, in that order.
fn says(line: &str, format: &str) -> bool {
    let mut rest = line;
    format.split("%s").all(|piece| {
        let found = rest.find(piece);
        rest = found.map_or("", |at| &rest[at + piece.len()..]);
        found.is_some()
    })
}

/// Types the commands one by one. A command which vanilla does not carry out is a failure.
fn console(server: &mut Server, commands: &str, said: &str) -> Result {
    let lines = commands.lines().filter(|l| !l.starts_with('#'));
    for (number, line) in lines.enumerate() {
        let from = server.output().len();
        server.command(line)?;
        server.command(&format!("say {said} {number};"))?;
        server.wait_for(&format!("[Server] {said} {number};"))?;
        let output = server.output();
        if !answered(line, output.get(from..).unwrap_or_default()) {
            return Err(format!("`{line}` was not carried out"));
        }
    }
    Ok(())
}

fn save(server: &mut Server) -> Result {
    server.command("save-all flush")?;
    server.wait_for(&english_message("commands.save.success", &[]))
}

fn join(server: &Server, name: &str) -> Result<Bot> {
    let mut bots = [Bot::join(server.address, name, false)?];
    settle(&mut bots)?;
    let [bot] = bots;
    Ok(bot)
}

/// Vanilla makes the world, with two players who leave a file.
fn create(server: &mut Server) -> Result {
    console(server, CREATE, "created")?;
    let mut bots = vec![join(server, "Alice")?, join(server, "Bob")?];
    console(server, PLAYER, "equipped")?;
    ticks(&mut bots, 20)?;
    for mut bot in bots {
        bot.leave()?;
    }
    // The fluids of the new terrain settle: only those placed next are left waiting.
    sleep(SETTLE);
    console(server, TICKS, "frozen")?;
    save(server)
}

/// Walks in a straight line on the platform, at the pace of a walking player.
fn go(bots: &mut [Bot], index: usize, x: f64, z: f64) -> Result {
    let from = position(&bots[index])?;
    let (dx, dz) = (x - from.x, z - from.z);
    let steps = (dx.hypot(dz) / 0.2).ceil().max(1.0) as u32;
    for step in 1..=steps {
        let part = f64::from(step) / f64::from(steps);
        let at = Vec3 {
            x: from.x + dx * part,
            y: FLOOR,
            z: from.z + dz * part,
        };
        place(&mut bots[index], at, true)?;
        tick(bots)?;
    }
    input(&mut bots[index], Default::default())
}

fn block(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}

fn action(bot: &mut Bot, action: PlayerActionKind, position: BlockPos) -> Result {
    bot.play(Serverbound::PlayerAction(PlayerAction {
        action,
        position,
        direction: 1,
        sequence: VarInt(1),
    }))
}

/// A use on the top of the block at `position`.
fn use_on(bots: &mut [Bot], index: usize, position: BlockPos) -> Result {
    bots[index].play(Serverbound::UseItemOn(UseItemOn {
        hand: InteractionHand::MainHand,
        position,
        face: Direction::Up,
        cursor_x: 0.5,
        cursor_y: 1.0,
        cursor_z: 0.5,
        inside: false,
        world_border: false,
        sequence: VarInt(2),
    }))?;
    ticks(bots, 4)
}

/// A creative player takes the item in the first slot of the hotbar and places it on a block.
fn put(bots: &mut [Bot], item: &str, x: i32, y: i32, z: i32) -> Result {
    let item = Item::from_name(item).ok_or_else(|| format!("no item {item}"))?;
    bots[0].play(Serverbound::SetCreativeModeSlot(SetCreativeModeSlot {
        slot: 36,
        item: UntrustedStack {
            count: 1,
            item,
            added: 0,
            removed: 0,
            components: &[],
        },
    }))?;
    bots[0].play(Serverbound::SetCarriedItem(SetCarriedItem { slot: 0 }))?;
    use_on(bots, 0, block(x, y, z))
}

fn break_at(bots: &mut [Bot], x: i32, y: i32, z: i32) -> Result {
    action(
        &mut bots[0],
        PlayerActionKind::StartDestroyBlock,
        block(x, y, z),
    )?;
    ticks(bots, 4)
}

/// Bob breaks a block by hand, holding the button long enough for dirt.
fn dig(bots: &mut [Bot], position: BlockPos) -> Result {
    action(&mut bots[1], PlayerActionKind::StartDestroyBlock, position)?;
    ticks(bots, 30)?;
    action(&mut bots[1], PlayerActionKind::StopDestroyBlock, position)?;
    ticks(bots, 20)
}

/// Alice builds and breaks across the platform, Bob digs by hand, drops and picks up.
fn modify(server: &mut Server) -> Result {
    let mut bots = [join(server, "Alice")?];
    let b = &mut bots[..];
    go(b, 0, 0.5, 0.5)?;
    put(b, "minecraft:stone", 1, 150, -1)?;
    put(b, "minecraft:stone", 1, 151, -1)?;
    put(b, "minecraft:glowstone", -1, 150, -1)?;
    put(b, "minecraft:torch", 0, 150, -2)?;
    put(b, "minecraft:oak_log", 2, 150, -1)?;
    put(b, "minecraft:oak_fence", -2, 150, 0)?;
    put(b, "minecraft:oak_stairs", -2, 150, -1)?;
    put(b, "minecraft:composter", 3, 150, 0)?;
    // A chest with items, a barrel, a sign: their block entities go with them.
    break_at(b, 2, 151, 2)?;
    break_at(b, -2, 151, 2)?;
    break_at(b, 4, 151, 2)?;
    // A hole in the platform: the sky light below changes.
    break_at(b, -1, 150, 1)?;
    // The door and the lever are used by hand.
    go(b, 0, -2.5, -2.0)?;
    use_on(b, 0, block(-2, 151, -4))?;
    // Points of interest: a composter, a bed, a lectern and a bell go.
    go(b, 0, -13.0, 0.5)?;
    break_at(b, -14, 151, 2)?;
    break_at(b, -16, 151, 2)?;
    break_at(b, -10, 151, 2)?;
    go(b, 0, 17.0, 0.5)?;
    break_at(b, 16, 151, 2)?;
    break_at(b, 20, 151, 2)?;
    // Other chunks, corners of the platform included.
    go(b, 0, 17.0, -17.0)?;
    put(b, "minecraft:stone", 17, 150, -19)?;
    break_at(b, 18, 150, -17)?;
    go(b, 0, -17.0, 17.0)?;
    put(b, "minecraft:glowstone", -17, 150, 19)?;
    break_at(b, -18, 150, 17)?;
    go(b, 0, 0.5, 0.5)?;
    action(&mut b[0], PlayerActionKind::DropAllItems, block(0, 0, 0))?;
    ticks(b, 20)?;

    let mut bots = vec![
        bots.into_iter().next().ok_or("no bot")?,
        join(server, "Bob")?,
    ];
    go(&mut bots, 1, 1.5, 4.5)?;
    // Picks up the first dirt, leaves the second, then drops what the hand holds.
    dig(&mut bots, block(1, 151, 6))?;
    go(&mut bots, 1, 1.5, 6.5)?;
    ticks(&mut bots, 20)?;
    go(&mut bots, 1, 1.5, 4.5)?;
    dig(&mut bots, block(3, 151, 6))?;
    bots[1].play(Serverbound::SetCarriedItem(SetCarriedItem { slot: 1 }))?;
    action(&mut bots[1], PlayerActionKind::DropItem, block(0, 0, 0))?;
    ticks(&mut bots, 20)?;
    go(&mut bots, 1, 6.5, 4.5)?;
    ticks(&mut bots, 40)?;
    for mut bot in bots {
        bot.leave()?;
    }
    // The server sees the departures before it stops.
    sleep(Duration::from_secs(1));
    Ok(())
}

/// A block set and taken back in every forced chunk.
fn touches() -> String {
    let mut commands = String::new();
    for x in CHUNKS {
        for z in CHUNKS {
            let at = format!("{} 319 {}", x * 16 + 1, z * 16 + 1);
            commands.push_str(&format!(
                "setblock {at} minecraft:barrier\nsetblock {at} minecraft:air\n"
            ));
        }
    }
    commands
}

/// Vanilla reads the world and writes it all back: every forced chunk is changed and changed
/// back, under a frozen tick.
fn reopen(server: &mut Server) -> Result {
    // The forced chunks are kept by the world: they are loaded on their own, without ticking.
    server.command("tick freeze")?;
    sleep(Duration::from_secs(10));
    console(server, &touches(), "touched")?;
    let mut bots = [join(server, "Alice")?, join(server, "Bob")?];
    ticks(&mut bots, 20)?;
    console(server, READ, "read")?;
    for mut bot in bots {
        bot.leave()?;
    }
    sleep(Duration::from_secs(1));
    save(server)
}

/// The warnings and errors of a log, without their time.
fn complaints(log: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(log).map_err(|e| format!("{}: {e}", log.display()))?;
    Ok(text
        .lines()
        .filter(|l| l.contains("WARN]") || l.contains("ERROR]") || l.contains("Exception"))
        // Says how a connection closed, or how loaded the machine was: at random.
        .filter(|l| !l.contains("handleDisconnection() called twice"))
        .filter(|l| !l.contains("Can't keep up!"))
        .map(|l| l.split_once("] ").map_or(l, |(_, rest)| rest).to_owned())
        .collect())
}

/// The lines of `ours` which `known` does not have as many times.
fn more_often(mut known: Vec<String>, ours: Vec<String>) -> Vec<String> {
    let mut new = ours;
    new.retain(|line| match known.iter().position(|k| k == line) {
        Some(at) => {
            known.swap_remove(at);
            false
        }
        None => true,
    });
    new
}

fn differences(out: &Path, title: &str) -> PathBuf {
    out.join(format!("{}.txt", title.replace(' ', "-")))
}

/// Takes out of `out` what an earlier run wrote there, and nothing else. A folder which holds
/// something without the mark of a run is refused: it may be anything.
fn prepare(out: &Path) -> Result {
    let failed = |e: std::io::Error| format!("{}: {e}", out.display());
    // `join` would give the names of a run in the current folder.
    if out.as_os_str().is_empty() {
        return Err("the folder of the run has an empty name".into());
    }
    // Made first: `missing/..` is not found before, and the parent once `missing` is made.
    fs::create_dir_all(out).map_err(failed)?;
    let empty = fs::read_dir(out).map_err(failed)?.next().is_none();
    if !empty && !out.join(MARK).is_file() {
        return Err(format!(
            "{} is not empty and holds no `{MARK}` of an earlier run: left as it is",
            out.display()
        ));
    }
    fs::write(out.join(MARK), "").map_err(failed)?;
    let absent = |removed: std::io::Result<()>| match removed {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(error)),
        _ => Ok(()),
    };
    for name in WORLDS {
        absent(fs::remove_dir_all(out.join(name)))?;
        absent(fs::remove_file(out.join(format!("{name}.log"))))?;
    }
    for (title, ..) in COMPARISONS {
        absent(fs::remove_file(differences(out, title)))?;
    }
    Ok(())
}

/// Plays the whole comparison into `out`, an empty folder or that of an earlier run. False if
/// vanilla complains of our world more than of its own.
pub fn compare_world(servers: Servers, out: &Path) -> Result<bool> {
    // Before anything is touched.
    let eula = servers.vanilla.join("eula.txt");
    if !accepted(&fs::read_to_string(&eula).unwrap_or_default()) {
        return Err(format!("the EULA is not accepted in {}", eula.display()));
    }
    if let Some(absent) = [servers.ours, servers.jar].iter().find(|f| !f.is_file()) {
        return Err(format!("{} is not there", absent.display()));
    }
    prepare(out)?;
    let vanilla = |dir: &Path| {
        if !copy_eula(servers.vanilla, dir)? {
            return Err("the EULA is not accepted".into());
        }
        Server::vanilla_with(servers.jar, dir, SETTINGS)
    };
    let created = session(out, "created", None, vanilla, create)?;
    let ours = |dir: &Path| Server::ours_with(servers.ours, dir, SETTINGS);
    // Without players, on the world as vanilla left it.
    session(out, "idle", Some(&created), ours, |_| Ok(()))?;
    let flat = Scratch::new("world-flat")?;
    copy(&created, &flat.0)?;
    make_flat(&flat.0)?;
    let modified = session(out, "modified", Some(&flat.0), ours, modify)?;
    // The same play on vanilla: what both servers should have written.
    session(out, "played", Some(&created), vanilla, modify)?;
    fs::copy(created.join(GENERATOR), modified.join(GENERATOR)).map_err(|e| e.to_string())?;
    session(out, "reopened", Some(&modified), vanilla, reopen)?;
    // The control: what vanilla does and says to its own world.
    session(out, "control", Some(&created), vanilla, reopen)?;

    for (title, first, second) in COMPARISONS {
        let lines = diff_worlds(&out.join(first), &out.join(second))?;
        let file = differences(out, title);
        fs::write(&file, lines.join("\n")).map_err(|e| format!("{}: {e}", file.display()))?;
        println!("{title}: {}", file.display());
    }
    println!(
        "Vanilla runs what is due between its start and its freeze: block and fluid ticks, and \
         what they move, can differ from one run to the next.\n\
         Our server only lets players into flat worlds: during their session, the generator \
         in {GENERATOR} said flat, and was then put back.\n\
         Light is compared as stored: a chunk vanilla or our server wrote without light \
         (`isLightOn` absent) shows as removed layers, not as wrong levels."
    );
    for line in complaints(&out.join("modified.log"))? {
        println!("our server: {line}");
    }
    let known = complaints(&out.join("control.log"))?;
    let new = more_often(known, complaints(&out.join("reopened.log"))?);
    new.iter()
        .for_each(|line| println!("vanilla, only on our world: {line}"));
    Ok(new.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without the EULA, or in a folder which is not of a run, nothing is touched.
    #[test]
    fn a_folder_of_something_else_is_left_as_it_is() {
        let dir = Scratch::new("world-guard").unwrap();
        let out = dir.0.join("out");
        fs::create_dir_all(out.join("played")).unwrap();
        fs::write(out.join("played/level.dat"), "a world").unwrap();
        fs::write(out.join(MARK), "").unwrap();
        // No EULA there, so nothing can start.
        let servers = Servers {
            ours: &dir.0,
            vanilla: &dir.0,
            jar: &dir.0,
        };
        assert!(compare_world(servers, &out).is_err());
        assert!(out.join("played/level.dat").is_file());

        fs::remove_file(out.join(MARK)).unwrap();
        assert!(prepare(&out).is_err());
        assert!(out.join("played/level.dat").is_file());
        assert!(!out.join(MARK).exists());
    }

    /// Run where `join` puts the names: in the current folder, which holds none of them.
    #[test]
    fn an_empty_folder_name_is_refused() {
        assert!(prepare(Path::new("")).is_err());
        assert!(!Path::new(MARK).exists());
    }

    #[test]
    fn the_folder_of_a_run_loses_only_what_a_run_writes() {
        let dir = Scratch::new("world-prepare").unwrap();
        prepare(&dir.0).unwrap();
        fs::create_dir_all(dir.0.join("played")).unwrap();
        fs::write(dir.0.join("played.log"), "").unwrap();
        let theirs = dir.0.join("notes.txt");
        fs::write(&theirs, "kept").unwrap();
        prepare(&dir.0).unwrap();
        assert!(!dir.0.join("played").exists() && !dir.0.join("played.log").exists());
        assert!(theirs.is_file());
    }

    #[test]
    fn a_command_which_fails_is_not_taken_as_done() {
        let said = |text: &str| format!("[Server thread/INFO]: System chat: {text}");
        let setblock = "setblock 0 0 0 minecraft:stone";
        let changed = english_message("commands.setblock.success", &["0", "0", "0"]);
        assert!(answered(setblock, &said(&changed)));
        let unloaded = english_message("argument.pos.unloaded", &[]);
        assert!(!answered(setblock, &said(&unloaded)));
        let filled = english_message("commands.fill.success", &["1"]);
        assert!(!answered(setblock, &said(&filled)));
    }

    #[test]
    fn each_answer_is_a_message_whose_places_are_known() {
        for (_, key) in ANSWERS {
            let format = english_format(key);
            assert!(!format.contains("%1$"), "{key}: {format}");
            // A format which is all places would take any line.
            let fixed = format.split("%s").any(|piece| piece.len() >= 5);
            assert!(fixed, "{key}: {format}");
        }
    }

    /// What vanilla answers to the commands of the scripts, by how they begin.
    const SENT: [(&str, &str); 29] = [
        ("advancement grant", "advancement.grant.one.to.one.success"),
        ("attribute", "attribute.base_value.set.success"),
        ("bossbar add", "bossbar.create.success"),
        ("data get block", "data.block.query"),
        ("data get entity", "data.entity.query"),
        ("data modify storage", "data.storage.modified"),
        ("effect give", "effect.give.success.single"),
        ("experience add", "experience.add.levels.success.single"),
        ("fill", "fill.success"),
        ("forceload add", "forceload.added.multiple"),
        ("gamemode", "gamemode.success.other"),
        ("gamerule", "gamerule.set"),
        ("item replace entity", "item.entity.replace.success.single"),
        (
            "item replace entity",
            "item.entity.replace.success.single.known_item",
        ),
        ("random value", "random.sample.success"),
        ("recipe give", "recipe.give.success.single"),
        (
            "scoreboard objectives add",
            "scoreboard.objectives.add.success",
        ),
        (
            "scoreboard players set",
            "scoreboard.players.set.success.single",
        ),
        ("setblock", "setblock.success"),
        ("setworldspawn", "setworldspawn.success"),
        ("spawnpoint", "spawnpoint.success.single"),
        ("summon", "summon.success"),
        ("tag", "tag.add.success.single"),
        ("team add", "team.add.success"),
        ("tick freeze", "tick.status.frozen"),
        ("time set", "time.set.absolute"),
        ("weather rain", "weather.set.rain"),
        ("worldborder center", "worldborder.center.success"),
        ("worldborder set", "worldborder.set.immediate"),
    ];

    #[test]
    fn every_command_of_the_scripts_has_its_answer_listed() {
        let touched = touches();
        let scripts = [CREATE, PLAYER, TICKS, &touched, READ];
        let lines = scripts.iter().flat_map(|script| script.lines());
        for command in lines.filter(|line| !line.starts_with('#')) {
            let mut known = false;
            for (start, key) in SENT {
                if command.starts_with(start) {
                    let said = english_format(&format!("commands.{key}")).replace("%s", "x");
                    let said = format!("[Server thread/INFO]: System chat: {said}");
                    assert!(answered(command, &said), "{command}: {key}");
                    known = true;
                }
            }
            assert!(known, "{command}");
        }
    }

    #[test]
    fn a_complaint_said_more_often_of_our_world_is_counted() {
        let lines = |all: &[&str]| all.iter().map(|&l| l.to_owned()).collect::<Vec<_>>();
        let new = more_often(lines(&["a", "b"]), lines(&["a", "a", "b", "c"]));
        assert_eq!(new, ["a", "c"]);
    }
}
