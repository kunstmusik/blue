use blue_data::project::{
    AutomationEdit, AutomationParameter, EditError, MixerEdit, MixerTap, ProjectChange,
    ProjectDocument, ProjectOperation,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const SEND: &str = r#"<send><sendChannel>Bus</sendChannel><level>0.4</level>
  <parameter name="Send Amount" uniqueId="linked-send" value="0.8" automationEnabled="true"/>
</send>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "mixer.blue", "fixture");
    assert!(report.ok, "{report:?}");
    doc
}

fn parameter(doc: &ProjectDocument, id: &str) -> AutomationParameter {
    doc.automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
}

fn mixer(doc: &mut ProjectDocument, op: MixerEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
        .unwrap()
        .unwrap()
}

fn automate(doc: &mut ProjectDocument, layer: String, op: AutomationEdit) -> ProjectChange {
    doc.submit(ProjectOperation::Automation(
        doc.automation_patch(layer, op),
    ))
    .unwrap()
    .unwrap()
}

fn bsb(id: &str) -> String {
    format!(
        r#"<instrument type="blue.orchestra.BlueSynthBuilder">
          <name>Controls</name>
          <parameterList><parameter name="nestedValue" uniqueId="{id}" min="0" max="1" value="0.4" bdresolution="0.10"/></parameterList>
          <graphicInterface>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="nested">
                <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="control" version="2">
                  <objectName>nestedValue</objectName><minimum>0</minimum><maximum>1</maximum><value>0.4</value>
                  <bdresolution>0.10</bdresolution><automationAllowed>true</automationAllowed>
                </bsbObject>
              </bsbObject>
            </bsbObject>
          </graphicInterface>
        </instrument>"#
    )
}

