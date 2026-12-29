//! A controlled launcher observation, independent of the silent engine test.
//! Drive real Clips edits and republish the same run at each document revision.
use super::*;
use crate::engine::{LauncherBinding, LauncherStatus};
use blue_data::project::ClipMode;
use blue_host::engine::{ClipSessionState, ClipSource, ClipTrackState, ScheduledTransport};
use std::{io, sync::Arc};

pub(in crate::workbench) fn capture(
    app: &mut VisualTestAppContext,
    handle: AnyWindowHandle,
    panel: Entity<Clips>,
    edited: bool,
) -> io::Result<()> {
    let slot = ClipsSlot {
        scene_id: "s1".into(),
        group_id: "group".into(),
        track_id: "t1".into(),
    };
    let edits = [
        ClipsEdit::SetClipText {
            slot: slot.clone(),
            clip_id: "c1".into(),
            text: "i1 0 1 880".into(),
        },
        ClipsEdit::UpdateClip {
            slot: slot.clone(),
            clip_id: "c1".into(),
            name: Some("Loop 880".into()),
            color: None,
            mode: None,
        },
    ];
    let observe = |app: &mut VisualTestAppContext| {
        app.update(|cx| {
            panel.update(cx, |view, cx| {
                let (doc, revision) = view.seen.clone().unwrap();
                view.playback.status = Some(Rc::new(status(doc, revision)));
                cx.notify();
            })
        });
        app.run_until_parked();
        app.read(|cx| {
            let feedback = panel.read(cx).bin_feedback("c1");
            assert!(feedback.playing);
            assert_eq!(feedback.phase, Some(0.5));
        });
    };
    observe(app);
    if edited {
        for edit in edits {
            app.update_window(handle, |_, window, cx| {
                panel.update(cx, |view, cx| {
                    let scope = view.scope(window, cx).unwrap();
                    assert!(view.act(&scope, Action::Edit(edit), window, cx));
                })
            })
            .map_err(io::Error::other)?;
            app.run_until_parked();
            observe(app);
        }
    }
    app.read(|cx| {
        let view = panel.read(cx);
        let history = view.project.read(cx).history().unwrap();
        assert_eq!(history.dirty(), edited);
        let pitch = if edited { 880 } else { 440 };
        assert_eq!(
            history.document().clips_clip_text(&slot, "c1").unwrap(),
            format!("i1 0 1 {pitch}")
        );
        assert!(matches!(
            view.cell(&slot),
            Some(ClipsCellContent::Clip { id, name, mode: ClipMode::Loop, .. })
                if id == "c1" && name == &format!("Loop {pitch}")
        ));
    });
    Ok(())
}

fn status(document: String, revision: u32) -> LauncherStatus {
    LauncherStatus {
        input: Default::default(),
        powered: false,
        startup_confirmed: true,
        mode_hold: Default::default(),
        document,
        revision,
        run: 7,
        ordinary: false,
        supports_shared_audition: false,
        audition_active: false,
        startup_instruments: Arc::from([]),
        score_clock: None,
        score_end: Some(16.),
        score_refused: None,
        clip_notice: None,
        clips_waiting: false,
        clip_refresh_revision: revision,
        state: Some(Arc::new(ClipSessionState {
            frame: 24000,
            run_token: 1,
            beat: 0.5,
            pass: 0,
            applied_revision: 1,
            applied_wire_revision: 2,
            limits: blue_host::engine::ClipLimits::default(),
            retained_clips: vec![],
            commands_in_flight: false,
            sample_rate: 48_000.,
            ksmps: 64,
            transport: ScheduledTransport::Playing,
            score_participating: false,
            audition_active: false,
            loop_range: None,
            tracks: vec![ClipTrackState {
                track_key: 1,
                source: ClipSource::Clip(11),
                phase_frames: Some((24000., 48000.)),
                pending: None,
            }],
            results: vec![],
            effects: vec![],
            output: vec![],
            meters: None,
            meters_unavailable: false,
        })),
        tracks: None,
        activations: Arc::default(),
        bindings: [LauncherBinding {
            clip_id: "c1".into(),
            track_key: 1,
            instance_id: 11,
            retained_instances: Arc::from([]),
        }]
        .into(),
        results: vec![],
    }
}
