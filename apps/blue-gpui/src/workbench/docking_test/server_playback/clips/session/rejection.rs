//! Refuse delayed Blue Live work at the managed input port before it
//! reaches the engine. Keep a held preview audible across both refusals.
use super::*;

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn powered_mixer_rejects_foreign_and_stale_live_batches_without_retiring_the_mix(
    cx: &mut TestAppContext,
) {
    let study = session_study();
    let (dir, _, input) = editable(&study);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("rejection.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let lease = cx.update(|_, cx| {
        player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap()
    });
    let held = lease.press(1, 4500., 0.05).unwrap();
    let initial = [0.12, 0.18, 0., 0., 0., 0.05];
    witness.measure(cx, "held over Clips", initial);

    // Same literal notes and revision, but another document's authority.
    let original = trigger(&shell, cx);
    let mut other = ProjectDocument::default();
    assert!(other.load_xml(&study, "other.blue", "other-session").ok);
    let foreign = other
        .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
        .unwrap();
    assert_ne!(foreign.document, original.document);
    assert_eq!(foreign.revision, original.revision);
    assert_eq!(foreign.notes, original.notes);
    let refused = "The Live project changed before the trigger.";
    assert_eq!(lease.trigger(foreign).unwrap_err(), refused);
    witness.measure(cx, "foreign trigger rejected", initial);

    // A supported return edit advances the revision without revoking input.
    fader(&shell, cx, "Room");
    let current = trigger(&shell, cx);
    assert_eq!(current.document, original.document);
    assert!(current.revision > original.revision);
    assert_eq!(current.notes, original.notes);
    assert_eq!(lease.trigger(original).unwrap_err(), refused);
    witness.measure(cx, "stale trigger rejected", [0.12, 0.15, 0., 0., 0., 0.05]);
    assert!(held.active() && lease.ready());

    // Exactly one 3 kHz voice now joins the unchanged Clip and preview owners.
    lease.trigger(current).unwrap();
    witness.measure(
        cx,
        "current trigger accepted",
        [0.12, 0.15, 0., 0.09, 0., 0.05],
    );
    drop(held);
    witness.measure(cx, "independent release", [0.12, 0.15, 0., 0.09, 0., 0.]);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn disconnect_and_held_key_limit_release_only_the_device_voice(cx: &mut TestAppContext) {
    // A three-degree scale puts key 69 exactly three octaves above 468.75 Hz.
    // This keeps the real device mapping on its own phase-aligned probe tone.
    let study = session_study().replace(
        "</blueData>",
        r#"<midiInputProcessor>
        <keyMapping>TUNING_CPS</keyMapping><velMapping>CONSTANT</velMapping>
        <ampConstant>0.07</ampConstant>
        <scale><baseFrequency>468.75</baseFrequency><octave>2</octave>
        <ratios><ratio>1</ratio><ratio>1.25</ratio><ratio>1.5</ratio></ratios>
        </scale></midiInputProcessor></blueData>"#,
    );
    let (dir, _, input) = editable(&study);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("device.pcm");
    let player = capture(&shell, cx, &pcm);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let (doc, lease) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected editable project")
        };
        let doc = project.read(cx).history().unwrap().document().clone();
        let lease = player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap();
        (doc, lease)
    });
    assert_eq!(doc.map_midi_input(69, 80).unwrap(), (3750., 0.07));
    let preview = lease.press(1, 4500., 0.05).unwrap();
    let backing = [0.12, 0.18, 0., 0., 0., 0.05];
    witness.measure(cx, "before device", backing);
    for (overflow, label) in [
        (false, "lost MIDI device"),
        (true, "held key limit"),
        (false, "new device after overflow"),
    ] {
        crate::workbench::midi::simulate_input_termination(&lease, &doc, overflow, || {
            witness.measure(
                cx,
                "device key and preview",
                [0.12, 0.18, 0., 0., 0.07, 0.05],
            );
        });
        witness.measure(cx, label, backing);
        assert!(preview.active() && lease.ready());
    }
    drop(preview);
    witness.measure(cx, "only Clips", [0.12, 0.18, 0., 0., 0., 0.]);
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}
