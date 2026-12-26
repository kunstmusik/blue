use blue_data::project::{
    ChangeKind, EditError, MixerChannel, MixerEdit, MixerRoutingIssue, MixerTap, ProjectChange,
    ProjectDocument, ProjectOperation,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const EFFECT: &str = "<effect><name>Insert</name><code>aout1 = ain1\naout2 = ain2</code></effect>";
const WIDGET: &str = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBSubChannelDropdown"
    uniqueId="route"><objectName>route</objectName><channelOutput>Bus</channelOutput></bsbObject>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "routing.blue", "fixture");
    assert!(report.ok, "{report:?}");
    doc
}

fn channel(doc: &ProjectDocument, name: &str) -> MixerChannel {
    doc.mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.name == name)
        .unwrap()
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn edit(doc: &mut ProjectDocument, op: MixerEdit) -> Result<Option<ProjectChange>, EditError> {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
}

fn apply(doc: &mut ProjectDocument, op: MixerEdit) -> ProjectChange {
    let change = edit(doc, op).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::Mixer);
    change
}

fn output(doc: &ProjectDocument, from: &str, to: &str) -> MixerEdit {
    MixerEdit::SetOutput {
        target: channel(doc, from).id,
        destination: channel(doc, to).id,
    }
}

fn rename(doc: &ProjectDocument, from: &str, to: &str) -> MixerEdit {
    MixerEdit::RenameSubchannel {
        target: channel(doc, from).id,
        name: to.to_owned(),
    }
}

fn remove(doc: &ProjectDocument, name: &str) -> MixerEdit {
    MixerEdit::RemoveSubchannel {
        target: channel(doc, name).id,
    }
}

fn reject(doc: &mut ProjectDocument, op: MixerEdit, error: EditError) {
    let before = xml(doc);
    let revision = doc.revision();
    let state = doc.history_state();
    assert_eq!(edit(doc, op).unwrap_err(), error);
    assert_eq!(xml(doc), before);
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
}

fn send(destination: &str, enabled: bool, amount: f64) -> String {
    format!(
        "<send><sendChannel>{destination}</sendChannel><enabled>{enabled}</enabled><level>{amount}</level></send>"
    )
}

fn strip(name: &str, output: &str, pre: &str, post: &str) -> String {
    format!(
        r#"<channel><name>{name}</name><outChannel>{output}</outChannel><effectsChain bin="pre">{pre}</effectsChain><effectsChain bin="post">{post}</effectsChain></channel>"#
    )
}

fn returns(xml: &str, strips: &[String]) -> String {
    let marker = r#"<channelList list="subChannels">"#;
    let (prefix, rest) = xml.split_once(marker).unwrap();
    let (_, suffix) = rest.split_once("</channelList>").unwrap();
    format!("{prefix}{marker}{}</channelList>{suffix}", strips.concat())
}

#[test]
fn dormant_send_and_output_feedback_use_the_same_policy_as_choices() {
    for (enabled, amount) in [(false, 0.75), (true, 0.0), (false, 0.0)] {
        for (pre, post) in [
            (send("Second", enabled, amount), String::new()),
            (String::new(), send("Second", enabled, amount)),
        ] {
            let mut doc = load(&returns(
                STUDY,
                &[
                    strip("Bus", "Master", &pre, &post),
                    strip("Second", "Third", "", ""),
                    strip("Third", "Master", "", ""),
                ],
            ));
            let third = channel(&doc, "Third");
            assert_eq!(
                third
                    .output_choices
                    .iter()
                    .map(|c| (c.name.as_str(), c.issue))
                    .collect::<Vec<_>>(),
                [
                    ("Bus", Some(MixerRoutingIssue::Feedback)),
                    ("Second", Some(MixerRoutingIssue::Feedback)),
                    ("Third", Some(MixerRoutingIssue::Feedback)),
                    ("Master", None),
                ]
            );
            let mixed = output(&doc, "Third", "Bus");
            reject(
                &mut doc,
                mixed,
                EditError::MixerRouting(MixerRoutingIssue::Feedback),
            );
            let output_cycle = output(&doc, "Third", "Second");
            reject(
                &mut doc,
                output_cycle,
                EditError::MixerRouting(MixerRoutingIssue::Feedback),
            );
            let self_route = output(&doc, "Third", "Third");
            reject(
                &mut doc,
                self_route,
                EditError::MixerRouting(MixerRoutingIssue::Feedback),
            );
            let source = output(&doc, "Third", "1");
            reject(
                &mut doc,
                source,
                EditError::MixerRouting(MixerRoutingIssue::SourceDestination),
            );
            let master = output(&doc, "Master", "Bus");
            reject(
                &mut doc,
                master,
                EditError::MixerRouting(MixerRoutingIssue::MasterCannotRoute),
            );
            assert!(channel(&doc, "Master").output_choices.is_empty());
        }
    }
}

