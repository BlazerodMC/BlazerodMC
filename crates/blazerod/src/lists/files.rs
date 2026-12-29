//! The writing of the lists, and of the settings a command changes, on a thread: the tick
//! does not wait for the disk. Each file is replaced whole, in the order asked.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender, SyncSender};
use std::thread::JoinHandle;

use serde_json::Value;

use crate::properties::{self, Properties};

enum Job {
    File(PathBuf, String),
    Property(PathBuf, &'static str, String),
    /// Answered once what was asked before is done.
    Flush(SyncSender<()>),
}

/// Dropping it waits for what was asked to be written.
pub struct Writer {
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn start() -> io::Result<Self> {
        let (jobs, asked) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("List writer".to_owned())
            .spawn(move || {
                for job in asked {
                    match job {
                        Job::File(path, content) => {
                            if let Err(error) = properties::replace(&path, content.as_bytes()) {
                                log::warn!("Could not save {}: {error}", path.display());
                            }
                        }
                        Job::Property(path, key, value) => set_property(&path, key, value),
                        Job::Flush(done) => drop(done.send(())),
                    }
                }
            })?;
        Ok(Self {
            jobs: Some(jobs),
            thread: Some(thread),
        })
    }

    fn ask(&self, job: Job) {
        if !self
            .jobs
            .as_ref()
            .is_some_and(|jobs| jobs.send(job).is_ok())
        {
            log::warn!("The thread which writes the lists is gone: nothing is saved");
        }
    }

    pub fn file(&self, path: PathBuf, content: String) {
        self.ask(Job::File(path, content));
    }

    /// `Settings.update`: the settings file with this value.
    pub fn property(&self, path: PathBuf, key: &'static str, value: String) {
        self.ask(Job::Property(path, key, value));
    }

    pub fn flush(&self) {
        let (done, written) = mpsc::sync_channel(1);
        self.ask(Job::Flush(done));
        // An error says the thread is gone, which `ask` has told.
        let _ = written.recv();
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            // A panic has been logged.
            let _ = thread.join();
        }
    }
}

/// Changes one value of the file as it is now: vanilla writes what it read at its start,
/// over what was edited since. A file which cannot be read is left alone.
fn set_property(path: &Path, key: &str, value: String) {
    let saved = properties::read(path).and_then(|content| {
        let content = content.ok_or_else(|| "there is no file".to_owned())?;
        let mut settings = Properties::parse_utf8_or_latin1(&content)
            .map_err(|_| "malformed \\uxxxx encoding".to_owned())?;
        settings.0.insert(key.to_owned(), value);
        let comment = "Minecraft server properties";
        settings
            .store(path, comment)
            .map_err(|error| error.to_string())
    });
    if let Err(error) = saved {
        log::error!(
            "Failed to store properties to file: {}: {error}",
            path.display()
        );
    }
}

/// An array of objects with these fields, as the pretty printer of Gson writes it, which
/// escapes what HTML reads.
pub fn render(entries: impl Iterator<Item = Vec<(String, Value)>>) -> String {
    let object = |fields: Vec<(String, Value)>| {
        let lines: Vec<String> = fields
            .into_iter()
            .map(|(key, value)| {
                let value = format!("{value:#}").replace('\n', "\n    ");
                format!("    {}: {value}", Value::String(key))
            })
            .collect();
        format!("  {{\n{}\n  }}", lines.join(",\n"))
    };
    let entries: Vec<String> = entries.map(object).collect();
    match entries.is_empty() {
        true => "[]".to_owned(),
        false => html_safe(&format!("[\n{}\n]", entries.join(",\n"))),
    }
}

/// Gson escapes these wherever they are, which is only in strings.
pub fn html_safe(json: &str) -> String {
    let mut safe = String::with_capacity(json.len());
    for c in json.chars() {
        match c {
            '<' | '>' | '&' | '=' | '\'' | '\u{2028}' | '\u{2029}' => {
                safe += &format!("\\u{:04x}", u32::from(c));
            }
            c => safe.push(c),
        }
    }
    safe
}
