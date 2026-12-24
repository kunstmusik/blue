//! Creating, clearing and editing the instrument of a Track.
use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbWidgetType, EditError, EnginePlan, HostReply, HostRequest,
    InstrumentEdit, LayerEdit, LiveEdit, ProjectChange, ProjectDocument, ProjectEdit,
    ProjectOpcodeEdit, ProjectOperation, ScoreLayerTarget, StructureEdit, TrackInstrumentKind,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");
const TRACKS: &str = r#"<trackLayerGroup uniqueId="tracks"><tracks>
    <track name="Layer 1" uniqueId="first"></track>
    <track name="Layer 2" uniqueId="second"></track></tracks></trackLayerGroup>"#;
const KNOBBED: &str = r#"<instrument type="blue.orchestra.BlueSynthBuilder"><name>Knobbed</name>
  <instrumentText>aTone poscil &lt;gain&gt;, 440
outs aTone, aTone</instrumentText>
  <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="gain-knob">
      <objectName>gain</objectName><value>0.5</value><automationAllowed>true</automationAllowed></bsbObject>
  </bsbObject></graphicInterface>
  <parameterList><parameter name="gain" uniqueId="gain-id" min="0" max="1" value="0.5" bdresolution="-1" automationEnabled="false">
    <line version="2" min="0" max="1" bdresolution="-1"><linePoint x="0" y="0.5"/><linePoint x="1" y="0.5"/></line>
  </parameter></parameterList></instrument>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "tracks.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn project() -> ProjectDocument {
    load(&XML.replace("  </score>", &format!("{TRACKS}</score>")))
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn track(document: &ProjectDocument, row: usize) -> ScoreLayerTarget {
    document
        .score_layer_targets()
        .into_iter()
        .find(|layer| layer.path == [1, row])
        .expect("a Track row")
}

fn layer(document: &mut ProjectDocument, row: usize, edit: LayerEdit) -> Option<ProjectChange> {
    let patch = document.layer_patch(track(document, row).id, edit);
    document.submit(ProjectOperation::Layer(patch)).unwrap()
}

fn create(document: &mut ProjectDocument, kind: TrackInstrumentKind) -> ProjectChange {
    layer(document, 0, LayerEdit::NewInstrument { instrument: kind }).unwrap()
}

fn operation(document: &ProjectDocument, edit: ArrangementEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(document.arrangement_patch(edit))
}

fn arrange(document: &mut ProjectDocument, edit: ArrangementEdit) -> ProjectChange {
    let operation = operation(document, edit);
    document.submit(operation).unwrap().unwrap()
}

fn code(document: &mut ProjectDocument, edit: InstrumentEdit) -> ProjectChange {
    let patch = document.patch(
        None,
        ProjectEdit {
            instrument: Some(edit),
            ..Default::default()
        },
    );
    document
        .submit(ProjectOperation::Text(patch))
        .unwrap()
        .unwrap()
}

/// Undo then redo must reproduce the saved project exactly both times.
fn replays(document: &mut ProjectDocument, before: &str, change: &ProjectChange) {
    let after = save(document);
    let undone = document.replay(&change.inverse).unwrap();
    assert_eq!(save(document), before);
    document.replay(&undone.inverse).unwrap();
    assert_eq!(save(document), after);
}

#[test]
fn a_new_instrument_has_the_orchestra_defaults_and_clearing_it_is_reversible() {
    let orchestra = [
        (
            TrackInstrumentKind::Generic,
            ArrangementEdit::Add {},
            "untitled",
        ),
        (
            TrackInstrumentKind::Python,
            ArrangementEdit::AddPython {},
            "PythonInstrument",
        ),
        (
            TrackInstrumentKind::JavaScript,
            ArrangementEdit::AddJavaScript {},
            "JavaScriptInstrument",
        ),
        (
            TrackInstrumentKind::BlueX7,
            ArrangementEdit::AddBlueX7 {},
            "",
        ),
        (
            TrackInstrumentKind::BlueSynthBuilder,
            ArrangementEdit::AddBsb {},
            "",
        ),
    ];
    for (kind, add, name) in orchestra {
        let mut document = project();
        let empty = save(&document);
        let id = track(&document, 0).id;
        let change = create(&mut document, kind);
        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
        let target = document.track_instrument_target(&id).unwrap();
        assert_eq!((target.id.as_str(), target.enabled), (id.as_str(), true));
        assert_eq!(target.arrangement_id, "");
        let mut arrangement = project();
        arrange(&mut arrangement, add);
        let same = arrangement.instrument_targets().pop().unwrap();
        assert_eq!(
            (&target.name, target.kind, &target.text, &target.comment),
            (&same.name, same.kind, &same.text, &same.comment),
            "{kind:?}"
        );
        if !name.is_empty() {
            assert_eq!(target.name, name);
        }
        // The shared clipboard takes every kind of Track instrument.
        document.copy_library_instrument(&id).unwrap();
        let created = save(&document);
        replays(&mut document, &empty, &change);
        assert_eq!(save(&load(&created)), created, "{kind:?}");

        let cleared = layer(&mut document, 0, LayerEdit::ClearInstrument).unwrap();
        assert_eq!(save(&document), empty);
        assert_eq!(document.track_instrument_target(&id), None);
        replays(&mut document, &created, &cleared);
        assert!(layer(&mut document, 0, LayerEdit::ClearInstrument).is_none());
    }
}

