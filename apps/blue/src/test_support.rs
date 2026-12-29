//! Shared GPUI test fixtures. Each test owns its window and temporary project.
pub(crate) mod composition;
use crate::{Input, project::ProjectEditor, workbench::Workbench, zoom};
use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, component::Root, px, size,
};

pub(crate) const TRACKER_FREEZE: &str = include_str!("../../../rust/fixtures/tracker-freeze.blue");
pub(crate) const SINE: &str = include_str!("../../../rust/fixtures/sine.blue");
pub(crate) const TARGETS: &str = include_str!("../../../rust/fixtures/targets.blue");
pub(crate) const UNTITLED: &str = include_str!("../samples/Untitled.blue");
pub(crate) const TRACK_MEDIA: &str =
    include_str!("../../../rust/fixtures/scheduled-track-media.blue");

/// Same display names, distinct Track identities and runtime instruments.
pub(crate) fn midi_tracks() -> String {
    SINE.replacen(
        "<score>",
        r#"<score><trackLayerGroup uniqueId="tracks"><tracks>
        <track name="Same" uniqueId="one" heightIndex="2">
            <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                <name>Left</name><instrumentText>outs p5, 0</instrumentText>
            </instrument>
        </track>
        <track name="Same" uniqueId="two" heightIndex="2">
            <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                <name>Right</name><instrumentText>outs 0, p5</instrumentText>
            </instrument>
        </track>
    </tracks></trackLayerGroup>"#,
        1,
    )
}

pub(crate) fn write_track_wave(path: &std::path::Path, left: i16, right: i16) {
    write_constant_wave(path, &[left, right], 1);
}

pub(crate) fn write_mono_track_wave(path: &std::path::Path, value: i16, seconds: u32) {
    write_constant_wave(path, &[value], seconds);
}

fn write_constant_wave(path: &std::path::Path, frame: &[i16], seconds: u32) {
    const RATE: u32 = 48_000;
    let channels = frame.len() as u16;
    let stride = channels * 2;
    let size = seconds * RATE * u32::from(stride);
    let mut bytes = Vec::from(b"RIFF".as_slice());
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(channels.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * u32::from(stride)).to_le_bytes());
    bytes.extend(stride.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    let sample: Vec<_> = frame.iter().flat_map(|value| value.to_le_bytes()).collect();
    for _ in 0..RATE * seconds {
        bytes.extend_from_slice(&sample);
    }
    std::fs::write(path, bytes).unwrap();
}

/// GPUI's simulate_keystrokes sends only key-down. A focused Kit button
/// activates on release, including Enter inside a dialog.
pub(crate) fn press_key(view: &mut VisualTestContext, key: &'static str) {
    let keystroke = gpui_kit::Keystroke::parse(key).unwrap();
    view.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    view.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    view.run_until_parked();
}

pub(crate) fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::configure(cx);
        zoom::install(cx, None);
        // Never depend on the helper or Java of this computer.
        let helper = std::env::temp_dir().join("test-blue-java.jar");
        cx.set_global(crate::script_permission::TestRuntime(Ok(helper)));
        // Never the credential store of this computer.
        let keys = std::rc::Rc::<crate::controls::FakeStore>::default();
        cx.set_global(crate::controls::Keys(keys));
    });
}

pub(crate) fn open(
    cx: &mut TestAppContext,
    input: Input,
) -> (Entity<Workbench>, VisualTestContext) {
    let mut shell = None;
    let handle = cx.open_window(size(px(1100.), px(800.)), |window, cx| {
        let view = cx.new(|cx| Workbench::new(input, window, cx));
        shell = Some(view.clone());
        Root::new(crate::document_content(view, cx), window, cx)
    });
    let view = VisualTestContext::from_window(handle.into(), cx);
    view.run_until_parked();
    (shell.unwrap(), view)
}

