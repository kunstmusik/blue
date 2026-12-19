use super::{Playback, ProjectEditor, click, show};
use crate::test_support::open_score;
use gpui_kit::{
    self as gpui, App, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext,
    component::dock::DockPlacement, point, px,
};

const STUDY: &str = include_str!("../../../../../rust/crates/blue-data/tests/bsb-controls.blue");

fn open(
    cx: &mut TestAppContext,
    xml: &str,
) -> (tempfile::TempDir, Entity<ProjectEditor>, VisualTestContext) {
    let (dir, shell, mut view) = open_score(cx, xml, true);
    view.update(|window, cx| {
        window.activate_window();
        shell.read(cx).area.clone().update(cx, |area, cx| {
            area.toggle_dock(DockPlacement::Bottom, window, cx)
        });
    });
    view.run_until_parked();
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    (dir, project, view)
}

fn xml(project: &Entity<ProjectEditor>, cx: &App) -> String {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .project()
        .unwrap()
        .checked_save_xml()
        .unwrap()
}

fn tap(view: &mut VisualTestContext, x: f32, y: f32) {
    let pos = view.debug_bounds("bsb-performance").unwrap().origin + point(px(x), px(y));
    view.simulate_click(pos, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn bank_axes_toggle_and_line_round_trip_as_independent_steps(cx: &mut TestAppContext) {
    let (dir, project, mut view) = open(cx, STUDY);
    let initial = cx.read(|cx| xml(&project, cx));
    for (x, y, expected) in [
        (111., 118., "<selected>false</selected>"),
        (323., 174., "<value>0.5</value>"),
        (560., 63., "<value>0.5</value>"),
        (367., 41., "<xValue>0.75"),
        (225., 287., "<linePoint"),
    ] {
        tap(&mut view, x, y);
        let after = cx.read(|cx| xml(&project, cx));
        assert_ne!(initial, after, "unchanged at {x},{y}");
        if x == 225. {
            assert_eq!(
                after.matches("<linePoint ").count(),
                initial.matches("<linePoint ").count() + 1
            );
        }
        assert!(after.contains(expected), "missing {expected} at {x},{y}");
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| xml(&project, cx)), initial);
        cx.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| xml(&project, cx)), after);
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    tap(&mut view, 347., 174.);
    tap(&mut view, 560., 63.);
    tap(&mut view, 367., 41.);
    tap(&mut view, 225., 287.);
    let edited = cx.read(|cx| project.read(cx).csd().unwrap().to_string());
    assert!(
        edited.contains("; other controls 0.75 0.5 0.75"),
        "{edited}"
    );
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reloaded = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(&*reloaded.csd().unwrap(), edited);
}

#[gpui::test]
fn line_selection_and_right_click_do_not_leave_the_knob_active(cx: &mut TestAppContext) {
    let (_dir, project, mut view) = open(cx, STUDY);
    tap(&mut view, 225., 287.);
    tap(&mut view, 53., 66.);
    tap(&mut view, 317., 360.);
    let first = cx.read(|cx| xml(&project, cx));
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| xml(&project, cx)), first);
    tap(&mut view, 53., 66.);
    let pos = view.debug_bounds("bsb-performance").unwrap().origin + point(px(225.), px(287.));
    view.simulate_mouse_down(pos, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(pos, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    let deleted = cx.read(|cx| xml(&project, cx));
    assert_ne!(first, deleted);
    view.simulate_keystrokes("up");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| xml(&project, cx)), deleted);
}

#[gpui::test]
fn options_and_subchannels_use_the_painted_bounds_and_original_keys(cx: &mut TestAppContext) {
    let source = STUDY.replacen(
        "<score>",
        "<mixer><subChannels><channel><name>Bus</name></channel></subChannels></mixer><score>",
        1,
    );
    let (_dir, project, mut view) = open(cx, &source);
    let start = view.debug_bounds("bsb-performance").unwrap().origin;
    for (selector, option, x, expected) in [
        (
            "bsb-choice-5",
            "bsb-option-square",
            47.,
            "<selectedIndex>1</selectedIndex>",
        ),
        (
            "bsb-choice-6",
            "bsb-channel-Bus",
            143.,
            "<channelOutput>Bus</channelOutput>",
        ),
    ] {
        let bounds = view.debug_bounds(selector).unwrap();
        assert!(
            bounds.contains(&(start + point(px(x), px(171.)))),
            "{selector}: {bounds:?}"
        );
        let before = cx.read(|cx| xml(&project, cx));
        tap(&mut view, x, 171.);
        click(&mut view, option);
        view.run_until_parked();
        assert!(
            cx.read(|cx| xml(&project, cx)).contains(expected),
            "{expected}"
        );
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(|cx| xml(&project, cx)), before);
    }
}

#[gpui::test]
fn editing_a_nested_gain_does_not_bake_display_size_into_the_project(cx: &mut TestAppContext) {
    let section =
        r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="section">"#;
    let wave = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" uniqueId="wave""#;
    let source = STUDY.replace(section,&format!(r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="outer">
        <x>8</x><y>9</y><groupName>Rack</groupName><width>20</width><height>20</height><titleEnabled>true</titleEnabled>{section}"#))
        .replace(wave,&format!("</bsbObject>{wave}"));
    let (dir, project, mut view) = open(cx, &source);
    let initial = cx.read(|cx| xml(&project, cx));
    // Rack and Oscillator each have a 20 px title and one body border.
    tap(&mut view, 62., 96.);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert!(reopened.csd().unwrap().contains("gk_blue_auto0 init 0.5"));
    let interface = reopened
        .history()
        .unwrap()
        .document()
        .bsb_interface(&reopened.instruments()[0].id)
        .unwrap();
    let mut group = &interface.widgets[0];
    for name in ["Rack", "Oscillator"] {
        let blue_data::project::BsbKind::Group {
            width,
            height,
            title,
            children,
            ..
        } = &group.kind
        else {
            panic!("missing {name}")
        };
        assert_eq!(title, name);
        assert_eq!((*width, *height), (20, 20));
        group = &children[0];
    }
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| xml(&project, cx)), initial);
}

#[gpui::test]
fn a_later_bank_covers_the_menu_beneath_it(cx: &mut TestAppContext) {
    let source = STUDY.replace("wave</objectName><x>12</x>", "wave</objectName><x>274</x>");
    let (_dir, project, mut view) = open(cx, &source);
    tap(&mut view, 323., 174.);
    assert!(view.debug_bounds("bsb-option-square").is_none());
    cx.read(|cx| {
        assert!(
            project
                .read(cx)
                .csd()
                .unwrap()
                .contains("; other controls 0.5 ")
        )
    });
}
