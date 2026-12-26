//! Timeline owns the preview until a release or a settled rename can produce
//! a revision-bound operation. Focus loss cancels drags and settles renames.
use super::*;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::MarkerSnapshot;
use gpui_kit::component::{
    input::{Input, InputEvent, InputState},
    menu::ContextMenuExt,
};

#[derive(Clone)]
pub(super) struct MarkerRevision {
    document: String,
    revision: u32,
}

impl MarkerRevision {
    pub(super) fn new(state: &MarkerState) -> Self {
        Self {
            document: state.document.clone(),
            revision: state.revision,
        }
    }

    fn matches(&self, state: &MarkerState) -> bool {
        self.document == state.document && self.revision == state.revision
    }

    fn patch(&self, op: MarkerEdit) -> MarkerPatch {
        MarkerPatch {
            document: self.document.clone(),
            revision: self.revision,
            op,
        }
    }
}

pub(super) struct MarkerActivity {
    revision: MarkerRevision,
    space: DragSpace,
    mode: MarkerMode,
}

enum MarkerMode {
    Drag {
        kind: MarkerDrag,
        origin: Pixels,
        offset: f64,
        beat: f64,
        moved: bool,
        _guard: DragGuard,
    },
    Rename {
        index: usize,
        input: Entity<InputState>,
        _events: Subscription,
    },
}

#[derive(Clone, Copy)]
enum MarkerDrag {
    Add,
    Move(usize),
    Position,
}

impl MarkerActivity {
    pub(super) fn matches_project(&self, state: Option<&MarkerState>) -> bool {
        state.is_some_and(|state| self.revision.matches(state) && state.markers_visible)
    }

    pub(super) fn matches_layout(&self, rem: Pixels, header: f32) -> bool {
        self.is_rename() || self.space.matches(rem, header)
    }

    fn is_rename(&self) -> bool {
        matches!(self.mode, MarkerMode::Rename { .. })
    }

    pub(super) fn drag_axis(&self) -> Option<Axis> {
        (!self.is_rename()).then_some(self.space.axis)
    }
}

impl Timeline {
    pub(super) fn commit_marker(
        &self,
        revision: &MarkerRevision,
        op: MarkerEdit,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        if self.path.is_empty()
            && project.can_set_range(cx)
            && project.marker_state().is_some_and(|s| revision.matches(s))
        {
            cx.emit(ProjectOperation::Marker(revision.patch(op)));
        }
    }

    pub(in crate::workbench) fn marker_renaming(&self) -> bool {
        self.marker_activity
            .as_ref()
            .is_some_and(MarkerActivity::is_rename)
    }

    pub(in crate::workbench) fn marker_rename_patch(&self, cx: &App) -> Option<MarkerPatch> {
        let g = self.marker_activity.as_ref()?;
        let MarkerMode::Rename { index, input, .. } = &g.mode else {
            return None;
        };
        let project = self.project.read(cx);
        let state = project.marker_state()?;
        if !self.path.is_empty()
            || !project.can_set_range(cx)
            || !state.markers_visible
            || !g.revision.matches(state)
        {
            return None;
        }
        let original = state.markers.iter().find(|m| m.source_index == *index)?;
        let name = input.read(cx).value();
        let name = name.trim();
        (!name.is_empty() && name != original.name).then(|| {
            g.revision.patch(MarkerEdit::Rename {
                source_index: *index,
                name: name.into(),
            })
        })
    }

