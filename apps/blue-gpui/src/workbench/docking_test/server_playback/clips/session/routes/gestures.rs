//! Real Workbench controls over a silent engine. Only the physical MIDI
//! endpoint is substituted. Each pitch has its own stereo PCM witness.
use super::*;
use blue_data::project::LayerEdit;
use gpui_kit::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, point, px};

fn add_path(shell: &Entity<Workbench>, cx: &mut VisualTestContext) {
    apply(shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSubchannel {})).into()
    });
    apply(shell, cx, |doc| {
        let strips = doc.mixer_snapshot().channels;
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::AddSend {
            channel: strips[0].id.clone(),
            tap: MixerTap::Post,
            destination: strips[1].id.clone(),
        }))
        .into()
    });
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn live_trigger_keyboard_and_device_disconnect_share_score_and_clips(cx: &mut TestAppContext) {
    // Key 69 from the device is 3750 Hz. Computer key J maps to key 70,
    // the next degree at 6/5. The enabled pair replaces the released low Clip.
    let xml = routed_voices()
        .replace("<ratio>1.25</ratio>", "<ratio>1.2</ratio>")
        .replace(" 1 440 0.12\n", " 1 1500 0.12\n")
        // Suppress only the periodic Score marker. All held voices keep
        // their attack markers even if they restart in phase.
        .replace("aAttack linseg 0.03", "aAttack linseg (p4 == 1500 ? 0 : 0.03)")
        .replace(r#"columns="1" rows="1""#, r#"columns="1" rows="2""#)
        .replace("</liveObject></bin>", r#"</liveObject>
          <liveObject uniqueId="pair"><enabled>true</enabled><soundObject type="blue.soundObject.GenericScore">
            <name>Pair</name><score>i1 0 24 2250 0.06</score>
          </soundObject></liveObject></bin>"#);
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("gestures.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.update(|window, _| window.activate_window());
    cx.dispatch_action(crate::ShowBlueLive);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let master = 10_f64.powf(-6. / 20.);
    witness.measure(
        cx,
        "initial attacks",
        [0.12 * master, 0.12 * master, 0., 0., 0., 0.],
    );
    let first = join(&shell, &player, cx);
    witness.begin_score(cx);
    return_first(&shell, &player, cx, first);
    let (doc, lease) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let doc = project.read(cx).document().unwrap().clone();
        let port = player
            .read(cx)
            .clips_status()
            .unwrap()
            .input
            .lease()
            .unwrap();
        (doc, port)
    });
    let mix = |paths: f64, live: f64, midi: f64, key: f64| {
        [0.06 * live, 0.12, 0.12, 0.09 * live, midi, key].map(|v| v * master * paths)
    };
    witness.measure(cx, "Score and Clip", mix(1., 0., 0., 0.));
    let mut cursor = 0;
    check_attacks(&pcm, &mut cursor, 2, master);
    let key = || Keystroke {
        key: "j".into(),
        ..Default::default()
    };
    crate::workbench::midi::simulate_input_termination(&lease, &doc, false, || {
        witness.measure(cx, "held device", mix(1., 0., 0.07, 0.));
        check_attacks(&pcm, &mut cursor, 1, master);
        click_transport(cx, "blue-live-trigger");
        witness.measure(cx, "enabled Live pair", mix(1., 1., 0.07, 0.));
        check_attacks(&pcm, &mut cursor, 2, master);
        add_path(&shell, cx);
        witness.measure(cx, "held voices routed", mix(2., 1., 0.07, 0.));
        check_attacks(&pcm, &mut cursor, 0, master);
        cx.update(|window, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!()
            };
            let project = project.clone();
            let id = project.read(cx).instruments()[0].id.clone();
            project.update(cx, |project, cx| {
                project.accept_selection(&crate::project::Target::Instrument(id), window, cx);
            });
            let current = project.read(cx).document().unwrap();
            assert_eq!(current.map_midi_input(70, 127).unwrap(), (4500., 0.07));
            assert!(player.read(cx).input_port(current).is_some());
        });
        cx.dispatch_action(crate::ShowVirtualKeyboard);
        cx.run_until_parked();
        let piano = cx.debug_bounds("virtual-keyboard-piano").unwrap();
        cx.simulate_click(piano.center(), Modifiers::default());
        cx.simulate_event(KeyDownEvent {
            keystroke: key(),
            is_held: false,
            prefer_character_input: false,
        });
        witness.measure(cx, "new keyboard attack", mix(2., 1., 0.07, 0.07));
        // The focus click may also have sounded a note. Start counting
        // again once the computer-key attack has settled.
        cursor = (fs::metadata(&pcm).unwrap().len() as usize - 16) / 16;
        apply(&shell, cx, |_| Command::Undo);
        witness.measure(cx, "Undo while held", mix(1., 1., 0.07, 0.07));
        check_attacks(&pcm, &mut cursor, 0, master);
        apply(&shell, cx, |_| Command::Redo);
        witness.measure(cx, "Redo while held", mix(2., 1., 0.07, 0.07));
        check_attacks(&pcm, &mut cursor, 0, master);
    });
    witness.measure(cx, "device disconnected", mix(2., 1., 0., 0.07));
    check_attacks(&pcm, &mut cursor, 0, master);
    cx.simulate_event(KeyUpEvent { keystroke: key() });
    witness.measure(cx, "keyboard released", mix(2., 1., 0., 0.));
    click_transport(cx, "blue-notes-off");
    witness.measure(cx, "only Score and Clip remain", mix(2., 0., 0., 0.));
    click_transport(cx, "blue-audio");
    witness.await_retirement(cx, &lease);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn piano_roll_pitch_header_releases_only_its_routed_preview(cx: &mut TestAppContext) {
    // A literal template gives a deterministic signal for any visible row.
    // The placed roll has no scheduled notes and uses Orchestra assignment 1.
    // Keep the launcher Score Track-only. This Track has no private
    // instrument, so the roll addresses the same numeric assignment.
    let mut xml = routed_voices();
    let start = xml
        .find(r#"<soundObject type="blue.soundObject.GenericScore">"#)
        .unwrap();
    let end = xml[start..].find("</soundObject>").unwrap() + start;
    xml.replace_range(
        start..end,
        r#"<soundObject type="blue.soundObject.PianoRoll">
              <startTime>0</startTime><subjectiveDuration>32</subjectiveDuration>
              <name>Audition</name><timeBehavior>2</timeBehavior>
              <noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; 4500 0.05</noteTemplate>
              <instrumentId>1</instrumentId>"#,
    );
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("pitch.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let block = cx.debug_bounds("timeline-block-0-0-0").unwrap();
    cx.simulate_click(
        point(block.left() + px(24.), block.center().y),
        Modifiers::default(),
    );
    cx.run_until_parked();
    cx.update(|_, cx| assert!(shell.read(cx).can_audition(cx)));
    cx.dispatch_action(crate::ShowScoreEditor);
    cx.run_until_parked();
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let master = 10_f64.powf(-6. / 20.);
    let mix =
        |paths: f64, preview: f64| [0.12, 0.12, 0., 0., 0., preview].map(|v| v * master * paths);
    witness.measure(cx, "Clips", mix(1., 0.));
    let mut cursor = 0;
    check_attacks(&pcm, &mut cursor, 2, master);
    add_path(&shell, cx);
    witness.measure(cx, "new path", mix(2., 0.));
    let header = cx.debug_bounds("piano-roll-pitch-header").unwrap().center();
    let press = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(header, MouseButton::Left, Modifiers::default());
    };
    let release = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_up(header, MouseButton::Left, Modifiers::default());
    };

    press(cx);
    witness.measure(cx, "held pitch", mix(2., 0.05));
    check_attacks(&pcm, &mut cursor, 1, 2. * master);

    // Use the Mixer's transient Send lease without transferring pointer
    // capture or changing the editor revision underneath the held pitch.
    let (preview, reduced) = cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("editable project")
        };
        let doc = project.read(cx).document().unwrap();
        let strips = doc.mixer_snapshot().channels;
        let entry = &strips[0].post[0];
        let send = entry.send.as_ref().unwrap();
        assert_eq!(send.amount, 1.);
        let target = |value| vec![(entry.id.clone(), send.parameter_id.clone(), value)];
        let preview = player
            .read(cx)
            .preview(doc.document_id(), doc.revision(), target(send.amount))
            .unwrap();
        (preview, target(0.25))
    });
    assert!(preview.update(reduced));
    witness.measure(cx, "reduced Send while pitch held", mix(1.25, 0.05));
    drop(preview);
    witness.measure(cx, "cancel Send preview while pitch held", mix(2., 0.05));
    check_attacks(&pcm, &mut cursor, 0, master);
    release(cx);
    witness.measure(cx, "explicit release", mix(2., 0.));
    check_attacks(&pcm, &mut cursor, 0, master);

    // Undo cancels the Score editor gesture before replaying history.
    // A late drag or release must not reissue it on the new binding.
    press(cx);
    witness.measure(cx, "second press", mix(2., 0.05));
    check_attacks(&pcm, &mut cursor, 1, 2. * master);
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "Undo cancels preview and removes Send", mix(1., 0.));
    cx.simulate_mouse_move(
        header + point(px(0.), px(20.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    release(cx);
    witness.measure(cx, "stale drag and release", mix(1., 0.));
    check_attacks(&pcm, &mut cursor, 0, master);

    // An ordinary Mixer operation skips the Undo preflight but publishes
    // a fresh editor revision. Even an unused Subchannel edit retires the
    // old gesture. The sounding Clips must continue without a new attack.
    press(cx);
    witness.measure(cx, "fresh press after Undo", mix(1., 0.05));
    check_attacks(&pcm, &mut cursor, 1, master);
    apply(&shell, cx, |doc| {
        let strips = doc.mixer_snapshot().channels;
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
            target: strips[1].id.clone(),
            level: -6.,
        }))
        .into()
    });
    witness.measure(cx, "new revision cancels preview", mix(1., 0.));
    release(cx);
    check_attacks(&pcm, &mut cursor, 0, master);
    stop(&shell, &player, cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing, managed input and paced null PCM"]
fn linked_audio_mute_solo_and_master_gate_the_held_mix_independently(cx: &mut TestAppContext) {
    let xml = session_study().replacen("<score>", r#"<score trackLayerMuteSoloMode="audio">"#, 1);
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("linked.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.update(|window, _| window.activate_window());
    cx.dispatch_action(crate::ShowBlueLive);
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    let first = join(&shell, &player, cx);
    witness.begin_score(cx);
    return_first(&shell, &player, cx, first);
    click_transport(cx, "blue-live-trigger");
    let full = [0., 0.18, 0.12, 0.09, 0., 0.];
    witness.measure(cx, "three sources", full);
    let layer = |cx: &mut VisualTestContext, edit| {
        apply(&shell, cx, |doc| {
            let second = doc.score_layer_targets()[1].id.clone();
            ProjectOperation::Layer(doc.layer_patch(second, edit)).into()
        });
    };
    layer(cx, LayerEdit::SetMuted { muted: true });
    witness.measure(cx, "muted linked Clip", [0., 0., 0.12, 0.09, 0., 0.]);
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "Clip restored", full);
    layer(cx, LayerEdit::SetSolo { solo: true });
    witness.measure(cx, "solo includes the Send", [0., 0.18, 0., 0., 0., 0.]);
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "solo released", full);
    apply(&shell, cx, |doc| {
        ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
            target: doc.mixer_snapshot().channels.pop().unwrap().id,
            muted: Some(true),
            solo: None,
        }))
        .into()
    });
    witness.measure(cx, "Master muted", [0.; 6]);
    apply(&shell, cx, |_| Command::Undo);
    witness.measure(cx, "Master restored", full);
    stop(&shell, &player, cx);
}

#[gpui::test]
#[ignore = "requires Blue Engine shared routing and paced null PCM"]
fn event_mute_filters_score_attacks_without_gating_the_launched_clip(cx: &mut TestAppContext) {
    let xml = session_study()
        .replacen("<score>", r#"<score trackLayerMuteSoloMode="event">"#, 1)
        .replacen(
            r#"<track name="First""#,
            r#"<track name="First" muted="true""#,
            1,
        );
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let pcm = dir.path().join("events.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        let doc = project.read(cx).document().unwrap();
        let (score, _) = doc.prepare_clips(false, Default::default()).unwrap();
        assert!(score.events.is_empty(), "First is the only Score source");
    });
    power_and_launch(&shell, &player, cx);
    let mut witness = Witness::new(cx, &pcm, &player, true);
    witness.measure(cx, "both Clips audible", [0.12, 0.18, 0., 0., 0., 0.]);
    stop(&shell, &player, cx);
}