#[test]
fn a_reverse_display_route_renders_and_an_unrelated_missing_target_allows_repair() {
    let mut doc = load(&returns(
        STUDY,
        &[
            strip("Bus", "Master", "", ""),
            strip("Second", "Lost", "", ""),
            strip("Third", "Also lost", "", ""),
        ],
    ));
    let second = channel(&doc, "Second");
    assert_eq!(second.output, "Lost");
    assert_eq!(second.output_target, None);
    assert_eq!(
        second.output_issue,
        Some(MixerRoutingIssue::MissingDestination)
    );
    let repair = output(&doc, "Second", "Bus");
    apply(&mut doc, repair);
    assert_eq!(channel(&doc, "Third").output, "Also lost");
    let repair = output(&doc, "Third", "Master");
    apply(&mut doc, repair);
    let no_change = output(&doc, "Third", "Master");
    assert!(edit(&mut doc, no_change).unwrap().is_none());
    let output = output(&doc, "1", "Second");
    apply(&mut doc, output);
    let realtime = doc.to_csd().unwrap();
    let first_route = realtime
        .find("ga_bluesub_Second_0\t+=\tga_bluemix_0_0")
        .unwrap();
    let second_route = realtime
        .find("ga_bluesub_Bus_0\t+=\tga_bluesub_Second_0")
        .unwrap();
    assert!(first_route < second_route);
    let reopened = load(&xml(&doc));
    assert_eq!(doc.to_disk_csd().unwrap(), reopened.to_disk_csd().unwrap());
    assert_eq!(realtime, reopened.to_csd().unwrap());
    assert_eq!(
        reopened
            .mixer_snapshot()
            .channels
            .into_iter()
            .map(|c| c.name)
            .collect::<Vec<_>>(),
        ["1", "Bus", "Second", "Third", "Master"]
    );
}

