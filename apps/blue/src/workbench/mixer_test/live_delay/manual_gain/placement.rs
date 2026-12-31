//! The direct path and a parallel Send hear different gain orders on one pass.
use super::*;

#[gpui::test]
fn installed_gain_send_history(cx: &mut TestAppContext) {
    move_across_send(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and temporary capture only"]
fn installed_gain_send_playback(cx: &mut TestAppContext) {
    move_across_send(cx, true);
}

fn move_across_send(cx: &mut TestAppContext, play: bool) {
    const POST: &str = "mixer-chain-2-post";
    let xml = insertion::empty_study()
        .replace("i1 0 4 0.5 0", "i1 0 4 1 0")
        .replacen(
            r#"<effectsChain bin="pre"/>"#,
            r#"<effectsChain bin="pre">
                <send><sendChannel>Room</sendChannel><level>0.25</level><enabled>true</enabled></send>
            </effectsChain>"#,
            1,
        )
        .replace(
            "</channelList>",
            r#"</channelList>
            <channelList list="subChannels">
                <channel><name>Room</name><outChannel>Master</outChannel><level>0</level></channel>
            </channelList>"#,
        );
    let (dir, shell, project, mut main) = setup_with_xml_focus(cx, &xml, POST);
    let initial = mixer(cx, &project);
    let send = &initial.channels[0].pre[0];
    let gain = donor_gain(false);
    let base = seed_gain(&mut main, &project, &gain);
    let path = dir.path().join("gain-placement.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut main, &path));
    insertion::command(&mut main, POST, "mixer-paste");
    let master = mixer(cx, &project);
    let gain = &master.channels[2].post[0];
    let mut samples = Vec::new();
    let mut check = |view: &mut VisualTestContext, step: u32, cursor, stage, scale| {
        let pos = cx.read(|cx| project.read(cx).history().unwrap().position());
        assert_eq!((pos.cursor, pos.revision), (cursor, base + step));
        if let Some(pass) = &playing {
            pass.wait(view, base + step, step);
            samples.push(sample_window(pass, view, stage, [scale; 2]));
        }
    };
    // Master Post and before the Send both scale the dry and return signals.
    let both = 0.75 * 1.25;
    let dry_only = 0.75 + 0.25;
    check(&mut main, 1, 1, "Master Post", both);
    insertion::command(&mut main, "mixer-entry-2-post-0", "mixer-move-effect");
    // Five append choices precede the only positioned choice, before Send.
    click(&mut main, "mixer-send-choice-5");
    let before = mixer(cx, &project);
    assert!(before.channels[2].post.is_empty());
    assert_eq!(
        before.channels[0].pre.as_slice(),
        [gain.clone(), send.clone()]
    );
    assert_history(cx, &project, true, Some(MOVE));
    check(&mut main, 2, 2, "before Send", both);
    insertion::command(&mut main, "mixer-entry-0-pre-0", "mixer-push-down");
    let after = mixer(cx, &project);
    assert_eq!(
        after.channels[0].pre.as_slice(),
        [send.clone(), gain.clone()]
    );
    assert_history(cx, &project, true, Some(MOVE));
    check(&mut main, 3, 3, "after Send", dry_only);
    project_key(&mut main, "z");
    assert_eq!(mixer(cx, &project), before);
    check(&mut main, 4, 2, "Undo", both);
    project_key(&mut main, "shift-z");
    assert_eq!(mixer(cx, &project), after);
    check(&mut main, 5, 3, "Redo", dry_only);
    if let Some(pass) = playing {
        pass.finish(&mut main, 6.1);
        verify(&path, samples);
    }
}
