//! Exercise the ordinary bottom dock with keyboard focus and nested scroll regions.
use super::*;
use gpui_kit::{point, px, size};

const PRE: &str = "mixer-chain-0-pre";
const POST: &str = "mixer-chain-0-post";

fn tab_to(view: &mut VisualTestContext, label: &str) {
    traverse_to(view, "tab", label);
}

fn traverse_to(view: &mut VisualTestContext, shortcut: &str, label: &str) {
    // Level, pan and meter controls can contribute different tab stops.
    for _ in 0..16 {
        key(view, shortcut);
        let json = view
            .update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                window.debug_a11y_tree_json()
            })
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        if let Some(id) = tree["gpui_focus"].as_str()
            && tree["nodes"][id]["aria"]["label"].as_str() == Some(label)
        {
            return;
        }
    }
    panic!("{shortcut} did not reach {label}");
}

fn assert_visible(view: &mut VisualTestContext, selector: &'static str) {
    let main = view.debug_bounds("mixer-main").unwrap();
    let strips = view.debug_bounds("mixer-channels-scroll").unwrap();
    let target = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    assert!(
        target.top() >= main.top()
            && target.bottom() <= main.bottom()
            && target.left() >= strips.left()
            && target.right() <= strips.right(),
        "{selector}: {target:?} outside {main:?} or {strips:?}"
    );
}

#[gpui::test]
fn tab_reveals_empty_post_before_add_send_and_respects_manual_scroll(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_docked(cx, STUDY);
    view.simulate_accessibility_activation();
    let before = mixer(cx, &project);
    let main = view.debug_bounds("mixer-main").unwrap();
    assert_visible(&mut view, PRE);
    assert!(
        view.debug_bounds(POST)
            .is_none_or(|list| list.bottom() > main.bottom())
    );
    click(&mut view, PRE);
    tab_to(&mut view, "Post chain for 1");
    assert_visible(&mut view, POST);
    assert_eq!(view.debug_bounds("mixer-main").unwrap(), main);
    key(&mut view, "alt-enter");
    assert!(view.debug_bounds("mixer-send-chooser").is_some());
    key(&mut view, "escape");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    // The channel bank redirects the wheel horizontally. Use the fixed
    // Master background to scroll back to the top without changing focus.
    let master = view.debug_bounds("mixer-master").unwrap();
    let position = point(master.center().x, main.top() + px(8.));
    view.simulate_mouse_move(position, None, gpui::Modifiers::default());
    view.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(600.))),
        ..Default::default()
    });
    view.run_until_parked();
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    assert_visible(&mut view, PRE);
    assert!(
        view.debug_bounds(POST)
            .is_none_or(|list| list.bottom() > main.bottom())
    );
}

const ROWS: [(&str, &str); 4] = [
    ("mixer-entry-0-post-0", "mixer-entry-selected-0-post-0"),
    ("mixer-entry-0-post-1", "mixer-entry-selected-0-post-1"),
    ("mixer-entry-0-post-2", "mixer-entry-selected-0-post-2"),
    ("mixer-entry-0-post-3", "mixer-entry-selected-0-post-3"),
];

