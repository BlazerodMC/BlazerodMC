//! The `java.util.Properties` text format, as used by vanilla's `Settings` and `Eula`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub(crate) mod date;

/// A `\uXXXX` escape without four hexadecimal digits (`IllegalArgumentException` in Java).
#[derive(Debug, PartialEq, Eq)]
pub struct MalformedEscape;

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Properties(pub BTreeMap<String, String>);

/// Keys only: the values include passwords and a secret.
impl fmt::Debug for Properties {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.0.keys()).finish()
    }
}

impl Properties {
    /// `Properties.load(Reader)`; a repeated key keeps its last value.
    pub fn parse(text: &str) -> Result<Self, MalformedEscape> {
        let entry = |line: &String| {
            let (key, value) = split_entry(line);
            let value = unescape(value)?;
            Ok((unescape(key)?, value))
        };
        logical_lines(text)
            .iter()
            .map(entry)
            .collect::<Result<_, _>>()
            .map(Self)
    }

    /// Decodes like `Settings.loadFromFile`: UTF-8, or ISO-8859-1 if the file is not valid UTF-8.
    pub fn parse_utf8_or_latin1(bytes: &[u8]) -> Result<Self, MalformedEscape> {
        match std::str::from_utf8(bytes) {
            Ok(text) => Self::parse(text),
            Err(_) => Self::parse_latin1(bytes),
        }
    }

    /// `Properties.load(InputStream)`.
    pub fn parse_latin1(bytes: &[u8]) -> Result<Self, MalformedEscape> {
        Self::parse(&bytes.iter().map(|&b| char::from(b)).collect::<String>())
    }

    /// `Properties.store(Writer, comment)`: keys in `String.compareTo` order, platform newlines.
    pub fn serialize(&self, comment: &str, now: SystemTime) -> String {
        let newline = if cfg!(windows) { "\r\n" } else { "\n" };
        let date = date::java_date(now);
        let mut out = format!("#{comment}{newline}#{date}{newline}");
        let mut entries: Vec<_> = self.0.iter().collect();
        entries.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
        for (key, value) in entries {
            escape(&mut out, key, true);
            out.push('=');
            escape(&mut out, value, false);
            out.push_str(newline);
        }
        out
    }

    pub fn store(&self, path: &Path, comment: &str) -> io::Result<()> {
        replace(path, self.serialize(comment, SystemTime::now()).as_bytes())
    }

    /// Like `store`, for a file whose content is partly lost by it: a copy is made first, and
    /// its path returned. Nothing is written without it, and it is removed if the write fails.
    pub fn store_keeping_copy(&self, path: &Path, comment: &str) -> io::Result<PathBuf> {
        let copy = set_aside(path)?;
        if let Err(error) = self.store(path, comment) {
            remove_if_redundant(&copy, path);
            return Err(error);
        }
        Ok(copy)
    }
}

/// After a failed write, a copy of an untouched file would only pile up at each start. A write
/// in place may have cut the file short: the copy is then all that is left.
fn remove_if_redundant(copy: &Path, path: &Path) {
    if let (Ok(kept), Ok(current)) = (fs::read(copy), fs::read(path))
        && kept == current
    {
        let _ = fs::remove_file(copy);
    }
}

/// The content of a settings file, `None` if there is none. Any other failure is the system's
/// and proves nothing about the content: the file must not be replaced.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => {
            let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
            Err(format!(
                "cannot read {}: {error}. Nothing was changed: fix this and start the server again",
                path.display()
            ))
        }
    }
}

/// Writes a temporary file then renames it over `path`, so that a failure leaves the old
/// content. A symbolic link stays, and its target keeps its permissions. Where the file cannot
/// be replaced but can be written, it is written in place, as vanilla does.
pub(crate) fn replace(path: &Path, contents: &[u8]) -> io::Result<()> {
    replace_by(path, contents, |from, to| fs::rename(from, to))
}

