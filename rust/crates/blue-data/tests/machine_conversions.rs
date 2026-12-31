use blue_data::project::{
    BsbKind, ChangeKind, EditError, InstrumentClipboard, MachineLanguage, MachineOutput,
    MachineScoreMode, ProjectChange, ProjectDocument, ProjectOperation, SelectionChange,
    SelectionEdit,
};

const SCORE: &str = include_str!("../../../fixtures/targets.blue");
const CONTROLS: &str = include_str!("../../../fixtures/bsb-controls.blue");
const UDO: &str = "<opcodeList><udo><style>CLASSIC</style><opcodeName>Local</opcodeName>\
    <outTypes>a</outTypes><inTypes>a</inTypes><codeBody>aSignal xin\nxout aSignal</codeBody>\
    <comments/></udo></opcodeList>";

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "score-machines.blue", "machines");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn submit(document: &mut ProjectDocument, edit: SelectionEdit) -> Result<ProjectChange, EditError> {
    let patch = document.selection_patch(edit);
    document
        .submit(ProjectOperation::Selection(patch))
        .map(|result| result.unwrap())
}

fn added(change: &ProjectChange) -> &str {
    let ChangeKind::Selection(SelectionChange::Added { targets }) = &change.kind else {
        panic!("expected a placed SoundObject");
    };
    assert_eq!(targets.len(), 1);
    &targets[0]
}

#[test]
fn converting_nested_python_keeps_key_geometry_and_replays_authored_order() {
    let xml = SCORE.replace(
        "<soundLayer name=\"Inner\">",
        r#"<soundLayer name="Inner">
            <soundObject type="blue.soundObject.PythonObject" onLoadProcessable="true">
              <name>Source</name><startTime type="SECONDS"><totalSeconds>0</totalSeconds></startTime>
              <subjectiveDuration type="SECONDS"><totalSeconds>1.25</totalSeconds></subjectiveDuration>
              <backgroundColor>-13158</backgroundColor><timeBehavior>1</timeBehavior><repeatPoint>0.5</repeatPoint>
              <noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor">
                <pfield>4</pfield><value>3</value>
              </noteProcessor></noteProcessorChain>
              <pythonCode># authored, never run here
score = ""
</pythonCode>
            </soundObject>"#,
    );
    let mut document = load(&xml);
    let before = save(&document);
    let saved = document.history_state();
    let timeline = document.keyed_score_timeline();
    let inner = &timeline[0].layers[0].objects[1].layers[0].objects;
    let source = &inner[0];
    let neighbor = &inner[1];
    let target = source.key.to_opaque_id();
    let edit = SelectionEdit::ConvertToMachine {
        target: target.clone(),
    };
    let stale = document.selection_patch(edit.clone());
    let change = submit(&mut document, edit).unwrap();
    assert_eq!(added(&change), target);

    let machine = document.machine_sound(&target).unwrap();
    assert_eq!(machine.output, MachineOutput::Score);
    assert_eq!(machine.score_mode, MachineScoreMode::Script);
    assert_eq!(machine.language, MachineLanguage::Python);
    assert_eq!(machine.code, "# authored, never run here\nscore = \"\"\n");
    assert!(machine.command_line.is_empty());
    let after = document.keyed_score_timeline();
    let converted = &after[0].layers[0].objects[1].layers[0].objects;
    assert_eq!(converted[0], *neighbor);
    assert_eq!(converted[1].key, source.key);
    assert_eq!(converted[1].start_beat, source.start_beat);
    assert_eq!(converted[1].duration_beats, source.duration_beats);
    assert_eq!(converted[1].color, source.color);
    assert_eq!(converted[1].name, source.name);
    let committed = save(&document);
    for field in [
        "<totalSeconds>1.25</totalSeconds>",
        "<timeBehavior>1</timeBehavior>",
        "blue.noteProcessor.AddProcessor",
    ] {
        assert!(committed.contains(field), "missing {field}");
    }
    assert!(!committed.contains("onLoadProcessable"));
    assert_eq!(save(&load(&committed)), committed);
    assert_eq!(
        document
            .submit(ProjectOperation::Selection(stale))
            .unwrap_err(),
        EditError::StaleRevision
    );

    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), before);
    assert_eq!(document.history_state(), saved);
    assert_eq!(document.keyed_score_timeline(), timeline);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), committed);
    assert_eq!(document.keyed_score_timeline(), after);
}

