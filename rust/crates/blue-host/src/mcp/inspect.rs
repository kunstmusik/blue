//! Electron's read tools and resources over one committed project.
//! Mirrors packages/blue-app/src/main/mcp-bridge.ts.
use super::{Failure, ScoreObjectsQuery};
use blue_data::project::{ProjectDocument, ScoreLayerInspectionError, TimelineLayer};
use serde_json::{Value, json};
use std::path::Path;

const RESPONSE_LIMIT: usize = 1024 * 1024;
const MAX_INSTRUMENTS: usize = 2000;
const MAX_SOUND_LAYERS: usize = 2000;
const MAX_POLY_DEPTH: usize = 32;
const MAX_SCORE_LAYER_OBJECTS: usize = 50_000;

/// The committed state of the active project. It borrows nothing outside it.
pub struct Snapshot<'a> {
    pub document: &'a ProjectDocument,
    /// Names the applied history entry, so that undo changes it too.
    pub state_id: String,
    pub path: Option<&'a Path>,
    pub dirty: bool,
}

pub fn no_project() -> Failure {
    Failure::new(
        "NO_ACTIVE_PROJECT",
        "No project is currently open in Blue. Open or create a project in Blue and retry.",
    )
}

pub fn receipt(document: &ProjectDocument, state_id: &str) -> Value {
    json!({
        "documentId": document.document_id(),
        "revision": document.revision(),
        "stateId": state_id,
    })
}

/// Console text is left out, because it can hold local paths and script output.
pub fn engine_status(connected: bool, playback: &str, document: Option<&str>) -> Value {
    json!({
        "connected": connected,
        "available": true,
        "playbackState": playback,
        "activeDocumentId": document,
        "consoleTail": [],
    })
}

/// The disk-profile CSD. The compiler gets no host, so nothing can run or read
/// a file. This may be slow: call it off the interface thread.
pub fn csd(document: &ProjectDocument) -> Result<String, Failure> {
    let csd = document.to_disk_csd().map_err(|error| {
        let reason = error.to_string();
        // The compiler's message names the file, so it is not passed on.
        if reason.contains("Audio asset unavailable") {
            return Failure::new(
                "UNSUPPORTED_CONTENT",
                "The CSD needs audio files, and this tool does not read them.",
            );
        }
        // Each compiler message that needs a script or command names its host.
        let code = if reason.contains("runtime") || reason.contains("Python host") {
            "EXECUTION_REQUIRED"
        } else {
            "UNSUPPORTED_CONTENT"
        };
        Failure::new(
            code,
            format!("Observation-only CSD generation failed: {reason}"),
        )
    })?;
    if csd.len() > RESPONSE_LIMIT {
        return Err(Failure::new(
            "RESPONSE_TOO_LARGE",
            format!(
                "Generated CSD ({} bytes) exceeds the {RESPONSE_LIMIT}-byte inspection limit.",
                csd.len()
            ),
        ));
    }
    Ok(csd)
}

/// The result of `generate_csd`, within the response limit.
pub fn csd_result(receipt: Value, csd: String) -> Result<Value, Failure> {
    bounded(
        json!({"receipt": receipt, "csd": csd, "diagnostics": []}),
        "Generated CSD response exceeds the inspection size limit.",
    )
}

pub fn summary(project: &Snapshot) -> Result<Value, Failure> {
    let props = project
        .document
        .project_properties()
        .map_err(|_| no_project())?;
    let state = if project.path.is_none() {
        "unsaved"
    } else if project.dirty {
        "modified"
    } else {
        "saved"
    };
    let instruments = instrument_rows(project.document)?;
    let mut layers = Vec::new();
    for (index, group) in project.document.score_timeline().iter().enumerate() {
        let kind = match group.kind {
            "poly" => "polyObject",
            "tracks" => "track",
            "patterns" => "patterns",
            _ => {
                return Err(Failure::new(
                    "UNSUPPORTED_CONTENT",
                    "Unsupported group type.",
                ));
            }
        };
        append_layers(
            &mut layers,
            &mut vec![index],
            &group.name,
            kind,
            &group.layers,
        )?;
    }
    bounded(
        json!({
            "receipt": receipt(project.document, &project.state_id),
            "title": props.title, "author": props.author, "notes": props.notes,
            "projectPath": project.path.map(|path| path.to_string_lossy()),
            "isDirty": project.dirty, "saveState": state,
            "instruments": instruments, "soundLayers": layers,
        }),
        "Reduce project metadata or inspect specific instruments or layers instead.",
    )
}

