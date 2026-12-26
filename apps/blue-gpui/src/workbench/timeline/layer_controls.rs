//! Layer header controls following the Electron SoundLayerHeader and
//! PatternLayerHeader at 823e164ac. Timeline owns local drafts and previews;
//! the project editor owns every durable publication.
use super::*;
use crate::color_picker::{ColorChosen, ColorPicker, parse_hex};
use blue_data::project::{LayerEdit, LayerKey, LayerPatch};
use gpui_kit::component::input::{InputEvent, InputState};

pub(super) const MIN_HEIGHT: i64 = 22;
const MAX_HEIGHT: i64 = 660;
pub(super) mod automation;
mod header;
mod instrument;
mod resize;
pub(super) use header::{LayerContext, LayerHeader, LayerPosition};
use resize::ResizeEdge;

#[derive(Clone, PartialEq)]
pub(super) struct LayerScope {
    document: String,
    revision: u32,
    target: LayerKey,
    path: Vec<PlacementKey>,
}

pub(super) struct LayerActivity {
    scope: LayerScope,
    mode: LayerMode,
    _escape: Subscription,
}

enum LayerMode {
    Draft {
        kind: DraftKind,
        input: Entity<InputState>,
        _events: Subscription,
        color: Option<ColorDraft>,
    },
    Resize {
        space: DragSpace,
        viewport: Bounds<Pixels>,
        scroll: Point<Pixels>,
        origin: Pixels,
        edge: ResizeEdge,
        preview: u64,
        _guard: DragGuard,
    },
}

struct ColorDraft {
    picker: Entity<ColorPicker>,
    placement: PickerPlacement,
    _chosen: Subscription,
    _activation: Subscription,
}

#[derive(PartialEq)]
struct PickerPlacement {
    rem: Pixels,
    window: Size<Pixels>,
    viewport: Bounds<Pixels>,
    scroll: Point<Pixels>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum DraftKind {
    Name,
    Color,
    Height,
}

impl DraftKind {
    fn edit(self, value: &str, layer: &TimelineLayer) -> Option<LayerEdit> {
        let value = value.trim();
        match self {
            Self::Name if !value.is_empty() && value != layer.name => {
                Some(LayerEdit::Rename { name: value.into() })
            }
            Self::Color => {
                let color = parse_hex(value)?;
                (color != display_color(layer)).then_some(set_color(color))
            }
            Self::Height => {
                let height: i64 = value.parse().ok()?;
                ((MIN_HEIGHT..=MAX_HEIGHT).contains(&height) && height as u64 != layer.height)
                    .then_some(LayerEdit::SetHeight { height })
            }
            _ => None,
        }
    }
}

fn display_color(layer: &TimelineLayer) -> u32 {
    layer.background_color as u32 & 0xffffff
}

fn set_color(rgb: u32) -> LayerEdit {
    LayerEdit::SetColor {
        color: i64::from(0xff000000 | rgb),
    }
}

impl Timeline {
    pub(super) fn scope_for_layer(&self, layer: &TimelineLayer, cx: &App) -> Option<LayerScope> {
        self.layer_identity(layer, cx)
            .filter(|_| self.project.read(cx).can_set_range(cx))
    }

    /// The layer's scope even while nothing can be committed, for controls
    /// that stay in place.
    fn layer_identity(&self, layer: &TimelineLayer, cx: &App) -> Option<LayerScope> {
        let p = self.project.read(cx);
        let t = p.transport()?;
        Some(LayerScope {
            document: t.patch.document.clone(),
            revision: t.patch.revision,
            target: layer.key.clone(),
            path: self.path.clone(),
        })
    }

    fn layer_in_scope(&self, scope: &LayerScope, cx: &App) -> Option<&TimelineLayer> {
        let p = self.project.read(cx);
        if self.path != scope.path
            || !p.can_set_range(cx)
            || !p.transport().is_some_and(|t| {
                t.patch.document == scope.document && t.patch.revision == scope.revision
            })
        {
            return None;
        }
        self.sections()
            .into_iter()
            .flat_map(|s| s.layers)
            .find(|layer| layer.key == scope.target)
    }

