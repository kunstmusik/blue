//! Every kind of project edit, committed, undone and redone under each kind of
//! running pass. The pass must sound on, its controls must still reach the
//! engine, and only an edit that waits says so.
use super::session::{Edit, ProjectSession};
use crate::engine::{Player, TestPerformance as Performance};
use blue_data::{
    project::*,
    time::{Curve, TempoPoint},
};
use std::{collections::BTreeSet, path::PathBuf};

const BASE: &str = include_str!("../../../../rust/fixtures/scheduled-parameter-mixer.blue");

type Make = fn(&ProjectDocument) -> ProjectOperation;

/// No arm may be a wildcard: a new operation needs a number, a larger
/// `FAMILIES` and a row in `rows`.
fn family(operation: &ProjectOperation) -> usize {
    use ProjectOperation as Op;
    match operation {
        Op::Text(_) => 0,
        Op::ProjectCode(_) => 1,
        Op::ProjectProperties(_) => 2,
        Op::ScratchPad(_) => 3,
        Op::MidiInput(_) => 4,
        Op::BlueLive(_) => 5,
        Op::Clips(_) => 6,
        Op::AudioClip(_) => 7,
        Op::AudioRepair(_) => 8,
        Op::ClipsPlacement(_) => 9,
        Op::ProjectOpcode(_) => 10,
        Op::ProjectOpcodeDefinition(_) => 11,
        Op::Arrangement(_) => 12,
        Op::Transport(_) => 13,
        Op::ScoreTiming(_) => 14,
        Op::Structure(_) => 15,
        Op::Freeze(_) => 16,
        Op::Placement(_) => 17,
        Op::Marker(_) => 18,
        Op::Automation(_) => 19,
        Op::AutomationRange(_) => 20,
        Op::Mixer(_) => 21,
        Op::Layer(_) => 22,
        Op::Selection(_) => 23,
        Op::ObjectProperties(_) => 24,
        Op::NoteProcessors(_) => 25,
        Op::SoundObject(_) => 26,
        Op::PatternGrid(_) => 27,
        Op::PianoRoll(_) => 28,
        Op::PatternSourceGrid(_) => 29,
        Op::ObjectiveDurations(_) => 30,
        Op::PatternSourcePianoRoll(_) => 31,
        Op::ClipsPianoRoll(_) => 32,
        Op::BlueLivePianoRoll(_) => 33,
        Op::BlueLivePatternGrid(_) => 34,
    }
}
const FAMILIES: usize = 35;

// Lookups by name, since identities are new on every load.

fn group(doc: &ProjectDocument, kind: &str) -> KeyedTimelineGroup {
    let mut groups = doc.keyed_score_timeline().into_iter();
    groups.find(|g| g.kind == kind).expect("group")
}

fn layer(doc: &ProjectDocument, index: usize) -> String {
    group(doc, "poly").layers[index].key.to_opaque_id()
}

fn track(doc: &ProjectDocument) -> String {
    group(doc, "tracks").layers[0].key.to_opaque_id()
}

fn object(doc: &ProjectDocument, kind: &str) -> String {
    let layers = doc
        .keyed_score_timeline()
        .into_iter()
        .flat_map(|g| g.layers);
    let mut objects = layers.flat_map(|l| l.objects);
    let found = objects.find(|o| o.kind.to_lowercase().contains(kind));
    found.expect(kind).key.to_opaque_id()
}

/// The text target of the GenericScore.
fn generic(doc: &ProjectDocument) -> String {
    let groups = doc.keyed_score_timeline();
    let layers = groups.into_iter().flat_map(|g| g.layers);
    let mut objects = layers.flat_map(|l| l.objects);
    objects.find_map(|o| o.target).expect("a GenericScore")
}

fn audio_clip(doc: &ProjectDocument) -> String {
    group(doc, "tracks").layers[0].clips[0].key.to_opaque_id()
}

fn roll(doc: &ProjectDocument) -> String {
    object(doc, "pianoroll")
}

fn channel(doc: &ProjectDocument) -> String {
    doc.mixer_snapshot().channels[0].id.clone()
}

fn instrument(doc: &ProjectDocument) -> String {
    doc.instrument_targets()[0].id.clone()
}

fn slot(doc: &ProjectDocument, scene: usize) -> ClipsSlot {
    let clips = doc.clips_snapshot().unwrap();
    ClipsSlot {
        scene_id: clips.scenes[scene].id.clone(),
        group_id: clips.tracks[0].group_id.clone(),
        track_id: clips.tracks[0].track_id.clone(),
    }
}