pub fn instruments(project: &Snapshot) -> Result<Value, Failure> {
    bounded(
        json!({
            "receipt": receipt(project.document, &project.state_id),
            "instruments": instrument_rows(project.document)?,
        }),
        "Use get_instrument with a specific instrumentId instead.",
    )
}

pub fn instrument(project: &Snapshot, id: &str) -> Result<Value, Failure> {
    let Some(found) = project
        .document
        .instrument_targets()
        .into_iter()
        .find(|item| item.arrangement_id == id)
    else {
        return Err(Failure::new(
            "NOT_FOUND",
            format!(
                "Instrument \"{id}\" was not found in the active project's arrangement. Read blue://project/instruments to list available IDs."
            ),
        ));
    };
    let kind = type_name(found.kind);
    let code = match kind {
        "GenericInstrument" => json!({
            "text": found.text.unwrap_or_default(),
            "globalOrc": found.global_orc.unwrap_or_default(),
            "globalSco": found.global_sco.unwrap_or_default(),
        }),
        "BlueSynthBuilder" => json!({
            "instrumentText": found.text.unwrap_or_default(),
            "alwaysOnInstrumentText": found.always_on.unwrap_or_default(),
            "globalOrc": found.global_orc.unwrap_or_default(),
            "globalSco": found.global_sco.unwrap_or_default(),
        }),
        _ => Value::Null,
    };
    bounded(
        json!({
            "receipt": receipt(project.document, &project.state_id),
            "id": found.arrangement_id, "name": found.name, "type": kind,
            "enabled": found.enabled, "code": code,
        }),
        "Instrument definition exceeds the inspection response size limit.",
    )
}

pub fn score_objects(project: &Snapshot, query: &ScoreObjectsQuery) -> Result<Value, Failure> {
    let layer = &query.layer;
    let mut entries = project
        .document
        .score_layer_entries(
            &layer.layer_group_path,
            layer.layer_index,
            MAX_SCORE_LAYER_OBJECTS,
        )
        .map_err(|error| match error {
            ScoreLayerInspectionError::MissingLayer => Failure::new(
                "NOT_FOUND",
                "The specified score layer was not found for the current project receipt. Read blue://project/summary to list current soundLayers.",
            ),
            ScoreLayerInspectionError::TooManyObjects => Failure::new(
                "RESPONSE_TOO_LARGE",
                format!(
                    "Score layer exceeds the {MAX_SCORE_LAYER_OBJECTS}-object inspection scan limit."
                ),
            ),
            ScoreLayerInspectionError::InvalidTiming => {
                Failure::new("UNSUPPORTED_CONTENT", "Score layer timing is unavailable.")
            }
        })?;
    if let (Some(start), Some(end)) = (query.start, query.end) {
        entries.retain(|entry| {
            let position = entry.start_beat;
            position < end
                && if entry.duration_beats <= 0. {
                    position >= start
                } else {
                    position + entry.duration_beats > start
                }
        });
    }
    entries.sort_unstable_by(|left, right| {
        // Timing is finite. Equal authored starts, including signed zero,
        // retain their placement order.
        left.start_beat
            .partial_cmp(&right.start_beat)
            .unwrap()
            .then_with(|| left.object_index.cmp(&right.object_index))
    });
    let mut text_bytes = 0;
    let mut objects = Vec::new();
    for entry in entries.iter().skip(query.offset).take(query.limit) {
        // Stop before a page that is already too large is copied.
        text_bytes += entry.name.len() + entry.text.map_or(0, str::len);
        if text_bytes > RESPONSE_LIMIT {
            return Err(too_large(
                text_bytes,
                "Reduce limit or narrow the beat range.",
            ));
        }
        let mut object = json!({
            "locator": {
                "layerGroupPath": layer.layer_group_path,
                "layerIndex": layer.layer_index,
                "objectIndex": entry.object_index,
            },
            "type": type_name(entry.kind),
            "name": entry.name,
            "start": entry.start_beat,
            "duration": entry.duration_beats,
        });
        if let Some(text) = entry.text {
            object["text"] = text.into();
        }
        objects.push(object);
    }
    let next = query.offset.saturating_add(objects.len());
    bounded(
        json!({
            "receipt": receipt(project.document, &project.state_id),
            "objects": objects,
            "nextOffset": (next < entries.len()).then_some(next),
        }),
        "Reduce limit or narrow the beat range.",
    )
}

