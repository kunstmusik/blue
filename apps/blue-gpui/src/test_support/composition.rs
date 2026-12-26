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