/// One audio Machine with a `level` knob beside the sine study.
pub(crate) fn machine_project() -> String {
    let machine = r#"<soundObject type="Machine"><name>Voice</name><outputMode>AUDIO</outputMode>
        <startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
          <instrumentText>kLevel = &lt;level&gt;
aTone poscil 0.3 * kLevel, 440
outs aTone, aTone</instrumentText>
          <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
              <objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.2</value>
            </bsbObject></bsbObject></graphicInterface>
          <parameterList><parameter uniqueId="level" name="level" min="0" max="1" value="0.2" automationEnabled="false">
            <line min="0" max="1" version="2"><linePoint x="0" y="0.2"/><linePoint x="1" y="0.2"/></line>
          </parameter></parameterList>
        </instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText>i&lt;MACHINE_ID&gt; 0 4</noteText><commandLine/></scoreGeneration>
        <comment/></soundObject>"#;
    let mut xml = SINE.to_owned();
    let start = xml
        .find("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap();
    let end = start + xml[start..].find("</soundObject>").unwrap() + "</soundObject>".len();
    xml.replace_range(start..end, machine);
    xml
}

/// Use a stable native parent for fixtures that compare paths across Save,
/// Open and Recents. Windows TEMP may use an 8.3 alias, while Open pins the
/// long parent. Alias tests deliberately use the unmodified temporary path.
pub(crate) fn project_dir() -> tempfile::TempDir {
    let parent = std::env::temp_dir();
    #[cfg(windows)]
    let parent = blue_host::conventional_path(&parent.canonicalize().unwrap());
    tempfile::tempdir_in(parent).unwrap()
}

pub(crate) fn open_score(
    cx: &mut TestAppContext,
    xml: &str,
    editable: bool,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    init(cx);
    open_score_in_app(cx, xml, editable)
}

/// Use after a fixture has already configured the app. Reinitializing Kit
/// notifies its existing theme observer, reloading the stock palette over
/// Blue's colors. It would also replace the fixture's fake credential store.
pub(crate) fn open_score_in_app(
    cx: &mut TestAppContext,
    xml: &str,
    editable: bool,
) -> (tempfile::TempDir, Entity<Workbench>, VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("score.blue");
    std::fs::write(&path, xml).unwrap();
    let (shell, view) = open(cx, Input::from(ProjectEditor::open(path, editable)));
    view.simulate_resize(size(px(1300.), px(920.)));
    view.run_until_parked();
    (dir, shell, view)
}

/// Recreate the two-tab group for docking and group movement tests.
pub(crate) fn open_editor_and_output(view: &mut VisualTestContext) {
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
}

pub(crate) fn stereo_pcm16(wav: &[u8]) -> (u32, Vec<i16>) {
    let (rate, samples) = interleaved_pcm16(wav);
    let mono = samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| {
            assert_eq!(frame[0], frame[1]);
            frame[0]
        })
        .collect();
    (rate, mono)
}

pub(crate) fn interleaved_pcm16(wav: &[u8]) -> (u32, Vec<i16>) {
    interleaved_pcm16_channels(wav, 2)
}

pub(crate) fn interleaved_pcm16_channels(wav: &[u8], channels: u16) -> (u32, Vec<i16>) {
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    let field = |start| u32::from_le_bytes(wav[start..start + 4].try_into().unwrap());
    let mut chunk = 12;
    let mut format = None;
    let data = loop {
        let end = chunk + 8 + field(chunk + 4) as usize;
        match &wav[chunk..chunk + 4] {
            b"fmt " => format = Some(chunk + 8),
            b"data" => break &wav[chunk + 8..end],
            _ => {}
        }
        chunk = end + end % 2;
    };
    let format = format.unwrap();
    assert_eq!(&wav[format..format + 2], &1_u16.to_le_bytes(), "PCM format");
    assert_eq!(
        data.len() % (2 * usize::from(channels)),
        0,
        "incomplete frame"
    );
    assert_eq!(&wav[format + 2..format + 4], &channels.to_le_bytes());
    let rate = field(format + 4);
    assert_eq!(&wav[format + 14..format + 16], &16_u16.to_le_bytes());
    let samples = data
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(i16::from_le_bytes)
        .collect();
    (rate, samples)
}

/// A small executable standing in for a user's external program.
#[cfg(unix)]
pub(crate) fn script(path: &std::path::Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_owned()
}

/// Release operating-system files on an element, as a drag from Finder does.
pub(crate) fn drop_files(
    view: &mut VisualTestContext,
    target: &'static str,
    paths: &[std::path::PathBuf],
) {
    let position = hover_files(view, target, paths);
    view.simulate_event(gpui_kit::FileDropEvent::Submit { position });
    view.run_until_parked();
}

/// Drag files over an element without releasing them.
pub(crate) fn hover_files(
    view: &mut VisualTestContext,
    target: &'static str,
    paths: &[std::path::PathBuf],
) -> gpui_kit::Point<gpui_kit::Pixels> {
    let bounds = view
        .debug_bounds(target)
        .unwrap_or_else(|| panic!("missing {target}"));
    // A Score lane is far wider than its window.
    let mut position = bounds.center();
    position.x = position.x.min(bounds.left() + gpui_kit::px(300.));
    view.simulate_event(gpui_kit::FileDropEvent::Entered {
        position,
        paths: gpui_kit::ExternalPaths(paths.iter().cloned().collect()),
    });
    view.simulate_event(gpui_kit::FileDropEvent::Pending { position });
    view.run_until_parked();
    position
}