fn with_linked_track() -> String {
    STUDY
        .replace(
            "<channel><name>1</name>",
            r#"<channel association="audio"><name>1</name>"#,
        )
        .replacen(
            r#"<effectsChain bin="pre"/>"#,
            &format!(r#"<effectsChain bin="pre">{SEND}</effectsChain>"#),
            1,
        )
        .replace(
            "  </score>",
            &format!(
                r#"<trackLayerGroup name="Tracks" uniqueId="group">
                  <tracks><track name="Audio" uniqueId="audio">{}</track></tracks>
                </trackLayerGroup></score>"#,
                bsb("track-control")
            ),
        )
        .replace(
            "</arrangement>",
            &format!(
                r#"<instrumentAssignment arrangementId="2">{}</instrumentAssignment>
                <instrumentAssignment arrangementId="3" isEnabled="false">{}</instrumentAssignment>
                </arrangement>"#,
                bsb("arrangement-control"),
                bsb("disabled-control")
            ),
        )
}

#[test]
fn catalog_follows_authored_order_and_keeps_disabled_and_same_name_owners() {
    let doc = load(&with_linked_track());
    let snapshot = doc.automation_snapshot();
    let controls = snapshot.parameters;
    assert_eq!(
        controls[..4]
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        [
            "arrangement-control",
            "disabled-control",
            "track-control",
            "linked-send"
        ]
    );
    assert_eq!(controls[0].resolution, "0.10");
    assert_eq!(
        (controls[0].min, controls[0].max, controls[0].fixed),
        (0., 1., 0.4)
    );
    assert!(controls[0].eligible && controls[0].menu);
    assert!(!controls[1].eligible && !controls[1].menu);
    let track = snapshot.layers.iter().find(|layer| layer.track).unwrap();
    assert_eq!(controls[2].track.as_deref(), Some(track.id.as_str()));
    assert_eq!(controls[3].track, controls[2].track);
    for id in ["master-pre-gain", "master-post-gain"] {
        assert_eq!(parameter(&doc, id).owner_label, "Gain");
    }
    assert_ne!(
        parameter(&doc, "master-pre-gain").owner,
        parameter(&doc, "master-post-gain").owner
    );
    assert_eq!(
        controls[controls.len() - 5..]
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["Volume", "Pan", "Width", "Dual Left", "Dual Right"]
    );
    let pan = &controls[controls.len() - 4];
    assert!(!pan.menu);
    let draw_pan = with_linked_track().replace("<mixer>", r#"<mixer panningEnabled="true">"#);
    let doc = load(&draw_pan);
    let pan = &doc.automation_snapshot().parameters[controls.len() - 4];
    assert!(pan.eligible && !pan.menu);
}

#[test]
fn a_moved_linked_send_keeps_its_owner_and_can_be_removed() {
    let xml = with_linked_track().replace(
        r#"<channelList list="subChannels">"#,
        r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel></channel>"#,
    );
    let mut doc = load(&xml);
    let before = parameter(&doc, "linked-send");
    assert_eq!((before.manual, before.fixed), (Some(0.4), 0.8));
    let track = before.track.clone().unwrap();
    automate(
        &mut doc,
        track.clone(),
        AutomationEdit::Assign {
            owner: before.owner.clone(),
            id: before.id.clone(),
            enable: true,
        },
    );
    assert_eq!(parameter(&doc, &before.id).points, [(0., 0.4)]);
    let channels = doc.mixer_snapshot().channels;
    let return_channel = channels
        .iter()
        .find(|channel| channel.name == "Return")
        .unwrap()
        .id
        .clone();
    let source = channels.iter().find(|channel| channel.name == "1").unwrap();
    let moved = mixer(
        &mut doc,
        MixerEdit::MoveSend {
            target: source.pre[0].id.clone(),
            channel: return_channel,
            tap: MixerTap::Post,
        },
    );
    let after = parameter(&doc, &before.id);
    assert_eq!(after.owner, before.owner);
    assert_eq!(after.track, None);
    let remove = automate(
        &mut doc,
        track,
        AutomationEdit::Remove {
            owner: after.owner.clone(),
            id: after.id.clone(),
        },
    );
    let removed = parameter(&doc, &before.id);
    assert!(!removed.enabled);
    assert_eq!((removed.manual, removed.fixed), (Some(0.4), 0.8));
    assert_eq!(removed.points, after.points);

    let saved = doc.project().unwrap().save_xml();
    assert!(saved.contains(r#"automationEnabled="false" value="0.8""#));
    let loaded = parameter(&load(&saved), &before.id);
    assert_eq!((loaded.manual, loaded.fixed), (Some(0.4), 0.4));
    assert_eq!(loaded.points, removed.points);

    // Removing the row reference must not turn a seeded send into disposable data.
    let delete = doc.mixer_patch(MixerEdit::RemoveEntry {
        target: source.pre[0].id.clone(),
    });
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(delete)).unwrap_err(),
        EditError::MixerAutomationReference
    );
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    let destination = doc
        .automation_snapshot()
        .layers
        .iter()
        .find(|row| !row.track)
        .unwrap()
        .id
        .clone();
    let again = automate(
        &mut doc,
        destination,
        AutomationEdit::Assign {
            owner: removed.owner.clone(),
            id: removed.id.clone(),
            enable: true,
        },
    );
    assert_eq!(parameter(&doc, &before.id).points, removed.points);
    doc.replay(&again.inverse).unwrap();

    doc.replay(&remove.inverse).unwrap();
    doc.replay(&moved.inverse).unwrap();
    let restored = parameter(&doc, &before.id);
    assert_eq!(restored.track, before.track);
    assert_eq!(restored.owner, before.owner);
    assert_eq!((restored.enabled, restored.fixed), (true, 0.8));
}

#[test]
fn manual_volume_tracks_empty_parameter_before_assigning_and_across_history() {
    let mut doc = load(STUDY);
    let channel = doc.mixer_snapshot().channels[0].id.clone();
    let p = doc.automation_snapshot().parameters[0].clone();
    let layer = doc.automation_snapshot().layers[0].id.clone();
    assert_eq!(p.name, "Volume");
    let initial = mixer(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: channel.clone(),
            level: -12.,
        },
    );
    assert_eq!(
        (parameter(&doc, &p.id).fixed, parameter(&doc, &p.id).manual),
        (-12., Some(-12.))
    );

    let assign = AutomationEdit::Assign {
        owner: p.owner.clone(),
        id: p.id.clone(),
        enable: true,
    };
    let assigned = automate(&mut doc, layer.clone(), assign.clone());
    assert_eq!(parameter(&doc, &p.id).points, [(0., -12.)]);
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(
            MixerEdit::SetChannelLevel {
                target: channel.clone(),
                level: -6.
            }
        )))
        .unwrap_err(),
        EditError::AutomatedMixerChannelLevel
    );
    let reloaded = load(&doc.project().unwrap().save_xml());
    assert_eq!(parameter(&reloaded, &p.id).fixed, -12.);
    assert_eq!(reloaded.to_csd().unwrap(), doc.to_csd().unwrap());
    assert_eq!(reloaded.to_disk_csd().unwrap(), doc.to_disk_csd().unwrap());

    let removed = automate(
        &mut doc,
        layer.clone(),
        AutomationEdit::Remove {
            owner: p.owner.clone(),
            id: p.id.clone(),
        },
    );
    let manual = mixer(
        &mut doc,
        MixerEdit::SetChannelLevel {
            target: channel,
            level: -6.,
        },
    );
    assert_eq!(parameter(&doc, &p.id).fixed, -6.);
    let reassigned = automate(&mut doc, layer, assign);
    assert_eq!(parameter(&doc, &p.id).points, [(0., -12.)]);
    assert_eq!(parameter(&doc, &p.id).fixed, -6.);
    let mut redo = vec![];
    for change in [reassigned, manual, removed, assigned, initial] {
        redo.push(doc.replay(&change.inverse).unwrap());
    }
    assert_eq!(parameter(&doc, &p.id).fixed, 0.);
    assert!(parameter(&doc, &p.id).points.is_empty());
    for inverse in redo.into_iter().rev() {
        doc.replay(&inverse.inverse).unwrap();
    }
    let final_value = parameter(&doc, &p.id);
    assert!(final_value.enabled);
    assert_eq!((final_value.manual, final_value.fixed), (Some(-6.), -6.));
    assert_eq!(final_value.points, [(0., -12.)]);
}