#[test]
fn rename_and_remove_restore_middle_strip_edges_controls_and_entry_keys() {
    let sends = format!("{}{}", send("Bus", false, 0.0), send("Bus", true, 0.5));
    let mut doc = load(&returns(
        STUDY,
        &[
            strip("First", "Bus", &sends, &send("Bus", false, 0.25)),
            strip("Bus", "Master", EFFECT, &send("Master", true, 0.2)),
            strip("Last", "Bus", EFFECT, &send("Bus", true, 0.0)),
        ],
    ));
    let savepoint = doc.history_state();
    let before = doc.mixer_snapshot();
    let original = xml(&doc);
    let original_csd = doc.to_csd().unwrap();
    let old = channel(&doc, "Bus");
    let rename_op = rename(&doc, "Bus", "  New & return  ");
    let rename = apply(&mut doc, rename_op);
    let name = "New & return";
    assert_eq!(channel(&doc, name).id, old.id);
    assert_eq!(channel(&doc, name).pre, old.pre);
    let renamed = doc.mixer_snapshot();
    let renamed_xml = xml(&doc);
    for from in ["First", "Last"] {
        let strip = channel(&doc, from);
        assert_eq!(strip.output, name);
        assert_eq!(strip.output_target.as_deref(), Some(old.id.as_str()));
        for entry in strip
            .pre
            .iter()
            .chain(&strip.post)
            .filter(|e| e.kind == blue_data::project::MixerEntryKind::Send)
        {
            assert_eq!(entry.name, name);
        }
    }
    let remove_op = remove(&doc, name);
    let removal = apply(&mut doc, remove_op);
    let removed_xml = xml(&doc);
    let removed_disk = doc.to_disk_csd().unwrap();
    assert_eq!(removed_disk, load(&removed_xml).to_disk_csd().unwrap());
    let last = channel(&doc, "Last");
    assert_eq!(last.pre, renamed.channels[3].pre);
    assert_eq!(last.post[0].id, renamed.channels[3].post[0].id);
    let first = channel(&doc, "First");
    assert_eq!(first.pre.len(), 2);
    assert_eq!(first.pre[0].name, "Master");
    assert_eq!(first.pre[1].name, "Master");
    assert!(!first.pre[0].enabled);
    assert!(first.pre[1].enabled);
    let stale = MixerEdit::RemoveSubchannel {
        target: old.id.clone(),
    };
    reject(&mut doc, stale, EditError::MissingMixerChannelTarget);

    let redo_remove = doc.replay(&removal.inverse).unwrap();
    assert_eq!(xml(&doc), renamed_xml);
    assert_eq!(doc.mixer_snapshot(), renamed);
    doc.replay(&redo_remove.inverse).unwrap();
    assert_eq!(xml(&doc), removed_xml);

    let undo_remove = doc.replay(&removal.inverse).unwrap();
    doc.replay(&rename.inverse).unwrap();
    assert_eq!(doc.history_state(), savepoint);
    assert_eq!(doc.mixer_snapshot(), before);
    assert_eq!(xml(&doc), original);
    assert_eq!(doc.to_csd().unwrap(), original_csd);

    let old_request = doc.mixer_patch(MixerEdit::SetOutput {
        target: channel(&doc, "First").id,
        destination: old.id,
    });
    apply(&mut doc, MixerEdit::AddSubchannel {});
    assert_eq!(
        doc.replay(&undo_remove.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(old_request.clone()))
            .unwrap_err(),
        EditError::StaleRevision
    );
    let mut reopened = load(&xml(&doc));
    assert_eq!(
        reopened
            .submit(ProjectOperation::Mixer(old_request))
            .unwrap_err(),
        EditError::WrongDocument
    );
}

#[test]
fn validates_xml_names_and_protects_real_compiled_aliases_and_orphans() {
    let mut doc = load(&returns(
        STUDY,
        &[
            strip("Bus", "Master", "", ""),
            strip("A B", "Master", "", ""),
            strip("Reverse", "A_B", "", ""),
            strip("Missing", "Orphan", "", ""),
        ],
    ));
    for name in [
        "\u{feff}",
        "Master",
        "master",
        "null",
        "bad\u{0}",
        "\u{b}Trimmed",
    ] {
        let op = rename(&doc, "Bus", name);
        reject(&mut doc, op, EditError::InvalidMixerSubchannelName);
    }
    for name in ["A_B", "A\u{feff}B", "1"] {
        let op = rename(&doc, "Bus", name);
        reject(&mut doc, op, EditError::DuplicateMixerSubchannelName);
    }
    let valid = rename(&doc, "Bus", "\u{feff}A\u{0085}B\u{feff}");
    apply(&mut doc, valid);
    assert_eq!(channel(&doc, "A\u{0085}B").output, "Master");
    let alias = channel(&doc, "Reverse");
    assert_eq!(alias.output_issue, Some(MixerRoutingIssue::AliasOnly));
    assert_eq!(alias.output_target, Some(channel(&doc, "A B").id));
    let lose_alias = rename(&doc, "A B", "Changed");
    reject(&mut doc, lose_alias, EditError::MixerRouteRetargeting);
    let remove_alias = remove(&doc, "A B");
    reject(&mut doc, remove_alias, EditError::MixerRouteRetargeting);
    let steal_orphan = rename(&doc, "A B", "Orphan");
    reject(&mut doc, steal_orphan, EditError::MixerRouteRetargeting);
    let repair = output(&doc, "Reverse", "A B");
    apply(&mut doc, repair);
    assert_eq!(channel(&doc, "Reverse").output_issue, None);
    let rename = rename(&doc, "A B", "Changed");
    apply(&mut doc, rename);
    assert_eq!(channel(&doc, "Reverse").output, "Changed");
    let padded_noop = MixerEdit::RenameSubchannel {
        target: channel(&doc, "Changed").id,
        name: "  Changed\u{feff}".into(),
    };
    assert!(edit(&mut doc, padded_noop).unwrap().is_none());
}