fn four_sends() -> String {
    let sends = "<send><sendChannel>Bus</sendChannel><level>0.4</level></send>".repeat(4);
    STUDY.replacen(
        r#"<effectsChain bin="post"/>"#,
        &format!(r#"<effectsChain bin="post">{sends}</effectsChain>"#),
        1,
    )
}

#[gpui::test]
fn arrows_reveal_selected_send_inside_overflowing_post(cx: &mut TestAppContext) {
    let xml = four_sends();
    let (_dir, _shell, project, mut view) = setup_docked(cx, &xml);
    view.simulate_accessibility_activation();
    let before = mixer(cx, &project);
    click(&mut view, PRE);
    tab_to(&mut view, "Post chain for 1");
    assert_visible(&mut view, POST);
    let list = view.debug_bounds(POST).unwrap();
    assert!(
        view.debug_bounds("mixer-entry-0-post-3")
            .is_none_or(|row| row.bottom() > list.bottom())
    );
    for (row, selector) in ROWS {
        key(&mut view, "down");
        assert_visible(&mut view, selector);
        let selected = view.debug_bounds(row).unwrap();
        assert!(
            selected.top() >= list.top() && selected.bottom() <= list.bottom(),
            "{selector} {selected:?} in {list:?} now {:?}",
            view.debug_bounds(POST)
        );
    }
    key(&mut view, "up");
    assert_visible(&mut view, "mixer-entry-selected-0-post-2");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn tab_to_hidden_subchannel_scrolls_the_bank_but_keeps_master_fixed(cx: &mut TestAppContext) {
    let returns = (2..=11)
        .map(|index| {
            format!("<channel><name>Room {index}</name><outChannel>Master</outChannel></channel>")
        })
        .collect::<String>();
    let xml = STUDY.replace(
        "</channelList>\n    <channel>",
        &format!("{returns}</channelList>\n    <channel>"),
    );
    let (_dir, _shell, project, mut view) = setup_docked(cx, &xml);
    view.simulate_resize(size(px(700.), px(500.)));
    view.run_until_parked();
    view.simulate_accessibility_activation();
    let before = mixer(cx, &project);
    let strips = view.debug_bounds("mixer-channels-scroll").unwrap();
    let master = view.debug_bounds("mixer-master").unwrap();
    assert!(
        view.debug_bounds("mixer-strip-11")
            .is_none_or(|strip| strip.left() >= strips.right())
    );
    click(&mut view, PRE);
    tab_to(&mut view, "Pre chain for Bus");
    for index in 2..=11 {
        tab_to(&mut view, &format!("Pre chain for Room {index}"));
    }
    assert_visible(&mut view, "mixer-chain-11-pre");
    assert_eq!(
        view.debug_bounds("mixer-master").unwrap().left(),
        master.left()
    );
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn detached_mixer_reveals_post_and_pre_in_both_tab_directions(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_docked(cx, STUDY);
    let before = mixer(cx, &project);
    let mut child = detach(cx, &shell, &mut main);
    let viewport = child.debug_bounds("mixer-main").unwrap();
    assert_visible(&mut child, PRE);
    assert!(
        child
            .debug_bounds(POST)
            .is_none_or(|list| list.bottom() > viewport.bottom())
    );
    click(&mut child, PRE);
    tab_to(&mut child, "Post chain for 1");
    assert_visible(&mut child, POST);
    assert!(
        child
            .debug_bounds(PRE)
            .is_none_or(|list| list.top() < viewport.top())
    );
    traverse_to(&mut child, "shift-tab", "Pre chain for 1");
    assert_visible(&mut child, PRE);
    assert_eq!(child.debug_bounds("mixer-main").unwrap(), viewport);

    click(&mut child, "mixer-extra-render-time");
    child.simulate_input("9.5");
    child.run_until_parked();
    key(&mut child, "alt-enter");
    assert!(child.debug_bounds("mixer-send-chooser").is_none());
    key(&mut child, "escape");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

fn detach(
    cx: &mut TestAppContext,
    shell: &Entity<Workbench>,
    main: &mut VisualTestContext,
) -> VisualTestContext {
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(crate::workbench::PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| shell.update(cx, |wb, cx| wb.float_panels(id, false, window, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(900.), px(260.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    child.simulate_accessibility_activation();

    child
}

#[gpui::test]
fn a_single_visible_row_follows_arrows_and_does_not_jump_on_repeat(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_docked(cx, &four_sends());
    let mut child = detach(cx, &shell, &mut main);
    click(&mut child, PRE);
    let height = child.debug_bounds("mixer-main").unwrap().size.height;
    child.simulate_resize(size(px(900.), px(260.) - height + px(34.)));
    child.run_until_parked();
    tab_to(&mut child, "Post chain for 1");
    let visible = child.debug_bounds("mixer-main").unwrap();
    assert!(
        visible.size.height >= px(24.) && visible.size.height < px(50.),
        "{visible:?}"
    );
    let mut last = None;
    for (step, index) in [0, 1, 2, 3, 3, 3, 2, 1, 0].into_iter().enumerate() {
        key(&mut child, if step < 6 { "down" } else { "up" });
        let list = child.debug_bounds(POST).unwrap();
        let row = child.debug_bounds(ROWS[index].0).unwrap();
        assert!(child.debug_bounds(ROWS[index].1).is_some());
        assert!(
            row.top() >= visible.top().max(list.top())
                && row.bottom() <= visible.bottom().min(list.bottom()),
            "row {index} {row:?}, list {list:?}, viewport {visible:?}"
        );
        if index == 3 {
            assert_eq!(*last.get_or_insert(row), row);
        }
    }
    traverse_to(&mut child, "shift-tab", "Pre chain for 1");
    tab_to(&mut child, "Post chain for 1");
    assert_visible(&mut child, "mixer-entry-0-post-0");
    assert_history(cx, &project, false, None);
    // A new trailing entry has no measured bounds until the next layout.
    key(&mut child, "down down down");
    assert!(child.debug_bounds(ROWS[3].1).is_some());
    project_key(&mut child, "d");
    assert_eq!(mixer(cx, &project).channels[0].post.len(), 5);
    assert!(
        child
            .debug_bounds("mixer-entry-selected-0-post-4")
            .is_some()
    );
    assert_visible(&mut child, "mixer-entry-0-post-4");
    let duplicated = mixer(cx, &project);
    project_key(&mut child, "z");
    assert_eq!(mixer(cx, &project).channels[0].post.len(), 4);
    project_key(&mut child, "shift-z");
    assert_eq!(mixer(cx, &project), duplicated);
    assert_visible(&mut child, "mixer-entry-0-post-4");
}
