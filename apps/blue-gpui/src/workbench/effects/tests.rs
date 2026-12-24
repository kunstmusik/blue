use super::Playback;
use crate::test_support::open_score;
use blue_data::project::BsbKind;
use gpui_kit::{
    self as gpui, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size,
};

const STUDY: &str = include_str!("../../../../../rust/fixtures/mixer-insert-study.blue");

#[gpui::test]
fn an_effect_without_controls_opens_in_a_small_resizable_window(cx: &mut TestAppContext) {
    let xml = STUDY.replacen(
        r#"<effectsChain bin="pre"/>"#,
        r#"<effectsChain bin="pre"><effect><name>Blank</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts><code>aout1 = ain1</code></effect></effectsChain>"#,
        1,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let target = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected project");
        };
        let document = project.read(cx).history().unwrap().document();
        let channels = document.mixer_snapshot().channels;
        let entry = channels
            .iter()
            .flat_map(|channel| &channel.pre)
            .find(|entry| entry.name == "Blank");
        entry.unwrap().id.clone()
    });
    view.update(|window, cx| shell.update(cx, |w, cx| w.open_effect(&target, window, cx)));
    view.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).effects.open[&target].handle);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.run_until_parked();
    assert_eq!(
        child.update(|window, _| window.viewport_size()),
        size(px(320.), px(200.))
    );
    child.simulate_resize(size(px(500.), px(400.)));
    assert_eq!(
        child.update(|window, _| window.viewport_size()),
        size(px(500.), px(400.))
    );
}

#[gpui::test]
fn same_name_effect_previews_follow_their_owner_and_cancel_when_the_frame_closes(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = open_score(cx, STUDY, true);
    let (project, player) = cx.read(|cx| {
        let workbench = shell.read(cx);
        let Playback::Project(project) = &workbench.playback else {
            panic!("expected project");
        };
        (project.clone(), workbench.player.clone())
    });
    let [pre, post] = cx.update(|cx| {
        let document = project.read(cx).history().unwrap().document().clone();
        let mixer = document.mixer_snapshot();
        let master = mixer.channels.last().unwrap();
        assert_eq!(master.pre[0].name, master.post[0].name);
        player.update(cx, |player, _| player.enable_preview_test(&document));
        [master.pre[0].id.clone(), master.post[0].id.clone()]
    });
    for (target, parameter) in [(&pre, "master-pre-gain"), (&post, "master-post-gain")] {
        view.update(|window, cx| shell.update(cx, |w, cx| w.open_effect(target, window, cx)));
        view.run_until_parked();
        let (handle, surface) = cx.read(|cx| {
            let slot = &shell.read(cx).effects.open[target];
            (slot.handle, slot.surface.clone())
        });
        let mut child = VisualTestContext::from_window(handle, cx);
        child.update(|window, _| window.activate_window());
        child.run_until_parked();
        // The 60 px knob begins at (12, 36) with its caption above it.
        let at = child.debug_bounds("bsb-performance").unwrap().origin + point(px(42.), px(68.));
        let modifiers = Modifiers::default();
        child.simulate_mouse_down(at, MouseButton::Left, modifiers);
        child.run_until_parked();
        cx.read(|cx| {
            assert_eq!(
                player.read(cx).preview_values(),
                vec![(target.clone(), parameter.into(), 0.5)]
            );
            assert!(!project.read(cx).history().unwrap().dirty());
        });

        if target == &pre {
            // Hold a surface reference across close to verify retirement
            // cancels directly, even before the surface itself is dropped.
            child.simulate_close();
            view.run_until_parked();
            cx.read(|cx| {
                assert!(shell.read(cx).effect_handle(target).is_none());
                assert!(player.read(cx).preview_values().is_empty());
                assert!(project.read(cx).history().unwrap().undo_label().is_none());
            });
            drop(surface);
        } else {
            child.simulate_mouse_up(at, MouseButton::Left, modifiers);
            child.run_until_parked();
            cx.read(|cx| {
                assert!(player.read(cx).preview_values().is_empty());
                let history = project.read(cx).history().unwrap();
                assert_eq!(history.undo_label(), Some("Edit Project Effect"));
                assert_eq!(history.document().revision(), 1);
                for (target, expected) in [(&pre, 0.25), (&post, 0.5)] {
                    let effect = history.document().effect_snapshot(target).unwrap();
                    let BsbKind::Knob { value, .. } = &effect.interface.widgets[1].kind else {
                        panic!("expected Gain knob");
                    };
                    assert_eq!(*value, expected);
                }
            });
        }
    }
}