    pub(in crate::workbench) fn finish_marker_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(g) = &self.marker_activity
            && let MarkerMode::Rename { input, .. } = &g.mode
        {
            let focused = input.focus_handle(cx).is_focused(window);
            self.cancel_marker(cx);
            if focused {
                window.focus(&self.marker_focus, cx);
            }
        }
    }

    // The local edit is settled before the pointer can start a replacement
    // gesture. Workbench handles the queued patch after Timeline's update ends.
    pub(super) fn settle_marker_rename_on_click(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.marker_renaming() {
            return false;
        }
        if !self.marker_draft_valid(cx) {
            return true;
        }
        if let Some(patch) = self.marker_rename_patch(cx) {
            cx.emit(ProjectOperation::Marker(patch));
        }
        self.finish_marker_rename(window, cx);
        true
    }

    fn cancel_marker(&mut self, cx: &mut Context<Self>) {
        if self.marker_activity.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn marker_rename_input(&self) -> Option<&Entity<InputState>> {
        match &self.marker_activity.as_ref()?.mode {
            MarkerMode::Rename { input, .. } => Some(input),
            MarkerMode::Drag { .. } => None,
        }
    }

    pub(in crate::workbench) fn marker_draft_valid(&self, cx: &App) -> bool {
        self.marker_rename_input().is_none_or(|input| {
            let input = input.read(cx);
            !input.is_composing() && !input.value().trim().is_empty()
        })
    }

    fn press_marker(
        source: &WeakEntity<Self>,
        axis: Axis,
        marker: Option<&MarkerSnapshot>,
        painted: &MarkerRevision,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(revision) = Self::prepare_press(
            source,
            PressTarget::SharedTextOnly,
            &painted.document,
            painted.revision,
            window,
            cx,
        ) else {
            return;
        };
        _ = source.update(cx, |view, cx| {
            let Some(state) = view.project.read(cx).marker_state() else {
                return;
            };
            if revision != painted.revision
                && (!view.matching_press_axis(axis, window, cx)
                    || marker.is_some_and(|target| !state.markers.contains(target)))
            {
                crate::workbench::files::alert(
                    "The Score changed. Click the marker row again.",
                    window,
                    cx,
                );
                return;
            }
            let current = MarkerRevision::new(state);
            view.start_marker(axis, marker, &current, event, window, cx);
        });
    }

    fn start_marker(
        &mut self,
        axis: Axis,
        marker: Option<&MarkerSnapshot>,
        revision: &MarkerRevision,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_placement(cx);
        if self.settle_timeline_draft_on_press(window, cx) {
            return;
        }
        let p = self.project.read(cx);
        if !self.path.is_empty() || !p.can_set_range(cx) {
            return;
        }
        let Some(_) = p
            .marker_state()
            .filter(|s| s.markers_visible && revision.matches(s))
        else {
            return;
        };
        let Some(transport) = p.transport() else {
            return;
        };
        let rem = window.rem_size();
        let mode = if let Some(marker) = marker.filter(|_| event.click_count == 2) {
            if self.inline_draft_blocked(cx) {
                return;
            }
            let input = cx.new(|cx| InputState::new(window, cx).default_value(marker.name.clone()));
            let events = crate::workbench::listeners::listen(
                cx,
                &input,
                window,
                |s, input, event, window, cx| {
                    if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        return;
                    }
                    if let Some(g) = &s.marker_activity
                        && let MarkerMode::Rename { input: active, .. } = &g.mode
                        && input == active
                    {
                        s.settle_marker_rename_on_click(window, cx);
                    }
                },
            );
            input.update(cx, |input, cx| input.focus(window, cx));
            MarkerMode::Rename {
                index: marker.source_index,
                input,
                _events: events,
            }
        } else {
            let raw = self.pointer_beat(axis, event.position.x, window);
            let (kind, beat) = if let Some(marker) = marker {
                let Some(beat) = marker.beat else { return };
                (MarkerDrag::Move(marker.source_index), beat)
            } else {
                let kind = if event.modifiers.shift {
                    MarkerDrag::Add
                } else {
                    MarkerDrag::Position
                };
                (
                    kind,
                    transport.snap_beat_at_scale(raw, axis.pixels_per_beat()),
                )
            };
            window.focus(&self.marker_focus, cx);
            MarkerMode::Drag {
                kind,
                origin: event.position.x,
                offset: if matches!(kind, MarkerDrag::Move(_)) {
                    beat - raw
                } else {
                    0.
                },
                beat,
                moved: false,
                _guard: DragGuard::new(&self.marker_focus, window, cx, Self::cancel_marker),
            }
        };
        self.gesture = None;
        self.marker_activity = Some(MarkerActivity {
            revision: revision.clone(),
            space: DragSpace { axis, rem },
            mode,
        });
        cx.notify();
    }

    fn marker_context_current(&self, g: &MarkerActivity, window: &Window, cx: &App) -> bool {
        let p = self.project.read(cx);
        let rem = window.rem_size();
        self.path.is_empty()
            && p.can_set_range(cx)
            && g.matches_project(p.marker_state())
            && g.matches_layout(rem, self.header_width(window))
    }

    fn update_marker_drag(
        &mut self,
        x: Pixels,
        shift: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(g) = &self.marker_activity else {
            return;
        };
        let MarkerMode::Drag {
            kind,
            origin,
            offset,
            moved,
            ..
        } = g.mode
        else {
            return;
        };
        if !self.marker_context_current(g, window, cx) {
            return self.cancel_marker(cx);
        }
        // Keeping clicks separate from moves preserves an off-grid marker
        // when a user grabs it and then releases without dragging.
        let moved = moved || g.space.past_threshold(x - origin);
        if !moved {
            return;
        }
        let raw = (self.pointer_beat(g.space.axis, x, window) + offset).max(0.);
        let beat = if shift {
            raw
        } else {
            let Some(t) = self.project.read(cx).transport() else {
                return self.cancel_marker(cx);
            };
            t.snap_beat_at_scale(raw, g.space.axis.pixels_per_beat())
        };
        if let Some(g) = &mut self.marker_activity {
            g.mode.set_drag_preview(beat);
        }
        if !matches!(kind, MarkerDrag::Position) {
            cx.notify();
        }
    }

    fn release_marker(&mut self, event: &MouseUpEvent, window: &Window, cx: &mut Context<Self>) {
        if !self.marker_dragging() {
            return;
        }
        self.update_marker_drag(event.position.x, event.modifiers.shift, window, cx);
        let Some(g) = self.marker_activity.take() else {
            return;
        };
        let MarkerMode::Drag {
            kind, beat, moved, ..
        } = g.mode
        else {
            return;
        };
        match kind {
            MarkerDrag::Add => {
                self.commit_marker(&g.revision, MarkerEdit::Add { beat, name: None }, cx)
            }
            MarkerDrag::Move(source_index) if moved => {
                self.commit_marker(&g.revision, MarkerEdit::Move { source_index, beat }, cx)
            }
            MarkerDrag::Move(_) => {}
            MarkerDrag::Position => {
                self.suspend_follow_for_navigation(cx);
                if let Some(t) = self.project.read(cx).transport() {
                    let range = blue_data::project::RenderRange {
                        start: beat,
                        end: -1.,
                        ..t.patch.range
                    };
                    if range != t.patch.range {
                        cx.emit(ProjectOperation::Transport(TransportPatch {
                            range,
                            ..t.patch.clone()
                        }));
                    }
                }
            }
        }
        cx.notify();
    }

    fn marker_dragging(&self) -> bool {
        self.marker_activity
            .as_ref()
            .is_some_and(|g| matches!(g.mode, MarkerMode::Drag { .. }))
    }

    pub(super) fn marker_row(
        &self,
        axis: Axis,
        state: &MarkerState,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let mode = self.marker_activity.as_ref().map(|g| &g.mode);
        let moving = match mode {
            Some(MarkerMode::Drag {
                kind: MarkerDrag::Move(index),
                beat,
                ..
            }) => Some((*index, *beat)),
            _ => None,
        };
        let renaming = match mode {
            Some(MarkerMode::Rename { index, input, .. }) => Some((*index, input)),
            _ => None,
        };
        let mut row = div()
            .id("timeline-marker-row")
            .debug_selector(|| "timeline-marker-row".into())
            .relative()
            .w(rems(axis.width()))
            .h_full()
            .overflow_hidden()
            .bg(rgb(palette::CANVAS));
        for marker in &state.markers {
            if moving.is_some_and(|(index, _)| index == marker.source_index) {
                continue;
            }
            let input = renaming
                .filter(|(index, _)| *index == marker.source_index)
                .map(|(_, input)| input);
            row = row.children(self.marker_widget(axis, state, marker, input, editable, cx));
        }
        if let Some((index, beat)) = moving {
            if let Some(marker) = state.markers.iter().find(|m| m.source_index == index) {
                row = row.child(marker_label(axis, marker.source_index, beat, &marker.name));
            }
        } else if let Some(MarkerMode::Drag {
            kind: MarkerDrag::Add,
            beat,
            ..
        }) = mode
        {
            row = row.child(marker_label(
                axis,
                state.markers.len(),
                *beat,
                &format!("Marker {}", state.markers.len() + 1),
            ));
        }
        if editable {
            let revision = MarkerRevision::new(state);
            let source = cx.weak_entity();
            row = row
                .track_focus(&self.marker_focus)
                .capture_key_down(cx.listener(|s, e: &KeyDownEvent, window, cx| {
                    if e.keystroke.key == "escape"
                        && !e.keystroke.modifiers.shift
                        && s.marker_activity.is_some()
                    {
                        s.cancel_marker(cx);
                        window.focus(&s.marker_focus, cx);
                        cx.stop_propagation();
                    }
                }))
                .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                    Self::press_marker(&source, axis, None, &revision, e, w, cx)
                })
                .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                    if !s.marker_dragging() {
                        return;
                    }
                    if e.pressed_button == Some(MouseButton::Left) {
                        s.update_marker_drag(e.position.x, e.modifiers.shift, w, cx);
                    } else {
                        s.cancel_marker(cx);
                    }
                }))
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        if s.marker_dragging() {
                            s.cancel_marker(cx)
                        }
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|s, e, w, cx| s.release_marker(e, w, cx)),
                );
        }
        div()
            .flex()
            .flex_none()
            .h(rems(RULER_HEIGHT))
            .w(rems(axis.width()))
            .bg(rgb(palette::SURFACE))
            .child(row)
    }

    pub(super) fn marker_row_label(&self) -> Div {
        div()
            .flex_none()
            .w_full()
            .h(rems(RULER_HEIGHT))
            .flex()
            .items_center()
            .justify_end()
            .pr(unit(8.))
            .bg(rgb(palette::SURFACE))
            .border_b_1()
            .border_color(rgb(palette::LAYER_EDGE))
            .child(super::timing_rows::timing_label("Markers"))
    }

    fn marker_widget(
        &self,
        axis: Axis,
        state: &MarkerState,
        marker: &MarkerSnapshot,
        input: Option<&Entity<InputState>>,
        editable: bool,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let beat = marker.beat?;
        let index = marker.source_index;
        let mut flag = marker_flag();
        if let Some(input) = input {
            flag = flag.child(
                div()
                    .debug_selector(|| "timeline-marker-name".into())
                    .w(rems((marker.name.chars().count() as f32 * 0.5).max(4.5)))
                    .h(rems(1.))
                    .rounded(unit(2.))
                    .bg(rgb(palette::MARKER_LABEL))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        Input::new(input)
                            .h(rems(1.))
                            .appearance(false)
                            .aria_label("Marker name")
                            .blue_text(TextRole::Body),
                    ),
            );
        } else {
            flag = flag.child(marker_text(&marker.name));
        }
        let outer = marker_position(axis, index, beat);
        if editable && input.is_none() {
            let revision = MarkerRevision::new(state);
            let target = revision.clone();
            let source = cx.weak_entity();
            let timeline = cx.weak_entity();
            let marker = marker.clone();
            Some(
                outer.child(
                    flag.id(("marker-flag", index))
                        .cursor_move()
                        .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                            cx.stop_propagation();
                            Self::press_marker(&source, axis, Some(&marker), &target, e, w, cx);
                        })
                        .context_menu(move |menu, popup_window, _| {
let menu = crate::menus::bounded_popup(menu, popup_window);
                            let (timeline, revision) = (timeline.clone(), revision.clone());
                            menu.item(crate::style::popup::item("Remove").on_click(move |_, window, cx| {
                                // A menu may outlive its opening press. Only remove
                                // from the exact marker list the user inspected.
                                let Some(current) = Self::prepare_press(&timeline, PressTarget::SharedTextOnly, &revision.document, revision.revision, window, cx) else {
                                    return;
                                };
                                if current != revision.revision {
                                    crate::workbench::files::alert("Project text applied. Open the marker menu again to remove it.", window, cx);
                                    return;
                                }
                                _ = timeline.update(cx, |s, cx| {
                                    s.commit_marker(
                                        &revision,
                                        MarkerEdit::Remove {
                                            source_index: index,
                                        },
                                        cx,
                                    );
                                });
                            }))
                        }),
                ),
            )
        } else {
            Some(outer.child(flag))
        }
    }
}

