//! The compiled instrument owns Room until the end of this performance,
//! even after the project has stopped using it.
use super::*;
use crate::{
    project::{Command, ProjectEditor},
    test_support,
};
use blue_data::project::{InstrumentEdit, ProjectEdit};
use gpui_kit::{self as gpui, TestAppContext};

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn named_writer_keeps_its_subchannel_until_playing_the_reopened_correction(
    cx: &mut TestAppContext,
) {
    let xml = held_xml(3, "<mixer>").replace(
        "</channelList>",
        r#"</channelList>
        <channelList list="subChannels">
          <channel><name>Room</name><outChannel>Master</outChannel><level>-9</level>
            <muted>false</muted><solo>false</solo></channel>
        </channelList>"#,
    );
    let (dir, shell, mut view) = test_support::open_score(
        cx,
        &xml.replace("blueMixerOut ", r#"blueMixerOut "Room", "#),
        true,
    );
    let editor = cx.read(|cx| shell.read(cx).script_project().unwrap());
    let copy = dir.path().join("corrected.blue");
    let mut player = Player::default();
    player.test_capture_path = Some(dir.path().join("installed.pcm"));
    let request = cx.read(|cx| {
        let project = editor.read(cx);
        play_as_workbench(
            &mut player,
            project.document().unwrap(),
            project.playback_snapshot().unwrap(),
        )
    });
    let Some(MixerStartup::Routing(startup, ..)) = &request.mixer else {
        panic!("expected a routed Score");
    };
    assert_eq!(startup.graph.strips.len(), 3);
    assert!(startup.dynamic_owners().is_some());

    let mut stage = 0;
    let mut run = None;
    let installed = perform_stereo(&mut player, request, |player, elapsed| {
        let due = 0.75 * (stage + 1) as f64;
        if stage < 3 && elapsed < due {
            return;
        }
        let server = player.server.as_ref().unwrap();
        let token = server.token();
        let (first, epoch) = run.get_or_insert_with(|| (token.clone(), server.latest.epoch));
        assert!(Arc::ptr_eq(first, &token));
        assert_eq!(*epoch, server.latest.epoch);
        if stage == 3 {
            return;
        }
        // Each command must precede its own measurement window.
        assert!(
            elapsed < due + 0.25,
            "missed command {stage} at {elapsed} s"
        );
        view.update(|window, cx| {
            editor.update(cx, |project, cx| {
                let doc = project.document().unwrap();
                let command = match stage {
                    0 => {
                        // Edit the project without applying the new body to audio.
                        let owner = doc.instrument_targets().remove(0);
                        let patch = doc.patch(
                            None,
                            ProjectEdit {
                                instrument: Some(InstrumentEdit {
                                    target: owner.id,
                                    text: owner.text.unwrap().replace(r#""Room", "#, ""),
                                    ..Default::default()
                                }),
                                ..Default::default()
                            },
                        );
                        ProjectOperation::Text(patch).into()
                    }
                    1 => {
                        let target = doc.mixer_snapshot().channels[1].id.clone();
                        let patch = doc.mixer_patch(MixerEdit::RemoveSubchannel { target });
                        ProjectOperation::Mixer(patch).into()
                    }
                    2 => Command::SaveAs(&copy),
                    _ => unreachable!(),
                };
                let mut reconciled = false;
                assert!(project.command_with_playback(
                    command,
                    false,
                    |_, change| {
                        if stage == 2 {
                            assert!(matches!(
                                change,
                                Some((_, blue_data::project::LiveEdit::Stored))
                            ));
                        }
                        player.reconcile(change);
                        reconciled = true;
                    },
                    window,
                    cx
                ));
                assert!(
                    reconciled && player.server.is_some(),
                    "{}",
                    player.messages()
                );
                if stage == 2 {
                    assert_eq!(project.path(), Some(copy.as_path()));
                    assert!(!project.history().unwrap().dirty());
                }
            })
        });
        player.poll_server();
        assert!(
            player.server.is_some() && player.position.is_some_and(|now| now < due + 0.375),
            "command {stage} finished too late for its PCM window: {:?}",
            player.position
        );
        stage += 1;
    });
    assert_eq!(stage, 3);
    assert!(
        !player.messages().contains("Using ordinary mixer playback"),
        "{}",
        player.messages()
    );

    let opened = ProjectEditor::open(copy, true);
    let reopened = opened.document().unwrap();
    assert_eq!(reopened.mixer_snapshot().channels.len(), 2);
    assert!(
        !reopened.instrument_targets()[0]
            .text
            .as_ref()
            .unwrap()
            .contains("Room")
    );

    let mut fresh = Player::default();
    fresh.test_capture_path = Some(dir.path().join("corrected.pcm"));
    let request = play_as_workbench(&mut fresh, reopened, opened.playback_snapshot().unwrap());
    assert_dynamic(&request);
    let corrected = perform_stereo(&mut fresh, request, |_, _| {});

    assert!(
        !fresh.messages().contains("Using ordinary mixer playback"),
        "{}",
        fresh.messages()
    );

    // The installed writer still crosses Room's -9 dB fader before and
    // after both edits and Save As. The reopened assignment goes straight to Master.
    for (lane, hz, input) in [(0, 448., 0.16), (1, 712., 0.08)] {
        let dry = input * gain(-6.);
        let reference = window(&installed[lane], 0.375, 0.125);
        for time in [0.375, 1.125, 1.875, 2.625] {
            let samples = window(&installed[lane], time, 0.125);
            close(tone(samples, hz), dry * gain(-9.));
            assert!(
                samples
                    .iter()
                    .zip(reference)
                    .all(|(a, b)| (a - b).abs() < 1e-5),
                "interrupted {hz} Hz writer at {time} s"
            );
        }
        close(tone(window(&corrected[lane], 0.5, 0.125), hz), dry);
    }
}