/// The control study with its two banks inside undersized titled groups.
pub(crate) fn nested_banks() -> String {
    const STUDY: &str = include_str!("../../../rust/fixtures/bsb-controls.blue");
    const H: &str = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank""#;
    const NEXT: &str = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBValue""#;
    let (head, tail) = STUDY.split_once(H).unwrap();
    let (banks, tail) = tail.split_once(NEXT).unwrap();
    let banks = banks
        .replace("<x>274</x><y>158</y>", "<x>10</x><y>10</y>")
        .replace("<x>479</x><y>12</y>", "<x>175</x><y>10</y>");
    format!(r#"{head}
        <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="outer">
          <x>12</x><y>390</y><width>20</width><height>20</height>
          <groupName>Spectrum</groupName><titleEnabled>true</titleEnabled>
          <font><name>Roboto</name><size>16</size><style>0</style></font>
          <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="inner">
            <x>10</x><y>10</y><width>20</width><height>20</height>
            <groupName>Harmonic distribution and spectral weighting</groupName><titleEnabled>true</titleEnabled>
            <font><name>Missing Blue Font</name><size>16</size><style>3</style></font>
            {H}{banks}
          </bsbObject>
        </bsbObject>
        {NEXT}{tail}"#)
    .replace("&lt;partials_0&gt; &lt;weights_1&gt;", "&lt;partials_0&gt; &lt;partials_1&gt; &lt;weights_0&gt; &lt;weights_1&gt;")
    .replace(r#"<setting name="partials">0.75:0.25</setting>"#, r#"<setting name="partials">0.75:0.25</setting><setting name="weights">0.875:0.125</setting>"#)
    .replace(r#"<setting name="wave">id:sine</setting>"#, r#"<setting name="wave">id:sine</setting><setting name="partials">0.25:0.75</setting><setting name="weights">0.25:0.75</setting>"#)
}

/// Serialize a manual Mixer route before preparing either playback writer.
/// Loading the result must establish fresh document-local control owners.
pub(crate) fn saved_shared_send(xml: &str, tap: blue_data::project::MixerTap) -> String {
    use blue_data::project::{MixerEdit, ProjectDocument, ProjectOperation};
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "routing.blue", "before-save").ok);
    let edit = |doc: &mut ProjectDocument, edit| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
    };
    edit(&mut doc, MixerEdit::AddSubchannel {});
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    edit(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: room.id.clone(),
            level: -6.,
        },
    );
    edit(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap,
            destination: room.id,
        },
    );
    let [source, _, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    let entry = source.pre.into_iter().chain(source.post).next().unwrap();
    edit(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: entry.id,
            amount: 0.375,
        },
    );
    doc.project().unwrap().checked_save_xml().unwrap()
}

/// Pair a saved Post writer with a Pre writer on the same Subchannel.
/// The source fader distinguishes tap order in the captured audio.
pub(crate) fn add_automated_pre_send(doc: &mut blue_data::project::ProjectDocument) {
    use blue_data::project::{AutomationEdit, MixerEdit, MixerTap, ProjectOperation};
    let [source, room, _] = doc.mixer_snapshot().channels.try_into().unwrap();
    for edit in [
        MixerEdit::SetChannelLevel {
            target: source.id.clone(),
            level: -3.,
        },
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Pre,
            destination: room.id,
        },
    ] {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
    }
    let pre = &doc.mixer_snapshot().channels[0].pre[0];
    let owner = pre.id.clone();
    let id = pre.send.as_ref().unwrap().parameter_id.clone();
    let amount = MixerEdit::SetSendAmount {
        target: owner.clone(),
        amount: 0.625,
    };
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(amount)))
        .unwrap()
        .unwrap();
    let layer = doc
        .automation_snapshot()
        .layers
        .into_iter()
        .find(|l| !l.track)
        .unwrap()
        .id;
    for edit in [
        AutomationEdit::Assign {
            owner: owner.clone(),
            id: id.clone(),
            enable: true,
        },
        AutomationEdit::MovePoint {
            owner,
            id,
            index: 0,
            time: 0.,
            value: 0.25,
        },
    ] {
        doc.submit(ProjectOperation::Automation(
            doc.automation_patch(layer.clone(), edit),
        ))
        .unwrap()
        .unwrap();
    }
}

/// One saved Post Send through a stereo delay, optionally using a
/// behaviorally equivalent definition outside the retained template.
pub(crate) fn saved_shared_delay(voices: &str, routed: bool) -> String {
    use blue_data::project::{EffectEdit, MixerEdit, MixerTap, ProjectDocument, ProjectOperation};
    const DELAY: &str = "aout1 delay ain1 * 0.125, 0.013\naout2 delay ain2 * -0.25, 0.019";

    let xml = saved_shared_send(voices, MixerTap::Post);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "delay.blue", "delay").ok);
    let patch = doc.mixer_patch(MixerEdit::AddEffect {
        channel: doc.mixer_snapshot().channels[1].id.clone(),
        tap: MixerTap::Pre,
        edits: vec![EffectEdit::Definition {
            name: "Stereo delay".into(),
            inputs: 2,
            outputs: 2,
            modern: true,
            // Reversing two independent statements preserves the sound
            // but falls outside the exact retained-processor template.
            code: if routed {
                DELAY.into()
            } else {
                DELAY.lines().rev().collect::<Vec<_>>().join("\n")
            },
            comments: String::new(),
        }],
    });
    doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    doc.project().unwrap().checked_save_xml().unwrap()
}
