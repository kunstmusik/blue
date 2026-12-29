use super::{FIRST, SECOND, TARGETS, click, open_group, setup};
use gpui_kit::{self as gpui, TestAppContext};

#[gpui::test]
fn two_nested_polyobjects_expose_processor_and_ancestor_commands(cx: &mut TestAppContext) {
    let xml = TARGETS
        .replace(
            r#"<soundLayer name="Inner">"#,
            r#"<soundLayer name="Inner">
            <soundObject type="blue.soundObject.PolyObject">
              <name>Deeper</name><subjectiveDuration>2</subjectiveDuration>
              <soundLayer name="Leaf">"#,
        )
        .replace(
            "          </soundLayer>",
            "              </soundLayer></soundObject></soundLayer>",
        );
    let (_dir, shell, project, mut view) = setup(cx, &xml);
    let timeline = cx.read(|cx| shell.read(cx).timeline.clone().unwrap());
    open_group(&mut view, SECOND);
    open_group(&mut view, FIRST);
    let path = cx.read(|cx| timeline.read(cx).path.clone());
    assert_eq!(path.len(), 2);
    for id in [
        "score-root-processors",
        "score-ancestor-processors-1",
        "score-nested-processors",
    ] {
        click(&mut view, id);
        click(&mut view, "score-edit-note-processors");
        assert!(view.debug_bounds("score-note-processor-dialog").is_some());
        click(&mut view, "processors-cancel");
        assert_eq!(cx.read(|cx| timeline.read(cx).path.clone()), path);
    }
    click(&mut view, "score-ancestor-processors-1");
    click(&mut view, "score-navigate-1");
    assert_eq!(cx.read(|cx| timeline.read(cx).path.clone()), path[..1]);
    open_group(&mut view, FIRST);
    click(&mut view, "score-root-processors");
    click(&mut view, "score-navigate-0");
    assert!(cx.read(|cx| timeline.read(cx).path.is_empty()));
    assert!(view.debug_bounds("timeline-back").is_none());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}
