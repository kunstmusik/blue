//! Every Mixer edit has a live class, so none of them can end a running pass.
use blue_data::project::{
    LiveEdit, MixerEdit, MixerEntryTransfer, MixerPanControl, MixerPanMode, MixerTap,
    ProjectDocument, ProjectOperation,
};
use std::collections::BTreeSet;

/// One number for each variant. A new variant must be added here and below.
fn variant(edit: &MixerEdit) -> usize {
    use MixerEdit::*;
    match edit {
        AddSubchannel {} => 0,
        RenameSubchannel { .. } => 1,
        RemoveSubchannel { .. } => 2,
        SetOutput { .. } => 3,
        SetEnabled { .. } => 4,
        SetMetersEnabled { .. } => 5,
        SetMeterProfile { .. } => 6,
        SetExtraRenderTime { .. } => 7,
        RenameGroup { .. } => 8,
        SetChannelGates { .. } => 9,
        SetChannelLevel { .. } => 10,
        SetPanningEnabled { .. } => 11,
        SetPanLaw { .. } => 12,
        SetPanBoost { .. } => 13,
        SetPanMode { .. } => 14,
        SetPanValue { .. } => 15,
        SetEntryEnabled { .. } => 16,
        MoveEntry { .. } => 17,
        RemoveEntry { .. } => 18,
        EditEffect { .. } => 19,
        AddEffect { .. } => 20,
        DuplicateEffect { .. } => 21,
        PasteEffect { .. } => 22,
        AddSend { .. } => 23,
        MoveSend { .. } => 24,
        SetSendDestination { .. } => 25,
        SetSendAmount { .. } => 26,
        DuplicateSend { .. } => 27,
        PasteSend { .. } => 28,
        MoveEntryTo { .. } => 29,
        PasteChainEntries { .. } => 30,
        PasteEffectBefore { .. } => 31,
    }
}
const VARIANTS: usize = 32;

const EFFECT: &str = "<effect><name>Insert</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts><code>aout1 = ain1\naout2 = ain2</code></effect>";

fn project() -> ProjectDocument {
    let chain = format!(
        r#"<effectsChain bin="pre"/><effectsChain bin="post">{EFFECT}<send><sendChannel>Room</sendChannel><level>0.5</level><enabled>true</enabled></send></effectsChain>"#
    );
    let xml = format!(
        r#"<blueData version="2.10.1"><projectProperties><sampleRate>44100</sampleRate><ksmps>64</ksmps><channels>2</channels></projectProperties>
        <arrangement/><mixer><enabled>true</enabled>
        <channelListGroups><channelList listName="Tracks" association="group"><channel association="one"><name>one</name><outChannel>Master</outChannel></channel></channelList></channelListGroups>
        <channelList list="channels"><channel><name>1</name><outChannel>Master</outChannel>{chain}</channel></channelList>
        <channelList list="subChannels"><channel><name>Room</name><outChannel>Master</outChannel></channel><channel><name>Delay</name><outChannel>Master</outChannel></channel></channelList>
        <channel><name>Master</name><outChannel>Master</outChannel><effectsChain bin="pre"/><effectsChain bin="post">{EFFECT}{EFFECT}</effectsChain></channel></mixer>
        <score><trackLayerGroup name="Tracks" uniqueId="group"><tracks><track name="one" uniqueId="one"/></tracks></trackLayerGroup></score></blueData>"#
    );
    let mut document = ProjectDocument::default();
    let report = document.load_xml(&xml, "classes.blue", "classes");
    assert!(report.ok, "{report:?}");
    document
}