    fn layer_patch(&self, scope: &LayerScope, op: LayerEdit, cx: &App) -> Option<LayerPatch> {
        self.layer_in_scope(scope, cx)?;
        let document = self.project.read(cx).history()?.document();
        Some(document.layer_patch(scope.target.to_opaque_id(), op))
    }

    pub(super) fn commit_layer(&self, scope: &LayerScope, op: LayerEdit, cx: &mut Context<Self>) {
        if let Some(patch) = self.layer_patch(scope, op, cx) {
            cx.emit(ProjectOperation::Layer(patch));
        }
    }

    pub(in crate::workbench) fn layer_renaming(&self) -> bool {
        self.layer_activity.as_ref().is_some_and(|activity| {
            matches!(
                activity.mode,
                LayerMode::Draft {
                    kind: DraftKind::Name | DraftKind::Height,
                    ..
                }
            )
        })
    }

    pub(in crate::workbench) fn layer_draft_patch(&self, cx: &App) -> Option<LayerPatch> {
        let activity = self.layer_activity.as_ref()?;
        let LayerMode::Draft {
            kind, input, color, ..
        } = &activity.mode
        else {
            return None;
        };
        if color
            .as_ref()
            .is_some_and(|draft| draft.picker.read(cx).slider_pending())
        {
            return None;
        }
        let layer = self.layer_in_scope(&activity.scope, cx)?;
        let op = kind.edit(input.read(cx).value().as_ref(), layer)?;
        self.layer_patch(&activity.scope, op, cx)
    }

    pub(in crate::workbench) fn finish_layer_activity(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(activity) = self.layer_activity.take() else {
            return;
        };
        if let LayerMode::Draft { kind, input, .. } = activity.mode
            && kind != DraftKind::Color
            && input.focus_handle(cx).is_focused(window)
        {
            window.focus(&self.placement_focus, cx);
        }
        cx.notify();
    }

    pub(super) fn cancel_layer_activity(&mut self, cx: &mut Context<Self>) {
        if self.layer_activity.take().is_some() {
            cx.notify();
        }
    }

    // A press elsewhere settles a name entry before starting a conflicting
    // interaction. Color/height drafts and resize previews can be discarded.
    fn settle_layer_on_press(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let patch = self.layer_activity.as_ref().and_then(|activity| {
            matches!(
                activity.mode,
                LayerMode::Draft {
                    kind: DraftKind::Name,
                    ..
                }
            )
            .then(|| self.layer_draft_patch(cx))
            .flatten()
        });
        self.finish_layer_activity(window, cx);
        if let Some(patch) = patch {
            cx.emit(ProjectOperation::Layer(patch));
            true
        } else {
            false
        }
    }

    pub(super) fn settle_timeline_draft_on_press(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.settle_marker_rename_on_click(window, cx) || self.settle_layer_on_press(window, cx)
    }

    fn prepare_layer_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.settle_timeline_draft_on_press(window, cx) {
            return false;
        }
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_placement(cx);
        self.cancel_curve_gesture(cx);
        self.cancel_multi_line(cx);
        self.structure_generation += 1;
        self.cancel_automation(cx);
        true
    }

    fn layer_escape(&self, window: &Window, cx: &mut Context<Self>) -> Subscription {
        let timeline = cx.weak_entity();
        let own_window = window.window_handle();
        cx.intercept_keystrokes(move |e, w, cx| {
            if e.keystroke.key == "escape"
                && !e.keystroke.modifiers.shift
                && w.window_handle() == own_window
            {
                let _ = timeline.update(cx, |s, cx| {
                    if s.layer_activity.is_some() {
                        s.finish_layer_activity(w, cx);
                        cx.stop_propagation();
                    }
                });
            }
        })
    }

