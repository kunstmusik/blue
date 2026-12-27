//! Dynamic meters arrive on the event stream alongside ordinary meter windows.
use super::*;
use std::time::{Duration, Instant};

fn read_return(audio: &mut Capture, room: &str, full_scale: f64) -> (u16, u64) {
    let end = Instant::now() + Duration::from_secs(2);
    let mut stock = false;
    loop {
        let state = audio.run.state().unwrap();
        assert!(
            state.running && Instant::now() < end,
            "missing Subchannel reading: {state:?}"
        );
        assert_eq!(state.pass_id, Some(audio.pass));
        assert!(!state.meters_unavailable);
        if let Some(window) = state.meters {
            assert_eq!(window.lanes.len(), 4);
            stock = true;
        }
        let dynamic = state.dynamic_meters.unwrap();
        assert_eq!(dynamic.bindings.len(), 1);
        let binding = &dynamic.bindings[0];
        assert_eq!(binding.owner, room);
        if let Some(window) = dynamic.window
            && stock
            && window.lanes[0][0] > 0.
        {
            assert_eq!(window.lanes.len(), 2);
            for (lane, amplitude) in window.lanes.iter().zip([0.16, 0.08]) {
                // Source has unity gain, Send is half, return is -6 dB.
                let peak = amplitude * 0.5 * level(-6.) / full_scale;
                let rms = peak / std::f64::consts::SQRT_2;
                assert!((f64::from(lane[0]) - rms).abs() < rms * 0.08, "{window:?}");
                assert!(
                    (f64::from(lane[1]) - peak).abs() < peak * 0.02,
                    "{window:?}"
                );
                assert!(lane[2] >= lane[1]);
            }
            return (binding.token, binding.incarnation);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn fresh_return_meters_use_effective_full_scale_and_follow_restoration() {
    for scale in [1., 8.] {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../fixtures/automation-gain.blue").replace(
            "<zeroDbFS>1</zeroDbFS>",
            &format!("<zeroDbFS>{scale}</zeroDbFS>"),
        );
        assert!(doc.load_xml(&xml, "meters.blue", "meter-study").ok);
        let source = doc.mixer_snapshot().channels[0].id.clone();
        let mut audio = Capture::start(&doc, 1., true);
        assert!(
            audio
                .run
                .state()
                .unwrap()
                .dynamic_meters
                .unwrap()
                .bindings
                .is_empty()
        );
        edit(&mut doc, MixerEdit::AddSubchannel {});
        let room = doc.mixer_snapshot().channels[1].id.clone();
        edit(
            &mut doc,
            MixerEdit::SetChannelLevel {
                target: room.clone(),
                level: -6.,
            },
        );
        add_send(&mut doc, &source, MixerTap::Pre, &room, 0.5);
        let wet = 1. + 0.5 * level(-6.);
        audio.adopt(&doc, "new Subchannel", wet);
        let first = read_return(&mut audio, &room, scale);
        let removal = edit(
            &mut doc,
            MixerEdit::RemoveSubchannel {
                target: room.clone(),
            },
        );
        audio.adopt(&doc, "Subchannel removed", 1.5);
        let empty = audio.run.state().unwrap().dynamic_meters.unwrap();
        assert!(empty.bindings.is_empty() && empty.window.is_none());
        doc.replay(&removal.inverse).unwrap();
        audio.adopt(&doc, "restored Subchannel", wet);
        let restored = read_return(&mut audio, &room, scale);
        assert_eq!(restored.0, first.0);
        assert_ne!(restored.1, first.1);
        audio.run.stop().unwrap();
    }
}
