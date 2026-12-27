//! Which Machine edits a running pass can take as replacement instruments.
use blue_data::project::{
    BsbEdit, BsbWidgetType, EnginePlan, LiveEdit, MachineEdit, MachineOutput, MachineTextChange,
    MachineTextField, MixerEdit, ObjectPropertiesKind, ProjectChange, ProjectCodeField,
    ProjectDocument, ProjectOpcodeEdit, ProjectOperation, SelectionEdit, SelectionMove,
    SoundObjectEdit,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn udo(name: &str, value: &str) -> String {
    format!(
        "<udo><opcodeName>{name}</opcodeName><outTypes>a</outTypes><inTypes>0</inTypes>\
         <codeBody>aout = a({value})\nxout aout</codeBody><comments/></udo>"
    )
}

fn machine(output: &str, start: f64, body: &str, udos: &str) -> String {
    format!(
        r#"<soundObject type="Machine"><outputMode>{output}</outputMode>
        <startTime>{start}</startTime><subjectiveDuration>2</subjectiveDuration>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
          <instrumentText>{body}</instrumentText>
          <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
              <objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
            </bsbObject></bsbObject></graphicInterface>
          <parameterList><parameter uniqueId="level" name="level" min="0" max="1" value="0.25" automationEnabled="false">
            <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="0"/></line>
          </parameter></parameterList>
          <opcodeList>{udos}</opcodeList>
        </instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText>i&lt;MACHINE_ID&gt; 0 2 7 8</noteText><commandLine/></scoreGeneration>
        <comment/></soundObject>"#
    )
}

const BODY: &str = "setksmps 16\nkGain = &lt;level&gt;\naTone oscili kGain, 440\nouts aTone, aTone";

fn load(voices: &str) -> ProjectDocument {
    let xml = SINE.replace("</soundLayer>", &format!("{voices}</soundLayer>"));
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "apply.blue", "apply");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn one() -> (ProjectDocument, String, EnginePlan) {
    let doc = load(&machine("AUDIO", 0., BODY, ""));
    let target = targets(&doc).remove(0);
    let plan = plan(&doc);
    (doc, target, plan)
}

fn targets(doc: &ProjectDocument) -> Vec<String> {
    doc.object_properties_targets()
        .into_iter()
        .filter(|t| t.kind == ObjectPropertiesKind::Machine)
        .map(|t| t.id)
        .collect()
}

fn plan(doc: &ProjectDocument) -> EnginePlan {
    doc.to_realtime_engine_plan().unwrap()
}

fn submit(doc: &mut ProjectDocument, operation: ProjectOperation) -> ProjectChange {
    doc.submit(operation).unwrap().unwrap()
}

fn edit(doc: &mut ProjectDocument, target: &str, edit: MachineEdit) -> ProjectChange {
    let patch = doc.sound_object_patch(target.into(), SoundObjectEdit::Machine { edit });
    submit(doc, ProjectOperation::SoundObject(patch))
}

fn text(
    doc: &mut ProjectDocument,
    target: &str,
    field: MachineTextField,
    value: &str,
) -> ProjectChange {
    let value = value.replace("&lt;", "<").replace("&gt;", ">");
    edit(doc, target, MachineEdit::SetText { field, value })
}

fn body(doc: &mut ProjectDocument, target: &str, value: &str) -> ProjectChange {
    text(doc, target, MachineTextField::InstrumentText, value)
}

#[test]
fn changed_code_replaces_the_machine_under_its_numbers_and_undo_asks_again() {
    let (mut doc, target, given) = one();
    let csd = doc.to_realtime_playback_csd().unwrap().csd_text;
    assert_eq!(given.playback.csd_text, csd);
    assert!(given.engine_helper().is_some() && !csd.contains("BlueEngineApply"));
    assert!(given.has_machine(&target));
    assert_eq!(given.machine_pending(&doc, &target), Some(false));
    assert!(
        given
            .machine_replacement(&plan(&doc), &target, 1)
            .unwrap()
            .is_none()
    );

    let change = body(&mut doc, &target, &BODY.replace("440", "880"));
    assert_eq!(given.machine_pending(&doc, &target), Some(true));
    assert_eq!(given.pending_machines(&doc), std::slice::from_ref(&target));
    let disk = doc.to_disk_csd().unwrap();
    let candidate = plan(&doc);
    let replacement = given
        .machine_replacement(&candidate, &target, 1)
        .unwrap()
        .unwrap();
    assert_eq!(doc.to_disk_csd().unwrap(), disk);
    let id = replacement.instruments().next().unwrap().to_owned();
    assert!(csd.contains(&format!("\tinstr {id}\t;Private\n")));
    assert_eq!(replacement.probes, 1);
    assert!(
        replacement
            .commit
            .starts_with(&format!("\tinstr {id}\t;Private\n"))
    );
    assert!(replacement.commit.contains("aTone oscili kGain, 880"));
    assert!(!replacement.commit.contains("turnoff"));
    // Instance settings stay first, and the probe takes the note's fields.
    assert!(
        replacement.probe.contains(
            "instr BlueApplyProbe1_0\nsetksmps 16\nturnoff\nkgoto blueApplyProbeEnd1_0\n"
        ),
        "{}",
        replacement.probe
    );
    // `turnoff` alone would still perform a probe that has release time.
    assert!(
        replacement.probe.contains(
            "blueApplyProbeEnd1_0:\ngkBlueApplyReady init i(gkBlueApplyReady) + 1\nendin"
        ),
        "{}",
        replacement.probe
    );
    assert!(
        replacement.probe.contains("i \"BlueApplyProbe1_0\" 0 2\n"),
        "{}",
        replacement.probe
    );
    let adopted = given.with_machine(&replacement);
    assert_eq!(adopted.machine_pending(&doc, &target), Some(false));
    assert!(adopted.playback.csd_text.contains("oscili kGain, 880"));
    assert!(!adopted.playback.csd_text.contains("oscili kGain, 440"));
    assert_eq!(adopted.machine_channels(), given.machine_channels());
    assert_eq!(adopted.controls, given.controls);

    doc.replay(&change.inverse).unwrap();
    assert_eq!(adopted.machine_pending(&doc, &target), Some(true));
    let back = adopted
        .machine_replacement(&plan(&doc), &target, 2)
        .unwrap()
        .unwrap();
    assert!(back.commit.contains("oscili kGain, 440"));
}

#[test]
fn performed_values_are_not_code_changes() {
    let (mut doc, target, given) = one();
    let change = edit(
        &mut doc,
        &target,
        MachineEdit::SetParameterValue {
            parameter: "level".into(),
            value: 0.75,
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    assert_eq!(given.machine_pending(&doc, &target), Some(false));
    assert!(
        given
            .machine_replacement(&plan(&doc), &target, 1)
            .unwrap()
            .is_none()
    );
    // A later code change still compiles against the turned knob.
    body(&mut doc, &target, &BODY.replace("440", "880"));
    assert!(
        given
            .machine_replacement(&plan(&doc), &target, 2)
            .unwrap()
            .is_some()
    );
}

#[test]
fn edits_that_need_another_start_are_refused_with_the_reason() {
    let refused = |change: &dyn Fn(&mut ProjectDocument, &str), expected: &str| {
        let (mut doc, target, given) = one();
        change(&mut doc, &target);
        let error = given
            .machine_replacement(&plan(&doc), &target, 1)
            .map(|r| r.map(|r| r.commit))
            .unwrap_err();
        assert!(error.contains(expected), "{expected}: {error}");
    };
    refused(
        &|doc, target| {
            let patch = doc.sound_object_patch(
                target.into(),
                SoundObjectEdit::Machine {
                    edit: MachineEdit::SetInterfaceEditEnabled { enabled: true },
                },
            );
            doc.submit(ProjectOperation::SoundObject(patch)).unwrap();
            edit(
                doc,
                target,
                MachineEdit::Bsb {
                    edit: Box::new(BsbEdit::AddWidget {
                        parent: None,
                        widget: "added".into(),
                        kind: BsbWidgetType::Knob,
                        x: 0,
                        y: 0,
                    }),
                    phase: None,
                },
            );
        },
        "A control was added, removed or renamed.",
    );
    // Always-on code in a private Machine already stops Play from compiling.
    refused(
        &|doc, target| {
            text(doc, target, MachineTextField::GlobalOrc, "giNew = 1");
        },
        "always-on or global code",
    );
    for field in [ProjectCodeField::GlobalOrchestra, ProjectCodeField::Tables] {
        refused(
            &|doc, _| {
                let patch = doc.project_code_patch(field, "f99 0 8 10 1".into());
                submit(doc, ProjectOperation::ProjectCode(patch));
            },
            "Project global code or tables",
        );
    }
    refused(
        &|doc, target| {
            let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
            submit(doc, ProjectOperation::Mixer(patch));
            body(doc, target, &BODY.replace("440", "880"));
        },
        "Mixer channels changed.",
    );
    refused(
        &|doc, target| {
            let sound = doc.machine_sound(target).unwrap();
            edit(
                doc,
                target,
                MachineEdit::SetConfiguration {
                    output: MachineOutput::Both,
                    score_mode: sound.score_mode,
                    language: sound.language,
                    edit_enabled: sound.edit_enabled,
                },
            );
        },
        "output mode",
    );
    refused(
        &|doc, target| {
            body(doc, target, "Sresult system_i 1, \"true\"\nouts a(0), a(0)");
        },
        "system_i, which can't be tried safely",
    );
}

#[test]
fn the_probe_takes_the_fields_of_a_note_the_pass_plays() {
    let doc = load(&machine("BOTH", 0., BODY, ""));
    let target = targets(&doc).remove(0);
    let given = plan(&doc);
    let mut changed = doc;
    body(&mut changed, &target, &BODY.replace("440", "880"));
    let replacement = given
        .machine_replacement(&plan(&changed), &target, 1)
        .unwrap()
        .unwrap();
    let line = replacement
        .probe
        .lines()
        .find(|line| line.starts_with("i \"BlueApplyProbe1_0\" 0 "))
        .unwrap();
    assert!(line.ends_with("7\t8"), "{line}");
}

#[test]
fn a_score_change_that_renumbers_the_machine_is_refused() {
    let both = |start| machine("AUDIO", start, BODY, "");
    let mut doc = load(&(both(1.) + &both(2.)));
    let keys = targets(&doc);
    let given = plan(&doc);
    // The second Machine now sounds first and takes the first number.
    let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    let patch = doc.selection_patch(SelectionEdit::Move {
        moves: vec![SelectionMove {
            target: keys[1].clone(),
            layer,
        }],
        delta: -2.,
    });
    submit(&mut doc, ProjectOperation::Selection(patch));
    let error = given
        .machine_replacement(&plan(&doc), &keys[0], 1)
        .map(|r| r.map(|r| r.commit))
        .unwrap_err();
    assert!(error.contains("renumbered"), "{error}");
}

#[test]
fn a_changed_udo_takes_a_new_name_and_leaves_its_other_callers_alone() {
    let body_text = "aTone ToneSource\nouts aTone, aTone";
    let shared = udo("ToneSource", "0.25");
    let mut doc = load(
        &(machine("AUDIO", 0., body_text, &shared) + &machine("AUDIO", 2., body_text, &shared)),
    );
    let keys = targets(&doc);
    let given = plan(&doc);
    let opcode = doc.machine_sound(&keys[0]).unwrap().opcodes.remove(0);
    edit(
        &mut doc,
        &keys[0],
        MachineEdit::Opcode {
            edit: ProjectOpcodeEdit::Edit {
                id: opcode.id,
                name: None,
                inputs: None,
                out_types: None,
                code: Some("aout = a(0.5)\nxout aout".into()),
                comments: None,
            },
        },
    );
    assert_eq!(given.pending_machines(&doc), [keys[0].clone()]);
    let replacement = given
        .machine_replacement(&plan(&doc), &keys[0], 3)
        .unwrap()
        .unwrap();
    // The other Machine still calls the definition of that name.
    assert!(
        replacement.probe.contains("opcode ToneSource"),
        "{}",
        replacement.probe
    );
    assert!(
        !replacement.probe.contains("opcode ToneSource,"),
        "{}",
        replacement.probe
    );
    assert!(replacement.probe.contains("a(0.5)"));
    assert_eq!(replacement.commit.matches("ToneSource").count(), 1);
    let renamed = replacement
        .commit
        .split_whitespace()
        .find(|word| word.contains("_bla3"))
        .unwrap()
        .to_owned();
    assert!(replacement.probe.contains(&format!("opcode {renamed},")));
    let adopted = given.with_machine(&replacement);
    assert!(
        adopted
            .playback
            .csd_text
            .contains(&format!("opcode {renamed},"))
    );
    assert_eq!(adopted.machine_pending(&doc, &keys[0]), Some(false));
    // Applied again, the engine already holds that definition.
    body(
        &mut doc,
        &keys[0],
        "aTone ToneSource\naTone = aTone * 2\nouts aTone, aTone",
    );
    let again = adopted
        .machine_replacement(&plan(&doc), &keys[0], 4)
        .unwrap()
        .unwrap();
    assert!(!again.probe.contains("opcode "), "{}", again.probe);
    assert!(again.commit.contains(&renamed), "{}", again.commit);
}

#[test]
fn a_score_only_machine_takes_no_replacement() {
    let score_only =
        machine("SCORE", 0., BODY, "").replace("i&lt;MACHINE_ID&gt; 0 2 7 8", "i1 0 2");
    let doc = load(&score_only);
    let target = targets(&doc).remove(0);
    let plan = plan(&doc);
    assert!(!plan.has_machine(&target));
    assert!(plan.engine_helper().is_none());
}

/// Offer `body` to a pass of a Machine in a project with these UDOs.
fn offer(udos: &str, body_text: &str) -> Result<(), String> {
    let project = SINE.replace(
        "</blueData>",
        &format!("<opcodeList>{udos}</opcodeList></blueData>"),
    );
    let xml = project.replace(
        "</soundLayer>",
        &format!("{}</soundLayer>", machine("AUDIO", 0., BODY, "")),
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "offer.blue", "offer").ok);
    let target = targets(&doc).remove(0);
    let given = plan(&doc);
    body(&mut doc, &target, body_text);
    given
        .machine_replacement(&plan(&doc), &target, 1)
        .map(|replacement| assert!(replacement.is_some(), "{body_text}"))
}

#[test]
fn a_replacement_holds_nothing_but_its_own_instruments() {
    for code in [
        "endin\ninstr 1\nouts a(0), a(0)",
        "opcode Mine, 0, 0\nendop",
        "a1 = a(0) \\\n endin",
        "kx = 1 \\\nendin",
        "$SMUGGLED",
        "Sa = \"$SMUGGLED\"",
        "#include \"other.orc\"",
        "  #define X #endin#",
        "#ifdef X\n#end",
    ] {
        let error = offer("", code).unwrap_err();
        assert!(!error.is_empty(), "{code}");
    }
    for code in [
        "; endin\naOut = a(0)",
        "// instr 2\naOut = a(0)",
        "/* opcode\nendop */\naOut = a(0)",
        "Sa = \"endin\"",
        "Sa = {{\n#include x\nendin\n}}",
        "INSTR_count = 1\nkendin = 2",
    ] {
        assert_eq!(offer("", code), Ok(()), "{code}");
    }
}

#[test]
fn a_trial_start_never_runs_what_acts_outside_the_instrument() {
    for opcode in [
        "fout",
        "fouti",
        "foutk",
        "fiopen",
        "dumpk2",
        "fprints",
        "fprintks",
        "ftsave",
        "setscorepos",
        "rewindscore",
        "compileorc",
        "evalstr",
        "schedule",
        "event_i",
        "scoreline_i",
        "turnoff2_i",
        "mute",
        "maxalloc",
        "alwayson",
        "massign",
        "remove",
        "exitnow",
        "subinstr",
    ] {
        let error = offer("", &format!("{opcode} 1")).unwrap_err();
        assert!(error.contains(opcode), "{error}");
    }
    // A project UDO the pass already holds runs in the trial as well, also
    // when another UDO is what calls it.
    let udo = |name: &str, body: &str| {
        format!(
            "<udo><opcodeName>{name}</opcodeName><outTypes>0</outTypes><inTypes>0</inTypes>\
             <codeBody>{body}</codeBody><comments/></udo>"
        )
    };
    let udos = udo("Log", "fprints \"log.txt\", \"x\"") + &udo("Outer", "Log");
    for call in ["Log", "Outer"] {
        let error = offer(&udos, call).unwrap_err();
        assert!(error.contains("fprints"), "{error}");
    }
    let error = offer("", "ihold").unwrap_err();
    assert!(error.contains("holds"), "{error}");
}

#[test]
fn held_or_turned_off_notes_in_the_score_are_refused() {
    let offer = |score: &str| {
        let project = SINE.replace(
            "</blueData>",
            &format!("<globalOrcSco><globalSco>{score}</globalSco></globalOrcSco></blueData>"),
        );
        let xml = project.replace(
            "</soundLayer>",
            &format!("{}</soundLayer>", machine("AUDIO", 0., BODY, "")),
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "held.blue", "held").ok);
        let target = targets(&doc).remove(0);
        let given = plan(&doc);
        assert!(
            given
                .playback
                .csd_text
                .contains(score.lines().next().unwrap())
        );
        body(&mut doc, &target, &BODY.replace("440", "880"));
        let candidate = plan(&doc);
        let replacement = given.machine_replacement(&candidate, &target, 1);
        replacement.map(|r| {
            r.unwrap()
                .instruments()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
    };
    // The number the pass gives the Machine.
    let id = offer("i99 0 1").unwrap().remove(0);
    assert_eq!(id, "2");
    for score in [
        "i2 0 -1",
        "i-2 3 0",
        "i -2 3 0",
        "  i2.5 0 -1",
        "i -2.5 1 0",
        "i 2 0 .",
        "i . 0 1",
        "i [1+1] 0 1",
        "i 2 0 [0-1]",
        "i \"2\" 0 1",
        "i 2 0 z",
    ] {
        let error = offer(score).unwrap_err();
        assert!(error.contains("holds or turns off"), "{score}: {error}");
    }
    for score in [
        "i99 0 -1",
        "i-99 1 0",
        "i \"Other\" 0 -1",
        "i -\"Other\" 1 0",
        "i2 0 1 ; i-2 0 0",
        "i99 0 1 // i-2 0 0",
        "i2 [0+1] 1",
        "i2 0",
    ] {
        assert!(offer(score).is_ok(), "{score}: {:?}", offer(score));
    }
}

#[test]
fn the_event_escapes_paths_and_waits_two_control_blocks() {
    for (ksmps, delay) in [("64", "0.02"), ("4096", "0.18575963718820862")] {
        let project = SINE.replace("<ksmps>64</ksmps>", &format!("<ksmps>{ksmps}</ksmps>"));
        let xml = project.replace(
            "</soundLayer>",
            &format!("{}</soundLayer>", machine("AUDIO", 0., BODY, "")),
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "event.blue", "event").ok);
        let target = targets(&doc).remove(0);
        let given = plan(&doc);
        body(&mut doc, &target, &BODY.replace("440", "880"));
        let replacement = given
            .machine_replacement(&plan(&doc), &target, 7)
            .unwrap()
            .unwrap();
        assert_eq!(
            replacement.event(r#"/tmp/a b\c"d/7.probe"#, "/tmp/7.orc"),
            format!(
                "i \"BlueEngineApply\" 0 0.1 \"/tmp/a b\\\\c\\\"d/7.probe\" \"/tmp/7.orc\" 1 7 {delay}\n"
            )
        );
    }
}

/// Offer `new` to a pass of a Machine that has `old`, in a project with this
/// global orchestra and these UDOs.
fn change(global: &str, udos: &str, old: &str, new: &str) -> Result<(), String> {
    let project = SINE.replace(
        "</blueData>",
        &format!(
            "<globalOrcSco><globalOrc>{global}</globalOrc></globalOrcSco>\
             <opcodeList>{udos}</opcodeList></blueData>"
        ),
    );
    let xml = project.replace(
        "</soundLayer>",
        &format!("{}</soundLayer>", machine("AUDIO", 0., old, "")),
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "change.blue", "change").ok);
    let target = targets(&doc).remove(0);
    let given = plan(&doc);
    body(&mut doc, &target, new);
    given
        .machine_replacement(&plan(&doc), &target, 1)
        .map(|replacement| assert!(replacement.is_some(), "{new}"))
}

#[test]
fn other_global_variables_need_another_start() {
    let udo = "<udo><opcodeName>Read</opcodeName><outTypes>0</outTypes><inTypes>0</inTypes>\
               <codeBody>kx = gkFromUdo</codeBody><comments/></udo>";
    let writes = "gkShared = 0.5\nouts a(0), a(0)";
    for (udos, old, new) in [
        ("", BODY, "kx = gkNew\nouts a(0), a(0)"),
        ("", BODY, "gkNew init 1\nouts a(0), a(0)"),
        ("", BODY, "gaNew[] init 2\nouts a(0), a(0)"),
        ("", BODY, "shared@global:k init 1\nouts a(0), a(0)"),
        // A later instrument may be what still reads it.
        ("", writes, "outs a(0), a(0)"),
        (udo, BODY, "Read\nouts a(0), a(0)"),
    ] {
        let error = change("", udos, old, new).unwrap_err();
        assert!(error.contains("global variables"), "{new}: {error}");
    }
    for (global, old, new) in [
        // The same names, however they are used.
        ("", writes, "kx = gkShared\nouts a(0), a(0)"),
        // Project global code defines these before any instrument.
        ("gkProject init 1", BODY, "kx = gkProject\nouts a(0), a(0)"),
        ("gkProject init 1", "kx = gkProject\nouts a(0), a(0)", BODY),
        // Opcodes and comments, not variables.
        (
            "",
            BODY,
            "; gkNew\na1 gain a(0), 1\nkx gauss 1\nouts a1, a1",
        ),
    ] {
        assert_eq!(change(global, "", old, new), Ok(()), "{new}");
    }
}

#[test]
fn csound_constants_are_the_only_macros_sent() {
    for code in [
        "ix = $M_PI\nouts a(0), a(0)",
        "ix = $M_PI. + $M_SQRT1_2 + $M_1_PI\nSa = \"$M_E\"\nouts a(0), a(0)",
        "; $FOO\n// $BAR\n/* $BAZ */\nouts a(0), a(0)",
    ] {
        assert_eq!(change("", "", BODY, code), Ok(()), "{code}");
    }
    for (global, code) in [
        ("", "ix = $M_PIE"),
        ("", "Sa = \"$FOO\""),
        ("#define M_PI #3#", "ix = $M_PI"),
        ("# undef M_PI", "ix = $M_PI."),
        ("#include \"other.orc\"", "ix = $M_PI"),
    ] {
        let error = change(global, "", BODY, &format!("{code}\nouts a(0), a(0)")).unwrap_err();
        assert!(error.contains("macro"), "{code}: {error}");
    }
}

/// Events and turnoffs at control rate do not run in a trial.
#[test]
fn a_monophonic_instrument_can_be_replaced() {
    let mono = |pitch: u32| {
        format!(
            "kNew init 1\nif kNew == 1 then\nturnoff2 p1, 2, 1\nkNew = 0\nendif\n\
             aTone oscili 0.2, {pitch}\nouts aTone, aTone"
        )
    };
    assert_eq!(change("", "", &mono(440), &mono(880)), Ok(()));
    for opcode in [
        "turnoff2 p1, 2, 1",
        "turnoff3 p1",
        "event \"i\", 1, 0, 1",
        "scoreline {{i1 0 1}}, 1",
        "schedkwhen 1, 0, 0, 1, 0, 1",
    ] {
        assert_eq!(change("", "", BODY, opcode), Ok(()), "{opcode}");
    }
}

#[test]
fn a_pass_can_go_back_to_the_code_it_had() {
    let (mut doc, target, given) = one();
    body(&mut doc, &target, &BODY.replace("440", "880"));
    let replacement = given
        .machine_replacement(&plan(&doc), &target, 1)
        .unwrap()
        .unwrap();
    assert!(given.takes(&replacement));
    let adopted = given.with_machine(&replacement);
    // Built against code the pass no longer has, or has not had.
    assert!(!adopted.takes(&replacement));
    let back = adopted.with_code_of(&given);
    assert_eq!(back.playback.csd_text, given.playback.csd_text);
    assert_eq!(back.machine_pending(&doc, &target), Some(true));
    assert!(back.takes(&replacement));
}

/// Csound 7.1 names, the older spellings it still accepts, typed suffixes and
/// call syntax all run the same opcode.
#[test]
fn every_spelling_of_an_acting_opcode_is_refused() {
    let names = "systemi system_i eventi event_i scorelinei scoreline_i turnoff2i turnoff2_i \
                 midiouti midiout_i oscinit OSCinit oscinitm OSCinitM serialbegin serialBegin \
                 serialwritei serialWrite_i arduinostart arduinoStart create createinstr \
                 getinstance delete count push exitnowk mrtmsg vco2init writescratch \
                 unscheduleall connect play";
    for name in names.split_whitespace() {
        for code in [
            format!("{name} 1"),
            format!("i1 {name} 1"),
            format!("i1 = {name}:i(1, \"x\")"),
            format!("{name}(1)"),
        ] {
            let error = change("", "", BODY, &format!("{code}\nouts a(0), a(0)")).unwrap_err();
            assert!(error.contains(name), "{code}: {error}");
        }
    }
    // Csound matches case exactly, so these are other names.
    assert_eq!(
        change("", "", BODY, "Systemi = 1\nOscInit = 1\nouts a(0), a(0)"),
        Ok(())
    );
}

#[test]
fn a_udo_spelled_like_a_global_can_be_edited_and_added() {
    let body_text = "aTone gate1\nouts aTone, aTone";
    let udos = udo("gate1", "0.25") + &udo("gainStage", "0.5");
    let mut doc = load(&machine("AUDIO", 0., body_text, &udos));
    let target = targets(&doc).remove(0);
    let given = plan(&doc);
    let opcode = doc.machine_sound(&target).unwrap().opcodes.remove(0);
    edit(
        &mut doc,
        &target,
        MachineEdit::Opcode {
            edit: ProjectOpcodeEdit::Edit {
                id: opcode.id,
                name: None,
                inputs: None,
                out_types: None,
                code: Some("aout = a(0.75)\nxout aout".into()),
                comments: None,
            },
        },
    );
    let edited = given
        .machine_replacement(&plan(&doc), &target, 1)
        .unwrap()
        .unwrap();
    let adopted = given.with_machine(&edited);
    body(
        &mut doc,
        &target,
        "aTone gate1\naMore gainStage\nouts aTone, aMore",
    );
    assert!(
        adopted
            .machine_replacement(&plan(&doc), &target, 2)
            .unwrap()
            .is_some()
    );
}

#[test]
fn machine_audio_source_compares_local_instrument_fields_without_mutation() {
    use MachineTextField::*;
    let (mut doc, target, given) = one();
    let original = doc.machine_audio_source(&target, &[]).unwrap();
    let revision = doc.revision();
    let xml = doc.project().unwrap().save_xml();
    assert!(original.matches(&given));
    for field in [
        InstrumentText,
        AlwaysOn,
        GlobalOrc,
        GlobalSco,
        Comment,
        CommandLine,
        Code,
        NoteText,
    ] {
        let value = "invalid, still editing".to_string();
        let visible = doc
            .machine_audio_source(&target, &[MachineTextChange { field, value }])
            .unwrap();
        assert_eq!(
            visible.matches(&given),
            matches!(field, Comment | CommandLine | Code | NoteText)
        );
    }
    assert!(doc.machine_audio_source("absent", &[]).is_none());
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    let initial = doc.machine_sound(&target).unwrap().instrument_text;
    body(&mut doc, &target, &BODY.replace("440", "660"));
    assert!(
        !doc.machine_audio_source(&target, &[])
            .unwrap()
            .matches(&given)
    );
    let restored = doc
        .machine_audio_source(
            &target,
            &[MachineTextChange {
                field: InstrumentText,
                value: initial,
            }],
        )
        .unwrap();
    assert!(restored == original);
    assert!(!restored.matches(&plan(&doc)));
}

#[test]
fn authored_control_tokens_do_not_alias_literal_channel_names() {
    let mut doc = load(&(machine("AUDIO", 0., BODY, "") + &machine("AUDIO", 2., BODY, "")));
    let second = targets(&doc).remove(1);
    let sounding = plan(&doc);
    let literal = BODY.replace("&lt;level&gt;", "gk_blue_auto0");
    let draft = doc
        .machine_audio_source(
            &second,
            &[MachineTextChange {
                field: MachineTextField::InstrumentText,
                value: literal.clone(),
            }],
        )
        .unwrap();
    assert!(!draft.matches(&sounding));
    body(&mut doc, &second, &literal);
    assert_eq!(sounding.machine_pending(&doc, &second), Some(true));
    assert!(
        sounding
            .machine_replacement(&plan(&doc), &second, 1)
            .unwrap()
            .is_some()
    );
}

#[test]
fn installed_mixer_controls_follow_applied_machine_code_without_readmitting_old_startup() {
    let voice = machine("AUDIO", 0., BODY, "");
    let xml = include_str!("../../../fixtures/live-terminal-return.blue")
        .replace("</soundLayer>", &format!("{voice}</soundLayer>"));
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "apply.blue", "apply");
    assert!(report.ok, "{:?}", report.diagnostics);
    let target = targets(&doc).remove(0);
    let given = plan(&doc);
    let fixed = doc.prepare_live_mixer_startup(&given).unwrap();
    let routed = doc.prepare_live_mixer_routing(&given).unwrap();
    routed.live_state(&given, &doc).unwrap();

    body(&mut doc, &target, &BODY.replace("440", "880"));
    let next = plan(&doc);
    let replacement = given
        .machine_replacement(&next, &target, 1)
        .unwrap()
        .unwrap();
    let applied = given.with_machine(&replacement);
    assert_ne!(given.playback.csd_text, applied.playback.csd_text);
    assert!(!fixed.matches_plan(&applied));
    assert!(!routed.matches_plan(&applied));
    assert!(routed.installed_controls(&next, &doc).is_err());
    routed.installed_controls(&applied, &doc).unwrap();
    routed.live_state(&applied, &doc).unwrap();

    body(&mut doc, &target, &BODY.replace("440", "660"));
    let second = applied
        .machine_replacement(&plan(&doc), &target, 2)
        .unwrap()
        .unwrap();
    let updated = applied.with_machine(&second);
    routed.installed_controls(&updated, &doc).unwrap();
    let reverted = updated.with_code_of(&applied);
    routed.installed_controls(&reverted, &doc).unwrap();
    assert!(!routed.matches_plan(&reverted));
    let original = reverted.with_code_of(&given);
    assert!(fixed.matches_plan(&original));
    assert!(routed.matches_plan(&original));

    let mut changed = applied.clone();
    changed.playback.csd_text.push(' ');
    assert!(routed.installed_controls(&changed, &doc).is_err());
    assert!(
        routed
            .installed_controls(&changed.with_machine(&second), &doc)
            .is_err()
    );
    let mut altered_startup = routed.clone();
    altered_startup.csd_text.push(' ');
    assert!(altered_startup.installed_controls(&applied, &doc).is_err());
}
