//! An inserted Master Post writer joins the running Score clock on adoption.
use super::*;
use blue_data::project::ProjectChange;

fn paste(doc: &mut ProjectDocument, from: f64, to: f64) -> ProjectChange {
    let study = study_with(&INSERT.replace(
        r#"bdresolution="-1"/>"#,
        &format!(
            r#"bdresolution="-1" automationEnabled="true">
           <line version="2" min="0" max="1">
           <linePoint x="0" y="{from}"/><linePoint x="4" y="{to}"/>
           </line></parameter>"#
        ),
    ));
    let master = study.mixer_snapshot().channels.pop().unwrap();
    let effect = study.copy_effect(&master.post[0].id).unwrap();
    let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    edit(
        doc,
        MixerEdit::PasteEffect {
            channel,
            tap: MixerTap::Post,
            after: None,
            effect: doc.detached_effect_transfer(&effect.xml()).unwrap(),
        },
    )
}

fn adopt(doc: &ProjectDocument, audio: &mut Capture, revision: u64, inserted: bool) -> usize {
    let next = if inserted {
        doc.live_mixer_routing_with_inserted_gain(&audio.startup, &audio.plan)
    } else {
        doc.live_mixer_routing_update(&audio.startup)
    }
    .unwrap();
    let receipt = audio
        .run
        .publish_current_routing_and_effect(next, Arc::new(AtomicU32::new(doc.revision())))
        .unwrap()
        .unwrap();
    assert_eq!(receipt.revision, doc.revision());
    assert_eq!(receipt.audible_revision, revision);
    assert_eq!(receipt.sample_frame % QUANTUM, 0);
    assert!(audio.run.confirmed_manual_gains().is_empty());
    let window = master_windows(&mut audio.run, receipt.sample_frame);
    if !inserted {
        audio.changes.push(("undo", window, [level(-6.); 2]));
    }
    assert_eq!(audio.run.state().unwrap().pass_id, Some(audio.pass));
    receipt.sample_frame as usize
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7"]
fn inserted_automated_gain_adopts_score_time_and_retires_its_writer_in_one_pass() {
    let mut doc = held(false);
    let dry = level(-6.);
    let mut audio = Capture::start_with(&doc, dry, false, true);
    let first = audio.changes[0].1;
    let paste_gain = paste(&mut doc, 0.75, 0.25);
    let install = adopt(&doc, &mut audio, 1, true);
    let redo = doc.replay(&paste_gain.inverse).unwrap();
    let removal = adopt(&doc, &mut audio, 2, false);
    let undo = doc.replay(&redo.inverse).unwrap();
    let restore = adopt(&doc, &mut audio, 3, true);
    doc.replay(&undo.inverse).unwrap();
    let retire = adopt(&doc, &mut audio, 4, false);

    // A new owner with an opposite slope exposes a leaked earlier writer
    // even when Redo itself restored the exact same parameter and curve.
    paste(&mut doc, 0.25, 0.75);
    let replacement = adopt(&doc, &mut audio, 5, true);
    let end = replacement + RATE / 8;
    assert!(end < 4 * RATE);
    audio.verify_with(|pcm| {
        let sample = |frame: usize, lane: usize| {
            let i = 16 + frame * 16 + lane * 8;
            f64::from_le_bytes(pcm[i..i + 8].try_into().unwrap())
        };
        for (start, until, initial, slope) in [
            (install, removal, 0.75, -0.125),
            (restore, retire, 0.75, -0.125),
            (replacement, end, 0.25, 0.125),
        ] {
            // One value per k-block, mixed in with the native 10 ms
            // admission envelope. The held voice repeats every 50 ms.
            for frame in start..until {
                let block = frame - frame % QUANTUM as usize;
                let gain = initial + slope * block as f64 / RATE as f64;
                let wet = ((frame - start) as f64 / (RATE / 100 - 1) as f64).min(1.);
                let reference = first + (frame - first) % (RATE / 20);
                for lane in 0..2 {
                    let expected = sample(reference, lane) * (1. + (gain - 1.) * wet);
                    let actual = sample(frame, lane);
                    assert!(
                        (actual - expected).abs() < 1e-6,
                        "insert {start} lane {lane} frame {frame}: {actual} vs {expected}"
                    );
                }
            }
        }
    });
}
