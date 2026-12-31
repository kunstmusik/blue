//! Keyboard-only positioned transfer with both scroll regions constrained.
use super::*;

#[gpui::test]
fn tab_reveals_a_position_then_follows_the_moved_effect_and_undo(cx: &mut TestAppContext) {
    let mut returns = String::new();
    for index in 2..=11 {
        returns.push_str(&format!(
            "<channel><name>Room {index}</name><outChannel>Master</outChannel>"
        ));
        if index == 11 {
            returns.push_str(
                r#"<effectsChain bin="post"><effect><name>Pass</name><enabled>true</enabled>
                   <numIns>2</numIns><numOuts>2</numOuts>
                   <code>aout1 = ain1
aout2 = ain2</code></effect></effectsChain>"#,
            );
        }
        returns.push_str("</channel>");
    }
    let xml = STUDY.replace(
        "</channelList>\n    <channel>",
        &format!("{returns}</channelList>\n    <channel>"),
    );
    const SOURCE: &str = "mixer-entry-12-pre-0";
    const POSITION: &str = "mixer-send-choice-25";
    let (_dir, _shell, project, mut view) = setup_with_xml_focus(cx, &xml, SOURCE);
    view.simulate_resize(size(px(700.), px(500.)));
    view.run_until_parked();
    click(&mut view, SOURCE);
    let before = mixer(cx, &project);
    let strips = view.debug_bounds("mixer-channels-scroll").unwrap();
    assert!(
        view.debug_bounds("mixer-strip-11")
            .is_none_or(|strip| strip.left() >= strips.right())
    );

    key(&mut view, "alt-m");
    let viewport = view.debug_bounds("mixer-send-list").unwrap();
    assert!(
        view.debug_bounds(POSITION)
            .is_none_or(|row| row.top() >= viewport.bottom())
    );
    // 13 strips, two taps each, excluding the origin. After the 25
    // append choices come Before Pass and Before Master Post Gain.
    // Cancel starts focused. Traverse back through both position choices.
    key(&mut view, "shift-tab");
    key(&mut view, "shift-tab");
    let choice = view.debug_bounds(POSITION).unwrap();
    assert!(choice.top() >= viewport.top() && choice.bottom() <= viewport.bottom());
    assert_history(cx, &project, false, None);
    activate_control(&mut view, "space");
    assert!(view.debug_bounds("mixer-send-chooser").is_none());
    let after = mixer(cx, &project);
    assert!(after.channels[12].pre.is_empty());
    assert_eq!(after.channels[11].post[0], before.channels[12].pre[0]);
    assert_eq!(after.channels[11].post[1], before.channels[11].post[0]);
    assert_history(cx, &project, true, Some("Move Mixer Chain Entry"));

    let row = view.debug_bounds("mixer-entry-11-post-0").unwrap();
    let main = view.debug_bounds("mixer-main").unwrap();
    assert!(row.left() >= strips.left() && row.right() <= strips.right());
    assert!(row.top() >= main.top() && row.bottom() <= main.bottom());
    // Actual arrow handling proves keyboard focus followed the selection.
    key(&mut view, "down");
    assert!(
        view.debug_bounds("mixer-entry-selected-11-post-1")
            .is_some()
    );
    key(&mut view, "up");
    assert!(
        view.debug_bounds("mixer-entry-selected-11-post-0")
            .is_some()
    );
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    assert!(view.debug_bounds("mixer-entry-selected-12-pre-0").is_some());
    key(&mut view, "alt-m");
    assert!(view.debug_bounds("mixer-send-chooser").is_some());
    key(&mut view, "escape");
    assert_history(cx, &project, false, None);
}
