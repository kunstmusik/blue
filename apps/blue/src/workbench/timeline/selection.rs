//! Hit testing and commands for the visible score surface.
use super::*;
use crate::workbench::library_transfer::{self, Transfer};
use blue_data::project::{InstrumentClipboard, LayerKey};
use blue_host::libraries::LibraryType;
use std::{cell::RefCell, rc::Rc};

pub(in crate::workbench) struct SelectScores(pub Vec<String>);

#[derive(Clone)]
pub(in crate::workbench) enum ScoreClipboardRequest {
    Copy,
    Cut,
    Delete,
    Paste {
        layer: String,
        start: f64,
        generation: u64,
    },
    PasteAsPolyObject {
        layer: String,
        start: f64,
        generation: u64,
    },
    ReplaceWithBuffer {
        generation: u64,
    },
    PasteAudioClip {
        layer: String,
        start: f64,
        generation: u64,
    },
    PasteBsbAsMachine {
        layer: String,
        start: f64,
        value: Box<Transfer>,
    },
    PasteLibrary(Box<LibraryPaste>),
}

#[derive(Clone)]
pub(in crate::workbench) struct ClipboardCommand {
    pub document: String,
    pub revision: u32,
    pub targets: Vec<String>,
    pub request: ScoreClipboardRequest,
}

#[derive(Clone)]
pub(in crate::workbench) struct LibraryPaste {
    pub host: AnyWindowHandle,
    pub layer: String,
    pub start: f64,
    pub value: Transfer,
    root: EntityId,
    path: Vec<PlacementKey>,
    inspected: Option<PlacementKey>,
    from_clipboard: bool,
}

impl LibraryPaste {
    pub fn source_current(&self, cx: &App) -> bool {
        if self.from_clipboard {
            library_transfer::is_current(&self.value, cx)
        } else {
            self.value.valid(cx)
        }
    }
}

#[derive(Clone)]
pub(super) struct PastePoint {
    pub(super) layer: String,
    pub(super) start: f64,
}

#[derive(Clone)]
pub(super) struct BarHit {
    pub(super) target: String,
    pub(super) start: f64,
    pub(super) duration: f64,
    pub(super) accepts_track: bool,
    pub(super) bounds: Bounds<Pixels>,
}

#[derive(Clone)]
pub(super) struct ScoreRow {
    pub(super) layer: LayerKey,
    pub(super) eligible: bool,
    pub(super) track: bool,
    pub(super) bounds: Bounds<Pixels>,
    pub(super) bars: Vec<BarHit>,
}

/// Bounds are sampled from the same frame that installed the press handler.
/// A gesture retains that frame's rows and applies the subsequent scroll delta.
#[derive(Clone, Default)]
pub(super) struct ScoreLayout(Rc<RefCell<Vec<ScoreRow>>>);

impl ScoreLayout {
    pub(super) fn layer_bounds(&self, key: &LayerKey) -> Option<Bounds<Pixels>> {
        self.0
            .borrow()
            .iter()
            .find(|row| row.layer == *key)
            .map(|row| row.bounds)
    }

