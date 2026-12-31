//! Playback suites share one process. Keep global settings and working directories unchanged.
mod audio_clip_stretch;
mod blue_live;
mod managed_input;
mod prepared_track_media;
mod realtime_automation;
mod scheduled_dependencies;
mod stock_score;

#[test]
fn every_playback_suite_is_listed() {
    let listed = include_str!("main.rs");
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/playback");
    for entry in std::fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "main.rs" {
            continue;
        }
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "rs") || path.join("mod.rs").is_file() {
            let name = path.file_stem().unwrap().to_str().unwrap();
            assert!(
                listed.lines().any(|line| line == format!("mod {name};")),
                "Add `mod {name};` to tests/playback/main.rs"
            );
        }
    }
}
