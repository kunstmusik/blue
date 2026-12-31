//! Shared Score and project-edit workloads. Read examples only for opt-in probes.
use std::{fmt::Write, path::Path};

fn example(relative: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(relative),
    )
    .unwrap()
}

pub(crate) fn tape_piece() -> String {
    example("techniques/tapePiece.blue")
}

pub(crate) fn syzygyr() -> String {
    example("pieces/brianWong/syzygr/syzygyr.blue")
}

pub(crate) fn dense() -> String {
    let (prefix, rest) = super::SINE.split_once("<soundLayer ").unwrap();
    let (_, suffix) = rest.split_once("</soundLayer>").unwrap();
    let mut xml = prefix.replace(
        "<csoundBeats>4</csoundBeats>",
        "<csoundBeats>100</csoundBeats>",
    );
    for layer in 1..=40 {
        writeln!(xml, r#"<soundLayer name="Layer {layer}">"#).unwrap();
        for start in (0..100).step_by(2) {
            writeln!(
                xml,
                r#"<soundObject type="blue.soundObject.GenericScore">
<startTime type="BEATS"><csoundBeats>{start}</csoundBeats></startTime>
<subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>
<name>Phrase {layer}/{start}</name><score>i1 0 2 440 0.005</score>
</soundObject>"#
            )
            .unwrap();
        }
        xml.push_str("</soundLayer>\n");
    }
    xml.push_str(suffix);
    xml
}

/// Time input through the headless event loop going idle. Prepare gestures,
/// verify each state, and reset to the original without timing those steps.
pub(crate) fn measure_edit_history<T>(
    name: &str,
    view: &mut gpui_kit::VisualTestContext,
    prepare: impl Fn(&mut gpui_kit::VisualTestContext) -> T,
    edit: impl Fn(&mut gpui_kit::VisualTestContext, T),
    verify: impl Fn(&gpui_kit::App, bool),
) {
    use std::time::Instant;

    view.read(|cx| verify(cx, false));
    for step in 1..=23 {
        let input = prepare(view);
        let start = Instant::now();
        edit(view, input);
        view.run_until_parked();
        let edit_us = start.elapsed().as_micros();
        view.read(|cx| verify(cx, true));

        let start = Instant::now();
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        let undo_us = start.elapsed().as_micros();
        view.read(|cx| verify(cx, false));

        let start = Instant::now();
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        let redo_us = start.elapsed().as_micros();
        view.read(|cx| verify(cx, true));

        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        view.read(|cx| verify(cx, false));
        // Keep all raw observations. Steps 1–3 warm up, 4–23 are measured.
        eprintln!("{name} step={step} edit_us={edit_us} undo_us={undo_us} redo_us={redo_us}");
    }
}