#[test]
fn edits_name_a_track_and_keep_identities_and_automation() {
    let mut document = project();
    let id = track(&document, 0).id;
    create(&mut document, TrackInstrumentKind::Generic);
    let before = save(&document);
    let change = code(
        &mut document,
        InstrumentEdit {
            target: id.clone(),
            text: "outs 0, 0".into(),
            ..Default::default()
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
    replays(&mut document, &before, &change);

    let before = save(&document);
    let change = code(
        &mut document,
        InstrumentEdit {
            target: id.clone(),
            text: "outs 0, 0".into(),
            comment: Some("only a note".into()),
            ..Default::default()
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Stored));
    replays(&mut document, &before, &change);

    let before = save(&document);
    let change = arrange(
        &mut document,
        ArrangementEdit::Rename {
            target: id.clone(),
            name: "Lead".into(),
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Stored));
    assert_eq!(document.track_instrument_target(&id).unwrap().name, "Lead");
    replays(&mut document, &before, &change);

    let before = save(&document);
    let change = arrange(
        &mut document,
        ArrangementEdit::Opcode {
            target: id.clone(),
            edit: ProjectOpcodeEdit::Add {
                style: Default::default(),
                after: None,
            },
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
    let udo = document.instrument_opcode_state(&id).unwrap().opcodes;
    assert_eq!(udo.len(), 1);
    replays(&mut document, &before, &change);
    assert_eq!(document.instrument_opcode_state(&id).unwrap().opcodes, udo);
    // The definition keeps its identity while the instrument is away.
    let cleared = layer(&mut document, 0, LayerEdit::ClearInstrument).unwrap();
    document.replay(&cleared.inverse).unwrap();
    assert_eq!(document.instrument_opcode_state(&id).unwrap().opcodes, udo);
    // Another Track never shares the target.
    layer(
        &mut document,
        1,
        LayerEdit::NewInstrument {
            instrument: TrackInstrumentKind::Generic,
        },
    );
    let other = track(&document, 1).id;
    assert!(
        document
            .instrument_opcode_state(&other)
            .unwrap()
            .opcodes
            .is_empty()
    );
}

#[test]
fn a_track_interface_and_voice_take_the_orchestra_edits() {
    let mut document = project();
    let id = track(&document, 0).id;
    layer(
        &mut document,
        0,
        LayerEdit::SetInstrument {
            xml: KNOBBED.into(),
        },
    );
    let knob = document.bsb_interface(&id).unwrap();
    let parameter = document
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.owner == id)
        .unwrap();
    let before = save(&document);
    let change = arrange(
        &mut document,
        ArrangementEdit::Bsb {
            target: id.clone(),
            edit: BsbEdit::SetValue {
                widget: knob.widgets[0].id.clone(),
                value: 0.25,
            },
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    assert_ne!(document.bsb_interface(&id).unwrap(), knob);
    replays(&mut document, &before, &change);
    let before = save(&document);
    let change = arrange(
        &mut document,
        ArrangementEdit::Bsb {
            target: id.clone(),
            edit: BsbEdit::AddWidget {
                parent: None,
                widget: "added".into(),
                kind: BsbWidgetType::Knob,
                x: 40,
                y: 40,
            },
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
    replays(&mut document, &before, &change);
    let kept = document
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.owner == id)
        .unwrap();
    assert_eq!(kept.id, parameter.id);

    create(&mut document, TrackInstrumentKind::BlueX7);
    let voice = document.blue_x7(&id).unwrap();
    let before = save(&document);
    let change = arrange(
        &mut document,
        ArrangementEdit::BlueX7 {
            target: id.clone(),
            edit: blue_data::project::BlueX7Edit::SetEnvelopePoint {
                operator: None,
                stage: 0,
                rate: 40,
                level: 60,
            },
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    assert_ne!(document.blue_x7(&id).unwrap(), voice);
    replays(&mut document, &before, &change);
}

#[test]
fn a_missing_instrument_or_wrong_owner_changes_nothing() {
    let mut document = project();
    let id = track(&document, 0).id;
    create(&mut document, TrackInstrumentKind::Generic);
    arrange(&mut document, ArrangementEdit::Add {});
    let assignment = document.instrument_targets().pop().unwrap().id;
    let rename = |target: String| ArrangementEdit::Rename {
        target,
        name: "Other".into(),
    };
    let stale = operation(&document, rename(id.clone()));
    layer(&mut document, 0, LayerEdit::ClearInstrument);
    let before = save(&document);
    assert_eq!(
        document.submit(stale).unwrap_err(),
        EditError::StaleRevision
    );
    for target in [
        id.clone(),
        id.replace("layer:", "instrument:"),
        assignment.replace("instrument:", "layer:"),
    ] {
        let edit = operation(&document, rename(target.clone()));
        assert!(document.submit(edit).is_err(), "{target}");
    }
    assert_eq!(save(&document), before);
    assert_eq!(document.track_instrument_target(&assignment), None);
}

fn knob(plan: &EnginePlan, owner: &str) -> (String, String) {
    let control = plan
        .controls
        .iter()
        .find(|control| control.owner == owner)
        .expect("the Track knob is bound");
    (control.owner.clone(), control.parameter_id.clone())
}

fn reaches(plan: &EnginePlan, document: &ProjectDocument, (owner, id): &(String, String)) -> bool {
    plan.running_state(document)
        .unwrap()
        .manual_preview(owner, id, 0.75)
        .is_ok()
}

#[test]
fn a_running_pass_never_drives_a_replaced_instrument_until_undo_returns_the_old_one() {
    let mut document = project();
    let id = track(&document, 0).id;
    let assign = || LayerEdit::SetInstrument {
        xml: KNOBBED.into(),
    };
    layer(&mut document, 0, assign());
    let plan = document.to_realtime_engine_plan().unwrap();
    let control = knob(&plan, &id);
    assert!(reaches(&plan, &document, &control));
    // With the old one gone, a new copy mints the same identity again.
    let cleared = layer(&mut document, 0, LayerEdit::ClearInstrument).unwrap();
    assert!(!reaches(&plan, &document, &control));
    let replaced = layer(&mut document, 0, assign()).unwrap();
    assert!(
        document
            .automation_snapshot()
            .parameters
            .iter()
            .any(|p| p.id == control.1),
        "the case needs a reused identity"
    );
    assert!(!reaches(&plan, &document, &control));
    let without = document.replay(&replaced.inverse).unwrap();
    let original = document.replay(&cleared.inverse).unwrap();
    assert!(reaches(&plan, &document, &control));
    document.replay(&original.inverse).unwrap();
    document.replay(&without.inverse).unwrap();
    assert!(!reaches(&plan, &document, &control));
    // The next pass compiles the new instrument.
    let next = document.to_realtime_engine_plan().unwrap();
    assert!(reaches(&next, &document, &knob(&next, &id)));
}

/// A Generic instrument file with one UDO of this name.
fn defining(udo: &str) -> String {
    format!(
        "<instrument type=\"blue.orchestra.GenericInstrument\"><name>Own</name>\
         <instrumentText>aOut {udo} 1</instrumentText><opcodeList><udo>\
         <opcodeName>{udo}</opcodeName><outTypes>a</outTypes><inTypes>i</inTypes>\
         <codeBody>iIn xin\nxout oscili:a(iIn, 440)</codeBody></udo></opcodeList></instrument>"
    )
}

fn set(udo: &str) -> LayerEdit {
    LayerEdit::SetInstrument { xml: defining(udo) }
}

/// Every way the instrument of the first Track, or the Track, can leave.
fn leaving(document: &ProjectDocument) -> Vec<ProjectOperation> {
    let id = track(document, 0).id;
    let layer = |edit| ProjectOperation::Layer(document.layer_patch(id.clone(), edit));
    vec![
        layer(LayerEdit::ClearInstrument),
        layer(LayerEdit::NewInstrument {
            instrument: TrackInstrumentKind::Generic,
        }),
        layer(set("Other")),
        ProjectOperation::Structure(
            document.structure_patch(StructureEdit::RemoveLayer { layer: id.clone() }),
        ),
    ]
}

/// The fixture with a script instrument, whose orchestra code cannot be read,
/// and a Track instrument that defines `Wob`.
fn scripted_project(global_orc: &str) -> ProjectDocument {
    let script = r#"<instrumentAssignment arrangementId="9"><instrument type="blue.orchestra.PythonInstrument"><name>Script</name><instrumentText>instrument = "a1 = 0"</instrumentText></instrument></instrumentAssignment></arrangement>"#;
    let mut document = load(
        &XML.replace("</arrangement>", script)
            .replace("  </score>", &format!("{TRACKS}</score>"))
            .replace(
                "</blueData>",
                &format!(
                    "<globalOrcSco><globalOrc>{global_orc}</globalOrc></globalOrcSco></blueData>"
                ),
            ),
    );
    layer(&mut document, 0, set("Wob")).unwrap();
    document
}

#[test]
fn a_script_instrument_is_no_reason_to_keep_an_uncalled_udo() {
    for index in 0..4 {
        let mut document = scripted_project("");
        let operation = leaving(&document).swap_remove(index);
        let before = save(&document);
        let change = document.submit(operation).unwrap().unwrap();
        replays(&mut document, &before, &change);
    }
}

#[test]
fn an_instrument_whose_udo_is_still_called_cannot_leave() {
    for index in 0..4 {
        let mut document = scripted_project("gaOut Wob 1");
        let operation = leaving(&document).swap_remove(index);
        let before = save(&document);
        let error = document.submit(operation).unwrap_err();
        assert_eq!(
            error.to_string(),
            "The UDO Wob would be missing, and the global orchestra calls it"
        );
        assert_eq!(save(&document), before);
    }
    // Another instrument file that still defines the name can take its place.
    let mut document = scripted_project("gaOut Wob 1");
    let replacement = defining("Wob").replace("Own", "Next");
    layer(
        &mut document,
        0,
        LayerEdit::SetInstrument { xml: replacement },
    )
    .unwrap();
}

#[test]
fn the_refusal_names_the_calling_track() {
    let mut document = scripted_project("");
    let caller = defining("Own").replace("aOut Own 1", "aOut Wob 1");
    layer(&mut document, 1, LayerEdit::SetInstrument { xml: caller }).unwrap();
    let operation = leaving(&document).swap_remove(0);
    let error = document.submit(operation).unwrap_err();
    assert_eq!(
        error.to_string(),
        "The UDO Wob would be missing, and Track Layer 2 calls it"
    );
}

#[test]
fn a_track_script_instrument_compiles_the_code_its_host_generates() {
    for kind in [TrackInstrumentKind::Python, TrackInstrumentKind::JavaScript] {
        let mut document = project();
        create(&mut document, kind);
        let target = track(&document, 0).id;
        let edit = InstrumentEdit {
            target,
            text: "generate()".into(),
            ..Default::default()
        };
        code(&mut document, edit);
        let csd = document
            .compile_with_host(false, &mut |request| {
                let HostRequest::Script { phase, .. } = request else {
                    panic!("only the instrument needs a host")
                };
                assert_eq!(phase, "instrument");
                Ok(HostReply::Text {
                    text: "aGenerated = 0 ; from the Track".into(),
                })
            })
            .unwrap();
        assert!(csd.contains("aGenerated = 0 ; from the Track"), "{csd}");
    }
}

/// A Generic instrument whose UDO takes `inputs` and returns `gain` of them.
fn typed(name: &str, udo: &str, inputs: &str, gain: &str, text: &str) -> String {
    let args = if inputs == "ii" { "iIn, iTwo" } else { "iIn" };
    format!(
        "<instrument type=\"blue.orchestra.GenericInstrument\"><name>{name}</name>\
         <instrumentText>{text}</instrumentText><opcodeList><udo><opcodeName>{udo}</opcodeName>\
         <outTypes>a</outTypes><inTypes>{inputs}</inTypes><codeBody>{args} xin\n\
         xout oscili:a({gain}, 440)</codeBody></udo></opcodeList></instrument>"
    )
}

/// The fixture with these Orchestra instruments, numbered from 2.
fn orchestra(instruments: &[String]) -> ProjectDocument {
    let rows: String = instruments
        .iter()
        .enumerate()
        .map(|(row, instrument)| {
            format!(
                "<instrumentAssignment arrangementId=\"{}\">{instrument}</instrumentAssignment>",
                row + 2
            )
        })
        .collect();
    load(
        &XML.replace("</arrangement>", &format!("{rows}</arrangement>"))
            .replace("  </score>", &format!("{TRACKS}</score>")),
    )
}

fn caller(text: &str) -> String {
    format!(
        "<instrument type=\"blue.orchestra.GenericInstrument\"><name>C</name>\
         <instrumentText>{text}</instrumentText></instrument>"
    )
}

fn refusal(document: &mut ProjectDocument, operation: ProjectOperation) -> String {
    let before = save(document);
    let error = document.submit(operation).unwrap_err().to_string();
    assert_eq!(save(document), before);
    error
}

#[test]
fn a_replacement_definition_the_compiler_would_drop_does_not_keep_its_name() {
    let mut document = orchestra(&[typed("O", "bar", "i", "1", "a1 bar 1"), caller("a1 foo 1")]);
    let first = typed("T", "foo", "i", "iIn", "a1 foo 1");
    layer(&mut document, 0, LayerEdit::SetInstrument { xml: first }).unwrap();
    // The same body as `bar`, so only `bar` would be declared.
    let id = track(&document, 0).id;
    let xml = typed("T2", "foo", "i", "1", "a1 foo 1");
    let patch = document.layer_patch(id, LayerEdit::SetInstrument { xml });
    assert_eq!(
        refusal(&mut document, ProjectOperation::Layer(patch)),
        "The UDO foo would be missing, and instrument 3 (C) calls it"
    );
}

#[test]
fn a_called_name_cannot_pass_to_a_definition_with_other_types() {
    let instruments = [
        typed("A", "foo", "i", "iIn", ""),
        typed("B", "foo", "ii", "iIn + iTwo", ""),
        caller("a1 foo 1"),
    ];
    let mut document = orchestra(&instruments);
    let a = document.instrument_targets()[1].id.clone();
    let remove = operation(&document, ArrangementEdit::Remove { target: a });
    assert_eq!(
        refusal(&mut document, remove),
        "The UDO foo would take other argument types, and instrument 4 (C) calls it"
    );

    let mut document = orchestra(&[caller("a1 foo 1")]);
    let first = typed("T", "foo", "i", "iIn", "");
    layer(&mut document, 0, LayerEdit::SetInstrument { xml: first }).unwrap();
    let id = track(&document, 0).id;
    let xml = typed("T2", "foo", "ii", "iIn + iTwo", "");
    let patch = document.layer_patch(id, LayerEdit::SetInstrument { xml });
    assert_eq!(
        refusal(&mut document, ProjectOperation::Layer(patch)),
        "The UDO foo would take other argument types, and instrument 2 (C) calls it"
    );
    // The same types with another body can take the name over.
    let xml = typed("T3", "foo", "i", "iIn * 2", "");
    layer(&mut document, 0, LayerEdit::SetInstrument { xml }).unwrap();
}

#[test]
fn a_call_in_blue_x7_post_code_keeps_a_udo() {
    let mut document = project();
    layer(&mut document, 0, set("Wob")).unwrap();
    layer(
        &mut document,
        1,
        LayerEdit::NewInstrument {
            instrument: TrackInstrumentKind::BlueX7,
        },
    )
    .unwrap();
    let saved = save(&document).replace("blueMixerOut aout, aout", "aout Wob 1");
    let mut document = load(&saved);
    let id = track(&document, 0).id;
    let patch = document.layer_patch(id, LayerEdit::ClearInstrument);
    assert_eq!(
        refusal(&mut document, ProjectOperation::Layer(patch)),
        "The UDO Wob would be missing, and Track Layer 2 calls it"
    );
}

#[test]
fn overloads_of_a_project_opcode_let_an_unrelated_instrument_leave() {
    let udo = |kind: &str, input: &str| {
        format!(
            "<udo><opcodeName>foo</opcodeName><outTypes>a</outTypes><inTypes>{kind}</inTypes>\
             <codeBody>{input} xin\nxout oscili:a({input}, 440)</codeBody></udo>"
        )
    };
    let list = format!(
        "<opcodeList>{}{}</opcodeList>",
        udo("i", "iIn"),
        udo("k", "kIn")
    );
    let mut document = orchestra(&[typed("Own", "bar", "i", "iIn", ""), caller("a1 foo 1")]);
    let xml = save(&document);
    let (start, _) = xml.rmatch_indices("<opcodeList/>").next().unwrap();
    let end = start + "<opcodeList/>".len();
    document = load(&format!("{}{list}{}", &xml[..start], &xml[end..]));
    assert!(save(&document).contains("<inTypes>k</inTypes>"));
    let own = document.instrument_targets()[1].id.clone();
    let remove = operation(&document, ArrangementEdit::Remove { target: own });
    document.submit(remove).unwrap();

    let own = typed("Own", "bar", "i", "iIn", "");
    layer(&mut document, 0, LayerEdit::SetInstrument { xml: own }).unwrap();
    layer(&mut document, 0, LayerEdit::ClearInstrument {}).unwrap();
}