impl MarkerMode {
    fn set_drag_preview(&mut self, next: f64) {
        if let Self::Drag { beat, moved, .. } = self {
            *beat = next;
            *moved = true;
        }
    }
}

fn marker_position(axis: Axis, i: usize, beat: f64) -> Div {
    div()
        .debug_selector(move || format!("timeline-marker-{i}"))
        .absolute()
        .top_0()
        .left(rems(axis.x(beat)))
}

fn marker_flag() -> Div {
    div()
        .relative()
        .flex()
        .items_center()
        .h(rems(RULER_HEIGHT))
        .pl(unit(4.))
        .pr(unit(3.))
        .border_1()
        .border_color(rgba(palette::MARKER_EDGE))
        .bg(rgba(palette::MARKER_FILL))
        .child(
            canvas(
                |_, _, _| {},
                |bounds, _, window, _| {
                    let mut path = PathBuilder::fill();
                    path.move_to(bounds.origin);
                    path.line_to(bounds.top_right());
                    path.line_to(bounds.bottom_left());
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(palette::MARKER_FLAG));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size(unit(10.)),
        )
}

fn marker_text(name: &str) -> Div {
    div()
        .relative()
        .blue_text(TextRole::Callout)
        .text_color(rgb(palette::MARKER_FLAG_TEXT))
        .whitespace_nowrap()
        .child(name.to_owned())
}

fn marker_label(axis: Axis, index: usize, beat: f64, name: &str) -> Div {
    marker_position(axis, index, beat).child(marker_flag().child(marker_text(name)))
}
