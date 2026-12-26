//! Half a second of the note A in every kind of file the app offers to open.
//! The files were made for these tests, so there is nobody's music in them.
use std::{collections::BTreeSet, fs, path::PathBuf};

pub fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/sounds")
}

/// All of them. On a Mac this includes silence as xHE-AAC, a kind of its own that
/// also ends in .m4a: there the app has to read it with the help of the system.
pub fn all() -> Vec<PathBuf> {
    let files: BTreeSet<PathBuf> = fs::read_dir(folder())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    let config = include_str!("../../../src-tauri/tauri.conf.json");
    let config: serde_json::Value = serde_json::from_str(config).unwrap();
    for kind in config["bundle"]["fileAssociations"].as_array().unwrap() {
        for ending in kind["ext"].as_array().unwrap() {
            let ending = ending.as_str().unwrap();
            assert!(
                ending.starts_with("m3u")
                    || files.contains(&folder().join(format!("tone.{ending}"))),
                "The app offers .{ending}, but no test sound has that ending"
            );
        }
    }
    files
        .into_iter()
        .filter(|file| cfg!(target_os = "macos") || !is_silent(file))
        .collect()
}

pub fn is_silent(path: &std::path::Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("silence"))
}

/// Fails unless the note is there, neither too high nor too low, too loud nor
/// too quiet. Expects one channel with 44,100 steps a second.
pub fn assert_note(samples: &[u8], path: &std::path::Path) {
    let samples: Vec<f64> = samples
        .chunks_exact(2)
        .map(|pair| f64::from(i16::from_le_bytes([pair[0], pair[1]])) / 32_768.0)
        .collect();
    let middle = &samples[samples.len() / 4..samples.len() * 3 / 4];
    let waves = middle
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count();
    let pitch = waves as f64 * 44_100.0 / middle.len() as f64;
    let height = middle.iter().map(|v| v * v).sum::<f64>() / middle.len() as f64;
    let height = (2.0 * height).sqrt();
    let seconds = samples.len() as f64 / 44_100.0;
    // The MP3 was put together by hand; its note is a little higher and quieter.
    assert!(
        (0.45..0.55).contains(&seconds)
            && (430.0..465.0).contains(&pitch)
            && (0.17..0.26).contains(&height),
        "{}: {seconds:.3} s, {pitch:.0} Hz, {height:.3}",
        path.display()
    );
}