#[test]
fn a_blank_legacy_return_can_be_repaired_but_cannot_receive_new_routes() {
    let mut doc = load(&returns(STUDY, &[strip("  ", "Master", "", "")]));
    let issue = MixerRoutingIssue::InvalidDestination;
    assert_eq!(channel(&doc, "1").output_choices[0].issue, Some(issue));
    let op = output(&doc, "1", "  ");
    reject(&mut doc, op, EditError::MixerRouting(issue));
    let op = rename(&doc, "  ", "Bus");
    apply(&mut doc, op);
    let op = output(&doc, "1", "Bus");
    apply(&mut doc, op);
}

#[test]
fn a_return_cannot_capture_an_orphaned_master_edge_used_by_the_gate_graph() {
    for fixture in [
        STUDY.replace(
            "<name>Master</name><outChannel>Master",
            "<name>Master</name><outChannel>Missing",
        ),
        STUDY.replacen(
            "        <effect>",
            &format!("{}<effect>", send("Missing", false, 0.)),
            1,
        ),
    ] {
        let mut doc = load(&fixture);
        let op = rename(&doc, "Bus", "Missing");
        reject(&mut doc, op, EditError::MixerRouteRetargeting);
    }
}

#[test]
fn add_skips_unresolved_default_name_and_reserves_persistent_bindings() {
    let input = STUDY
        .replace("<name>1</name><outChannel>Master</outChannel>", "<name>1</name><outChannel>SubChannel2</outChannel>")
        .replace(r#"<soundLayer name="Layer 1">"#, r#"<soundLayer name="Layer 1"><parameterId>mixer-subchannel-0-parameter-0</parameterId>"#);
    let mut doc = load(&input);
    let add = apply(&mut doc, MixerEdit::AddSubchannel {});
    let created = channel(&doc, "SubChannel3");
    assert_eq!(created.output, "Master");
    assert_eq!(created.level, 0.0);
    assert!(created.pre.is_empty() && created.post.is_empty());
    assert_eq!(channel(&doc, "1").output, "SubChannel2");
    assert_eq!(
        channel(&doc, "1").output_issue,
        Some(MixerRoutingIssue::MissingDestination)
    );
    let saved = xml(&doc);
    assert!(!saved.contains(r#"uniqueId="mixer-subchannel-0-parameter-0""#));
    assert_eq!(saved.matches("mixer-subchannel-0-parameter-").count(), 6);
    assert_eq!(xml(&load(&saved)), saved);
    let redo = doc.replay(&add.inverse).unwrap();
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(channel(&doc, "SubChannel3"), created);
}

#[test]
fn track_stored_bsb_and_automation_protect_their_subchannel() {
    let retained = STUDY.replacen(
        "</bsbObject>\n            </bsbObject>",
        &format!("</bsbObject>{WIDGET}\n            </bsbObject>"),
        1,
    );
    let mut doc = load(&retained);
    let rename_op = rename(&doc, "Bus", "A");
    reject(&mut doc, rename_op, EditError::MixerBsbReference);
    let remove_op = remove(&doc, "Bus");
    reject(&mut doc, remove_op, EditError::MixerBsbReference);

    let linked = STUDY.replace("<channel><name>Bus", r#"<channel association="link"><name>Bus"#)
        .replace("  </score>", r#"    <trackLayerGroup name="Tracks" uniqueId="group"><tracks><track name="Audio" uniqueId="link"/></tracks></trackLayerGroup>
  </score>"#);
    let mut doc = load(&linked);
    let rename_op = rename(&doc, "Bus", "A");
    reject(&mut doc, rename_op, EditError::MixerTrackReference);
    let remove_op = remove(&doc, "Bus");
    reject(&mut doc, remove_op, EditError::MixerTrackReference);

    let hidden = r#"<parameter name="Pan" uniqueId="hidden" automationEnabled="false"><points><point time="0" value="0.5"/></points></parameter>"#;
    let assigned = r#"<parameter name="Pan" uniqueId="hidden" automationEnabled="false"/>"#;
    let live = r#"<liveData><liveObject uniqueId="cell"><soundObject type="blue.soundObject.PolyObject">
        <soundLayer name="Live"><parameterId>hidden</parameterId></soundLayer>
        </soundObject></liveObject></liveData>"#;
    for (control, owner) in [(hidden, ""), (assigned, live)] {
        let fixture_strip =
            strip("Bus", "Master", "", "").replace("</channel>", &format!("{control}</channel>"));
        let xml =
            returns(STUDY, &[fixture_strip]).replace("</blueData>", &format!("{owner}</blueData>"));
        let mut doc = load(&xml);
        assert!(!doc.mixer_snapshot().panning_enabled);
        let remove_op = remove(&doc, "Bus");
        reject(&mut doc, remove_op, EditError::MixerAutomationReference);
        let rename_op = rename(&doc, "Bus", "A");
        apply(&mut doc, rename_op);
        assert!(self::xml(&doc).contains(r#"uniqueId="hidden""#));
    }
    let dormant_send = r#"<send><sendChannel>Master</sendChannel><enabled>false</enabled>
        <parameter name="Send Amount" uniqueId="owned-send" automationEnabled="false">
          <points><point time="0" value="0.25"/></points>
        </parameter></send>"#;
    let mut doc = load(&returns(STUDY, &[strip("Bus", "Master", "", dormant_send)]));
    let remove_op = remove(&doc, "Bus");
    reject(&mut doc, remove_op, EditError::MixerAutomationReference);
}

#[test]
fn cut_effect_does_not_follow_a_replacement_return_with_the_same_name() {
    let with_widget = STUDY.replacen(
        "</bsbObject>\n            </bsbObject>",
        &format!("</bsbObject>{WIDGET}\n            </bsbObject>"),
        1,
    );
    let mut doc = load(&with_widget);
    let source = channel(&doc, "Master").pre[0].id.clone();
    let detached = doc.copy_effect(&source).unwrap();
    let previous = channel(&doc, "Bus").id;
    apply(&mut doc, MixerEdit::RemoveEntry { target: source });
    let remove_op = remove(&doc, "Bus");
    apply(&mut doc, remove_op);
    apply(&mut doc, MixerEdit::AddSubchannel {});
    let rename_op = rename(&doc, "SubChannel1", "Bus");
    apply(&mut doc, rename_op);
    assert_ne!(channel(&doc, "Bus").id, previous);
    let paste = MixerEdit::PasteEffect {
        channel: channel(&doc, "Master").id,
        tap: MixerTap::Pre,
        after: None,
        effect: detached,
    };
    reject(&mut doc, paste, EditError::InvalidBsbChannel);
}

#[test]
fn an_unrelated_legacy_cycle_survives_a_local_repair() {
    let mut doc = load(&returns(
        STUDY,
        &[
            strip("Bus", "Second", "", ""),
            strip("Second", "Master", &send("Bus", false, 0.0), ""),
            strip("Third", "Missing", "", ""),
        ],
    ));
    assert_eq!(
        channel(&doc, "Bus").output_issue,
        Some(MixerRoutingIssue::Feedback)
    );
    let repair = output(&doc, "Third", "Master");
    apply(&mut doc, repair);
    assert_eq!(channel(&doc, "Bus").output, "Second");
    assert_eq!(channel(&doc, "Second").pre[0].name, "Bus");
    assert!(!channel(&doc, "Second").pre[0].enabled);
    let break_cycle = output(&doc, "Bus", "Master");
    apply(&mut doc, break_cycle);
    assert!(channel(&doc, "Bus").output_issue.is_none());
}

#[test]
fn retained_alias_only_output_keeps_its_compiled_order_during_another_edit() {
    let mut doc = load(&returns(
        STUDY,
        &[
            strip("A B", "Master", "", ""),
            strip("Reverse", "A_B", "", ""),
            strip("Bus", "Master", "", ""),
        ],
    ));
    let edit = output(&doc, "1", "Bus");
    apply(&mut doc, edit);
    assert_eq!(channel(&doc, "Reverse").output, "A_B");
    let csd = doc.to_csd().unwrap();
    let into_alias = csd
        .find("ga_bluesub_A_B_0\t+=\tga_bluesub_Reverse_0")
        .unwrap();
    let to_master = csd
        .find("ga_bluesub_Master_0\t+=\tga_bluesub_A_B_0")
        .unwrap();
    assert!(into_alias < to_master);
    let reopened = load(&xml(&doc));
    assert_eq!(csd, reopened.to_csd().unwrap());
    assert_eq!(doc.to_disk_csd().unwrap(), reopened.to_disk_csd().unwrap());
}
#[test]
fn distinct_legacy_names_that_share_a_bus_cannot_mask_dormant_send_feedback() {
    let mut doc = load(&returns(
        STUDY,
        &[
            strip("Bus A", "Master", "", ""),
            strip("Bus_A", "Master", "", ""),
            strip("Bus", "Master", &send("Bus A", false, 0.), ""),
        ],
    ));
    let owner = channel(&doc, "Bus A");
    let destination = channel(&doc, "Bus").id;
    assert_eq!(
        owner
            .output_choices
            .iter()
            .find(|c| c.id == destination)
            .unwrap()
            .issue,
        Some(MixerRoutingIssue::Feedback)
    );
    reject(
        &mut doc,
        MixerEdit::AddSend {
            channel: owner.id,
            tap: MixerTap::Post,
            destination,
        },
        EditError::MixerRouting(MixerRoutingIssue::Feedback),
    );
    let repair = rename(&doc, "Bus_A", "Return");
    apply(&mut doc, repair);
    assert_eq!(channel(&doc, "Bus").pre[0].name, "Bus A");
}

#[test]
fn activation_preserves_unmatched_effects_and_routes_missing_strips_to_master() {
    let (before, rest) = STUDY
        .split_once(r#"<channelList list="channels">"#)
        .unwrap();
    let (_, after) = rest.split_once("</channelList>").unwrap();
    let gain = r#"<effect><name>Insert</name><code>aout1 = ain1 * &lt;gain&gt;
aout2 = ain2 * &lt;gain&gt;</code><bsbParameterList><parameter uniqueId="unmatched-gain" name="gain" value="0.75"/></bsbParameterList></effect>"#;
    let orphan = strip("Absent", "Bus", gain, "");
    let associated = orphan.replacen("<channel>", r#"<channel association="99">"#, 1);
    for channels in ["", &orphan, &associated] {
        let source =
            format!(r#"{before}<channelList list="channels">{channels}</channelList>{after}"#);
        let doc = load(&source);
        let saved = xml(&doc);
        let reopened = load(&saved);
        assert_eq!(xml(&reopened), saved);
        for project in [&doc, &reopened] {
            let snapshot = project.mixer_snapshot();
            assert!(!snapshot.channels.iter().any(|c| c.name == "1"));
            let stray = snapshot.channels.iter().find(|c| c.name == "Absent");
            if channels.is_empty() {
                assert!(stray.is_none());
            } else {
                let preserved = stray.unwrap();
                let parameter = saved
                    .split_once(r#"uniqueId="unmatched-gain""#)
                    .unwrap()
                    .1
                    .split('>')
                    .next()
                    .unwrap();
                assert!(parameter.contains(r#"value="0.75""#), "{parameter}");
                assert_eq!(
                    saved.contains(r#"association="99""#),
                    channels == associated
                );
                assert_eq!(preserved.output, "Bus");
                assert_eq!(preserved.pre.len(), 1);
                assert_eq!(preserved.pre[0].name, "Insert");
                assert!(preserved.post.is_empty());
            }
        }
        for (first, second) in [
            (doc.to_csd().unwrap(), reopened.to_csd().unwrap()),
            (doc.to_disk_csd().unwrap(), reopened.to_disk_csd().unwrap()),
        ] {
            assert_eq!(first, second);
            let writes: Vec<_> = first
                .lines()
                .filter(|line| line.contains("aTone") && line.contains("+="))
                .map(|line| line.split_whitespace().collect::<Vec<_>>())
                .collect();
            assert_eq!(
                writes,
                [
                    ["ga_bluesub_Master_0", "+=", "aTone"],
                    ["ga_bluesub_Master_1", "+=", "aTone"]
                ]
            );
            if !channels.is_empty() {
                assert!(first.contains("ga_bluesub_Bus_0\t+=\tga_bluemix_0_0"));
            }
        }
    }
}