fn replace_by(
    path: &Path,
    contents: &[u8],
    rename: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    match path.metadata() {
        Ok(metadata) if metadata.is_file() => {}
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        // Nothing to lose: no file, a dangling link (written through) or not a regular file.
        _ => return fs::write(path, contents),
    }
    let target = fs::canonicalize(path)?;
    // A rename only needs a writable directory: ask for what writing in place needs.
    let metadata = OpenOptions::new().write(true).open(&target)?.metadata()?;
    // Random, so that what a killed process left is never in the way.
    let temporary = suffixed(&target, &format!(".{:x}.tmp", getrandom::u64()?));
    let file = match create_private(&temporary) {
        // The directory takes no new file.
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            return fs::write(&target, contents);
        }
        file => file?,
    };
    fill(&temporary, file, &metadata, |file| file.write_all(contents))?;
    let renamed = rename(&temporary, &target);
    if renamed.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    match renamed {
        // A mount point, such as a single file mounted in a container.
        Err(error) if error.kind() == io::ErrorKind::ResourceBusy => fs::write(&target, contents),
        renamed => renamed,
    }
}

/// Copies `path` to `<path>_corrupted_<date>`, without replacing anything.
fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let mut source = File::open(path)?;
    let now = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S%.3f");
    let copy = suffixed(path, &format!("_corrupted_{now}"));
    let like = source.metadata()?;
    fill(&copy, create_private(&copy)?, &like, |file| {
        io::copy(&mut source, file).map(drop)
    })?;
    Ok(copy)
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Creates a new file, never an existing one. The settings hold passwords: it is closed to
/// others until `fill` has given it its rights.
fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Fills and syncs the file just created at `path`, with the rights of `like`. It is removed if
/// that fails.
fn fill(
    path: &Path,
    mut file: File,
    like: &Metadata,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, fchown};
        // Only root may give a file away, so each is tried on its own.
        let _ = fchown(&file, None, Some(like.gid()));
        let _ = fchown(&file, Some(like.uid()), None);
    }
    let filled = (|| {
        write(&mut file)?;
        file.set_permissions(like.permissions())?;
        file.sync_all()
    })();
    if filled.is_err() {
        drop(file);
        let _ = fs::remove_file(path);
    }
    filled
}

fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\x0c')
}

/// Whether an odd number of backslashes ends `text`: the last one then escapes what follows.
fn ends_escaped(text: &str) -> bool {
    (text.len() - text.trim_end_matches('\\').len()) % 2 == 1
}

/// The entries of a file, still escaped, as the documentation of `Properties.load` describes
/// them. A natural line ends at `\n`, `\r`, `\r\n` or the end of the text, and loses its
/// leading blanks. Blank lines and comments are dropped. A line ending with an escaping
/// backslash goes on, without it, on the next natural line.
fn logical_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (natural, end) = rest.split_at(rest.find(['\r', '\n']).unwrap_or(rest.len()));
        rest = &end[if end.starts_with("\r\n") {
            2
        } else {
            end.len().min(1)
        }..];
        let natural = natural.trim_start_matches(is_blank);
        // Once a line has begun, `#` and `!` are part of it.
        if line.is_empty() && natural.starts_with(['#', '!']) {
            continue;
        }
        let continues = ends_escaped(natural);
        line.push_str(&natural[..natural.len() - usize::from(continues)]);
        // As Java, a backslash followed by at most one character of the text, a terminator,
        // makes an entry even of an empty line.
        let last = continues && end.len() <= 1;
        if last || (!continues && !line.is_empty()) {
            lines.push(std::mem::take(&mut line));
        }
    }
    // The text ended in the middle of a continued line.
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Key and value of a logical line. The key ends at the first `=`, `:` or blank that no
/// backslash escapes; blanks around one `=` or `:` belong to neither.
fn split_entry(line: &str) -> (&str, &str) {
    let end = line
        .match_indices(|c| matches!(c, '=' | ':') || is_blank(c))
        .map(|(at, _)| at)
        .find(|&at| !ends_escaped(&line[..at]))
        .unwrap_or(line.len());
    let (key, rest) = line.split_at(end);
    let rest = rest.trim_start_matches(is_blank);
    let value = rest.strip_prefix(['=', ':']).unwrap_or(rest);
    (key, value.trim_start_matches(is_blank))
}