fn type_name(kind: &str) -> &str {
    kind.rsplit('.').next().unwrap_or("Unknown")
}

fn instrument_rows(document: &ProjectDocument) -> Result<Vec<Value>, Failure> {
    let instruments = document.instrument_targets();
    if instruments.len() > MAX_INSTRUMENTS {
        return Err(Failure::new(
            "RESPONSE_TOO_LARGE",
            format!(
                "Arrangement exceeds the maximum inspection limit of {MAX_INSTRUMENTS} instruments."
            ),
        ));
    }
    Ok(instruments
        .into_iter()
        .map(|item| {
            json!({
                "id": item.arrangement_id, "name": item.name,
                "type": type_name(item.kind), "enabled": item.enabled,
            })
        })
        .collect())
}

fn append_layers(
    rows: &mut Vec<Value>,
    path: &mut Vec<usize>,
    name: &str,
    kind: &str,
    layers: &[TimelineLayer],
) -> Result<(), Failure> {
    if path.len() > 2 * MAX_POLY_DEPTH + 1 {
        return Err(Failure::new(
            "RESPONSE_TOO_LARGE",
            format!("Score nesting depth exceeds the inspection limit ({MAX_POLY_DEPTH})."),
        ));
    }
    for (i, layer) in layers.iter().enumerate() {
        if rows.len() >= MAX_SOUND_LAYERS {
            return Err(Failure::new(
                "RESPONSE_TOO_LARGE",
                format!(
                    "Project exceeds the maximum inspection limit of {MAX_SOUND_LAYERS} sound layers."
                ),
            ));
        }
        rows.push(json!({
            "layerGroupPath": path, "layerIndex": i, "name": layer.name, "groupName": name,
            "groupType": kind, "muted": layer.muted, "solo": layer.solo,
        }));
        if kind == "polyObject" {
            for (j, object) in layer
                .objects
                .iter()
                .enumerate()
                .filter(|(_, object)| !object.layers.is_empty())
            {
                path.extend([i, j]);
                append_layers(rows, path, &object.name, kind, &object.layers)?;
                path.truncate(path.len() - 2);
            }
        }
    }
    Ok(())
}

fn too_large(bytes: usize, guidance: &str) -> Failure {
    Failure::new(
        "RESPONSE_TOO_LARGE",
        format!(
            "Inspection response ({bytes} bytes) exceeds the {RESPONSE_LIMIT}-byte limit. {guidance}"
        ),
    )
}

pub(super) fn bounded(value: Value, guidance: &str) -> Result<Value, Failure> {
    let bytes = serde_json::to_vec(&value)
        .map_err(|_| Failure::new("UNSUPPORTED_CONTENT", "Could not encode the result."))?
        .len();
    if bytes > RESPONSE_LIMIT {
        return Err(too_large(bytes, guidance));
    }
    Ok(value)
}