#[test]
fn every_mixer_edit_has_a_live_class_for_commit_undo_and_redo() {
    use LiveEdit::*;
    let document = project();
    let channels = document.mixer_snapshot().channels;
    let named = |name: &str| channels.iter().find(|c| c.name == name).unwrap();
    let source = named("1").id.clone();
    let room = named("Room").id.clone();
    let delay = named("Delay").id.clone();
    let master = named("Master").id.clone();
    let effect = named("1").post[0].id.clone();
    let send = named("1").post[1].id.clone();
    let master_effect = named("Master").post[0].id.clone();
    let tap = MixerTap::Post;
    let transfer = document.library_effect_transfer(EFFECT).unwrap();
    let copied = document.copy_send(&send).unwrap();

    let table = [
        (MixerEdit::AddSubchannel {}, MixerStructure),
        (
            MixerEdit::RenameSubchannel {
                target: room.clone(),
                name: "Hall".into(),
            },
            Stored,
        ),
        (
            MixerEdit::RemoveSubchannel {
                target: room.clone(),
            },
            MixerStructure,
        ),
        (
            MixerEdit::SetOutput {
                target: source.clone(),
                destination: delay.clone(),
            },
            MixerRouting,
        ),
        (MixerEdit::SetEnabled { enabled: false }, Compiled),
        (MixerEdit::SetMetersEnabled { enabled: true }, Compiled),
        (
            MixerEdit::SetMeterProfile {
                profile: "k14-rms-peak".into(),
            },
            Stored,
        ),
        (MixerEdit::SetExtraRenderTime { beats: 2.0 }, Compiled),
        (
            MixerEdit::RenameGroup {
                association: "group".into(),
                name: "Takes".into(),
            },
            Stored,
        ),
        (
            MixerEdit::SetChannelGates {
                target: source.clone(),
                muted: Some(true),
                solo: None,
            },
            Gates,
        ),
        (
            MixerEdit::SetChannelLevel {
                target: source.clone(),
                level: -6.0,
            },
            Manual,
        ),
        (MixerEdit::SetPanningEnabled { enabled: true }, Compiled),
        (MixerEdit::SetPanLaw { db: -6.0 }, Manual),
        (MixerEdit::SetPanBoost { enabled: true }, Manual),
        (
            MixerEdit::SetPanMode {
                target: source.clone(),
                mode: MixerPanMode::DualPan,
            },
            Manual,
        ),
        (
            MixerEdit::SetPanValue {
                target: source.clone(),
                control: MixerPanControl::Position,
                value: 0.25,
            },
            Manual,
        ),
        (
            MixerEdit::SetEntryEnabled {
                target: effect.clone(),
                enabled: false,
            },
            Bypass,
        ),
        (
            MixerEdit::SetEntryEnabled {
                target: send.clone(),
                enabled: false,
            },
            MixerSendEnabled,
        ),
        (
            MixerEdit::MoveEntryTo {
                target: master_effect.clone(),
                channel: source.clone(),
                tap,
                index: 1,
            },
            MixerStructure,
        ),
        (
            MixerEdit::MoveEntryTo {
                target: master_effect.clone(),
                channel: master.clone(),
                tap,
                index: 2,
            },
            MixerEffects,
        ),
        (
            MixerEdit::MoveEntry {
                target: effect.clone(),
                tap,
                index: 2,
            },
            MixerStructure,
        ),
        (
            MixerEdit::RemoveEntry {
                target: effect.clone(),
            },
            MixerStructure,
        ),
        (
            MixerEdit::RemoveEntry {
                target: master_effect.clone(),
            },
            MixerEffects,
        ),
        (
            MixerEdit::EditEffect {
                target: effect.clone(),
                edits: vec![definition()],
            },
            Compiled,
        ),
        (
            MixerEdit::AddEffect {
                channel: source.clone(),
                tap,
                edits: vec![],
            },
            MixerStructure,
        ),
        (
            MixerEdit::AddEffect {
                channel: master.clone(),
                tap,
                edits: vec![],
            },
            MixerEffects,
        ),
        (
            MixerEdit::DuplicateEffect {
                target: effect.clone(),
            },
            MixerStructure,
        ),
        (
            MixerEdit::PasteEffectBefore {
                channel: source.clone(),
                tap,
                before: send.clone(),
                effect: transfer.clone(),
            },
            MixerStructure,
        ),
        (
            MixerEdit::PasteEffectBefore {
                channel: master.clone(),
                tap,
                before: master_effect.clone(),
                effect: transfer.clone(),
            },
            MixerEffects,
        ),
        (
            MixerEdit::PasteEffect {
                channel: source.clone(),
                tap,
                after: None,
                effect: transfer,
            },
            MixerStructure,
        ),
        (
            MixerEdit::AddSend {
                channel: source.clone(),
                tap,
                destination: delay.clone(),
            },
            MixerStructure,
        ),
        (
            MixerEdit::MoveEntry {
                target: send.clone(),
                tap,
                index: 0,
            },
            MixerStructure,
        ),
        (
            MixerEdit::MoveEntryTo {
                target: send.clone(),
                channel: delay.clone(),
                tap: MixerTap::Pre,
                index: 0,
            },
            MixerStructure,
        ),
        (
            MixerEdit::RemoveEntry {
                target: send.clone(),
            },
            MixerStructure,
        ),
        (
            MixerEdit::MoveSend {
                target: send.clone(),
                channel: source.clone(),
                tap: MixerTap::Pre,
            },
            MixerStructure,
        ),
        (
            MixerEdit::SetSendDestination {
                target: send.clone(),
                destination: delay.clone(),
            },
            MixerRouting,
        ),
        (
            MixerEdit::SetSendAmount {
                target: send.clone(),
                amount: 0.25,
            },
            MixerSendAmount,
        ),
        (
            MixerEdit::DuplicateSend {
                target: send.clone(),
            },
            MixerStructure,
        ),
        (
            MixerEdit::PasteSend {
                channel: source.clone(),
                tap,
                after: None,
                send: copied.clone(),
            },
            MixerStructure,
        ),
        (
            MixerEdit::PasteChainEntries {
                channel: source,
                tap,
                after: Some(effect.clone()),
                entries: vec![
                    MixerEntryTransfer::Effect {
                        effect: document.copy_effect(&effect).unwrap(),
                    },
                    MixerEntryTransfer::Send { send: copied },
                ],
            },
            MixerStructure,
        ),
    ];

    let covered: BTreeSet<_> = table.iter().map(|(edit, _)| variant(edit)).collect();
    assert_eq!(covered, (0..VARIANTS).collect());
    for (edit, class) in table {
        let label = format!("{edit:?}");
        // A transfer only pastes into the document it came from.
        let mut current = document.clone();
        let change = current
            .submit(ProjectOperation::Mixer(current.mixer_patch(edit)))
            .unwrap_or_else(|error| panic!("{label}: {error}"))
            .unwrap_or_else(|| panic!("{label}: changed nothing"));
        assert_eq!(change.inverse.live_edit(), Some(class), "{label}");
        let undo = current.replay(&change.inverse).unwrap();
        assert_eq!(undo.inverse.live_edit(), Some(class), "undo {label}");
        let redo = current.replay(&undo.inverse).unwrap();
        assert_eq!(redo.inverse.live_edit(), Some(class), "redo {label}");
    }
}