#[test]
fn converting_external_retains_literal_command_and_rejects_other_objects() {
    let xml = SCORE.replacen(
        "</soundLayer>",
        r#"<soundObject type="blue.soundObject.External">
          <name>External source</name><startTime>1</startTime><subjectiveDuration>2</subjectiveDuration>
          <text>  input &lt; score&#10;</text><commandLine>demo-tool "$infile"</commandLine>
          <syntaxType>Python</syntaxType>
        </soundObject></soundLayer>"#,
        1,
    );
    let mut document = load(&xml);
    let score = document.keyed_score_timeline();
    let parent = &score[0].layers[0];
    let nested = &parent.objects[1].layers[0];
    let unsupported = nested.objects[0].key.to_opaque_id();
    let external = nested.objects[1].key.to_opaque_id();
    let state = (
        save(&document),
        document.history_state(),
        document.revision(),
    );
    assert_eq!(
        submit(
            &mut document,
            SelectionEdit::ConvertToMachine {
                target: unsupported
            }
        )
        .unwrap_err(),
        EditError::UnsupportedSoundObjectContent
    );
    assert_eq!(
        (
            save(&document),
            document.history_state(),
            document.revision()
        ),
        state
    );

    let result = submit(
        &mut document,
        SelectionEdit::ConvertToMachine {
            target: external.clone(),
        },
    )
    .unwrap();
    assert_eq!(added(&result), external);
    let machine = document.machine_sound(&external).unwrap();
    assert_eq!(machine.output, MachineOutput::Score);
    assert_eq!(machine.language, MachineLanguage::External);
    assert_eq!(machine.code, "  input < score\n");
    assert_eq!(machine.command_line, "demo-tool \"$infile\"");
    let redo = document.replay(&result.inverse).unwrap();
    assert_eq!(save(&document), state.0);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.machine_sound(&external).unwrap(), machine);
}

fn bsb_fixture() -> String {
    CONTROLS
        .replacen("</instrument>", &format!("{UDO}</instrument>"), 1)
        .replace(
            r#"name="gain" uniqueId="gain-id" min="0" max="1" value="0.25" bdresolution="-1"/>"#,
            r#"name="gain" uniqueId="gain-id" min="0" max="1" value="0.25" bdresolution="-1" automationEnabled="true">
              <line version="2" min="0" max="1" bdresolution="-1" rightBound="true">
                <linePoint x="0" y="0.1"/><linePoint x="1" y="0.9"/>
              </line>
            </parameter>"#,
        )
        .replacen(
            "</soundLayer>",
            r#"<soundObject type="blue.soundObject.PolyObject">
              <name>Nested</name><startTime>2</startTime><subjectiveDuration>16</subjectiveDuration>
              <soundLayer name="Destination"/>
            </soundObject></soundLayer>"#,
            1,
        )
}

#[test]
fn bsb_paste_copies_private_controls_presets_and_udos_with_fresh_identities() {
    let mut document = load(&bsb_fixture());
    let arrangement = document.instrument_targets()[0].id.clone();
    let source = document.copy_library_instrument(&arrangement).unwrap();
    assert!(source.is_blue_synth_builder());
    assert!(source.xml().contains("automationEnabled=\"true\""));
    let layer = document.keyed_score_timeline()[0].layers[0].objects[1].layers[0]
        .key
        .to_opaque_id();
    let edit = |start| SelectionEdit::PasteBsbAsMachine {
        clipboard: source.clone(),
        layer: layer.clone(),
        start,
    };
    let before = save(&document);
    let first = submit(&mut document, edit(2.5)).unwrap();
    let first_xml = save(&document);
    let second = submit(&mut document, edit(9.)).unwrap();
    let left = document.machine_sound(added(&first)).unwrap();
    let right = document.machine_sound(added(&second)).unwrap();

    assert_eq!(left.output, MachineOutput::Audio);
    assert_eq!(left.score_mode, MachineScoreMode::Script);
    assert_eq!(left.comment, "Check the gain after reopening.");
    assert!(left.instrument_text.contains("<gain>"));
    assert!(!left.edit_enabled);
    assert!(!left.interface_edit_enabled);
    assert_eq!(left.opcodes[0].name, "Local");
    assert_ne!(left.opcodes[0].id, right.opcodes[0].id);
    let gain = left.parameters.iter().find(|p| p.name == "gain").unwrap();
    let other_gain = right.parameters.iter().find(|p| p.name == "gain").unwrap();
    assert_ne!(gain.id, "gain-id");
    assert_ne!(gain.id, other_gain.id);
    assert!(!gain.enabled);
    assert_eq!(gain.value, 0.25);
    assert_eq!(
        gain.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
        [(0., 0.25), (1., 0.25)]
    );

    let wave = left
        .interface
        .widgets
        .iter()
        .find(|w| w.name == "wave")
        .unwrap();
    let BsbKind::Dropdown { items, .. } = &wave.kind else {
        panic!("copied dropdown");
    };
    assert_ne!(wave.id, "wave");
    assert_ne!(items[0].id, "sine");
    let preset = document
        .export_machine_preset(added(&first), &[0, 0])
        .unwrap();
    assert!(preset.contains(&format!(
        "<setting name=\"wave\">id:{}</setting>",
        items[0].id
    )));
    assert_ne!(left.interface.selected_preset_id.as_deref(), Some("soft"));
    assert_eq!(
        left.interface.selected_preset_id.as_ref(),
        Some(&left.interface.presets[0].id)
    );
    assert_ne!(
        left.interface.selected_preset_id,
        right.interface.selected_preset_id
    );
    assert_eq!(
        document.copy_library_instrument(&arrangement).unwrap(),
        source
    );
    let placed = document.keyed_score_timeline();
    let objects = &placed[0].layers[0].objects[1].layers[0].objects;
    assert_eq!(objects[0].start_beat, 2.5);
    assert_eq!(objects[0].duration_beats, 4.);
    assert_eq!(objects[0].name, "Machine");
    assert_eq!(objects[1].start_beat, 9.);

    let committed = save(&document);
    assert_eq!(save(&load(&committed)), committed);
    let redo_second = document.replay(&second.inverse).unwrap();
    assert_eq!(save(&document), first_xml);
    let redo_first = document.replay(&first.inverse).unwrap();
    assert_eq!(save(&document), before);
    document.replay(&redo_first.inverse).unwrap();
    document.replay(&redo_second.inverse).unwrap();
    assert_eq!(document.machine_sound(added(&first)).unwrap(), left);
    assert_eq!(document.machine_sound(added(&second)).unwrap(), right);
    assert_eq!(save(&document), committed);
}