#[test]
fn new_mixer_controls_skip_unassigned_and_retained_parameter_ids() {
    let revision = load(STUDY).revision();
    let candidate = |i| format!("mixer-subchannel-{revision}-parameter-{i}");
    let nested = format!(
        r#"<soundObject type="blue.soundObject.PolyObject">
          <soundLayer name="Nested"><parameterId>{}</parameterId></soundLayer>
        </soundObject>"#,
        candidate(1)
    );
    let stored = format!(
        r#"<soundObjectLibrary>
          <soundObject type="blue.soundObject.PolyObject" objRefId="library">
            <soundLayer name="Library"><parameterId>{}</parameterId></soundLayer>
          </soundObject>
        </soundObjectLibrary>
        <liveData><liveObject uniqueId="cell"><soundObject type="blue.soundObject.PolyObject">
            <soundLayer name="Live"><parameterId>{}</parameterId></soundLayer>
        </soundObject></liveObject></liveData>"#,
        candidate(2),
        candidate(3)
    );
    let xml = with_linked_track()
        .replace("track-control", &candidate(0))
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            &format!(r#"<soundLayer name="Layer 1">{nested}"#),
        )
        .replace(
            "
  <score>",
            &format!(
                "
{stored}
  <score>"
            ),
        );
    let mut doc = load(&xml);
    mixer(&mut doc, MixerEdit::AddSubchannel {});
    let new_channel = doc
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.name == "SubChannel2")
        .unwrap();
    let ids: Vec<_> = doc
        .automation_snapshot()
        .parameters
        .into_iter()
        .filter(|p| p.owner == new_channel.id)
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, (4..9).map(candidate).collect::<Vec<_>>());
}

