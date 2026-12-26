//! Acceptance for the private voices produced by repeated and sequenced Machines.
use super::*;

fn levels(bytes: &[u8], seconds: f64) -> [f64; 2] {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        RATE as u32
    );
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let center = (seconds * RATE as f64).round() as usize;
    let half = RATE / 50;
    let frames = bytes[16..].as_chunks::<16>().0;
    let mut power = [0.; 2];
    for frame in &frames[center - half..center + half] {
        for (sum, channel) in power.iter_mut().zip(frame.as_chunks::<8>().0) {
            let sample = f64::from_le_bytes(*channel);
            assert!(sample.is_finite());
            *sum += sample * sample;
        }
    }
    power.map(|sum| (sum / (2 * half) as f64).sqrt())
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn repeated_both_machine_restarts_the_ramp_and_releases_each_voice(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../../../rust/fixtures/repeated-machine.blue");
    let (dir, _, input) = editable(xml);
    let (shell, view) = open_input(cx, input);
    for name in ["first.pcm", "replay.pcm"] {
        let path = dir.path().join(name);
        let player = capture(&shell, view, &path);
        click_transport(view, "blue-play");
        let (status, log, elapsed) = finish(&player, view, 4.2);
        assert!(elapsed > 3.5, "{status} {log}");
        let pcm = fs::read(path).unwrap();
        assert_eq!(levels(&pcm, 0.12), [0.; 2]);
        for cycle in 0..4 {
            let start = 0.25 + f64::from(cycle);
            // The release of the previous voice overlaps its successor's quiet attack.
            let [attack, right] = levels(&pcm, start + 0.03);
            assert!(right < 1e-5);
            if cycle == 0 {
                assert!((0.001..0.009).contains(&attack), "{attack}");
            } else {
                assert!((0.09..0.13).contains(&attack), "{attack}");
            }
            let [ramp, marker] = levels(&pcm, start + 0.23);
            assert!((0.028..0.038).contains(&ramp), "{ramp}");
            assert!((0.065..0.076).contains(&marker), "{marker}");
            let [late, right] = levels(&pcm, start + 0.45);
            assert!(
                (0.058..0.07).contains(&late) && right < 1e-5,
                "{late} {right}"
            );
        }
    }
}
