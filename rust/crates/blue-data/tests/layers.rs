use blue_data::project::{
    ChangeKind, EditError, HostReply, HostRequest, LayerEdit, LayerMuteSoloAuthority, LayerPatch,
    LiveEdit, ProjectChange, ProjectDocument, ProjectOperation, ScoreLayerTarget,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");
const TRACK: &str = r#"<trackLayerGroup uniqueId="tracks"><defaultHeightIndex>2</defaultHeightIndex>
    <tracks><track name="Layer 1" uniqueId="mixed">"#;
const END_TRACK: &str = "</track></tracks></trackLayerGroup>";
const PATTERN: &str = r#"<patternsLayerGroup><patternLayers><patternLayer name="Pulse">
    <soundObject type="GenericScore"><subjectiveDuration>1</subjectiveDuration>
        <score>i1 0 1 770 0.2</score></soundObject><patternData>1</patternData>
    </patternLayer></patternLayers></patternsLayerGroup>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "layers.blue", "seed");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().save_xml()
}

fn with_groups(groups: &str) -> String {
    XML.replace("  </score>", &format!("{groups}</score>"))
}

fn operation(
    document: &ProjectDocument,
    layer: &ScoreLayerTarget,
    edit: LayerEdit,
) -> ProjectOperation {
    ProjectOperation::Layer(document.layer_patch(layer.id.clone(), edit))
}

fn submit(
    document: &mut ProjectDocument,
    layer: &ScoreLayerTarget,
    edit: LayerEdit,
) -> ProjectChange {
    let op = operation(document, layer, edit);
    let change = document.submit(op).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::Layer);
    change
}

