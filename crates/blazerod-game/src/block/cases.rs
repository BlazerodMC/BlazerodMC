//! Pins what a function answers over many cases, as one digest for each run of them.
//!
//! When a digest differs, `BLAZEROD_CASES=<folder>` writes every case and its answer to
//! `<folder>/<name>.txt`: run it on this commit and on the last one which passed, and compare
//! the two files.

use std::fmt::Write;

/// `lines` holds one case a line. `expected` has the FNV-1a digest of each run of `run` lines.
pub(crate) fn check(name: &str, lines: &[String], run: usize, expected: &[u64]) {
    if let Ok(folder) = std::env::var("BLAZEROD_CASES") {
        let mut text = String::new();
        for (case, line) in lines.iter().enumerate() {
            writeln!(text, "{case} {line}").expect("a string");
        }
        std::fs::write(format!("{folder}/{name}.txt"), text).expect("cases");
    }
    let digest = |lines: &[String]| {
        let bytes = lines.iter().flat_map(|line| line.bytes().chain(*b"\n"));
        bytes.fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        })
    };
    let ours: Vec<u64> = lines.chunks(run).map(digest).collect();
    let differs = ours.iter().zip(expected).position(|(a, b)| a != b);
    let differs = differs.or((ours.len() != expected.len()).then_some(ours.len()));
    assert!(
        differs.is_none(),
        "{name}: the cases from {} differ (see block/cases.rs); digests {ours:#x?}",
        differs.unwrap_or(0) * run
    );
}