fn curve(doc: &ProjectDocument) -> (String, String, String) {
    let automation = doc.automation_snapshot();
    let row = automation.layers.iter().find(|row| !row.ids.is_empty());
    let row = row.expect("an automated row");
    let id = row.ids[0].clone();
    let parameter = automation.parameters.iter().find(|p| p.id == id).unwrap();
    (row.id.clone(), parameter.owner.clone(), id)
}

fn parameter(doc: &ProjectDocument, id: &str) -> (String, String) {
    let parameters = doc.automation_snapshot().parameters;
    let found = parameters.into_iter().find(|p| p.id == id).expect(id);
    (found.owner, found.id)
}

fn marker(doc: &ProjectDocument, op: MarkerEdit) -> ProjectOperation {
    ProjectOperation::Marker(MarkerPatch {
        document: doc.document_id().into(),
        revision: doc.revision(),
        op,
    })
}

fn opcodes(doc: &ProjectDocument, edit: ProjectOpcodeEdit) -> ProjectOperation {
    ProjectOperation::ProjectOpcodeDefinition(ProjectOpcodeDefinitionPatch {
        document: doc.document_id().into(),
        revision: doc.revision(),
        edit,
    })
}

fn add_opcode() -> ProjectOpcodeEdit {
    ProjectOpcodeEdit::Add {
        style: ProjectOpcodeStyle::Classic,
        after: None,
    }
}

fn structure(doc: &ProjectDocument, edit: StructureEdit) -> ProjectOperation {
    ProjectOperation::Structure(doc.structure_patch(edit))
}

fn mixer(doc: &ProjectDocument, edit: MixerEdit) -> ProjectOperation {
    ProjectOperation::Mixer(doc.mixer_patch(edit))
}

fn clips(doc: &ProjectDocument, edit: ClipsEdit) -> ProjectOperation {
    ProjectOperation::Clips(doc.clips_patch(edit))
}

fn automation(doc: &ProjectDocument, row: String, edit: AutomationEdit) -> ProjectOperation {
    ProjectOperation::Automation(doc.automation_patch(row, edit))
}

fn level(doc: &ProjectDocument, level: f64) -> ProjectOperation {
    let target = channel(doc);
    mixer(doc, MixerEdit::SetChannelLevel { target, level })
}

fn gain(doc: &ProjectDocument, value: f64) -> ProjectOperation {
    let edit = BsbEdit::SetValue {
        widget: "voice-knob".into(),
        value,
    };
    let target = instrument(doc);
    let edit = ArrangementEdit::Bsb { target, edit };
    ProjectOperation::Arrangement(doc.arrangement_patch(edit))
}

fn submit(session: &mut ProjectSession, edit: Edit<'_>, player: &mut Player) -> Option<String> {
    let mut notice = None;
    let outcome = session
        .execute_with_playback(edit, None, |live| {
            notice = player.reconcile(live).map(str::to_owned);
        })
        .unwrap();
    assert!(outcome.change.is_some(), "the edit changed nothing");
    notice
}

fn run(session: &mut ProjectSession, make: impl Fn(&ProjectDocument) -> ProjectOperation) {
    let operation = make(session.document().unwrap());
    let edit = Edit::Operation(operation, "Setup", None);
    let outcome = session.execute_with_playback(edit, None, |_| {}).unwrap();
    assert!(outcome.change.is_some());
}

