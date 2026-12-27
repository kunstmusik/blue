mod audition;
mod blue_live;
mod clipboard;
mod clips;
mod field_definitions;
mod note_details;
mod note_groups;
mod note_placement;
mod note_structure;
mod pattern_source;
mod resource;
mod roll_settings;
mod scale;
mod timing;
mod zoom;

use blue_data::project::{PianoRollEdit, ProjectDocument, ProjectOperation};

const EXAMPLE: &str = include_str!("../../../../../examples/soundObjects/pianoRoll.blue");
const NESTED: &str = include_str!("../../../../fixtures/targets.blue");

fn load(source: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(source, "piano-roll.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn csd(doc: &ProjectDocument) -> [String; 2] {
    [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()]
}

fn move_note(index: usize, start: f64, octave: i64, scale_degree: i64) -> PianoRollEdit {
    PianoRollEdit::MoveNote {
        index,
        start,
        octave,
        scale_degree,
    }
}

fn resize_note(index: usize, start: f64, duration: f64) -> PianoRollEdit {
    PianoRollEdit::ResizeNote {
        index,
        start,
        duration,
    }
}

fn add_note(start: f64, duration: f64, octave: i64, scale_degree: i64) -> PianoRollEdit {
    PianoRollEdit::AddNote {
        start,
        duration,
        octave,
        scale_degree,
    }
}

fn operation(doc: &ProjectDocument, target: &str, op: PianoRollEdit) -> ProjectOperation {
    ProjectOperation::PianoRoll(doc.piano_roll_patch(target.into(), op))
}

const CUSTOM: &str = r#"<soundObject type="blue.soundObject.PianoRoll">
  <name>Roll</name>
  <snapValueEnum>FRAME</snapValueEnum>
  <noteTemplate>i1 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;</noteTemplate>
  <fieldDef name="AMP" fieldType="CONTINUOUS" min="0" max="1" default="0.5"/>
  <pianoNote>
    <start>-1.25</start><duration>1.5</duration><octave>20</octave><scaleDegree>-2</scaleDegree>
    <noteTemplate>i2 &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; &lt;AMP&gt;</noteTemplate>
    <field name="AMP" val="0.25"/>
  </pianoNote>
</soundObject>"#;

fn append_to_nested_layer(object: &str) -> String {
    NESTED.replace(
        "</soundLayer>\n        </soundObject>",
        &format!("{object}</soundLayer>\n        </soundObject>"),
    )
}

fn set_properties(
    instrument_id: &str,
    template: &str,
    base_frequency: f64,
    pch_generation_method: i64,
    transposition: i64,
) -> PianoRollEdit {
    PianoRollEdit::SetProperties {
        instrument_id: instrument_id.into(),
        template: template.into(),
        base_frequency,
        pch_generation_method,
        transposition,
    }
}

fn field_rows(source: &str) -> Vec<Vec<(String, f64)>> {
    let parsed = roxmltree::Document::parse(source).unwrap();
    let roll = parsed
        .descendants()
        .find(|node| node.attribute("type") == Some("blue.soundObject.PianoRoll"))
        .unwrap();
    roll.children()
        .filter(|note| note.has_tag_name("pianoNote"))
        .map(|note| {
            note.children()
                .filter(|value| value.has_tag_name("field"))
                .map(|value| {
                    (
                        value.attribute("name").unwrap().to_owned(),
                        value.attribute("val").unwrap().parse::<f64>().unwrap(),
                    )
                })
                .collect()
        })
        .collect()
}
