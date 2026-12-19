use blue_data::project::{
    ChangeKind, EditError, MixerEdit, MixerRoutingIssue, ProjectDocument, ProjectOperation,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
pub(super) struct MixerStep {
    op: Value,
    changed: bool,
    #[serde(default)]
    rejected: bool,
    bind: Option<String>,
}

fn snapshot(doc: &ProjectDocument) -> Value {
    json!({
        "state": doc.mixer_snapshot(),
        "xml": doc.project().unwrap().save_xml(),
        "csd": super::compile_pair(doc, false, false, false),
    })
}

fn channels(snapshot: &Value) -> &[Value] {
    snapshot["state"]["channels"].as_array().unwrap()
}

fn channel_ids(snapshot: &Value) -> Vec<&str> {
    channels(snapshot)
        .iter()
        .map(|channel| channel["id"].as_str().unwrap())
        .collect()
}

fn entry_ids(channel: &Value) -> impl Iterator<Item = &str> {
    ["pre", "post"]
        .into_iter()
        .flat_map(|tap| channel[tap].as_array().unwrap())
        .map(|entry| entry["id"].as_str().unwrap())
}

fn ids(snapshot: &Value) -> Vec<String> {
    channels(snapshot)
        .iter()
        .flat_map(entry_ids)
        .map(str::to_owned)
        .collect()
}

fn comparable_snapshot(mut snapshot: Value, gate_aware: bool, routing_aware: bool) -> Value {
    let state = snapshot["state"].as_object_mut().unwrap();
    if gate_aware {
        let mut groups = Vec::<Value>::new();
        let mut last_start = None;
        for channel in state["channels"].as_array().unwrap() {
            if let Some(start) = channel["trackGroupStart"].as_u64()
                && last_start != Some(start)
            {
                last_start = Some(start);
                groups.push(json!({
                    "association": channel["groupAssociation"],
                    "name": channel["group"],
                }));
            }
        }
        state.insert("groups".into(), json!(groups));
        state.retain(|field, _| {
            matches!(
                field.as_str(),
                "enabled"
                    | "extraRenderTime"
                    | "groups"
                    | "gates"
                    | "channels"
                    | "linkedTracks"
                    | "panningEnabled"
                    | "panLawDb"
                    | "panOffCenterBoost"
            )
        });
    } else {
        state.retain(|field, _| {
            matches!(
                field.as_str(),
                "enabled" | "channels" | "panningEnabled" | "panLawDb" | "panOffCenterBoost"
            )
        });
    }
    for channel in state.get_mut("channels").unwrap().as_array_mut().unwrap() {
        channel.as_object_mut().unwrap().retain(|field, _| {
            if routing_aware && field == "output" {
                return true;
            }
            if matches!(
                field.as_str(),
                "panMode" | "pan" | "panWidth" | "dualPanLeft" | "dualPanRight" | "panAutomated"
            ) {
                return true;
            }
            if gate_aware {
                matches!(
                    field.as_str(),
                    "kind"
                        | "name"
                        | "muted"
                        | "solo"
                        | "level"
                        | "levelAutomated"
                        | "pre"
                        | "post"
                        | "soloAvailable"
                        | "soloEffective"
                        | "outputIncluded"
                        | "outputExcludedBySolo"
                        | "hasIncludedSend"
                        | "hasAudibleRoute"
                        | "reachesAudibleOutput"
                )
            } else {
                matches!(
                    field.as_str(),
                    "kind" | "name" | "level" | "levelAutomated" | "pre" | "post"
                )
            }
        });
        for tap in ["pre", "post"] {
            for entry in channel[tap].as_array_mut().unwrap() {
                entry
                    .as_object_mut()
                    .unwrap()
                    .retain(|field, _| matches!(field.as_str(), "kind" | "name" | "enabled"));
            }
        }
    }
    snapshot
}

pub(super) fn exercise_mixer(
    doc: &mut ProjectDocument,
    edits: Vec<MixerStep>,
    name: &str,
) -> Value {
    let gate_aware = edits.iter().any(|step| {
        matches!(
            step.op["type"].as_str(),
            Some("setChannelGates" | "renameGroup" | "setExtraRenderTime")
        )
    });
    let level_aware = edits
        .iter()
        .any(|step| step.op["type"] == "setChannelLevel");
    let routing_aware = edits.iter().any(|step| step.op["type"] == "setOutput");
    let snap = |doc: &ProjectDocument| {
        let mut value = snapshot(doc);
        let playback = (gate_aware || level_aware || routing_aware)
            .then(|| doc.to_realtime_playback_csd().unwrap());
        if routing_aware {
            let playback = playback.as_ref().unwrap();
            value["routingPlayback"] = json!({
                "parameters": playback.parameters,
                "mixerGateBindings": playback.mixer_gate_bindings,
            });
        }
        if gate_aware {
            let gates = playback
                .as_ref()
                .unwrap()
                .mixer_gate_bindings
                .as_ref()
                .map(|b| b.gates.iter().map(|g| g.initial).collect::<Vec<_>>())
                .unwrap_or_default();
            value["state"]["gates"] = json!(gates);
            value["state"]["linkedTracks"] = json!(
                doc.score_layer_targets()
                    .into_iter()
                    .filter(|track| track.name == "Track One")
                    .map(|track| json!({
                        "name": track.name,
                        "muted": track.muted,
                        "solo": track.solo,
                        "muteSoloAuthority": track.mute_solo_authority,
                    }))
                    .collect::<Vec<_>>()
            );
        }
        if level_aware {
            value["levelParameters"] = json!(
                playback
                    .unwrap()
                    .parameters
                    .into_iter()
                    .filter(|parameter| parameter.name == "Volume")
                    .map(|parameter| json!({
                        "uniqueId": parameter.unique_id,
                        "value": parameter.value,
                        "automationEnabled": parameter.automation_enabled,
                    }))
                    .collect::<Vec<_>>()
            );
        }
        value
    };
    let before = snap(doc);
    let mut expected_channels: Vec<String> = channel_ids(&before)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut seen_ids: HashSet<String> = expected_channels
        .iter()
        .cloned()
        .chain(ids(&before))
        .collect();
    let master = channels(&before)
        .iter()
        .find(|channel| channel["kind"] == "master")
        .unwrap();
    let bus = channels(&before)
        .iter()
        .find(|channel| channel["kind"] == "submix")
        .unwrap();
    let source = channels(&before)
        .iter()
        .find(|channel| channel["name"] == "1")
        .unwrap();
    let track = channels(&before)
        .iter()
        .find(|channel| channel["association"] == "trk-1");
    let monitor = channels(&before)
        .iter()
        .find(|channel| channel["name"] == "Monitor");
    let mut targets = json!({
        "first": master["pre"][0]["id"],
        "second": master["post"][0]["id"],
        "send": source["pre"][1]["id"],
        "channel:source": source["id"],
        "channel:track": track.map(|channel| &channel["id"]),
        "channel:bus": bus["id"],
        "channel:monitor": monitor.map(|channel| &channel["id"]),
        "channel:master": master["id"],
    });
    let mut previous = before.clone();
    let mut last_operation = None;
    let mut steps = Vec::new();
    let mut copied = HashMap::new();
    for MixerStep {
        mut op,
        changed,
        rejected,
        bind,
    } in edits
    {
        for field in ["target", "channel", "after", "destination"] {
            if let Some(alias) = op[field].as_str() {
                assert!(targets[alias].is_string(), "Unknown mixer alias: {alias}");
                op[field] = targets[alias].clone();
            }
        }
        if let Some(alias) = op["effect"].as_str() {
            let effect = copied.entry(alias.to_owned()).or_insert_with(|| {
                let effect = doc.copy_effect(targets[alias].as_str().unwrap()).unwrap();
                serde_json::to_value(effect).unwrap()
            });
            op["effect"] = effect.clone();
        }
        let history = doc.history_state();
        let revision = doc.revision();
        let edit: MixerEdit = serde_json::from_value(op.clone()).unwrap();
        let label = match op["type"].as_str() {
            Some("setChannelLevel") => Some("Set Channel Level"),
            Some("setOutput") => Some("Set Channel Output"),
            Some("addSubchannel") => Some("Add Subchannel"),
            Some("renameSubchannel") => Some("Rename Subchannel"),
            Some("removeSubchannel") => Some("Remove Subchannel"),
            _ => None,
        };
        if let Some(label) = label {
            assert_eq!(edit.label(), label);
        }
        let operation = ProjectOperation::Mixer(doc.mixer_patch(edit));
        let result = doc.submit(operation.clone());
        let current = snap(doc);
        if changed && op["type"] == "addSubchannel" {
            let slot = expected_channels.len() - 1;
            let fresh = channels(&current)[slot]["id"].as_str().unwrap();
            assert_eq!(channels(&current)[slot]["kind"], "submix");
            assert!(seen_ids.insert(fresh.to_owned()), "Reused strip key: {op}");
            let alias = bind.as_ref().unwrap();
            assert!(targets[alias].is_null());
            targets[alias] = json!(fresh);
            expected_channels.insert(slot, fresh.to_owned());
        } else if changed && op["type"] == "removeSubchannel" {
            expected_channels.retain(|id| id.as_str() != op["target"].as_str().unwrap());
        }
        assert_eq!(channel_ids(&current), expected_channels, "{op}");
        if routing_aware {
            let expected_entries = channels(&previous)
                .iter()
                .filter(|channel| {
                    !(changed && op["type"] == "removeSubchannel" && channel["id"] == op["target"])
                })
                .flat_map(entry_ids)
                .collect::<Vec<_>>();
            assert_eq!(ids(&current), expected_entries, "{op}");
        }
        assert_eq!(doc.revision(), revision + u32::from(changed), "{op}");
        assert_eq!(current["xml"] != previous["xml"], changed, "{op}");
        if rejected {
            let error = match op["type"].as_str().unwrap() {
                "setOutput" => EditError::MixerRouting(MixerRoutingIssue::Feedback),
                "moveEntry" => EditError::MixerEntryIndex,
                "removeEntry" => EditError::MissingMixerEntryTarget,
                "setChannelGates" if current["state"]["enabled"] == false => {
                    EditError::MixerDisabled
                }
                "setChannelGates" => EditError::MasterSoloUnsupported,
                "setExtraRenderTime" => EditError::InvalidExtraRenderTime,
                "setChannelLevel" if !(-96.0..=12.0).contains(&op["level"].as_f64().unwrap()) => {
                    EditError::InvalidMixerChannelLevel
                }
                "setChannelLevel" => EditError::AutomatedMixerChannelLevel,
                "setPanLaw" => EditError::InvalidMixerPanLaw,
                "setPanValue" if !(0.0..=1.0).contains(&op["value"].as_f64().unwrap()) => {
                    EditError::InvalidMixerPanValue
                }
                "setPanValue" => EditError::AutomatedMixerPanControl,
                "addEffect" => EditError::InvalidEffectPortCount,
                "duplicateEffect" => EditError::WrongMixerEntryKind,
                "pasteEffect" => EditError::MixerEntryIndex,
                _ => panic!("Unexpected rejected mixer operation: {op}"),
            };
            assert_eq!(result.unwrap_err(), error, "{name}: {op}");
        } else if let Some(change) = result.unwrap() {
            assert!(changed);
            if matches!(
                op["type"].as_str(),
                Some(
                    "setChannelLevel"
                        | "setPanningEnabled"
                        | "setPanLaw"
                        | "setPanBoost"
                        | "setPanMode"
                        | "setPanValue"
                )
            ) {
                assert!(matches!(change.kind, ChangeKind::Mixer));
            } else {
                assert!(matches!(
                    change.kind,
                    ChangeKind::Mixer | ChangeKind::MixerAndScore
                ));
            }
            let committed = doc.history_state();
            assert_ne!(history, committed);
            assert_eq!(
                doc.submit(operation.clone()).unwrap_err(),
                EditError::StaleRevision,
            );
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.history_state(), history);
            assert_eq!(snap(doc), previous);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), committed);
            assert_eq!(snap(doc), current);
            last_operation = Some(operation);
        } else {
            assert!(!changed, "{name}: {op}");
        }
        if !changed {
            assert_eq!(doc.history_state(), history);
            assert_eq!(current, previous);
        }
        if let Some(alias) = bind.filter(|_| op["type"] != "addSubchannel") {
            let prior_ids = ids(&previous);
            let current_ids = ids(&current);
            assert!(changed);
            assert_eq!(current_ids.len(), prior_ids.len() + 1, "{op}");
            assert!(prior_ids.iter().all(|id| current_ids.contains(id)));
            let fresh = current_ids
                .into_iter()
                .filter(|id| !prior_ids.contains(id))
                .collect::<Vec<_>>();
            assert_eq!(fresh.len(), 1, "{op}");
            assert!(seen_ids.insert(fresh[0].clone()), "Reused entry key: {op}");
            assert!(targets[&alias].is_null());
            targets[&alias] = json!(fresh[0]);
        }

        previous = current.clone();
        let mut current = comparable_snapshot(current, gate_aware, routing_aware);
        current["changed"] = json!(changed);
        steps.push(current);
    }

    let diagnostics = super::reload(doc, previous["xml"].as_str().unwrap(), name);
    assert_eq!(
        doc.submit(last_operation.unwrap()).unwrap_err(),
        EditError::WrongDocument,
    );
    let reopened = snap(doc);
    assert!(ids(&reopened).iter().all(|id| !seen_ids.contains(id)));
    assert!(
        channel_ids(&reopened)
            .into_iter()
            .all(|id| !seen_ids.contains(id))
    );
    let reopened = comparable_snapshot(reopened, gate_aware, routing_aware);
    assert_eq!(
        reopened,
        comparable_snapshot(previous, gate_aware, routing_aware)
    );
    json!({
        "before": comparable_snapshot(before, gate_aware, routing_aware),
        "steps": steps,
        "reopened": reopened,
        "diagnostics": diagnostics,
    })
}