    pub(super) fn measure_row(
        &self,
        layer: LayerKey,
        eligible: bool,
        track: bool,
        bars: Vec<BarHit>,
    ) -> impl IntoElement + use<> {
        let rows = self.0.clone();
        canvas(
            move |bounds, _, _| {
                rows.borrow_mut().push(ScoreRow {
                    layer,
                    eligible,
                    track,
                    bounds,
                    bars: bars
                        .into_iter()
                        .map(|bar| BarHit {
                            bounds: bar.bounds + bounds.origin,
                            ..bar
                        })
                        .collect(),
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn rows(&self) -> Vec<ScoreRow> {
        self.0.borrow().clone()
    }
}

pub(super) fn toggle(mut selected: Vec<String>, target: String) -> Vec<String> {
    if let Some(index) = selected.iter().position(|id| id == &target) {
        selected.remove(index);
    } else {
        selected.insert(0, target);
    }
    selected
}

pub(super) fn spanning(a: Point<Pixels>, b: Point<Pixels>) -> Bounds<Pixels> {
    Bounds {
        origin: point(a.x.min(b.x), a.y.min(b.y)),
        size: size((a.x - b.x).abs(), (a.y - b.y).abs()),
    }
}

pub(super) fn object_selection_target(item: &TimelineObject) -> String {
    item.target
        .clone()
        .unwrap_or_else(|| item.key.to_opaque_id())
}

impl Timeline {
    pub(super) fn additive_selection(&self, cx: &App) -> Vec<String> {
        let mut selected = self.visible_selection(cx);
        // A plain clip click opens its inspector without filling score_selection.
        // Promote that visible clip only for explicit additive selection.
        if selected.is_empty()
            && self.project.read(cx).score_selection().is_empty()
            && let Some(clip) = self.project.read(cx).selected_track_clip()
            && self.placement_mode()
            && self.path.is_empty()
            && self.track_clip(clip).is_some()
        {
            selected.push(clip.to_owned());
        }
        selected
    }

    pub(super) fn visible_selection(&self, cx: &App) -> Vec<String> {
        let mut selected = self.project.read(cx).score_selection().to_vec();
        if !self.placement_mode() {
            return Vec::new();
        }
        if !selected.is_empty() {
            let layers = self.sections();
            selected.retain(|id| {
                layers
                    .iter()
                    .filter(|section| section.placement_enabled)
                    .any(|section| {
                        section
                            .layers
                            .iter()
                            .filter(|l| l.accepts_new_phrase)
                            .any(|l| {
                                l.objects
                                    .iter()
                                    .any(|object| object_selection_target(object) == *id)
                                    || l.clips.iter().any(|clip| clip.key.to_opaque_id() == *id)
                            })
                    })
            });
        }
        selected
    }

    pub(super) fn paste_point(
        &self,
        axis: Axis,
        layer: String,
        x: Pixels,
        window: &Window,
        cx: &App,
    ) -> Option<PastePoint> {
        let transport = self.project.read(cx).transport()?;
        let start = self.creation_beat(axis, transport, x, window);
        Some(PastePoint { layer, start })
    }

    fn paste_layer_visible(&self, layer: &str) -> bool {
        self.sections()
            .iter()
            .filter(|section| section.placement_enabled)
            .any(|section| {
                section
                    .layers
                    .iter()
                    .any(|l| l.accepts_new_phrase && l.key.to_opaque_id() == layer)
            })
    }

    pub(super) fn revalidate_paste_target(&mut self) {
        if self
            .paste_point
            .as_ref()
            .is_some_and(|point| !self.paste_layer_visible(&point.layer))
        {
            self.paste_point = None;
        }
    }

    pub(super) fn paste_command(
        &self,
        point: &PastePoint,
        window: &Window,
        cx: &App,
    ) -> Option<ScoreClipboardRequest> {
        let project = self.project.read(cx);
        let document = &project.transport()?.patch.document;
        if !self.placement_mode() || !self.paste_layer_visible(&point.layer) {
            return None;
        }
        // Only a Track layer holds audio.
        if let Some(clip) = library_transfer::clip(cx).filter(|clip| clip.is_audio()) {
            let track_layer = self
                .groups
                .iter()
                .filter(|group| group.kind == "tracks")
                .flat_map(|group| &group.layers)
                .any(|layer| layer.key.to_opaque_id() == point.layer);
            return (clip.document == *document && track_layer).then(|| {
                ScoreClipboardRequest::PasteAudioClip {
                    layer: point.layer.clone(),
                    start: point.start,
                    generation: library_transfer::generation(cx),
                }
            });
        }
        if project.has_score_clipboard() && library_transfer::allows_score_clipboard(document, cx) {
            return Some(ScoreClipboardRequest::Paste {
                layer: point.layer.clone(),
                start: point.start,
                generation: library_transfer::generation(cx),
            });
        }
        self.library_paste(point, library_transfer::current(cx)?, true, window, cx)
    }

    pub(super) fn paste_as_poly_command(
        &self,
        point: &PastePoint,
        cx: &App,
    ) -> Option<ScoreClipboardRequest> {
        let project = self.project.read(cx);
        let document = &project.transport()?.patch.document;
        (self.placement_mode()
            && self.paste_layer_visible(&point.layer)
            && project.has_score_clipboard()
            && library_transfer::allows_score_clipboard(document, cx))
        .then(|| ScoreClipboardRequest::PasteAsPolyObject {
            layer: point.layer.clone(),
            start: point.start,
            generation: library_transfer::generation(cx),
        })
    }

    pub(super) fn paste_bsb_command(
        &self,
        point: &PastePoint,
        cx: &App,
    ) -> Option<ScoreClipboardRequest> {
        let project = self.project.read(cx);
        let document = &project.transport()?.patch.document;
        let value = library_transfer::current(cx)?;
        if self.placement_mode()
            && self.paste_layer_visible(&point.layer)
            && value.kind == LibraryType::Instrument
            && value.can_paste_into(document)
            && InstrumentClipboard::from_library_xml(&value.xml)
                .is_ok_and(|instrument| instrument.is_blue_synth_builder())
        {
            Some(ScoreClipboardRequest::PasteBsbAsMachine {
                layer: point.layer.clone(),
                start: point.start,
                value: Box::new(value),
            })
        } else {
            None
        }
    }

    pub(super) fn accepts_library_paste(&self, value: &Transfer, cx: &App) -> bool {
        value.kind == LibraryType::SoundObject
            && value.valid(cx)
            && self.project.read(cx).transport().is_some_and(|transport| {
                value.can_paste_into(&transport.patch.document)
                    && (!value.xml.is_empty()
                        || value
                            .project
                            .as_ref()
                            .is_some_and(|(document, _)| document == &transport.patch.document))
            })
    }

    pub(super) fn library_paste(
        &self,
        point: &PastePoint,
        value: Transfer,
        from_clipboard: bool,
        window: &Window,
        cx: &App,
    ) -> Option<ScoreClipboardRequest> {
        if !self.curve_host(window, cx) || !self.accepts_library_paste(&value, cx) {
            return None;
        }
        let paste = LibraryPaste {
            host: window.window_handle(),
            layer: point.layer.clone(),
            start: point.start,
            value,
            root: crate::window_content_id(window, cx)?,
            path: self.path.clone(),
            inspected: self.project.read(cx).inspected_object().cloned(),
            from_clipboard,
        };
        self.library_destination_current(&paste, window, cx)
            .then_some(ScoreClipboardRequest::PasteLibrary(Box::new(paste)))
    }

    pub(in crate::workbench) fn library_destination_current(
        &self,
        paste: &LibraryPaste,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.placement_mode()
            && paste.host == window.window_handle()
            && crate::window_content_id(window, cx) == Some(paste.root)
            && self.path == paste.path
            && self.project.read(cx).inspected_object() == paste.inspected.as_ref()
            && self.gesture.is_none()
            && self.placement.is_none()
            && self.layer_activity.is_none()
            && self.marker_activity.is_none()
            && self.paste_layer_visible(&paste.layer)
    }

    pub(in crate::workbench) fn copied_name(&self, target: &str) -> Option<String> {
        self.sections()
            .into_iter()
            .filter(|section| section.placement_enabled)
            .flat_map(|section| section.layers)
            .filter(|layer| layer.accepts_new_phrase)
            .flat_map(|layer| &layer.objects)
            .find(|item| {
                item.target.as_deref() == Some(target) || item.key.to_opaque_id() == target
            })
            .map(|item| {
                if item.name.is_empty() {
                    item.kind.rsplit('.').next().unwrap_or(item.kind).to_owned()
                } else {
                    item.name.clone()
                }
            })
    }

    pub(super) fn clipboard_command(
        &self,
        request: ScoreClipboardRequest,
        targets: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.placement_mode() {
            return;
        }
        let Some(transport) = self.project.read(cx).transport() else {
            return;
        };
        if targets.is_empty()
            && !matches!(
                request,
                ScoreClipboardRequest::Paste { .. }
                    | ScoreClipboardRequest::PasteAsPolyObject { .. }
                    | ScoreClipboardRequest::PasteAudioClip { .. }
                    | ScoreClipboardRequest::PasteBsbAsMachine { .. }
                    | ScoreClipboardRequest::PasteLibrary(_)
            )
        {
            return;
        }
        cx.emit(ClipboardCommand {
            document: transport.patch.document.clone(),
            revision: transport.patch.revision,
            targets,
            request,
        });
    }

    pub(super) fn focus_track_copy(
        &mut self,
        target: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(transport) = self.project.read(cx).transport() {
            self.track_copy_target = Some((target, transport.patch.revision));
            window.focus(&self.track_copy_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn is_track_copy_target(&self, target: &str, cx: &App) -> bool {
        if target.starts_with("clip:") && self.audio_gesture.is_none() {
            let project = self.project.read(cx);
            return project.score_selection().len() <= 1
                && project.selected_track_clip() == Some(target);
        }
        self.track_copy_target
            .as_ref()
            .is_some_and(|(key, revision)| {
                key == target
                    && self
                        .project
                        .read(cx)
                        .transport()
                        .is_some_and(|transport| transport.patch.revision == *revision)
            })
    }

    pub(super) fn score_shortcut(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        // The waveform's temporary copy focus is only a drag capture.
        // Never publish the pressed member of a group before release.
        if self.audio_gesture.is_some() {
            return;
        }
        let active_gesture = self.stroke.is_some()
            || self.placement.is_some()
            || self.layer_activity.is_some()
            || self.marker_activity.is_some();
        if !modifiers.modified() && !active_gesture && self.placement_focus.is_focused(window) {
            let action: Option<Box<dyn Action>> = match event.keystroke.key.as_str() {
                "[" => Some(Box::new(crate::PreviousMarker)),
                "]" => Some(Box::new(crate::NextMarker)),
                _ => None,
            };
            if let Some(action) = action {
                cx.stop_propagation();
                let focus = self.placement_focus.clone();
                window.defer(cx, move |window, cx| {
                    if focus.is_focused(window) {
                        window.dispatch_action(action, cx);
                    }
                });
                return;
            }
        }
        if self.track_copy_focus.is_focused(window) {
            if self.placement_mode()
                && self.curve_host(window, cx)
                && modifiers.secondary(cx)
                && !modifiers.alt
                && !modifiers.shift
                && event.keystroke.key.as_str() == "c"
                && let Some(target) = self
                    .project
                    .read(cx)
                    .selected_track_clip()
                    .map(str::to_owned)
                    .or_else(|| self.track_copy_target.as_ref().map(|(id, _)| id.clone()))
                && self.is_track_copy_target(&target, cx)
            {
                cx.stop_propagation();
                self.clipboard_command(ScoreClipboardRequest::Copy, vec![target.clone()], cx);
            }
            return;
        }
        // Marker and layer fields also live in this pane. Only the score
        // surface itself owns these shortcuts.
        if !self.placement_mode() || !self.placement_focus.is_focused(window) || active_gesture {
            return;
        }
        let request = match (modifiers.secondary(cx), event.keystroke.key.as_str()) {
            (true, "c") if !modifiers.alt && !modifiers.shift => Some(ScoreClipboardRequest::Copy),
            (true, "x") if !modifiers.alt && !modifiers.shift => Some(ScoreClipboardRequest::Cut),
            (true, "v") if !modifiers.alt && !modifiers.shift => self
                .paste_point
                .as_ref()
                .and_then(|point| self.paste_command(point, window, cx)),
            (false, "backspace" | "delete") if !modifiers.modified() => {
                Some(ScoreClipboardRequest::Delete)
            }
            _ => None,
        };
        if let Some(request) = request {
            cx.stop_propagation();
            let selected = self.visible_selection(cx);
            // A partly hidden selection must not silently edit only the visible rows.
            if selected.len() == self.project.read(cx).score_selection().len()
                && !self.project.read(cx).multi_selection_with_clips()
            {
                self.clipboard_command(request, selected, cx);
            }
        }
    }
}
