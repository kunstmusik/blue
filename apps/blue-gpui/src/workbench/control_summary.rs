use super::{Playback, Workbench};
use blue_data::project::TimelineLayer;
use gpui_kit::{AnyWindowHandle, App, Context, Window};
use serde_json::{Value, json};

const TOO_LARGE: &str = "Project exceeds the local inspection limit.";
const UNAVAILABLE: &str = "No editable project is selected.";

impl Workbench {
    pub(crate) fn select_for_control(&self, source: AnyWindowHandle, cx: &mut Context<Self>) {
        if matches!(&self.playback,Playback::Project(editor) if editor.read(cx).history().is_some())
        {
            crate::controls::select(cx.weak_entity(), self.main_window, source, cx);
        } else {
            crate::controls::clear(cx);
        }
    }

    pub(crate) fn owns_control_frame(&self, window: &Window, cx: &App) -> bool {
        self.frames.owns_content(window, cx)
            || crate::window_content_id(window, cx)
                .is_some_and(|id| self.effects.contains(window.window_handle(), id))
    }

    pub(crate) fn control_frames(&self) -> Vec<AnyWindowHandle> {
        self.frames
            .control_windows()
            .chain(self.effects.control_windows())
            .collect()
    }

    // Only canonical data enters inspection. Never flush a draft or compile a score.
    pub(crate) fn control_summary(&self, cx: &App) -> Result<Value, String> {
        let Playback::Project(editor) = &self.playback else {
            return Err(UNAVAILABLE.into());
        };
        let editor = editor.read(cx);
        let history = editor.history().ok_or(UNAVAILABLE)?;
        let doc = history.document();
        let props = editor.project_properties().ok_or(UNAVAILABLE)?;
        let path = editor.path();
        let dirty = history.dirty();
        let state = if path.is_none() {
            "unsaved"
        } else if dirty {
            "modified"
        } else {
            "saved"
        };
        let instruments = doc.instrument_targets();
        if instruments.len() > 2000 {
            return Err(TOO_LARGE.into());
        }
        let instruments = instruments
            .into_iter()
            .map(|i| {
                json!({
                    "id":i.arrangement_id, "name":i.name, "type":i.kind.rsplit('.').next().unwrap_or("Unknown"), "enabled":i.enabled
                })
            })
            .collect::<Vec<_>>();
        let mut layers = Vec::new();
        for (index, group) in doc.score_timeline().iter().enumerate() {
            let kind = match group.kind {
                "poly" => "polyObject",
                "tracks" => "track",
                "patterns" => "patterns",
                _ => return Err("Unsupported group type.".into()),
            };
            append_layers(
                &mut layers,
                &mut vec![index],
                &group.name,
                kind,
                &group.layers,
            )?;
        }
        let result = json!({
            "receipt": { "documentId":doc.document_id(), "revision":doc.revision(),
                "stateId":format!("{}:{}",doc.document_id(),history.applied_entry_id()) },
            "title":props.title, "author":props.author, "notes":props.notes,
            "projectPath":path.map(|p|p.to_string_lossy()), "isDirty":dirty,"saveState":state,
            "instruments":instruments, "soundLayers":layers,
        });
        if serde_json::to_vec(&result).map_err(|_| TOO_LARGE)?.len() > 1024 * 1024 {
            return Err(TOO_LARGE.into());
        }
        Ok(result)
    }
}

fn append_layers(
    rows: &mut Vec<Value>,
    path: &mut Vec<usize>,
    name: &str,
    kind: &str,
    layers: &[TimelineLayer],
) -> Result<(), String> {
    if path.len() > 65 {
        return Err(TOO_LARGE.into());
    }
    for (i, layer) in layers.iter().enumerate() {
        if rows.len() >= 2000 {
            return Err(TOO_LARGE.into());
        }
        rows.push(json!({
            "layerGroupPath":path,"layerIndex":i,"name":layer.name,"groupName":name,
            "groupType":kind,"muted":layer.muted,"solo":layer.solo
        }));
        if kind == "polyObject" {
            for (j, object) in layer
                .objects
                .iter()
                .enumerate()
                .filter(|(_, o)| !o.layers.is_empty())
            {
                path.extend([i, j]);
                append_layers(rows, path, &object.name, kind, &object.layers)?;
                path.truncate(path.len() - 2);
            }
        }
    }
    Ok(())
}