fn definition() -> blue_data::project::EffectEdit {
    blue_data::project::EffectEdit::Definition {
        name: "Renamed".into(),
        inputs: 2,
        outputs: 2,
        modern: true,
        code: "aout1 = ain1\naout2 = ain2".into(),
        comments: String::new(),
    }
}

#[test]
fn ordinary_pan_modes_match_compiled_identity_and_only_confirmed_seeds_repeat() {
    use blue_data::project::LiveControlError;
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../fixtures/automation-gain.blue").replace("</channelList>", r#"</channelList><channelList list="subChannels"><channel><name>Room</name><outChannel>Master</outChannel></channel></channelList>"#);
    assert!(doc.load_xml(&xml, "pan.blue", "pan").ok);
    let enable = doc.mixer_patch(MixerEdit::SetPanningEnabled { enabled: true });
    doc.submit(ProjectOperation::Mixer(enable))
        .unwrap()
        .unwrap();
    let plan = doc.to_realtime_engine_plan().unwrap();
    let before = plan.live_state(&doc).unwrap();
    let mixer = doc.mixer_snapshot();
    let strip = mixer
        .channels
        .iter()
        .find(|strip| strip.name == "Room")
        .unwrap();
    let level = doc.mixer_control_parameter_id(&strip.id, None).unwrap();
    let mode_channel = plan
        .playback
        .panner_bindings
        .as_ref()
        .unwrap()
        .channels
        .iter()
        .find(|p| p.channel_identity == level)
        .unwrap()
        .mode_channel
        .clone();
    let edit = MixerEdit::SetPanMode {
        target: strip.id.clone(),
        mode: MixerPanMode::DualPan,
    };
    let change = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
        .unwrap()
        .unwrap();
    let waiting = before
        .update_to(&plan.running_state(&doc).unwrap())
        .unwrap();
    assert!(waiting.values.is_empty());
    assert_eq!(waiting.deferred, Some(LiveControlError::Unsupported));
    let next = plan.ordinary_running_state(&doc).unwrap();
    let update = before.update_to(&next).unwrap();
    assert!(update.deferred.is_none());
    assert_eq!(update.values.len(), 1);
    let value = &update.values[0];
    assert_eq!(value.owner, strip.id);
    assert_eq!(value.channel, mode_channel);
    assert_eq!(value.value, 2.);
    let repeat = plan.restage(&update.values, None).unwrap();
    assert_eq!(repeat.controls, plan.controls);
    assert!(
        repeat
            .playback
            .csd_text
            .contains(&format!("{mode_channel} init 2\n"))
    );
    let other = doc.to_realtime_engine_plan().unwrap();
    assert!(matches!(
        other.restage(&update.values, None),
        Err(LiveControlError::BindingChanged)
    ));
    let mut invalid = value.clone();
    invalid.value = 1.5;
    assert!(matches!(
        plan.restage(&[invalid], None),
        Err(LiveControlError::BindingChanged)
    ));
    doc.replay(&change.inverse).unwrap();
    let restored = next
        .update_to(&plan.ordinary_running_state(&doc).unwrap())
        .unwrap();
    assert_eq!(restored.values[0].value, 0.);
    assert_eq!(
        repeat
            .restage(&restored.values, None)
            .unwrap()
            .playback
            .csd_text,
        plan.playback.csd_text
    );
}