#[test]
fn rejected_bsb_paste_leaves_project_at_the_saved_revision() {
    let mut document = load(SCORE);
    let layer = document.keyed_score_timeline()[0].layers[0]
        .key
        .to_opaque_id();
    let generic = document
        .copy_library_instrument(&document.instrument_targets()[0].id)
        .unwrap();
    assert!(!generic.is_blue_synth_builder());
    let bsb = InstrumentClipboard::from_library_xml(
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">
             <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
               <bsbObject type="blue.orchestra.blueSynthBuilder.BSBSubChannelDropdown" uniqueId="out">
                 <objectName>out</objectName><channelOutput>No such channel</channelOutput>
               </bsbObject>
             </bsbObject></graphicInterface>
           </instrument>"#,
    ).unwrap();
    let before = (
        save(&document),
        document.history_state(),
        document.revision(),
    );
    for (clipboard, expected) in [
        (generic, EditError::MissingBsbInstrument),
        (bsb, EditError::InvalidBsbChannel),
    ] {
        let edit = SelectionEdit::PasteBsbAsMachine {
            clipboard,
            layer: layer.clone(),
            start: 1.,
        };
        assert_eq!(submit(&mut document, edit).unwrap_err(), expected);
        assert_eq!(
            (
                save(&document),
                document.history_state(),
                document.revision()
            ),
            before
        );
    }
}

#[test]
fn score_clipboard_preserves_fractional_machine_font_sizes() {
    let mut doc = load(&bsb_fixture().replace("<size>14</size>", "<size>14.75</size>"));
    let clipboard = doc
        .copy_library_instrument(&doc.instrument_targets()[0].id)
        .unwrap();
    let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    let voice = submit(
        &mut doc,
        SelectionEdit::PasteBsbAsMachine {
            layer: layer.clone(),
            start: 2.,
            clipboard,
        },
    )
    .unwrap();
    let contents = doc
        .copy_score_selection(&[added(&voice).to_owned()])
        .unwrap();
    assert!(contents.entries[0].xml.contains("<size>14.75</size>"));
    let pasted = submit(
        &mut doc,
        SelectionEdit::Paste {
            layer,
            start: 5.,
            clipboard: contents,
        },
    )
    .unwrap();
    let copied = doc
        .copy_score_selection(&[added(&pasted).to_owned()])
        .unwrap();
    assert!(copied.entries[0].xml.contains("<size>14.75</size>"));
}

#[test]
fn bsb_machine_paste_normalizes_private_endpoints_before_publication() {
    let mut doc = load(SCORE);
    let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    let paste = |fixed| {
        SelectionEdit::PasteBsbAsMachine {
        clipboard: InstrumentClipboard::from_library_xml(&format!(
            r#"<instrument type="blue.orchestra.BlueSynthBuilder">
                <parameterList><parameter name="gain" uniqueId="gain-id" min="0" max="1.08" value="{fixed}" bdresolution="0.1"/></parameterList>
            </instrument>"#
        )).unwrap(),
        layer: layer.clone(),
        start: 1.,
    }
    };
    let before = save(&doc);
    let change = submit(&mut doc, paste(1.04)).unwrap();
    let machine = doc.machine_sound(added(&change)).unwrap();
    let lane = &machine.parameters[0];
    assert_eq!(lane.value, 1.04);
    assert_eq!(
        lane.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
        [(0., 1.), (1., 1.)]
    );
    let saved = save(&doc);
    assert_eq!(save(&load(&saved)), saved);
    let undo = doc.replay(&change.inverse).unwrap();
    let revision = doc.revision();
    assert_eq!(
        submit(&mut doc, paste(1.06)).unwrap_err(),
        EditError::InvalidMachineAutomation
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(&doc), before);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(save(&doc), saved);
}
