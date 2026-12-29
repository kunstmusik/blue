//! Render the saved arrangement from frame zero. A live performance has
//! different histories before the final edit, so start fresh delays here.
use super::{END, Pair, SR, Study};
use crate::{engine::Player, test_support::interleaved_pcm16};

pub(in super::super) fn chain(csd: &str, pre: bool, cursor: usize) {
    let mut study = Study::new(pre);
    verify(csd, |n| study.sample(n, cursor, 1.));
}

pub(in super::super) fn verify(csd: &str, mut sample: impl FnMut(usize) -> Pair) {
    let (rate, pcm) = interleaved_pcm16(&Player::render_test_wave(csd));
    assert_eq!(rate, SR as u32);
    assert_eq!(pcm.len(), 2 * END);
    let mut peak = [0_f64; 2];
    for (n, stereo) in pcm.as_chunks::<2>().0.iter().enumerate() {
        for (lane, expected) in sample(n).into_iter().enumerate() {
            let actual = f64::from(stereo[lane]) / 32768.;
            let error = (expected - actual).abs();
            // One PCM16 step allows truncation or rounding at the output.
            assert!(
                error <= 1. / 32768. + 1e-10,
                "fresh Disk frame {n}, lane {lane}: {actual} vs {expected}"
            );
            peak[lane] = peak[lane].max(error);
        }
    }
    eprintln!("fresh Disk {END} stereo frames, peak error {peak:?}");
}