#[test]
fn ambiguous_controls_are_ineligible_even_with_distinct_owner_keys() {
    let d = load(&with_linked_track().replace("arrangement-control", "track-control"));
    let snapshot = d.automation_snapshot();
    let matches: Vec<_> = snapshot
        .parameters
        .iter()
        .filter(|p| p.id == "track-control")
        .collect();
    assert_eq!(matches.len(), 2);
    assert_ne!(matches[0].owner, matches[1].owner);
    for p in matches {
        assert!(!p.menu && !p.eligible);
        assert!(snapshot.layers.iter().all(|row| !row.accepts(p)));
    }
}

#[test]
fn seeded_curve_matches_xml_quantization_before_reload() {
    let mut d = load(
        &with_linked_track().replace("value=\"0.4\" bdresolution", "value=\"0.41\" bdresolution"),
    );
    let p = parameter(&d, "track-control");
    assert_eq!(p.fixed, 0.41);
    let before = d.project().unwrap().save_xml();
    let change = automate(
        &mut d,
        p.track.unwrap(),
        AutomationEdit::Assign {
            owner: p.owner,
            id: p.id.clone(),
            enable: true,
        },
    );
    let reloaded = load(&d.project().unwrap().save_xml());
    assert_eq!(parameter(&d, &p.id).points, [(0., 0.4)]);
    assert_eq!(
        parameter(&d, &p.id).points,
        parameter(&reloaded, &p.id).points
    );
    d.replay(&change.inverse).unwrap();
    assert_eq!(d.project().unwrap().save_xml(), before);
}

#[test]
fn enabling_an_orphaned_parameter_cannot_silently_change_its_widget() {
    let mut d =
        load(&with_linked_track().replace("<automationAllowed>true", "<automationAllowed>false"));
    let before = d.project().unwrap().save_xml();
    let p = parameter(&d, "track-control");
    assert!(!p.eligible && !p.menu);
    let op = d.automation_patch(
        p.track.unwrap(),
        AutomationEdit::Assign {
            owner: p.owner,
            id: p.id,
            enable: true,
        },
    );
    assert_eq!(
        d.submit(ProjectOperation::Automation(op)).unwrap_err(),
        EditError::InvalidAutomationTarget
    );
    assert_eq!(d.project().unwrap().save_xml(), before);
}

#[test]
fn assigning_an_empty_lane_requires_a_stable_seed() {
    for fixed in [1.04, 1.06] {
        let mut doc = load(&with_linked_track().replace(
            r#"max="1" value="0.4" bdresolution="0.10""#,
            &format!(r#"max="1.08" value="{fixed}" bdresolution="0.1""#),
        ));
        let p = parameter(&doc, "track-control");
        assert!(p.eligible && p.points.is_empty());
        assert_eq!(p.fixed, fixed);
        let before = doc.project().unwrap().save_xml();
        let revision = doc.revision();
        let op = doc.automation_patch(
            p.track.unwrap(),
            AutomationEdit::Assign {
                owner: p.owner,
                id: p.id.clone(),
                enable: true,
            },
        );
        let result = doc.submit(ProjectOperation::Automation(op));
        if fixed == 1.06 {
            assert_eq!(result.unwrap_err(), EditError::InvalidAutomationTarget);
            assert_eq!(doc.revision(), revision);
        } else {
            let change = result.unwrap().unwrap();
            assert_eq!(parameter(&doc, &p.id).points, [(0., 1.)]);
            let saved = doc.project().unwrap().checked_save_xml().unwrap();
            assert_eq!(load(&saved).project().unwrap().save_xml(), saved);
            doc.replay(&change.inverse).unwrap();
        }
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}