    pub(super) fn start_layer_draft(
        &mut self,
        scope: &LayerScope,
        kind: DraftKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inline_draft_blocked(cx) || !self.prepare_layer_input(window, cx) {
            return;
        }
        let Some(layer) = self.layer_in_scope(scope, cx) else {
            return;
        };
        if kind == DraftKind::Height && layer.default_height.is_none() {
            return;
        }
        let value = match kind {
            DraftKind::Name => layer.name.clone(),
            DraftKind::Color => format!("#{:06x}", display_color(layer)),
            DraftKind::Height => layer.height.to_string(),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let events = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            move |s, input, event, window, cx| {
                let enter = matches!(event, InputEvent::PressEnter { .. });
                if !(enter || matches!(event, InputEvent::Blur) && kind != DraftKind::Color) {
                    return;
                }
                if s.layer_activity.as_ref().is_some_and(|activity| {
                matches!(&activity.mode, LayerMode::Draft { input: active, .. } if active == input)
            }) {
                let patch = s.layer_draft_patch(cx);
                // Keep an invalid color/height entry open on Enter for correction.
                if enter && patch.is_none() && kind != DraftKind::Name {
                    return;
                }
                s.finish_layer_activity(window, cx);
                if let Some(patch) = patch {
                    cx.emit(ProjectOperation::Layer(patch));
                }
            }
            },
        );
        let color = if kind == DraftKind::Color {
            let picker = cx.new(|cx| ColorPicker::new(input.clone(), window, cx));
            let target = scope.clone();
            let chosen = crate::workbench::listeners::listen(
                cx,
                &picker,
                window,
                move |s, picker, event: &ColorChosen, window, cx| {
                    s.invalidate_layer_activity(window, cx);
                    if s.color_picker(&target.target) == Some(picker) {
                        s.finish_layer_activity(window, cx);
                        s.commit_layer(&target, set_color(event.0), cx);
                    }
                },
            );
            Some(ColorDraft {
                picker,
                placement: self.picker_placement(window),
                _chosen: chosen,
                _activation: cx.observe_window_activation(window, |s, window, cx| {
                    if !window.is_window_active() {
                        s.finish_layer_activity(window, cx);
                    }
                }),
            })
        } else {
            None
        };
        if kind != DraftKind::Color {
            self.layer_more = None;
        }
        self.layer_activity = Some(LayerActivity {
            scope: scope.clone(),
            mode: LayerMode::Draft {
                kind,
                input: input.clone(),
                _events: events,
                color,
            },
            _escape: self.layer_escape(window, cx),
        });
        if kind != DraftKind::Color {
            input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        }
        cx.notify();
    }

    pub(super) fn draft_input(
        &self,
        layer: &TimelineLayer,
        kind: DraftKind,
    ) -> Option<&Entity<InputState>> {
        let activity = self.layer_activity.as_ref()?;
        let LayerMode::Draft {
            kind: active,
            input,
            ..
        } = &activity.mode
        else {
            return None;
        };
        (activity.scope.target == layer.key && *active == kind).then_some(input)
    }

    fn color_picker(&self, layer: &LayerKey) -> Option<&Entity<ColorPicker>> {
        let activity = self.layer_activity.as_ref()?;
        let LayerMode::Draft {
            color: Some(color), ..
        } = &activity.mode
        else {
            return None;
        };
        (activity.scope.target == *layer).then_some(&color.picker)
    }

    fn picker_placement(&self, window: &Window) -> PickerPlacement {
        PickerPlacement {
            rem: window.rem_size(),
            window: window.viewport_size(),
            viewport: self.scroll.bounds(),
            scroll: self.scroll.offset(),
        }
    }

    pub(super) fn invalidate_layer_activity(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layer_activity.as_ref().is_some_and(|activity| {
            self.layer_in_scope(&activity.scope, cx).is_none()
                || match &activity.mode {
                    LayerMode::Draft { color, .. } => color
                        .as_ref()
                        .is_some_and(|draft| draft.placement != self.picker_placement(window)),
                    LayerMode::Resize {
                        space,
                        viewport,
                        scroll,
                        ..
                    } => {
                        let rem = window.rem_size();
                        let header = self.header_width(window);
                        !self.placement_focus.is_focused(window)
                            || !space.matches(rem, header)
                            || *viewport != self.scroll.bounds()
                            || *scroll != self.scroll.offset()
                    }
                }
        }) {
            self.finish_layer_activity(window, cx);
        }
    }
}
