//! Hit testing and commands for the visible score surface.
use super::*;
use blue_data::project::LayerKey;
use std::{cell::RefCell, rc::Rc};

pub(in crate::workbench) struct SelectScores(pub Vec<String>);

#[derive(Clone)]
pub(in crate::workbench) enum ScoreClipboardRequest {
    Copy,
    Cut,
    Delete,
    Paste { layer: String, start: f64 },
}

pub(in crate::workbench) struct ClipboardCommand {
    pub document: String,
    pub revision: u32,
    pub targets: Vec<String>,
    pub request: ScoreClipboardRequest,
}

#[derive(Clone)]
pub(super) struct PastePoint {
    layer: String,
    start: f64,
}

#[derive(Clone)]
pub(super) struct BarHit {
    pub(super) target: String,
    pub(super) start: f64,
    pub(super) duration: f64,
    pub(super) bounds: Bounds<Pixels>,
}

#[derive(Clone)]
pub(super) struct ScoreRow {
    pub(super) layer: LayerKey,
    pub(super) eligible: bool,
    pub(super) bounds: Bounds<Pixels>,
    pub(super) bars: Vec<BarHit>,
}

/// Bounds are sampled from the same frame that installed the press handler.
/// A gesture retains that frame's rows and applies the subsequent scroll delta.
#[derive(Clone, Default)]
pub(super) struct ScoreLayout(Rc<RefCell<Vec<ScoreRow>>>);

impl ScoreLayout {
    pub(super) fn measure_row(
        &self,
        layer: LayerKey,
        eligible: bool,
        bars: Vec<BarHit>,
    ) -> impl IntoElement + use<> {
        let rows = self.0.clone();
        canvas(
            move |bounds, _, _| {
                rows.borrow_mut().push(ScoreRow {
                    layer,
                    eligible,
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

impl Timeline {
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
                                    .any(|object| object.target.as_ref() == Some(id))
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
        let beat = self.pointer_beat(axis, x, window);
        let start = transport.snap_creation_beat_at_scale(beat, axis.pixels_per_beat());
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
        cx: &App,
    ) -> Option<ScoreClipboardRequest> {
        let project = self.project.read(cx);
        if !self.placement_mode()
            || !project.has_score_clipboard()
            || !self.paste_layer_visible(&point.layer)
        {
            return None;
        }
        Some(ScoreClipboardRequest::Paste {
            layer: point.layer.clone(),
            start: point.start,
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
        if targets.is_empty() && !matches!(request, ScoreClipboardRequest::Paste { .. }) {
            return;
        }
        cx.emit(ClipboardCommand {
            document: transport.patch.document.clone(),
            revision: transport.patch.revision,
            targets,
            request,
        });
    }

    pub(super) fn score_shortcut(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Marker and layer fields also live in this pane. Only the score
        // surface itself owns these shortcuts.
        if !self.placement_mode()
            || !self.placement_focus.is_focused(window)
            || self.placement.is_some()
            || self.layer_activity.is_some()
            || self.marker_activity.is_some()
        {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let request = match (modifiers.secondary(cx), event.keystroke.key.as_str()) {
            (true, "c") if !modifiers.alt && !modifiers.shift => Some(ScoreClipboardRequest::Copy),
            (true, "x") if !modifiers.alt && !modifiers.shift => Some(ScoreClipboardRequest::Cut),
            (true, "v") if !modifiers.alt && !modifiers.shift => self
                .paste_point
                .as_ref()
                .and_then(|point| self.paste_command(point, cx)),
            (false, "backspace" | "delete") if !modifiers.modified() => {
                Some(ScoreClipboardRequest::Delete)
            }
            _ => None,
        };
        if let Some(request) = request {
            cx.stop_propagation();
            self.clipboard_command(request, self.visible_selection(cx), cx);
        }
    }
}