#[test]
fn nested_properties_and_historical_heights_keep_identity_and_exact_history() {
    let xml = with_groups(&format!("{TRACK}{END_TRACK}{PATTERN}")).replace(
        r#"<soundLayer name="Inner">"#,
        r#"<defaultHeightIndex>2</defaultHeightIndex>
                    <soundLayer name="Layer 1" heightIndex="40" customHeight="66">
                    <backgroundColor>1193046</backgroundColor>"#,
    );
    let mut document = load(&xml);
    let layers = document.score_layer_targets();
    let [root, inner, track, pattern] = layers.as_slice() else {
        panic!("expected four score rows");
    };
    assert_eq!(inner.path, [0, 0, 1, 0]);
    assert_eq!(inner.name, root.name);
    assert_eq!((inner.height, inner.default_height), (66, Some(66)));
    assert_eq!((pattern.height, pattern.default_height), (22, None));
    assert_eq!(inner.background_color, 0xff12_3456u32 as i32);
    assert_eq!(track.default_height, Some(66));
    let before = save(&document);
    let before_timeline = document.keyed_score_timeline();
    assert_eq!(
        inner.id,
        before_timeline[0].layers[0].objects[1].layers[0]
            .key
            .to_opaque_id()
    );
    let clean = document.history_state();
    for edit in [
        LayerEdit::ResetHeight,
        LayerEdit::SetHeight { height: 66 },
        LayerEdit::Rename {
            name: " Layer 1 ".into(),
        },
    ] {
        assert!(
            document
                .submit(operation(&document, inner, edit))
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(document.revision(), 0);
    assert_eq!(document.history_state(), clean);
    assert_eq!(save(&document), before);

    let resize = submit(&mut document, inner, LayerEdit::SetHeight { height: 55 });
    let rename = submit(
        &mut document,
        inner,
        LayerEdit::Rename {
            name: " New <&> \"Layer\" ".into(),
        },
    );
    let recolor = submit(
        &mut document,
        inner,
        LayerEdit::SetColor { color: 0x8054_3210 },
    );
    assert_eq!(document.score_layer_targets()[0], *root);
    let changed = &document.score_layer_targets()[1];
    assert_eq!(changed.id, inner.id);
    assert_eq!(changed.name, "New <&> \"Layer\"");
    assert_eq!(changed.height, 55);
    assert_eq!(changed.background_color, 0xff54_3210u32 as i32);
    let saved = save(&document);
    assert!(saved.contains(r#"name="New &lt;&amp;&gt; &quot;Layer&quot;""#));
    assert!(saved.contains(r#"heightIndex="2" customHeight="55""#));
    assert!(!saved.contains(&inner.id));
    let saved_state = document.history_state();
    let reloaded = load(&saved);
    assert_eq!(save(&reloaded), saved);
    let mut same_inner = reloaded.score_layer_targets().remove(1);
    assert_ne!(same_inner.id, inner.id);
    same_inner.id.clone_from(&inner.id);
    assert_eq!(same_inner, *changed);

    let redo_color = document.replay(&recolor.inverse).unwrap();
    let redo_name = document.replay(&rename.inverse).unwrap();
    let redo_height = document.replay(&resize.inverse).unwrap();
    assert_eq!(save(&document), before);
    assert_eq!(document.history_state(), clean);
    assert_eq!(document.keyed_score_timeline(), before_timeline);
    document.replay(&redo_height.inverse).unwrap();
    document.replay(&redo_name.inverse).unwrap();
    document.replay(&redo_color.inverse).unwrap();
    assert_eq!(save(&document), saved);
    assert_eq!(document.history_state(), saved_state);
    assert_eq!(document.revision(), 9);
}

#[test]
fn track_and_poly_encode_height_presets_distinctly_and_reset_to_group_default() {
    let mut document = load(&with_groups(&format!("{TRACK}{END_TRACK}")));
    let targets = document.score_layer_targets();
    let poly = &targets[0];
    let track = &targets[2];
    submit(&mut document, poly, LayerEdit::SetHeight { height: 220 });
    submit(&mut document, track, LayerEdit::SetHeight { height: 220 });
    let saved = save(&document);
    assert!(saved.contains(r#"heightIndex="8" customHeight="220""#));
    assert!(saved.contains(r#"heightIndex="9" uniqueId="mixed""#));
    let reset = submit(&mut document, track, LayerEdit::ResetHeight);
    assert!(save(&document).contains(r#"heightIndex="2" uniqueId="mixed""#));
    assert_eq!(document.score_layer_targets()[2].height, 66);
    document.replay(&reset.inverse).unwrap();
    assert_eq!(save(&document), saved);
}

fn clip(name: &str) -> String {
    format!(
        "<audioClip><audioFile>{name}.wav</audioFile><duration>1</duration><looping>false</looping></audioClip>"
    )
}

fn track_phrase() -> &'static str {
    r#"<soundObject type="GenericScore">
        <name>Track Phrase</name><subjectiveDuration>1</subjectiveDuration>
        <score>i1 0 1 660 0.2</score></soundObject>"#
}

fn mixed_csd(document: &ProjectDocument, disk: bool) -> String {
    document
        .compile_with_host(disk, &mut |request| {
            let HostRequest::Audio { path } = request else {
                panic!("unexpected host request {request:?}");
            };
            Ok(HostReply::Audio {
                path,
                channels: 1,
                sample_rate: 44100,
                frames: 44100,
            })
        })
        .unwrap()
}

#[test]
fn event_controls_filter_mixed_tracks_patterns_and_nested_layers_through_history() {
    let xml = with_groups(&format!(
        "{TRACK}{}{}{}{END_TRACK}{PATTERN}",
        clip("opening"),
        track_phrase(),
        clip("closing")
    ));
    let mut document = load(&xml);
    let layers = document.score_layer_targets();
    let original_xml = save(&document);
    let original_csd = mixed_csd(&document, false);
    for token in [
        "\t440\t",
        "\t550\t",
        "\t660\t",
        "\t770\t",
        "opening.wav",
        "closing.wav",
    ] {
        assert!(original_csd.contains(token), "missing {token}");
    }

    let nested = submit(
        &mut document,
        &layers[1],
        LayerEdit::SetMuted { muted: true },
    );
    let csd = mixed_csd(&document, false);
    assert!(!csd.contains("\t550\t"));
    for token in [
        "\t440\t",
        "\t660\t",
        "\t770\t",
        "opening.wav",
        "closing.wav",
    ] {
        assert!(csd.contains(token), "missing {token}");
    }
    document.replay(&nested.inverse).unwrap();
    let solo = submit(&mut document, &layers[2], LayerEdit::SetSolo { solo: true });
    let track_only = mixed_csd(&document, false);
    for token in ["\t440\t", "\t550\t", "\t770\t"] {
        assert!(!track_only.contains(token), "unexpected {token}");
    }
    for token in ["\t660\t", "opening.wav", "closing.wav"] {
        assert!(track_only.contains(token), "missing {token}");
    }
    let muted = submit(
        &mut document,
        &layers[2],
        LayerEdit::SetMuted { muted: true },
    );
    let muted_xml = save(&document);
    let muted_csd = mixed_csd(&document, true);
    for token in [
        "\t440\t",
        "\t550\t",
        "\t660\t",
        "\t770\t",
        "opening.wav",
        "closing.wav",
    ] {
        assert!(!muted_csd.contains(token), "unexpected {token}");
    }
    let slots =
        ["opening.wav", "Track Phrase", "closing.wav"].map(|token| muted_xml.find(token).unwrap());
    assert!(slots.windows(2).all(|pair| pair[0] < pair[1]));
    let reloaded = load(&muted_xml);
    assert_eq!(mixed_csd(&reloaded, true), muted_csd);
    let redo_mute = document.replay(&muted.inverse).unwrap();
    assert_eq!(mixed_csd(&document, false), track_only);
    let redo_solo = document.replay(&solo.inverse).unwrap();
    assert_eq!(save(&document), original_xml);
    assert_eq!(mixed_csd(&document, false), original_csd);
    document.replay(&redo_solo.inverse).unwrap();
    document.replay(&redo_mute.inverse).unwrap();
    assert_eq!(save(&document), muted_xml);

    document.replay(&muted.inverse).unwrap();
    document.replay(&solo.inverse).unwrap();
    submit(&mut document, &layers[3], LayerEdit::SetSolo { solo: true });
    let pattern_only = mixed_csd(&document, false);
    assert!(pattern_only.contains("\t770\t"));
    assert!(!pattern_only.contains("\t440\t"));
    assert!(!pattern_only.contains("opening.wav"));
}

fn audio_mode_xml(enabled: bool) -> String {
    audio_mixer_xml(
        enabled,
        r#"<channelListGroups><channelList association="tracks"><channel association="mixed">
            <name>Previous Channel</name><level>-3</level>
        </channel></channelList></channelListGroups>"#,
    )
}

fn audio_mixer_xml(enabled: bool, channels: &str) -> String {
    with_groups(&format!(
        "{TRACK}{}</track><track name=\"Unlinked\" uniqueId=\"orphan\" solo=\"true\"/>{}",
        track_phrase(),
        "</tracks></trackLayerGroup>"
    ))
    .replacen("<score>", r#"<score trackLayerMuteSoloMode="audio">"#, 1)
    .replace(
        r#"name="Layer 1" uniqueId="mixed""#,
        r#"name="Layer 1" uniqueId="mixed" muted="true""#,
    )
    .replace(
        "</blueData>",
        &format!("<mixer><enabled>{enabled}</enabled>{channels}</mixer></blueData>"),
    )
}

#[test]
fn audio_authority_edits_linked_gates_and_rename_preserves_independent_old_channel_name() {
    let mut document = load(&audio_mode_xml(true));
    let targets = document.score_layer_targets();
    let linked = &targets[2];
    let unlinked = &targets[3];
    assert_eq!(linked.mute_solo_authority, LayerMuteSoloAuthority::Audio);
    assert_eq!(
        unlinked.mute_solo_authority,
        LayerMuteSoloAuthority::UnlinkedAudio
    );
    assert!(!linked.muted && !unlinked.solo);
    assert!(document.score_timeline()[1].layers[0].muted);
    assert!(document.score_timeline()[1].layers[1].solo);
    let before = save(&document);
    let before_playback = document.to_realtime_playback_csd().unwrap();
    let before_bindings = before_playback.mixer_gate_bindings.unwrap();
    let source = before_bindings
        .gates
        .iter()
        .find(|gate| gate.locator.association == "mixed")
        .unwrap();
    let slot = source.ordinal;
    assert_eq!(source.initial, 1);

    let op = operation(&document, unlinked, LayerEdit::SetSolo { solo: false });
    assert_eq!(
        document.submit(op).unwrap_err(),
        EditError::UnlinkedTrackChannel
    );
    let muted = submit(&mut document, linked, LayerEdit::SetMuted { muted: true });
    assert!(document.score_layer_targets()[2].muted);
    let playback = document.to_realtime_playback_csd().unwrap();
    let bindings = playback.mixer_gate_bindings.unwrap();
    assert_eq!(bindings.signature, before_bindings.signature);
    assert_eq!(bindings.gates[slot].initial, 0);
    assert!(playback.csd_text.contains("\t660\t"));
    let solo = submit(&mut document, linked, LayerEdit::SetSolo { solo: true });
    assert!(document.score_layer_targets()[2].solo);
    assert!(!document.score_timeline()[1].layers[0].solo);
    let rename = submit(
        &mut document,
        linked,
        LayerEdit::Rename {
            name: "Sine Track".into(),
        },
    );
    let renamed_xml = save(&document);
    assert!(renamed_xml.contains("<name>Sine Track</name>"));
    assert!(renamed_xml.contains(r#"name="Sine Track" muted="true" solo="false""#));
    assert!(renamed_xml.contains(r#"<channel association="mixed">"#));
    assert!(renamed_xml.contains("<level>-3.0</level>"));
    assert_eq!(save(&load(&renamed_xml)), renamed_xml);
    let renamed_playback = document.to_realtime_playback_csd().unwrap();
    let named_gate = &renamed_playback.mixer_gate_bindings.unwrap().gates[slot];
    assert_eq!(
        named_gate.locator.channel_identity,
        source.locator.channel_identity
    );

    document.replay(&rename.inverse).unwrap();
    document.replay(&solo.inverse).unwrap();
    document.replay(&muted.inverse).unwrap();
    assert_eq!(save(&document), before);

    let mut bypass = load(&audio_mode_xml(false));
    let linked = bypass.score_layer_targets().remove(2);
    assert_eq!(linked.mute_solo_authority, LayerMuteSoloAuthority::Event);
    assert!(linked.muted);
    submit(&mut bypass, &linked, LayerEdit::SetMuted { muted: false });
    let orphan = bypass.score_layer_targets().remove(3);
    assert!(orphan.solo);
    assert!(!bypass.to_csd().unwrap().contains("\t660\t"));
    submit(&mut bypass, &orphan, LayerEdit::SetSolo { solo: false });
    assert!(bypass.to_csd().unwrap().contains("\t660\t"));
    assert!(save(&bypass).contains("<name>Previous Channel</name>"));
}

#[test]
fn audio_header_uses_grouped_source_then_orchestra_then_subchannel() {
    const GROUPED: &str = r#"<channelListGroups><channelList association="tracks">
        <channel association="mixed"><name>Group</name><muted>true</muted></channel>
        </channelList></channelListGroups>"#;
    const ORCHESTRA: &str = r#"<channelList list="channels">
        <channel association="mixed"><name>Orchestra</name><muted>true</muted><solo>true</solo></channel>
        </channelList>"#;
    const SUB: &str = r#"<channelList list="subChannels">
        <channel association="mixed"><name>Room</name><muted>true</muted></channel>
        </channelList>"#;
    for (channels, expected_name, solo) in [
        (format!("{GROUPED}{ORCHESTRA}{SUB}"), "Group", false),
        (format!("{ORCHESTRA}{SUB}"), "Orchestra", true),
        (SUB.to_owned(), "Room", false),
    ] {
        let mut document = load(&audio_mixer_xml(true, &channels));
        let layer = document.score_layer_targets().remove(2);
        assert_eq!(layer.mute_solo_authority, LayerMuteSoloAuthority::Audio);
        assert_eq!((layer.muted, layer.solo), (true, solo));
        let before = save(&document);

        let unmute = submit(&mut document, &layer, LayerEdit::SetMuted { muted: false });
        let current = document.score_layer_targets().remove(2);
        assert_eq!((current.muted, current.solo), (false, solo));
        let (prefix, channel) = before
            .split_once(&format!("<name>{expected_name}</name>"))
            .unwrap();
        assert_eq!(
            save(&document),
            format!(
                "{prefix}<name>{expected_name}</name>{}",
                channel.replacen("<muted>true</muted>", "<muted>false</muted>", 1)
            )
        );
        let after = save(&document);
        let redo = document.replay(&unmute.inverse).unwrap();
        assert_eq!(save(&document), before);
        document.replay(&redo.inverse).unwrap();
        assert_eq!(save(&document), after);

        let rename = submit(
            &mut document,
            &layer,
            LayerEdit::Rename {
                name: "Track Title".into(),
            },
        );
        let renamed = save(&document);
        assert!(renamed.contains("<name>Room</name>"));
        assert!(renamed.contains(r#"name="Track Title" muted="true" solo="false""#));
        assert_eq!(
            renamed.contains("<name>Track Title</name>"),
            expected_name != "Room"
        );
        document.replay(&rename.inverse).unwrap();
        assert_eq!(save(&document), after);
    }
}

#[test]
fn mixer_channel_gate_command_rejects_master_solo_atomically_and_keeps_event_flags() {
    use blue_data::project::MixerEdit;

    let xml = audio_mixer_xml(
        true,
        r#"<channelListGroups><channelList association="tracks">
          <channel association="mixed"><name>TrackCh</name><muted>false</muted><solo>false</solo></channel>
        </channelList></channelListGroups>
        <channel><name>Master</name><solo>true</solo><muted>false</muted></channel>"#,
    );
    let mut document = load(&xml);
    let before = save(&document);
    let before_state = document.history_state();
    let mixer = document.mixer_snapshot();
    let track_ch = mixer.channels[0].id.clone();
    let master_ch = mixer.channels[1].id.clone();
    assert!(!mixer.channels[1].solo_available);
    assert!(mixer.channels[1].solo);
    assert!(!mixer.channels[1].solo_effective);

    // Master solo patch carrying companion mute must fail atomically.
    let err = document
        .submit(ProjectOperation::Mixer(document.mixer_patch(
            MixerEdit::SetChannelGates {
                target: master_ch.clone(),
                muted: Some(true),
                solo: Some(false),
            },
        )))
        .unwrap_err();
    assert_eq!(err, EditError::MasterSoloUnsupported);
    assert_eq!(document.revision(), 0);
    assert_eq!(document.history_state(), before_state);
    assert_eq!(save(&document), before);

    // Editing through the channel owner updates Audio header and leaves Event flag intact.
    let mute = document
        .submit(ProjectOperation::Mixer(document.mixer_patch(
            MixerEdit::SetChannelGates {
                target: track_ch.clone(),
                muted: Some(true),
                solo: None,
            },
        )))
        .unwrap()
        .unwrap();
    let linked = &document.score_layer_targets()[2];
    assert_eq!(linked.mute_solo_authority, LayerMuteSoloAuthority::Audio);
    assert!(linked.muted);
    // Unmute through the Audio header and confirm channel owner reflects it.
    let unmute = submit(&mut document, linked, LayerEdit::SetMuted { muted: false });
    assert!(!document.mixer_snapshot().channels[0].muted);
    assert!(document.score_timeline()[1].layers[0].muted); // Event flag untouched.
    document.replay(&unmute.inverse).unwrap();
    let muted_xml = save(&document);
    let redo_mute = document.replay(&mute.inverse).unwrap();
    assert_eq!(save(&document), before);
    assert_eq!(document.history_state(), before_state);
    let undone_revision = document.revision();
    assert!(
        document
            .submit(ProjectOperation::Mixer(document.mixer_patch(
                MixerEdit::SetChannelGates {
                    target: track_ch.clone(),
                    muted: Some(false),
                    solo: None,
                },
            )))
            .unwrap()
            .is_none()
    );
    assert_eq!(document.revision(), undone_revision);
    document.replay(&redo_mute.inverse).unwrap();
    assert_eq!(save(&document), muted_xml);

    // Bypassing mixer preserves dormant mixer flags and routes header edits to Event flags.
    let gate_edit = MixerEdit::SetChannelGates {
        target: track_ch,
        muted: Some(false),
        solo: Some(true),
    };
    let stale_gate = ProjectOperation::Mixer(document.mixer_patch(gate_edit.clone()));
    let bypass = document
        .submit(ProjectOperation::Mixer(
            document.mixer_patch(MixerEdit::SetEnabled { enabled: false }),
        ))
        .unwrap()
        .unwrap();
    let linked = document.score_layer_targets().remove(2);
    assert_eq!(linked.mute_solo_authority, LayerMuteSoloAuthority::Event);
    assert!(linked.muted);
    let bypassed_xml = save(&document);
    let event_unmute = submit(&mut document, &linked, LayerEdit::SetMuted { muted: false });
    let event_unmuted_xml = save(&document);
    assert!(!document.score_layer_targets()[2].muted);
    let redo_event = document.replay(&event_unmute.inverse).unwrap();
    assert_eq!(save(&document), bypassed_xml);

    let before_rejection = (document.revision(), document.history_state());
    assert_eq!(
        document.submit(stale_gate).unwrap_err(),
        EditError::StaleRevision
    );
    assert_eq!(
        document
            .submit(ProjectOperation::Mixer(document.mixer_patch(gate_edit)))
            .unwrap_err(),
        EditError::MixerDisabled
    );
    assert_eq!(
        (document.revision(), document.history_state()),
        before_rejection
    );
    assert_eq!(save(&document), bypassed_xml);
    let dormant = document.mixer_snapshot();
    assert!(dormant.channels[0].muted);
    assert!(!dormant.channels[0].solo);
    assert!(dormant.channels[1].solo);

    let undo_event = document.replay(&redo_event.inverse).unwrap();
    assert_eq!(save(&document), event_unmuted_xml);
    document.replay(&undo_event.inverse).unwrap();
    let redo_bypass = document.replay(&bypass.inverse).unwrap();
    assert_eq!(save(&document), muted_xml);
    document.replay(&redo_bypass.inverse).unwrap();
    assert_eq!(save(&document), bypassed_xml);
}

#[test]
fn track_rename_keeps_unrelated_assignment_name_fallback() {
    for (current, requested, bus) in [
        ("Mine", "1", "ga_bluesub_Master_0 +=  aout"),
        ("1", "Mine", "ga_bluemix_0_0 +=  aout"),
    ] {
        let source = format!(
            r#"<channelList list="channels">
            <channel association="mixed"><name>{current}</name><muted>true</muted></channel>
            </channelList>"#
        );
        let xml =
            audio_mixer_xml(true, &source).replace("outs aout, aout", "blueMixerOut aout, aout");
        let mut document = load(&xml);
        let layer = document.score_layer_targets().remove(2);
        let before = save(&document);
        let csd = document.to_csd().unwrap();
        let state = document.history_state();
        assert!(
            csd.contains(bus),
            "missing {bus}; instrument output: {:?}",
            csd.lines()
                .filter(|line| line.contains("aout"))
                .collect::<Vec<_>>(),
        );
        let command = operation(
            &document,
            &layer,
            LayerEdit::Rename {
                name: requested.into(),
            },
        );
        assert_eq!(
            document.submit(command).unwrap_err(),
            EditError::LayerNameChangesMixerRoute
        );
        assert_eq!(document.revision(), 0);
        assert_eq!(document.history_state(), state);
        assert_eq!(save(&document), before);
        assert_eq!(document.to_csd().unwrap(), csd);

        // An explicit instrument association takes precedence over either name.
        let routed_source = source.replace(
            "</channelList>",
            r#"<channel association="1">
            <name>Arrangement</name></channel></channelList>"#,
        );
        let xml = xml.replace(&source, &routed_source);
        let mut document = load(&xml);
        let layer = document.score_layer_targets().remove(2);
        let rename = submit(
            &mut document,
            &layer,
            LayerEdit::Rename {
                name: requested.into(),
            },
        );
        assert!(
            document
                .to_csd()
                .unwrap()
                .contains("ga_bluemix_1_0 +=  aout")
        );
        document.replay(&rename.inverse).unwrap();
        assert!(
            document
                .to_csd()
                .unwrap()
                .contains("ga_bluemix_1_0 +=  aout")
        );
    }
}

#[test]
fn authoring_legacy_layer_color_normalizes_its_alpha_and_restores_the_original() {
    let xml = XML.replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><backgroundColor>1193046</backgroundColor>"#,
    );
    let mut document = load(&xml);
    let layer = document.score_layer_targets().remove(0);
    let before = save(&document);
    let color = LayerEdit::SetColor { color: 0x0012_3456 };
    let edit = submit(&mut document, &layer, color.clone());
    let normalized = save(&document);
    assert_eq!(
        normalized,
        before.replacen(
            "<backgroundColor>1193046</backgroundColor>",
            "<backgroundColor>-15584170</backgroundColor>",
            1
        )
    );
    assert_eq!(document.score_layer_targets()[0], layer);
    assert!(
        document
            .submit(operation(&document, &layer, color))
            .unwrap()
            .is_none()
    );
    let redo = document.replay(&edit.inverse).unwrap();
    assert_eq!(save(&document), before);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), normalized);
}

#[test]
fn invalid_or_stale_edits_leave_history_and_redo_intact() {
    let mut document = load(&with_groups(PATTERN));
    let targets = document.score_layer_targets();
    let [root, _, pattern] = targets.as_slice() else {
        panic!("expected three layers");
    };
    let original = save(&document);
    let original_state = document.history_state();
    let equal_but_stale = operation(&document, root, LayerEdit::SetMuted { muted: false });
    let change = submit(&mut document, root, LayerEdit::SetMuted { muted: true });
    let redo = document.replay(&change.inverse).unwrap();
    let revision = document.revision();

    assert_eq!(
        document.submit(equal_but_stale).unwrap_err(),
        EditError::StaleRevision
    );
    let invalid = [
        (
            root,
            LayerEdit::Rename { name: " \t".into() },
            EditError::InvalidLayerName,
        ),
        (
            root,
            LayerEdit::Rename {
                name: "\u{0001}x".into(),
            },
            EditError::InvalidLayerName,
        ),
        (
            root,
            LayerEdit::SetColor { color: 1 << 32 },
            EditError::InvalidLayerColor,
        ),
        (
            root,
            LayerEdit::SetHeight { height: 661 },
            EditError::InvalidLayerHeight,
        ),
        (
            pattern,
            LayerEdit::SetHeight { height: 22 },
            EditError::FixedLayerHeight,
        ),
        (pattern, LayerEdit::ResetHeight, EditError::FixedLayerHeight),
    ];
    for (layer, edit, expected) in invalid {
        let command = operation(&document, layer, edit);
        assert_eq!(document.submit(command).unwrap_err(), expected);
    }
    let foreign = load(XML);
    let op = LayerEdit::SetMuted { muted: true };
    assert_eq!(
        document
            .submit(operation(
                &foreign,
                &foreign.score_layer_targets()[0],
                op.clone()
            ))
            .unwrap_err(),
        EditError::WrongDocument,
    );
    let wrong_kind = format!("layer:{}", document.score_targets()[0].id);
    for (target, expected) in [
        (
            root.id.trim_start_matches("layer:").into(),
            EditError::InvalidLayerTarget,
        ),
        (wrong_kind, EditError::MissingLayerTarget),
    ] {
        let patch = document.layer_patch(target, op.clone());
        assert_eq!(
            document.submit(ProjectOperation::Layer(patch)).unwrap_err(),
            expected
        );
    }
    let noop = operation(&document, root, LayerEdit::SetMuted { muted: false });
    assert!(document.submit(noop).unwrap().is_none());
    assert_eq!(document.history_state(), original_state);
    assert_eq!(document.revision(), revision);
    assert_eq!(save(&document), original);
    document.replay(&redo.inverse).unwrap();
    assert!(document.score_layer_targets()[0].muted);
}

#[test]
fn layer_patch_wire_requires_named_authorable_fields() {
    let document = load(XML);
    let root = &document.score_layer_targets()[0];
    let patch = document.layer_patch(root.id.clone(), LayerEdit::ResetHeight);
    let value = serde_json::to_value(&patch).unwrap();
    assert_eq!(
        serde_json::from_value::<LayerPatch>(value.clone()).unwrap(),
        patch
    );
    for op in [
        serde_json::json!(["setMuted", true]),
        serde_json::json!({"type": "setMuted", "muted": true, "solo": false}),
        serde_json::json!({"type": "setHeight", "height": 25.5}),
        serde_json::json!({"type": "resetHeight", "height": 55}),
        serde_json::json!({"type": "restore", "heightIndex": 40}),
    ] {
        let mut payload = value.clone();
        payload["op"] = op;
        assert!(
            serde_json::from_value::<LayerPatch>(payload.clone()).is_err(),
            "{payload}"
        );
    }
}

fn library_instrument(name: &str, body: &str) -> String {
    format!(
        r#"<instrument type="blue.orchestra.GenericInstrument"><name>{name}</name>
        <instrumentText>{body}</instrumentText></instrument>"#
    )
}

const LIBRARY_BSB: &str = r#"<instrument type="blue.orchestra.BlueSynthBuilder"><name>Knobbed</name>
  <instrumentText>aTone poscil &lt;gain&gt;, 440
outs aTone, aTone</instrumentText>
  <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" version="2" uniqueId="gain-knob">
      <objectName>gain</objectName><value>0.5</value><automationAllowed>true</automationAllowed></bsbObject>
  </bsbObject></graphicInterface>
  <parameterList><parameter name="gain" uniqueId="gain-id" min="0" max="1" value="0.5" bdresolution="-1" automationEnabled="false">
    <line version="2" min="0" max="1" bdresolution="-1"><linePoint x="0" y="0.5"/><linePoint x="1" y="0.5"/></line>
  </parameter></parameterList></instrument>"#;

fn assign(xml: &str) -> LayerEdit {
    LayerEdit::SetInstrument { xml: xml.into() }
}

fn track_layer(document: &ProjectDocument) -> ScoreLayerTarget {
    document
        .score_layer_targets()
        .into_iter()
        .find(|layer| layer.path == [1, 0])
        .expect("the Track row")
}

fn instrument_name(document: &ProjectDocument) -> Option<String> {
    document.keyed_score_timeline()[1].layers[0]
        .instrument
        .clone()
}

#[test]
fn a_track_takes_a_detached_instrument_copy_as_one_reversible_step() {
    let mut document = load(&with_groups(&format!("{TRACK}{END_TRACK}")));
    let empty = save(&document);
    assert_eq!(instrument_name(&document), None);
    let mut source = library_instrument("First", "aOut = 1");
    let layer = track_layer(&document);
    let change = submit(&mut document, &layer, assign(&source));
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
    // The project holds its own copy.
    source = source.replace("aOut = 1", "aOut = 2");
    assert_eq!(instrument_name(&document).as_deref(), Some("First"));
    assert!(save(&document).contains("aOut = 1"));
    let first = save(&document);

    let layer = track_layer(&document);
    let replaced = submit(&mut document, &layer, assign(LIBRARY_BSB));
    let second = save(&document);
    assert_eq!(instrument_name(&document).as_deref(), Some("Knobbed"));
    assert!(!second.contains("aOut = 1") && !second.contains("gain-knob"));
    // Another copy on the same Track gets identities of its own.
    let redo = document.replay(&replaced.inverse).unwrap();
    assert_eq!(save(&document), first);
    let undone = document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), empty);
    let again = document.replay(&undone.inverse).unwrap();
    assert_eq!(save(&document), first);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), second);
    drop((again, source));

    let reopened = load(&second);
    assert_eq!(instrument_name(&reopened).as_deref(), Some("Knobbed"));
    assert_eq!(save(&reopened), second);
}

#[test]
fn a_track_refuses_other_instrument_kinds_rows_and_revisions_unchanged() {
    let mut document = load(&with_groups(&format!("{TRACK}{END_TRACK}{PATTERN}")));
    let before = save(&document);
    let state = document.history_state();
    let layer = track_layer(&document);
    for (xml, expected) in [
        (
            r#"<instrument type="blue.orchestra.Unknown"><name>x</name></instrument>"#,
            EditError::UnsupportedInstrumentClipboard,
        ),
        (
            r#"<soundObject type="GenericScore"/>"#,
            EditError::InvalidInstrumentClipboard,
        ),
        ("<instrument", EditError::InvalidInstrumentClipboard),
    ] {
        let edit = operation(&document, &layer, assign(xml));
        assert_eq!(document.submit(edit).unwrap_err(), expected, "{xml}");
    }
    // Only Track rows hold an instrument.
    let valid = library_instrument("Valid", "aOut = 1");
    for other in document.score_layer_targets() {
        if other.path == [1, 0] {
            continue;
        }
        let edit = operation(&document, &other, assign(&valid));
        assert_eq!(
            document.submit(edit).unwrap_err(),
            EditError::InvalidLayerTarget
        );
    }
    let stale = operation(&document, &layer, assign(&valid));
    assert_eq!(save(&document), before);
    assert_eq!(document.history_state(), state);
    submit(&mut document, &layer, LayerEdit::SetMuted { muted: true });
    assert_eq!(
        document.submit(stale).unwrap_err(),
        EditError::StaleRevision
    );
    assert_eq!(instrument_name(&document), None);
}

mod heights;

mod pattern_cells;

#[test]
fn frozen_layer_color_replays_only_outer_items_and_unfreezes_the_original() {
    let wrapper = |color| {
        format!(
            r#"<soundObject type="FrozenSoundObject">
        <backgroundColor>{color}</backgroundColor><numChannels>2</numChannels>
        <frozenWaveFileName>freeze.wav</frozenWaveFileName>
        <soundObject type="GenericScore"><backgroundColor>-9</backgroundColor>
         <score>i1 0 1 770 0.2</score></soundObject></soundObject>"#
        )
    };
    let source = include_str!("../../../fixtures/sine.blue").replace(
        r#"<soundLayer name="Layer 1">"#,
        &format!(
            r#"<soundLayer name="Layer 1" muted="true"><backgroundColor>1193046</backgroundColor>
            {}{}"#,
            wrapper(-8),
            wrapper(-15584170)
        ),
    );
    let mut doc = load(&source);
    let row = &doc.score_layer_targets()[0];
    let before = save(&doc);
    let original = doc.keyed_score_timeline();
    let target = original[0].layers[0].objects[0].key.to_opaque_id();
    assert_eq!(
        doc.object_properties(&target).unwrap_err(),
        EditError::UnsupportedObjectProperties
    );
    let change = submit(&mut doc, row, LayerEdit::ApplyColorToAllClips);
    let colored = save(&doc);
    let mut expected = original.clone();
    for item in &mut expected[0].layers[0].objects {
        item.color = -15584170;
    }
    assert_eq!(doc.keyed_score_timeline(), expected);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), original);
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), colored);
    let revision = doc.revision();
    assert!(
        doc.submit(operation(&doc, row, LayerEdit::ApplyColorToAllClips))
            .unwrap()
            .is_none()
    );
    assert_eq!(doc.revision(), revision);

    let mut reopened = load(&colored);
    assert_eq!(save(&reopened), colored);
    let frozen = reopened.keyed_score_timeline();
    let first = &frozen[0].layers[0].objects[0];
    assert_eq!(first.color, -15584170);
    let change = reopened
        .submit(reopened.unfreeze_operation(first.key.to_opaque_id()))
        .unwrap()
        .unwrap();
    let restored = reopened.keyed_score_timeline();
    assert_eq!(restored[0].layers[0].objects[0].key, first.key);
    assert_eq!(restored[0].layers[0].objects[0].color, -9);
    assert_eq!(
        restored[0].layers[0].objects[1..],
        frozen[0].layers[0].objects[1..]
    );
    assert_eq!(reopened.score_targets()[0].text, "i1 0 1 770 0.2");
    reopened.replay(&change.inverse).unwrap();
    assert_eq!(save(&reopened), colored);
}
