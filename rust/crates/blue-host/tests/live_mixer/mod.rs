use blue_data::project::{MixerEdit, ProjectChange, ProjectDocument, ProjectOperation};
use blue_host::engine::EngineSession;
use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

pub const RATE: usize = 44_100;
pub const QUANTUM: u64 = 64;
pub const STUDY: &str = include_str!("../../../../fixtures/automation-gain.blue");

pub struct Scratch(pub PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn edit(doc: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap()
}

pub fn master_windows(run: &mut EngineSession, frame: u64) -> usize {
    master_windows_at_rate(run, frame, RATE)
}

pub fn master_windows_at_rate(run: &mut EngineSession, frame: u64, rate: usize) -> usize {
    let target = frame + rate as u64 / 8;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let state = run.state().unwrap();
        assert!(state.running && Instant::now() < deadline, "{state:?}");
        if state.sample_frames >= target {
            return target as usize - rate / 20;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

pub fn stereo_rms(bytes: &[u8], frame: usize) -> [f64; 2] {
    let count = RATE / 20; // 22 periods at 440 Hz.
    let start = 16 + frame * 16;
    let window = &bytes[start..start + count * 16];
    [0, 8].map(|lane| {
        (window
            .chunks_exact(16)
            .map(|pair| f64::from_le_bytes(pair[lane..lane + 8].try_into().unwrap()).powi(2))
            .sum::<f64>()
            / count as f64)
            .sqrt()
    })
}
