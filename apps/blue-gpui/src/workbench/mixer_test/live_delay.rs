//! Master Post controls must move the selected delay, even when the other
//! end of the chain contains an identically named processor.
mod insertion;
mod manual_gain;
mod mono_pan;
mod occupied;
mod quad;
mod sample;
mod silent;
use super::{
    ProjectEditor, Workbench, assert_history, click, key, menu, mixer, project_key,
    setup_with_xml_focus,
};
use crate::{
    engine::Player,
    test_support::interleaved_pcm16,
    workbench::docking_test::{
        click_transport,
        server_playback::{capture, drive, finish},
    },
};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const STUDY: &str = include_str!("../../../../../rust/fixtures/live-delay.blue");
const FIRST: &str = "mixer-entry-1-post-0";
const SECOND: &str = "mixer-entry-1-post-1";
const MOVE: &str = "Move Mixer Chain Entry";

#[gpui::test]
fn master_post_delay_commands(cx: &mut TestAppContext) {
    exercise(cx, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio and temporary WAV only"]
fn master_post_delay_during_score_playback(cx: &mut TestAppContext) {
    exercise(cx, true);
}

fn exercise(cx: &mut TestAppContext, play: bool) {
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, STUDY, FIRST);
    let before = mixer(cx, &project);
    let chain = &before.channels[1].post;
    assert_eq!(chain.len(), 3);
    assert_eq!(chain[0].name, chain[2].name);
    assert_ne!(chain[0].id, chain[2].id);
    let mut moved = before.clone();
    moved.channels[1].post.swap(0, 1);
    let (base, controls, disk) = cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        (
            doc.revision(),
            doc.to_realtime_engine_plan().unwrap().controls,
            doc.to_disk_csd().unwrap(),
        )
    });
    assert!(controls.iter().any(|c| c.parameter_id == "study-gain"));
    let playing =
        play.then(|| Performance::start(&shell, &mut view, &dir.path().join("delay.pcm")));

    let mut step = 0_u32;
    let mut check = |view: &mut VisualTestContext, cursor: usize, down: bool| {
        step += 1;
        let selected = if down {
            "mixer-entry-selected-1-post-1"
        } else {
            "mixer-entry-selected-1-post-0"
        };
        assert!(view.debug_bounds(selected).is_some(), "step {step}");
        assert_eq!(&mixer(cx, &project), if down { &moved } else { &before });
        assert_history(cx, &project, cursor != 0, (cursor != 0).then_some(MOVE));
        let revision = base + step;
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            let position = history.position();
            assert_eq!((position.cursor, position.len), (cursor, cursor.max(1)));
            assert_eq!(position.revision, revision);
            assert_eq!(history.redo_label(), (cursor == 0).then_some(MOVE));
            assert_eq!(
                history
                    .document()
                    .to_realtime_engine_plan()
                    .unwrap()
                    .controls,
                controls
            );
        });
        if let Some(performance) = &playing {
            performance.wait(view, revision, step);
        }
    };

    // No refocus between the menu, project shortcuts and chain keys.
    menu(&mut view, FIRST);
    click(&mut view, "mixer-push-down");
    check(&mut view, 1, true);
    project_key(&mut view, "z");
    check(&mut view, 0, false);
    // Neither a boundary move nor a modified arrow may discard the redo step.
    key(&mut view, "alt-up");
    key(&mut view, "alt-shift-down");
    project_key(&mut view, "shift-z");
    check(&mut view, 1, true);
    menu(&mut view, SECOND);
    click(&mut view, "mixer-push-up");
    check(&mut view, 2, false);
    key(&mut view, "alt-down");
    check(&mut view, 3, true);
    key(&mut view, "alt-up");
    check(&mut view, 4, false);
    key(&mut view, "alt-down");
    check(&mut view, 5, true);
    if let Some(performance) = playing {
        performance.finish(&mut view, 6.1);
    }
    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some(MOVE));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let saved = reopened
        .history()
        .unwrap()
        .document()
        .to_disk_csd()
        .unwrap();
    let edited = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .to_disk_csd()
            .unwrap()
    });
    assert_eq!(saved, edited);
    assert_ne!(saved, disk);
    if play {
        let render = |csd| interleaved_pcm16(&Player::render_test_wave(csd));
        let (rate, samples) = render(&saved);
        let (initial_rate, initial) = render(&disk);
        assert_eq!(rate, initial_rate);
        assert_eq!(samples.len(), initial.len());
        assert!(samples.iter().any(|s| *s != 0));
        assert!(
            samples != initial,
            "saved PCM still matches the startup order"
        );
    }
}

pub(super) struct Performance {
    player: Entity<Player>,
    token: Arc<AtomicBool>,
}

impl Performance {
    pub(super) fn start(
        shell: &Entity<Workbench>,
        view: &mut VisualTestContext,
        path: &Path,
    ) -> Self {
        let player = capture(shell, view, path);
        click_transport(view, "blue-play");
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            drive(view);
            let p = view.update(|_, cx| {
                let p = player.read(cx);
                assert!(p.active() && Instant::now() < deadline, "{}", p.messages());
                p.elapsed()
                    .is_some_and(|t| t >= 0.4)
                    .then(|| p.score_token().unwrap())
            });
            if let Some(token) = p {
                return Self { player, token };
            }
        }
    }
    pub(super) fn assert_unpublished(&self, view: &mut VisualTestContext) {
        // Let the worker advance past the cancelled dialog on this same pass.
        // The first confirmed edit must still receive audible revision one.
        let until = view.update(|_, cx| self.player.read(cx).elapsed().unwrap()) + 0.1;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            drive(view);
            if view.update(|_, cx| {
                let p = self.player.read(cx);
                assert!(
                    p.active() && p.runs_score(&self.token) && Instant::now() < deadline,
                    "{}",
                    p.messages()
                );
                assert!(
                    !p.messages().contains("Live mixer revision"),
                    "{}",
                    p.messages()
                );
                p.elapsed().is_some_and(|t| t >= until)
            }) {
                return;
            }
        }
    }

    pub(super) fn finish(self, view: &mut VisualTestContext, limit: f64) {
        let (status, log, _) = finish(&self.player, view, limit);
        assert_eq!(status, "Finished", "{log}");
    }

    pub(super) fn wait(&self, view: &mut VisualTestContext, revision: u32, step: u32) -> usize {
        let receipt = format!("Live mixer revision {revision} · audible revision {step} at frame ");
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            drive(view);
            let heard = view.update(|_, cx| {
                let p = self.player.read(cx);
                assert!(
                    p.active() && p.runs_score(&self.token) && Instant::now() < deadline,
                    "waiting for {receipt}: {}",
                    p.messages()
                );
                p.messages().split_once(&receipt).map(|(_, rest)| {
                    rest.split(|ch: char| !ch.is_ascii_digit())
                        .next()
                        .unwrap()
                        .parse::<usize>()
                        .unwrap()
                })
            });
            if let Some(frame) = heard {
                return frame;
            }
        }
    }
}