/// `Properties.loadConvert`. Unpaired surrogates, which a `String` cannot hold, become U+FFFD.
fn unescape(text: &str) -> Result<String, MalformedEscape> {
    let mut out: Vec<u16> = Vec::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(mut c) = chars.next() {
        if c == '\\' {
            let Some(next) = chars.next() else { break };
            if next == 'u' {
                let mut unit = 0;
                for _ in 0..4 {
                    let digit = chars.next().and_then(|c| c.to_digit(16));
                    unit = unit * 16 + digit.ok_or(MalformedEscape)? as u16;
                }
                out.push(unit);
                continue;
            }
            c = match next {
                't' => '\t',
                'r' => '\r',
                'n' => '\n',
                'f' => '\x0c',
                other => other,
            };
        }
        out.extend_from_slice(c.encode_utf16(&mut [0; 2]));
    }
    Ok(String::from_utf16_lossy(&out))
}

/// `Properties.saveConvert` without unicode escaping.
fn escape(out: &mut String, text: &str, is_key: bool) {
    for (i, c) in text.chars().enumerate() {
        match c {
            ' ' if is_key || i == 0 => out.push_str("\\ "),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\x0c' => out.push_str("\\f"),
            '\\' | '=' | ':' | '#' | '!' => out.extend(['\\', c]),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn parse(text: &str) -> Vec<(String, String)> {
        Properties::parse(text).unwrap().0.into_iter().collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected
            .iter()
            .map(|&(k, v)| (k.into(), v.into()))
            .collect()
    }

    #[test]
    fn separators_and_blanks() {
        let text = " a = 1 \nb:2\nc 3\nd\t=\t=4\ne\nf==\n=g\nh : : i";
        let expected = [
            ("", "g"),
            ("a", "1 "),
            ("b", "2"),
            ("c", "3"),
            ("d", "=4"),
            ("e", ""),
            ("f", "="),
            ("h", ": i"),
        ];
        assert_eq!(parse(text), pairs(&expected));
    }

    #[test]
    fn comments_and_continuations() {
        let text = "#x=1\\\n  ! y\r\nlong=a\\\r\n   b\\\n#c\neven=d\\\\\nstop=e\\\n\nf=1\nlast=g\\";
        let expected = [
            ("even", "d\\"),
            ("f", "1"),
            ("last", "g"),
            ("long", "ab#c"),
            ("stop", "e"),
        ];
        assert_eq!(parse(text), pairs(&expected));
        assert_eq!(parse("\\\n#c=1\nk=v"), pairs(&[("k", "v")]));
        // A continuation onto nothing is not a line; a backslash at the very end is an empty key.
        for none in ["\\\r\n", "x\\\r\n\\\r\n", "\\\n "] {
            assert!(
                parse(none).iter().all(|(key, _)| !key.is_empty()),
                "{none:?}"
            );
        }
        // The text ends in the middle of a continued line.
        assert_eq!(parse("x\\\r\n"), pairs(&[("x", "")]));
        for empty_key in ["\\", "\\\n", "\\\r"] {
            assert_eq!(parse(empty_key), pairs(&[("", "")]), "{empty_key:?}");
        }
    }

    #[test]
    fn escapes() {
        let text = r"a\ b\=\:=\t\n\r\f\q\u00e9\uD83D\uDE00";
        assert_eq!(parse(text), pairs(&[("a b=:", "\t\n\r\x0cqé😀")]));
        for bad in [r"a=\u12", r"a=\u12g4", r"\u=1"] {
            assert_eq!(Properties::parse(bad), Err(MalformedEscape), "{bad}");
        }
    }

    #[test]
    fn encodings() {
        let utf8 = Properties::parse_utf8_or_latin1("k=é".as_bytes()).unwrap();
        let latin1 = Properties::parse_utf8_or_latin1(b"k=\xe9").unwrap();
        assert_eq!(utf8, latin1);
        assert_eq!(utf8.0["k"], "é");
    }

    #[test]
    fn serialize_escapes_sorts_and_reparses() {
        let mut p = Properties::default();
        p.0.insert("\u{ff00}".into(), "é".into());
        p.0.insert("\u{10000}".into(), String::new());
        p.0.insert("a b".into(), " c d=:#!\\\t".into());
        let text = p.serialize("Title", UNIX_EPOCH).replace("\r\n", "\n");
        // The date depends on the zone of the machine; `date` has its own tests.
        let date = date::java_date(UNIX_EPOCH);
        assert_eq!(
            text,
            format!(
                "#Title\n#{date}\n\
                 a\\ b=\\ c d\\=\\:\\#\\!\\\\\\t\n\u{10000}=\n\u{ff00}=é\n"
            )
        );
        assert_eq!(Properties::parse(&text).unwrap(), p);
    }

    fn entries(dir: &Path) -> usize {
        fs::read_dir(dir).unwrap().count()
    }

    #[test]
    fn only_a_missing_file_reads_as_none() {
        let dir = crate::test_dir("properties-read");
        assert_eq!(read(&dir.join("absent")), Ok(None));
        let error = read(&dir).unwrap_err();
        assert!(error.contains("properties-read"), "{error}");
        assert!(error.contains("os error"), "{error}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_write_that_cannot_be_done_leaves_the_file_and_no_other() {
        let dir = crate::test_dir("properties-keep");
        let path = dir.join("server.properties");
        fs::write(&path, "old").unwrap();
        let writable = fs::metadata(&path).unwrap().permissions();
        let mut readonly = writable.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&path, readonly).unwrap();
        // Root writes a read-only file, as it does in place.
        if OpenOptions::new().write(true).open(&path).is_err() {
            let properties = Properties::default();
            assert!(properties.store(&path, "c").is_err());
            assert!(properties.store_keeping_copy(&path, "c").is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "old");
            assert_eq!(entries(&dir), 1);
        }
        fs::set_permissions(&path, writable).unwrap();

        fs::remove_dir_all(dir).unwrap();
    }

    fn failing(kind: io::ErrorKind) -> impl FnOnce(&Path, &Path) -> io::Result<()> {
        move |_, _| Err(kind.into())
    }

    #[test]
    fn only_a_mount_point_is_written_in_place_when_the_rename_fails() {
        let dir = crate::test_dir("properties-rename");
        let path = dir.join("server.properties");
        fs::write(&path, "old").unwrap();
        for kind in [io::ErrorKind::PermissionDenied, io::ErrorKind::Other] {
            let error = replace_by(&path, b"new", failing(kind)).unwrap_err();
            assert_eq!(error.kind(), kind);
            assert_eq!(fs::read_to_string(&path).unwrap(), "old");
            assert_eq!(entries(&dir), 1);
        }
        replace_by(&path, b"new", failing(io::ErrorKind::ResourceBusy)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(entries(&dir), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_leftover_temporary_is_neither_in_the_way_nor_touched() {
        let dir = crate::test_dir("properties-leftover");
        let path = dir.join("server.properties");
        fs::write(&path, "old").unwrap();
        // What a killed server left, when names held the process id.
        let leftover = suffixed(&path, &format!(".{}.tmp", std::process::id()));
        fs::write(&leftover, "leftover").unwrap();
        for _ in 0..2 {
            Properties::default().store(&path, "c").unwrap();
        }
        assert_eq!(fs::read_to_string(&leftover).unwrap(), "leftover");
        assert_eq!(entries(&dir), 2);
        assert!(create_private(&leftover).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_filled_is_removed() {
        let dir = crate::test_dir("properties-fill");
        let path = dir.join("new");
        let file = create_private(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = file.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let like = dir.metadata().unwrap();
        let error = fill(&path, file, &like, |_| {
            Err(io::ErrorKind::StorageFull.into())
        });
        assert_eq!(error.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert_eq!(entries(&dir), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_copy_is_dropped_only_while_the_file_still_holds_it() {
        let dir = crate::test_dir("properties-redundant");
        let (path, copy) = (dir.join("file"), dir.join("copy"));
        fs::write(&copy, "old").unwrap();
        fs::write(&path, "cut").unwrap();
        remove_if_redundant(&copy, &path);
        assert!(copy.exists());
        fs::write(&path, "old").unwrap();
        remove_if_redundant(&copy, &path);
        assert!(!copy.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_that_takes_no_file_is_written_in_place_without_loss() {
        use std::os::unix::fs::PermissionsExt;

        let dir = crate::test_dir("properties-closed");
        let path = dir.join("server.properties");
        fs::write(&path, "old").unwrap();
        let mode = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o500);
        // Root creates files there all the same.
        if File::create_new(dir.join("probe")).is_err() {
            assert!(
                Properties::default()
                    .store_keeping_copy(&path, "c")
                    .is_err()
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), "old");
            Properties::default().store(&path, "c").unwrap();
            assert!(fs::read_to_string(&path).unwrap().starts_with("#c"));
            assert_eq!(entries(&dir), 1);
        }
        mode(0o700);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_group_of_the_file_is_kept() {
        use std::os::unix::fs::{MetadataExt, chown};

        let dir = crate::test_dir("properties-group");
        let path = dir.join("server.properties");
        fs::write(&path, "old").unwrap();
        let primary = fs::metadata(&path).unwrap().gid();
        let status = fs::read_to_string("/proc/self/status").unwrap();
        let groups = status.lines().find_map(|l| l.strip_prefix("Groups:"));
        // Another group this user may give the file to, if it has one.
        let other = groups
            .into_iter()
            .flat_map(str::split_whitespace)
            .filter_map(|group| group.parse().ok())
            .find(|&group| group != primary && chown(&path, None, Some(group)).is_ok());
        if let Some(group) = other {
            Properties::default().store(&path, "c").unwrap();
            assert_eq!(fs::metadata(&path).unwrap().gid(), group);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_without_delete_sharing_is_left_alone() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = crate::test_dir("properties-held");
        let path = dir.join("server.properties");
        fs::write(&path, "old").unwrap();
        // `FILE_SHARE_READ | FILE_SHARE_WRITE`: it can be written but not replaced.
        let held = OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(&path)
            .unwrap();
        assert!(Properties::default().store(&path, "c").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(entries(&dir), 1);
        drop(held);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_copy_holds_the_old_content() {
        let dir = crate::test_dir("properties-copy");
        let path = dir.join("server.properties");
        fs::write(&path, "old").unwrap();
        let copy = Properties::default()
            .store_keeping_copy(&path, "c")
            .unwrap();
        let name = copy.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("server.properties_corrupted_"), "{name}");
        assert_eq!(fs::read_to_string(&copy).unwrap(), "old");
        assert!(fs::read_to_string(&path).unwrap().starts_with("#c"));
        assert_eq!(entries(&dir), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_survive_a_write() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = crate::test_dir("properties-link");
        let (target, link) = (dir.join("target"), dir.join("link"));
        symlink("target", &link).unwrap();
        // A dangling link is written through.
        Properties::default().store(&link, "a").unwrap();
        assert!(link.symlink_metadata().unwrap().is_symlink() && target.is_file());

        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        let copy = Properties::default()
            .store_keeping_copy(&link, "b")
            .unwrap();
        assert!(link.symlink_metadata().unwrap().is_symlink());
        assert!(fs::read_to_string(&target).unwrap().starts_with("#b"));
        for file in [&target, &copy] {
            let mode = fs::metadata(file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o640, "{}", file.display());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