/// The fixture with something for every operation to change.
fn project(directory: &std::path::Path, mixer_enabled: bool, routed: bool) -> PathBuf {
    // Four seconds of silence.
    let frames = 4 * 48_000u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + frames * 4).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 2, 0]);
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(192_000u32.to_le_bytes());
    wav.extend([4, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend((frames * 4).to_le_bytes());
    wav.resize(wav.len() + frames as usize * 4, 0);
    std::fs::write(directory.join("take.wav"), wav).unwrap();
    let base = directory.join("base.blue");
    // The route owner needs panning off; freezing needs a plain root group.
    let fixture = BASE
        .replace(
            "</score>",
            r#"<patternsLayerGroup name="Pulse"><patternBeatsLength>4</patternBeatsLength>
          <patternLayers><patternLayer name="Row">
            <soundObject type="blue.soundObject.PatternObject"><name>Embedded</name>
              <subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
              <beats>4</beats><subDivisions>4</subDivisions><patterns><pattern>
                <patternName>One</patternName><patternScore>i1 0 .25 330 .1</patternScore>
                <values>1000000000000000</values></pattern></patterns>
            </soundObject><patternData>1</patternData>
          </patternLayer><patternLayer name="Phrase">
            <soundObject type="blue.soundObject.PianoRoll"><name>Embedded Roll</name>
              <subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
              <instrumentId>1</instrumentId>
              <noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt; 0.1</noteTemplate>
            </soundObject><patternData>1</patternData>
          </patternLayer></patternLayers></patternsLayerGroup></score>"#,
        )
        .replace("panningEnabled=\"true\"", "panningEnabled=\"false\"")
        .replace(
            "<name>Score</name><timeBehavior>2",
            "<name>Score</name><timeBehavior>0",
        )
        .replace(
            "<enabled>true</enabled><extraRenderTime>",
            &format!("<enabled>{mixer_enabled}</enabled><extraRenderTime>"),
        );
    std::fs::write(&base, fixture).unwrap();
    let mut session = ProjectSession::open(base, true, None, None);
    let s = &mut session;
    run(s, |d| {
        let edit = BlueLiveEdit::CreateSoundObject {
            slot: BlueLiveSlot { column: 0, row: 0 },
            object_type: BlueLiveSoundType::PianoRoll,
            expected_id: None,
        };
        ProjectOperation::BlueLive(d.blue_live_patch(edit))
    });
    run(s, |d| {
        let edit = BlueLiveEdit::CreateSoundObject {
            slot: BlueLiveSlot { column: 0, row: 1 },
            object_type: BlueLiveSoundType::PatternObject,
            expected_id: None,
        };
        ProjectOperation::BlueLive(d.blue_live_patch(edit))
    });
    run(s, |d| {
        let group = group(d, "poly").key.to_opaque_id();
        structure(d, StructureEdit::AddLayer { group, index: 1 })
    });
    run(s, |d| {
        let layer = layer(d, 1);
        structure(d, StructureEdit::Create { layer, start: 0. })
    });
    run(s, |d| {
        let edit = ProjectEdit {
            title: None,
            score_text: Some("i1 0 1.75 330".into()),
            instrument: None,
        };
        ProjectOperation::Text(d.patch(Some(generic(d)), edit))
    });
    run(s, |d| {
        let layer = layer(d, 1);
        structure(d, StructureEdit::CreatePatternObject { layer, start: 8. })
    });
    run(s, |d| {
        let edit = PatternGridEdit::AddRow {};
        let patch = d.pattern_grid_patch(object(d, "pattern"), edit);
        ProjectOperation::PatternGrid(patch)
    });
    run(s, |d| {
        let layer = layer(d, 1);
        structure(d, StructureEdit::CreateExternal { layer, start: 14. })
    });
    run(s, |d| {
        let group_type = ScoreGroupType::Track;
        structure(
            d,
            StructureEdit::AddGroup {
                group_type,
                index: 1,
            },
        )
    });
    run(s, |d| {
        let edit = AudioClipEdit::Create {
            name: "Take".into(),
            path: "take.wav".into(),
            channels: 2,
            duration_seconds: 4.,
            start_beat: 0.,
        };
        ProjectOperation::AudioClip(d.audio_clip_patch(track(d), edit))
    });
    run(s, |d| mixer(d, MixerEdit::AddSubchannel {}));
    if mixer_enabled {
        // The route owner takes no Mixer automation.
        let automated = if routed { "voice-gain" } else { "master-level" };
        run(s, |d| {
            let (owner, id) = parameter(d, automated);
            let row = d.automation_snapshot().layers[0].id.clone();
            automation(
                d,
                row,
                AutomationEdit::Assign {
                    owner,
                    id,
                    enable: true,
                },
            )
        });
        run(s, |d| {
            let (row, owner, id) = curve(d);
            let edit = AutomationEdit::InsertPoint {
                owner,
                id,
                index: 1,
                time: 4.,
                value: 0.5,
            };
            automation(d, row, edit)
        });
    }
    run(s, |d| {
        let edit = MarkerEdit::Add {
            beat: 4.,
            name: Some("Here".into()),
        };
        marker(d, edit)
    });
    run(s, |d| clips(d, ClipsEdit::CreateScene {}));
    run(s, |d| clips(d, ClipsEdit::CreateScene {}));
    run(s, |d| {
        let edit = ClipsEdit::CreateClip {
            slot: slot(d, 0),
            expected: ClipsExpected::Keep,
            object_type: ClipSoundType::GenericScore,
        };
        clips(d, edit)
    });
    run(s, |d| {
        clips(
            d,
            ClipsEdit::CreateClip {
                slot: slot(d, 1),
                expected: ClipsExpected::Keep,
                object_type: ClipSoundType::PianoRoll,
            },
        )
    });
    run(s, |d| opcodes(d, add_opcode()));
    let saved = directory.join(format!("rich-{mixer_enabled}-{routed}.blue"));
    std::fs::write(
        &saved,
        session
            .document()
            .unwrap()
            .project()
            .unwrap()
            .checked_save_xml()
            .unwrap(),
    )
    .unwrap();
    saved
}

/// Name, whether a Score pass and powered Project Audio wait, and the
/// operation.
type Row = (&'static str, (bool, bool), Make);

/// One or more edits of every operation.
fn rows() -> Vec<(&'static str, bool, bool, Make)> {
    let waits = (true, true);
    let quiet = (false, false);
    let rows: Vec<Row> = vec![
        ("score text", waits, |d| {
            let view = d.project().unwrap().view();
            let title = view.title.to_owned();
            let edit = ProjectEdit {
                title: Some(title),
                score_text: Some("i1 0 1 440".into()),
                instrument: None,
            };
            ProjectOperation::Text(d.patch(Some(generic(d)), edit))
        }),
        ("title", quiet, |d| {
            let edit = ProjectEdit {
                title: Some("Renamed".into()),
                score_text: None,
                instrument: None,
            };
            ProjectOperation::Text(d.patch(None, edit))
        }),
        ("global orchestra", waits, |d| {
            let field = ProjectCodeField::GlobalOrchestra;
            ProjectOperation::ProjectCode(d.project_code_patch(field, "gkA init 1".into()))
        }),
        ("notes", quiet, |d| {
            let edit = ProjectPropertiesEdit {
                notes: Some("Words".into()),
                ..Default::default()
            };
            ProjectOperation::ProjectProperties(d.project_properties_patch(edit))
        }),
        ("ksmps", waits, |d| {
            let edit = ProjectPropertiesEdit {
                ksmps: Some("32".into()),
                ..Default::default()
            };
            ProjectOperation::ProjectProperties(d.project_properties_patch(edit))
        }),
        ("scratch pad", quiet, |d| {
            let edit = ScratchPadEdit {
                text: Some("Idea".into()),
                ..Default::default()
            };
            ProjectOperation::ScratchPad(d.scratch_pad_patch(edit))
        }),
        ("MIDI mapping", quiet, |d| {
            let edit = MidiInputEdit {
                pitch_constant: Some("440".into()),
                ..Default::default()
            };
            ProjectOperation::MidiInput(d.midi_input_patch(edit))
        }),
        ("Blue Live tempo", quiet, |d| {
            let edit = BlueLiveEdit::SetTempo { tempo: 90 };
            ProjectOperation::BlueLive(d.blue_live_patch(edit))
        }),
        ("live pattern", quiet, |d| {
            let cell = d.blue_live().unwrap().cells.remove(1);
            ProjectOperation::BlueLivePatternGrid(d.blue_live_pattern_grid_patch(
                cell.slot,
                cell.id,
                PatternGridEdit::AddRow {},
            ))
        }),
        ("live note", quiet, |d| {
            let cell = d.blue_live().unwrap().cells.remove(0);
            let edit = PianoRollEdit::AddNote {
                start: 0.,
                duration: 0.5,
                octave: 8,
                scale_degree: 1,
            };
            ProjectOperation::BlueLivePianoRoll(
                d.blue_live_piano_roll_patch(cell.slot, cell.id, edit),
            )
        }),
        ("launch quantization", quiet, |d| {
            let value = ClipLaunchQuantization::Quarter;
            clips(d, ClipsEdit::SetLaunchQuantization { value })
        }),
        ("new scene", quiet, |d| clips(d, ClipsEdit::CreateScene {})),
        ("clip text", (false, true), |d| {
            let slot = slot(d, 0);
            let cells = d.clips_snapshot().unwrap().scenes[0].cells.clone();
            let ClipsCellContent::Clip { id, .. } = cells[0].content.clone() else {
                panic!("a clip");
            };
            let edit = ClipsEdit::SetClipText {
                slot,
                clip_id: id,
                text: "i1 0 1 330".into(),
            };
            clips(d, edit)
        }),
        ("bin note", (false, true), |d| {
            let cells = d.clips_snapshot().unwrap().scenes[1].cells.clone();
            let ClipsCellContent::Clip { id, .. } = cells[0].content.clone() else {
                panic!("missing bin roll");
            };
            let edit = PianoRollEdit::AddNote {
                start: 0.,
                duration: 0.5,
                octave: 8,
                scale_degree: 1,
            };
            ProjectOperation::ClipsPianoRoll(d.clips_piano_roll_patch(slot(d, 1), id, edit))
        }),
        ("audio clip move", waits, |d| {
            let edit = AudioClipEdit::Move { start_beat: 2. };
            ProjectOperation::AudioClip(d.audio_clip_patch(audio_clip(d), edit))
        }),
        ("audio clip name", quiet, |d| {
            let edit = AudioClipEdit::Rename {
                name: "Other".into(),
            };
            ProjectOperation::AudioClip(d.audio_clip_patch(audio_clip(d), edit))
        }),
        ("media repair", waits, |d| {
            let replacement = AudioRepairReplacement {
                original_path: "take.wav".into(),
                replacement_path: "better.wav".into(),
                channels: 2,
                duration_seconds: 4.,
            };
            ProjectOperation::AudioRepair(d.audio_repair_patch(vec![replacement]))
        }),
        ("scene to Score", waits, |d| {
            let request = ClipsPlacementRequest {
                scene_id: slot(d, 0).scene_id,
                clip_id: None,
                start_beat: 40.,
                duration_beats: None,
            };
            let preview = d.preview_clips_placement(&request).unwrap();
            ProjectOperation::ClipsPlacement(preview.patch())
        }),
        ("opcode code", waits, |d| {
            let state = d.project_opcode_state().unwrap();
            ProjectOperation::ProjectOpcode(ProjectOpcodePatch {
                document: state.document,
                revision: state.revision,
                id: state.opcodes[0].id.clone(),
                code: Some("xout 1".into()),
                comments: None,
            })
        }),
        ("opcode list", waits, |d| opcodes(d, add_opcode())),
        ("add instrument", waits, |d| {
            ProjectOperation::Arrangement(d.arrangement_patch(ArrangementEdit::Add {}))
        }),
        ("disable instrument", waits, |d| {
            let edit = ArrangementEdit::SetEnabled {
                target: instrument(d),
                enabled: false,
            };
            ProjectOperation::Arrangement(d.arrangement_patch(edit))
        }),
        ("instrument name", quiet, |d| {
            let edit = ArrangementEdit::Rename {
                target: instrument(d),
                name: "Other".into(),
            };
            ProjectOperation::Arrangement(d.arrangement_patch(edit))
        }),
        ("render range", waits, |d| {
            let mut range = d.transport().unwrap().patch.range;
            range.start = 1.;
            ProjectOperation::Transport(TransportPatch {
                document: d.document_id().into(),
                revision: d.revision(),
                range,
            })
        }),
        ("tempo map", waits, |d| {
            let points = vec![TempoPoint {
                beat: 0.,
                bpm: 90.,
                curve: Curve::Constant,
            }];
            let edit = ScoreTimingEdit::ReplaceTempo { points };
            ProjectOperation::ScoreTiming(d.score_timing_patch(edit))
        }),
        ("tempo row", quiet, |d| {
            let edit = ScoreTimingEdit::SetTempoRowVisible { visible: false };
            ProjectOperation::ScoreTiming(d.score_timing_patch(edit))
        }),
        ("new phrase", waits, |d| {
            let layer = layer(d, 1);
            structure(d, StructureEdit::Create { layer, start: 24. })
        }),
        ("delete object", waits, |d| {
            let target = object(d, "pattern");
            structure(d, StructureEdit::Delete { target })
        }),
        ("new layer", waits, |d| {
            let group = group(d, "poly").key.to_opaque_id();
            structure(d, StructureEdit::AddLayer { group, index: 2 })
        }),
        ("remove layer", waits, |d| {
            let layer = layer(d, 1);
            structure(d, StructureEdit::RemoveLayer { layer })
        }),
        ("comment", quiet, |d| {
            let layer = layer(d, 1);
            structure(d, StructureEdit::CreateComment { layer, start: 28. })
        }),
        ("freeze", waits, |d| {
            let target = object(d, "generic");
            d.freeze_operation(target, "freeze0.wav".into(), 2, 1.)
                .unwrap()
        }),
        ("move object", waits, |d| {
            let edit = PlacementEdit::Move { start: 2. };
            ProjectOperation::Placement(d.placement_patch(generic(d), edit))
        }),
        ("marker", quiet, |d| {
            let edit = MarkerEdit::Add {
                beat: 8.,
                name: None,
            };
            marker(d, edit)
        }),
        ("curve point", quiet, |d| {
            let (row, owner, id) = curve(d);
            let edit = AutomationEdit::MovePoint {
                owner,
                id,
                index: 1,
                time: 4.,
                value: 0.25,
            };
            automation(d, row, edit)
        }),
        ("curve colour", quiet, |d| {
            let (row, owner, id) = curve(d);
            let edit = AutomationEdit::Color {
                owner,
                id,
                color: 0x3399ff,
            };
            automation(d, row, edit)
        }),
        ("curve range", quiet, |d| {
            let (row, owner, id) = curve(d);
            let rows = vec![AutomationRangeRow {
                layer: row,
                lines: vec![AutomationRangeLine { owner, id }],
            }];
            let transform = AutomationRangeTransform::Move { delta: 0.5 };
            ProjectOperation::AutomationRange(d.automation_range_patch(
                3.,
                5.,
                rows,
                vec![],
                transform,
            ))
        }),
        ("curve range with objects", waits, |d| {
            let (row, owner, id) = curve(d);
            let rows = vec![AutomationRangeRow {
                layer: row,
                lines: vec![AutomationRangeLine { owner, id }],
            }];
            let transform = AutomationRangeTransform::Move { delta: 0.5 };
            ProjectOperation::AutomationRange(d.automation_range_patch(
                3.,
                5.,
                rows,
                vec![roll(d)],
                transform,
            ))
        }),
        ("new channel", waits, |d| {
            mixer(d, MixerEdit::AddSubchannel {})
        }),
        ("new effect", waits, |d| {
            let channel = channel(d);
            let tap = MixerTap::Pre;
            mixer(
                d,
                MixerEdit::AddEffect {
                    channel,
                    tap,
                    edits: vec![],
                },
            )
        }),
        ("channel name", quiet, |d| {
            let target = d.mixer_snapshot().channels[1].id.clone();
            let name = "Room".into();
            mixer(d, MixerEdit::RenameSubchannel { target, name })
        }),
        ("layer mute", waits, |d| {
            let edit = LayerEdit::SetMuted { muted: true };
            ProjectOperation::Layer(d.layer_patch(layer(d, 1), edit))
        }),
        ("layer height", quiet, |d| {
            let edit = LayerEdit::SetHeight { height: 44 };
            ProjectOperation::Layer(d.layer_patch(layer(d, 1), edit))
        }),
        ("track instrument", waits, |d| {
            let instrument = TrackInstrumentKind::Generic;
            let edit = LayerEdit::NewInstrument { instrument };
            ProjectOperation::Layer(d.layer_patch(track(d), edit))
        }),
        ("remove selection", waits, |d| {
            let targets = vec![generic(d)];
            ProjectOperation::Selection(d.selection_patch(SelectionEdit::Remove { targets }))
        }),
        ("prepared objective duration", waits, |d| {
            d.prepare_objective_durations_with_host(
                &[generic(d)],
                &mut |_| panic!("the control phrase needs no host"),
                Default::default(),
            )
            .unwrap()
            .unwrap()
        }),
        ("object duration", waits, |d| {
            let edit = ObjectPropertyEdit::SetDuration {
                beats: 3.,
                time_base: ObjectTimeBase::Beats,
            };
            let target = object(d, "generic");
            ProjectOperation::ObjectProperties(d.object_properties_patch(target, edit))
        }),
        ("object name", quiet, |d| {
            let edit = ObjectPropertyEdit::Rename {
                name: "Other".into(),
            };
            let target = object(d, "generic");
            ProjectOperation::ObjectProperties(d.object_properties_patch(target, edit))
        }),
        ("note processors", waits, |d| {
            let processors = vec![NoteProcessor::Add {
                field: 4,
                value: 1.,
            }];
            let edit = NoteProcessorEdit::Replace {
                processors,
                save_preset: None,
            };
            let target = NoteProcessorTarget::Score;
            ProjectOperation::NoteProcessors(d.note_processor_patch(target, edit))
        }),
        ("edited object", waits, |d| {
            let content = SoundObjectContent::External {
                command_line: String::new(),
                score_text: "i1 0 1 550".into(),
                syntax_type: "Csound".into(),
            };
            let edit = SoundObjectEdit::SetContent { content };
            let target = object(d, "external");
            ProjectOperation::SoundObject(d.sound_object_patch(target, edit))
        }),
        ("embedded pattern steps", waits, |d| {
            let rows = group(d, "patterns");
            let row = &rows.layers[0];
            let edit = PatternGridEdit::SetSteps {
                cells: vec![PatternCell { row: 0, step: 1 }],
                enabled: true,
            };
            ProjectOperation::PatternSourceGrid(d.pattern_source_grid_patch(
                row.key.to_opaque_id(),
                row.objects[0].key.to_opaque_id(),
                edit,
            ))
        }),
        ("pattern steps", waits, |d| {
            let edit = PatternGridEdit::SetSteps {
                cells: vec![PatternCell { row: 0, step: 0 }],
                enabled: true,
            };
            ProjectOperation::PatternGrid(d.pattern_grid_patch(object(d, "pattern"), edit))
        }),
        ("moved note", waits, |d| {
            let edit = PianoRollEdit::MoveNote {
                index: 1,
                start: 10.,
                octave: 8,
                scale_degree: 4,
            };
            ProjectOperation::PianoRoll(d.piano_roll_patch(roll(d), edit))
        }),
        ("embedded roll note", waits, |d| {
            let rows = group(d, "patterns");
            let row = &rows.layers[1];
            let edit = PianoRollEdit::AddNote {
                start: 0.,
                duration: 0.5,
                octave: 8,
                scale_degree: 1,
            };
            ProjectOperation::PatternSourcePianoRoll(d.pattern_source_piano_roll_patch(
                row.key.to_opaque_id(),
                row.objects[0].key.to_opaque_id(),
                edit,
            ))
        }),
        ("added note", waits, |d| {
            let edit = PianoRollEdit::AddNote {
                start: 2.,
                duration: 1.,
                octave: 8,
                scale_degree: 1,
            };
            ProjectOperation::PianoRoll(d.piano_roll_patch(roll(d), edit))
        }),
    ];
    rows.into_iter()
        .map(|(name, (score, clips), make)| (name, score, clips, make))
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Commit,
    Undo,
    Redo,
}

/// Each control reaches the engine on its own channel.
fn controls_work(
    session: &mut ProjectSession,
    player: &mut Player,
    kind: Performance,
    label: &str,
) {
    if matches!(kind, Performance::Scheduled) && !player.has_test_writer() {
        return;
    }
    player.test_written();
    let document = session.document().unwrap();
    let mixed = document.mixer_snapshot().enabled;
    let mut probes = Vec::new();
    // An automated knob takes its value from the curve.
    let automated = document.automation_snapshot().layers;
    if !automated
        .iter()
        .any(|l| l.ids.iter().any(|id| id == "voice-gain"))
    {
        probes.push(("widget", "voice-gain"));
    }
    if mixed {
        probes.push(("level", "source-level"));
    }
    let channels: Vec<_> = probes
        .iter()
        .map(|(_, id)| {
            let (owner, id) = parameter(document, id);
            player.test_channel(&owner, &id).expect("compiled")
        })
        .collect();
    for ((name, _), channel) in probes.into_iter().zip(channels) {
        let document = session.document().unwrap();
        let operation = match name {
            "level" => level(document, -11.),
            _ => gain(document, 0.125),
        };
        submit(session, Edit::Operation(operation, "Probe", None), player);
        let (values, _, _) = player.test_written();
        assert!(
            values.iter().any(|(written, _)| *written == channel),
            "{label}: {name} did not reach {channel}: {values:?}"
        );
    }
    if !mixed {
        return;
    }
    let document = session.document().unwrap();
    let muted = document.mixer_snapshot().channels[0].muted;
    let edit = MixerEdit::SetChannelGates {
        target: channel(document),
        muted: Some(!muted),
        solo: None,
    };
    let operation = mixer(document, edit);
    submit(session, Edit::Operation(operation, "Mute", None), player);
    assert!(player.test_written().1 > 0, "{label}: mute was not sent");
    let document = session.document().unwrap();
    let (row, owner, id) = curve(document);
    let edit = AutomationEdit::MovePoint {
        owner,
        id,
        index: 1,
        time: 4.,
        value: 0.875,
    };
    let operation = automation(document, row, edit);
    submit(session, Edit::Operation(operation, "Curve", None), player);
    assert!(player.test_written().2 > 0, "{label}: curve was not sent");
}

#[test]
fn no_edit_undo_or_redo_stops_a_pass() {
    let directory = tempfile::tempdir().unwrap();
    let path = project(directory.path(), true, false);
    let routed = project(directory.path(), true, true);
    // Freezing is only possible with the Mixer off.
    let unmixed = project(directory.path(), false, false);
    let mut seen = BTreeSet::new();
    let mut failures = Vec::new();
    for (name, score_waits, clips_waits, make) in rows() {
        for kind in [
            Performance::Ordinary,
            Performance::Routed,
            Performance::Scheduled,
            Performance::Clips,
        ] {
            // The routed owner needs the Mixer.
            if name == "freeze" && matches!(kind, Performance::Routed) {
                continue;
            }
            for step in [Step::Commit, Step::Undo, Step::Redo] {
                let label = format!("{name}, {kind:?}, {step:?}");
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let path = match kind {
                        _ if name == "freeze" => &unmixed,
                        Performance::Routed => &routed,
                        _ => &path,
                    };
                    let mut session = ProjectSession::open(path.clone(), true, None, None);
                    let mut player = Player::default();
                    let document = session.document().unwrap();
                    let _performer =
                        player.install_test_performance(kind, document, directory.path());
                    let operation = make(document);
                    let family = family(&operation);
                    let edit = Edit::Operation(operation, "Row", None);
                    let mut notice = submit(&mut session, edit, &mut player);
                    if !matches!(step, Step::Commit) {
                        notice = submit(&mut session, Edit::Undo, &mut player);
                    }
                    if matches!(step, Step::Redo) {
                        notice = submit(&mut session, Edit::Redo, &mut player);
                    }
                    assert!(player.test_sounds(kind), "{label}: the pass stopped");
                    assert!(
                        player.failure().is_none(),
                        "{label}: {:?}",
                        player.failure()
                    );
                    let waits = match kind {
                        Performance::Clips => clips_waits,
                        _ => score_waits,
                    };
                    // Undone back to what was compiled, nothing waits.
                    let waits = waits && !matches!(step, Step::Undo);
                    // A schedule takes a moved note, and says that the change
                    // is not yet confirmed.
                    if name == "moved note" && matches!(kind, Performance::Scheduled) {
                        let sent = notice.as_deref().is_some_and(|n| n.contains("was sent"));
                        assert!(sent || matches!(step, Step::Undo), "{label}: {notice:?}");
                    } else {
                        assert_eq!(notice.is_some(), waits, "{label}: {notice:?}");
                    }
                    // Only an instrument or a channel that the edit took away
                    // has no controls left.
                    if !(name == "disable instrument" && !matches!(step, Step::Undo)) {
                        controls_work(&mut session, &mut player, kind, &label);
                        assert!(player.test_sounds(kind), "{label}: a control stopped it");
                    }
                    family
                }));
                match result {
                    Ok(family) => {
                        seen.insert(family);
                    }
                    Err(error) => {
                        let text = error.downcast_ref::<String>().cloned();
                        let text =
                            text.or_else(|| error.downcast_ref::<&str>().map(|s| s.to_string()));
                        failures.push(format!("{label}: {}", text.unwrap_or_default()));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(seen, (0..FAMILIES).collect());
}

#[test]
fn a_track_mute_through_a_gate_says_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let path = project(directory.path(), true, false);
    // Track headers mute their channels, not their notes.
    let xml = std::fs::read_to_string(&path).unwrap();
    let audio = xml.replace("MuteSoloMode=\"event\"", "MuteSoloMode=\"audio\"");
    assert_ne!(audio, xml);
    std::fs::write(&path, audio).unwrap();
    for kind in [
        Performance::Ordinary,
        Performance::Scheduled,
        Performance::Clips,
    ] {
        let mut session = ProjectSession::open(path.clone(), true, None, None);
        // A Track added in this mode has a channel, and so a gate.
        run(&mut session, |d| {
            let group_type = ScoreGroupType::Track;
            structure(
                d,
                StructureEdit::AddGroup {
                    group_type,
                    index: 2,
                },
            )
        });
        let track = |d: &ProjectDocument| {
            let groups = d.keyed_score_timeline().into_iter();
            let added = { groups }.rfind(|g| g.kind == "tracks").unwrap();
            added.layers[0].key.to_opaque_id()
        };
        run(&mut session, |d| {
            let instrument = TrackInstrumentKind::Generic;
            let edit = LayerEdit::NewInstrument { instrument };
            ProjectOperation::Layer(d.layer_patch(track(d), edit))
        });
        let mut player = Player::default();
        let document = session.document().unwrap();
        let _performer = player.install_test_performance(kind, document, directory.path());
        player.test_written();
        let operation = ProjectOperation::Layer(
            document.layer_patch(track(document), LayerEdit::SetMuted { muted: true }),
        );
        let notice = submit(
            &mut session,
            Edit::Operation(operation, "Mute", None),
            &mut player,
        );
        assert_eq!(notice, None, "{kind:?}");
        assert!(player.test_sounds(kind), "{kind:?}");
    }
}
