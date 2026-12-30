use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Mutex, mpsc};
use std::time::SystemTime;

use chrono::{TimeDelta, TimeZone, Utc};
use flate2::read::GzDecoder;

use super::file::{STEPS_LEFT, move_new, pack};
use super::*;

fn line(day: u32, text: &str) -> Arc<Line> {
    let now = Local.with_ymd_and_hms(2026, 3, day, 1, 2, 3).unwrap();
    let now = now.naive_local();
    Arc::new(format_line(
        now,
        "Server thread",
        Level::Info,
        &format_args!("{text}"),
    ))
}

#[test]
fn a_line_has_the_format_of_log4j() {
    let now = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
    let now = now.and_hms_opt(3, 4, 5).unwrap();
    for (level, name) in [
        (Level::Info, "INFO"),
        (Level::Warn, "WARN"),
        (Level::Error, "ERROR"),
    ] {
        let line = format_line(now, "Netty NIO IO #0", level, &format_args!("a\nb"));
        assert_eq!(
            line.text,
            format!("[03:04:05] [Netty NIO IO #0/{name}]: a\nb{END_OF_LINE}")
        );
    }
}

fn unpacked(path: PathBuf) -> String {
    let mut text = String::new();
    GzDecoder::new(File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.retain(|name| name != ".lock");
    names.sort();
    names
}

/// Marks `latest.log`, if there is one, as last modified on March `day`.
fn date(folder: &Path, day: u32) {
    let Ok(latest) = File::options().append(true).open(folder.join("latest.log")) else {
        return;
    };
    let modified = Local.with_ymd_and_hms(2026, 3, day, 12, 0, 0).unwrap();
    latest.set_modified(SystemTime::from(modified)).unwrap();
}

/// One start of a server that logs `text`, leaving a file last modified on March `day`.
fn start(folder: &Path, day: u32, text: &str) {
    let mut log = LogFile::new(folder);
    log.write(&[line(day, text)]).unwrap();
    log.compressing.wait(Duration::MAX);
    date(folder, day);
}

/// Observed with the log4j 2.26.0 and the configuration vanilla ships: seven archives a
/// day, the oldest deleted and the others renumbered, dated by the last modification.
#[test]
fn starts_archive_the_previous_file_and_keep_seven_a_day() {
    let dir = crate::test_dir("rotation");
    let folder = dir.join("logs");
    start(&folder, 1, "first day");
    for run in 0..10 {
        start(&folder, 2, &format!("run {run}"));
    }
    let mut expected = vec!["2026-03-01-1.log.gz".to_owned()];
    expected.extend((1..=7).map(|i| format!("2026-03-02-{i}.log.gz")));
    expected.push("latest.log".to_owned());
    assert_eq!(names(&folder), expected);
    assert!(unpacked(folder.join("2026-03-01-1.log.gz")).contains("first day"));
    for i in 1..=7 {
        let text = unpacked(folder.join(format!("2026-03-02-{i}.log.gz")));
        assert_eq!(text, line(2, &format!("run {}", i + 1)).text);
    }
    let latest = fs::read_to_string(folder.join("latest.log")).unwrap();
    assert_eq!(latest, line(2, "run 9").text);

    // An empty file is left alone, as `OnStartupTriggeringPolicy`'s `minSize` of 1 does.
    fs::write(folder.join("latest.log"), "").unwrap();
    start(&folder, 3, "after an empty file");
    assert_eq!(names(&folder), expected);
    fs::remove_dir_all(folder.parent().unwrap()).unwrap();
}

/// Another server may keep more archives a day: Paper keeps 1000.
#[test]
fn the_archives_of_other_days_are_all_kept() {
    let dir = crate::test_dir("other-days");
    let folder = dir.join("logs");
    fs::create_dir_all(&folder).unwrap();
    for index in 1..=10 {
        let name = format!("2026-03-01-{index}.log.gz");
        fs::write(folder.join(name), index.to_string()).unwrap();
    }
    let before = names(&folder);
    start(&folder, 2, "one");
    start(&folder, 2, "two");
    let mut expected = before;
    expected.extend(["2026-03-02-1.log.gz".to_owned(), "latest.log".to_owned()]);
    assert_eq!(names(&folder), {
        expected.sort();
        expected
    });
    for index in 1..=10 {
        let name = format!("2026-03-01-{index}.log.gz");
        assert_eq!(
            fs::read(folder.join(name)).unwrap(),
            index.to_string().as_bytes()
        );
    }
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_new_day_archives_the_lines_of_the_previous_one() {
    let folder = crate::test_dir("midnight");
    let mut log = LogFile::new(&folder);
    // In one batch, with a late line of the day before.
    let lines = [
        line(1, "a"),
        line(1, "b"),
        line(2, "c"),
        line(1, "d"),
        line(2, "e"),
    ];
    log.write(&lines).unwrap();
    log.compressing.wait(Duration::MAX);
    let text = |range: &[Arc<Line>]| range.iter().map(|l| l.text.as_str()).collect::<String>();
    assert_eq!(
        unpacked(folder.join("2026-03-01-1.log.gz")),
        text(&lines[..2])
    );
    assert_eq!(
        fs::read_to_string(folder.join("latest.log")).unwrap(),
        text(&lines[2..])
    );
    drop(log);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_blocked_output_drops_the_oldest_lines_without_blocking_the_caller() {
    let (release, blocked) = mpsc::channel::<()>();
    let (written, output) = mpsc::channel();
    let capacity = 10 * line(1, "line 0000").cost();
    let queue = Queue::start("test writer", capacity, move |lines| {
        let _ = blocked.recv();
        for line in lines {
            written.send(line.text.clone()).unwrap();
        }
    })
    .unwrap();
    for i in 0..10_000 {
        queue.push(line(1, &format!("line {i:04}")));
    }
    assert!(queue.lock().bytes <= capacity);
    assert!(!queue.flush(Instant::now() + Duration::from_millis(50)));

    drop(release);
    assert!(queue.flush(Instant::now() + Duration::from_secs(10)));
    let lines: Vec<String> = output.try_iter().collect();
    // What the writer held when it blocked, then a notice, then the last lines.
    let (notices, kept): (Vec<_>, Vec<_>) = lines
        .iter()
        .partition(|l| l.contains("[Server log/WARN]: "));
    let dropped: usize = notices
        .iter()
        .map(|notice| {
            assert!(notice.contains(" lines were dropped here"), "{notice}");
            let count = notice.split("]: ").nth(1).and_then(|m| m.split(' ').next());
            count.unwrap().parse::<usize>().unwrap()
        })
        .sum();
    assert_eq!(kept.len() + dropped, 10_000);
    assert!(kept.len() <= 20, "{lines:?}");
    assert!(lines.last().unwrap().contains("line 9999"));
}

#[test]
fn a_line_longer_than_the_capacity_is_still_written() {
    let (written, output) = mpsc::channel();
    let queue = Queue::start("test writer", 1, move |lines| {
        written.send(lines.len()).unwrap();
    })
    .unwrap();
    queue.push(line(1, "long"));
    assert!(queue.flush(Instant::now() + Duration::from_secs(10)));
    assert_eq!(output.try_recv(), Ok(1));
}

/// The offset kept for a second is the one `chrono` gives, through a year of changes.
#[test]
fn local_time_is_chrono_s() {
    let start = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
    for quarter in 0..4 * 24 * 366 {
        let utc = start + TimeDelta::minutes(15 * quarter);
        // Both sides of the quarter, where offsets change.
        for utc in [utc - TimeDelta::milliseconds(1), utc] {
            let expected = utc.with_timezone(&Local).naive_local();
            assert_eq!(local_time(utc), expected, "{utc}");
            assert_eq!(local_time(utc), expected, "{utc}, kept");
        }
    }
}

fn today(text: &str) -> Arc<Line> {
    Arc::new(format_line(
        local_now(),
        "Server thread",
        Level::Info,
        &format_args!("{text}"),
    ))
}

/// The new file takes lines while the previous one is still being compressed.
#[test]
fn a_slow_compression_delays_no_line() {
    let folder = crate::test_dir("slow-pack");
    fs::write(folder.join("latest.log"), "previous run\n").unwrap();
    let (release, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let mut log = LogFile::new(&folder);
    let pack = log.pack.clone();
    log.pack = Arc::new(move |path| {
        // Bounded, so that a compression on the caller fails instead of hanging.
        let _ = held.lock().unwrap().recv_timeout(Duration::from_secs(10));
        pack(path)
    });
    let today = today("new run");
    log.write(std::slice::from_ref(&today)).unwrap();
    let latest = folder.join("latest.log");
    assert_eq!(fs::read_to_string(&latest).unwrap(), today.text);
    // A stop now would leave the lines of the previous run here.
    let plain = names(&folder);
    assert_eq!(plain.len(), 2, "{plain:?}");
    assert_eq!(
        fs::read_to_string(folder.join(&plain[0])).unwrap(),
        "previous run\n"
    );

    drop(release);
    log.compressing.wait(Duration::MAX);
    assert_eq!(
        unpacked(folder.join(format!("{}.gz", plain[0]))),
        "previous run\n"
    );
    assert_eq!(names(&folder).len(), 2);
    drop(log);
    fs::remove_dir_all(folder).unwrap();
}

/// What a kill in the middle of a compression leaves: a temporary file, or the complete
/// archive next to its source.
#[test]
fn the_next_start_finishes_an_interrupted_compression() {
    let folder = crate::test_dir("interrupted");
    fs::write(folder.join("2026-03-01-1.log"), "kept\n").unwrap();
    fs::write(folder.join("2026-03-01-1.log.gz.999.tmp"), "half").unwrap();
    let copied = folder.join("2026-03-01-2.log");
    fs::write(&copied, "copied\n").unwrap();
    pack(&copied).unwrap();
    fs::write(&copied, "copied\n").unwrap();
    // Not a copy of its source, as log4j leaves when killed: neither is replaced.
    fs::write(folder.join("2026-03-01-3.log"), "whole\n").unwrap();
    fs::write(folder.join("2026-03-01-3.log.gz"), [0x1f, 0x8b, 8]).unwrap();
    fs::write(folder.join("notes.log"), "not ours").unwrap();
    start(&folder, 2, "next");
    assert_eq!(unpacked(folder.join("2026-03-01-1.log.gz")), "kept\n");
    assert_eq!(unpacked(folder.join("2026-03-01-2.log.gz")), "copied\n");
    assert_eq!(
        names(&folder),
        [
            "2026-03-01-1.log.gz",
            "2026-03-01-2.log.gz",
            "2026-03-01-3.log",
            "2026-03-01-3.log.gz",
            "latest.log",
            "notes.log"
        ]
    );
    fs::remove_dir_all(folder).unwrap();
}

/// A second server started while the first compresses, then killed or not.
#[test]
fn a_second_server_leaves_a_compression_alone() {
    let folder = crate::test_dir("two-servers");
    fs::write(folder.join("latest.log"), "old\n").unwrap();
    let (release, held) = mpsc::channel::<()>();
    let held = Mutex::new(held);
    let mut first = LogFile::new(&folder);
    first.pack = Arc::new(move |path| {
        let temporary = path.with_extension("log.gz.1.tmp");
        fs::write(&temporary, "in progress").unwrap();
        let _ = held.lock().unwrap().recv_timeout(Duration::from_secs(10));
        assert_eq!(fs::read(&temporary).unwrap(), b"in progress");
        fs::remove_file(temporary).unwrap();
        pack(path)
    });
    first.write(&[today("first")]).unwrap();

    let mut second = LogFile::new(&folder);
    second.write(&[today("second")]).unwrap();
    assert!(second.compressing.wait(Duration::ZERO), "compressing too");

    drop(release);
    assert!(first.compressing.wait(Duration::from_secs(20)));
    first.write(&[today("first again")]).unwrap();
    // The second did not rename the file the first writes to.
    let latest = fs::read_to_string(folder.join("latest.log")).unwrap();
    for line in ["first", "second", "first again"] {
        assert!(latest.contains(&format!("]: {line}")), "{latest}");
    }
    let archive = names(&folder);
    assert_eq!(archive.len(), 2, "{archive:?}");
    assert_eq!(unpacked(folder.join(&archive[0])), "old\n");
    drop((first, second));
    fs::remove_dir_all(folder).unwrap();
}

/// Once the first is done compressing, its `latest.log` is still not to be taken.
#[test]
fn a_second_server_does_not_take_the_log_of_the_first() {
    let folder = crate::test_dir("second-server");
    let mut first = LogFile::new(&folder);
    first.write(&[today("first")]).unwrap();
    let mut second = LogFile::new(&folder);
    second.write(&[today("second")]).unwrap();
    first.write(&[today("first again")]).unwrap();
    let latest = fs::read_to_string(folder.join("latest.log")).unwrap();
    assert!(latest.contains("]: first again"), "{latest}");
    assert_eq!(names(&folder), ["latest.log"]);
    drop((first, second));
    fs::remove_dir_all(folder).unwrap();
}

/// The first server's midnight, with a second one writing to the same file.
#[test]
fn a_new_day_of_the_first_server_loses_no_line_of_the_second() {
    let folder = crate::test_dir("second-server-midnight");
    let mut first = LogFile::new(&folder);
    first.write(&[today("first")]).unwrap();
    let mut second = LogFile::new(&folder);
    second.write(&[today("second")]).unwrap();
    let tomorrow = local_now() + TimeDelta::days(1);
    let message = format_args!("first at midnight");
    let next = format_line(tomorrow, "Server thread", Level::Info, &message);
    first.write(&[Arc::new(next)]).unwrap();
    assert!(first.compressing.wait(Duration::from_secs(20)));
    second.write(&[today("second again")]).unwrap();
    drop((first, second));
    let all = contents(&folder).concat();
    for line in ["first", "second", "first at midnight", "second again"] {
        assert!(all.contains(&format!("]: {line}")), "{line}: {all}");
    }
    fs::remove_dir_all(folder).unwrap();
}

/// An archive which a server still writes to is not compressed away.
#[cfg(unix)]
#[test]
fn an_archive_being_written_is_left_alone() {
    let folder = crate::test_dir("written-archive");
    let plain = folder.join("2026-03-01-1.log");
    fs::write(&plain, "kept").unwrap();
    let writer = File::open(&plain).unwrap();
    writer.lock_shared().unwrap();
    pack(&plain).unwrap_err();
    assert_eq!(names(&folder), ["2026-03-01-1.log"]);
    drop(writer);
    pack(&plain).unwrap();
    assert_eq!(names(&folder), ["2026-03-01-1.log.gz"]);
    fs::remove_dir_all(folder).unwrap();
}

/// Two files of one archive which do not hold the same lines are both kept.
#[test]
fn a_plain_file_which_its_compressed_one_does_not_hold_is_kept() {
    let folder = crate::test_dir("different-twins");
    let plain = folder.join("2026-03-01-1.log");
    fs::write(&plain, "packed").unwrap();
    pack(&plain).unwrap();
    fs::write(&plain, "other").unwrap();
    fs::write(folder.join("latest.log"), "latest\n").unwrap();
    date(&folder, 1);
    start(&folder, 1, "after");
    let all = contents(&folder).concat();
    assert!(all.contains("packed") && all.contains("other"), "{all}");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_only_rename_replaces_nothing() {
    let folder = crate::test_dir("move-new");
    let (from, to) = (folder.join("from"), folder.join("to"));
    fs::write(&from, "from").unwrap();
    fs::write(&to, "to").unwrap();
    let error = move_new(&from, &to).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&from).unwrap(), "from");
    assert_eq!(fs::read_to_string(&to).unwrap(), "to");
    fs::remove_dir_all(folder).unwrap();
}

/// Every content, in the archives and in `latest.log`.
fn contents(folder: &Path) -> Vec<String> {
    let read = |name: &String| match name.ends_with(".gz") {
        true => unpacked(folder.join(name)),
        false => fs::read_to_string(folder.join(name)).unwrap(),
    };
    names(folder).iter().map(read).collect()
}

/// A full day, then a start killed after each rename and deletion in turn.
#[test]
fn a_rotation_interrupted_anywhere_loses_no_archive() {
    interrupted_rotations(None);
}

/// An archive left with both its files, by a kill before the plain one was deleted, is
/// still one archive if the renumbering is killed between the two.
#[test]
fn an_archive_with_two_files_is_never_split_in_two() {
    interrupted_rotations(Some(5));
}

fn interrupted_rotations(twin: Option<u32>) {
    for steps in 0.. {
        let folder = crate::test_dir(&format!("killed-{twin:?}"));
        for run in 0..8 {
            start(&folder, 1, &format!("run {run}"));
        }
        if let Some(index) = twin {
            let packed = folder.join(format!("2026-03-01-{index}.log.gz"));
            fs::write(packed.with_extension(""), unpacked(packed)).unwrap();
        }
        STEPS_LEFT.set(Some(steps));
        let mut log = LogFile::new(&folder);
        log.pack = Arc::new(|_| Ok(()));
        log.write(&[line(1, "run 8")]).unwrap();
        log.compressing.wait(Duration::MAX);
        let finished = STEPS_LEFT.replace(None) != Some(0);
        drop(log);
        date(&folder, 1);

        start(&folder, 1, "after");
        let all = contents(&folder).concat();
        // Run 0 is gone before the kill, run 1 may go with it: a full day keeps seven.
        for run in 2..=8 {
            assert!(all.contains(&format!("run {run}")), "{steps}: {all}");
        }
        let names = names(&folder);
        let expected = (1..=7).map(|i| format!("2026-03-01-{i}.log.gz"));
        assert!(
            expected.chain(["latest.log".to_owned()]).eq(names.clone()),
            "{steps}: {names:?}"
        );
        fs::remove_dir_all(folder).unwrap();
        if finished {
            assert!(steps > 7, "only {steps} steps");
            break;
        }
    }
}

/// An archive that a viewer holds, so that Windows refuses to rename or delete it.
#[cfg(windows)]
#[test]
fn a_held_archive_is_never_replaced() {
    use std::os::windows::fs::OpenOptionsExt;

    let folder = crate::test_dir("held");
    for run in 0..8 {
        start(&folder, 1, &format!("run {run}"));
    }
    let held = File::options()
        .read(true)
        .share_mode(3)
        .open(folder.join("2026-03-01-4.log.gz"))
        .unwrap();
    start(&folder, 1, "run 8");
    drop(held);
    for run in [9, 10] {
        start(&folder, 1, &format!("run {run}"));
        let all = contents(&folder).concat();
        for kept in run - 6..=run {
            assert!(all.contains(&format!("run {kept}")), "{run}: {all}");
        }
    }
    let names = names(&folder);
    assert!(!names.iter().any(|n| n.contains("-0.")), "{names:?}");
    assert_eq!(names.len(), 8, "{names:?}");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_failed_compression_keeps_the_lines() {
    let folder = crate::test_dir("failed-pack");
    let plain = folder.join("2026-03-01-1.log");
    fs::write(&plain, "kept\n").unwrap();
    // A folder where the temporary file goes.
    let temporary = format!("2026-03-01-1.log.gz.{}.tmp", std::process::id());
    fs::create_dir(folder.join(temporary)).unwrap();
    start(&folder, 2, "next");
    assert_eq!(fs::read_to_string(&plain).unwrap(), "kept\n");
    assert!(!folder.join("2026-03-01-1.log.gz").exists());
    fs::remove_dir_all(folder).unwrap();
}

/// A viewer may hold `latest.log` so that Windows refuses to rename it.
#[cfg(windows)]
#[test]
fn a_refused_rotation_deletes_no_archive() {
    use std::os::windows::fs::OpenOptionsExt;

    let folder = crate::test_dir("refused");
    for run in 0..8 {
        start(&folder, 1, &format!("run {run}"));
    }
    let before = names(&folder);
    assert_eq!(before.len(), 8);
    // Shared for reading and writing, not for deletion.
    let held = File::options()
        .read(true)
        .share_mode(3)
        .open(folder.join("latest.log"))
        .unwrap();
    start(&folder, 1, "while held");
    drop(held);
    assert_eq!(names(&folder), before);
    let latest = fs::read_to_string(folder.join("latest.log")).unwrap();
    assert!(latest.contains("run 7") && latest.contains("while held"));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn lines_lost_to_a_failing_file_are_counted_once_it_works_again() {
    let dir = crate::test_dir("lost");
    let folder = dir.join("logs");
    // A file where the folder goes.
    fs::write(&folder, "").unwrap();
    let mut log = LogFile::new(&folder);
    assert!(log.record(&[line(1, "a"), line(1, "b")]).is_some());
    assert!(log.record(&[line(1, "c")]).is_none());
    fs::remove_file(&folder).unwrap();
    assert!(log.record(&[line(1, "d")]).is_none());
    let latest = fs::read_to_string(folder.join("latest.log")).unwrap();
    let written: Vec<&str> = latest.lines().collect();
    assert_eq!(written.len(), 2, "{latest}");
    assert!(written[0].contains("/WARN]: Up to 3 lines could not be written"));
    assert!(written[1].ends_with("]: d"), "{latest}");
    drop(log);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_catch_inside_another_leaves_the_outer_one_its_trace() {
    keep_traces();
    for inner_panics in [false, true] {
        let outer = catch(|| {
            let inner = catch(|| assert!(!inner_panics, "a packet"));
            assert_eq!(inner.is_err(), inner_panics);
            panic!("the tick loop");
        });
        let trace = outer.unwrap_err();
        assert!(trace.contains("the tick loop"), "{trace:?}");
    }
    assert!(!CATCHING.get());
}
