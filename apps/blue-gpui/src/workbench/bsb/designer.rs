//! Edit mode shares the performance layout. Only the current group's direct
//! children can receive a design gesture. Selection and navigation are local.
mod canvas;
mod commands;
mod fonts;
mod geometry;
mod selection;
mod sheet;

use super::{Binding, BsbSurface, Frame, Layout, layout::Placed};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, scale, unit};
use blue_data::project::{BsbEdit, BsbInterface, BsbKind, BsbWidget};
use gpui_kit::{
    component::{Icon, IconName},
    prelude::FluentBuilder,
    *,
};
pub(super) use sheet::SheetEntry;
use std::{cell::Cell, rc::Rc};

pub(super) struct Designer {
    pub(super) active: bool,
    path: Vec<String>,
    selection: Vec<String>,
    grid_tab: bool,
    layout: Option<Rc<Layout>>,
    drag: Option<Drag>,
    sheet_width: Option<f32>,
    sheet_focus: FocusHandle,
    viewport: Rc<Cell<Option<Frame>>>,
    anchor: (f32, f32),
    next_id: u64,
    line_color: Option<sheet::LineColor>,
}

impl Designer {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            active: false,
            path: Vec::new(),
            selection: Vec::new(),
            grid_tab: false,
            layout: None,
            drag: None,
            sheet_width: crate::window_layout::split(
                crate::window_layout::SplitKey::BsbInterfaceProperties,
                cx,
            ),
            sheet_focus: cx.focus_handle().tab_stop(true),
            viewport: Rc::default(),
            anchor: (0., 0.),
            next_id: 0,
            line_color: None,
        }
    }

    pub(super) fn reset_sheet_width(&mut self) {
        if matches!(
            self.drag.as_ref().map(|d| &d.action),
            Some(Action::Split { .. })
        ) {
            self.drag = None;
        }
        self.sheet_width = None;
    }
}

enum Action {
    Marquee(bool),
    Move,
    Resize(geometry::Handle),
    Split { width: f32, outer: Frame },
}

struct Drag {
    frame: Frame,
    binding: Binding,
    start: (f32, f32),
    action: Action,
    marquee: Option<super::layout::Rect>,
    preview: Option<Rc<Layout>>,
    width: Option<f32>,
    _guards: [Subscription; 3],
}

impl Drag {
    fn outer_changed(&self, frame: Option<Frame>) -> bool {
        matches!(self.action, Action::Split { outer, .. } if Some(outer) != frame)
    }

    fn canvas_changed(&self, frame: Option<Frame>) -> bool {
        !matches!(self.action, Action::Split { .. })
            && frame.is_none_or(|frame| !self.frame.same_canvas_coordinates(frame))
    }
}

fn group<'a>(siblings: &'a [BsbWidget], id: &str) -> Option<(&'a str, &'a [BsbWidget])> {
    let w = siblings.iter().find(|w| w.id == id)?;
    match &w.kind {
        BsbKind::Group {
            title, children, ..
        } => Some((title, children)),
        _ => None,
    }
}

impl Designer {
    pub(super) fn reset(&mut self) {
        self.active = false;
        self.path.clear();
        self.selection.clear();
        self.grid_tab = false;
        self.anchor = (0., 0.);
        self.discard();
    }

    pub(super) fn discard(&mut self) {
        self.line_color = None;
        self.drag = None;
        self.layout = None;
    }

    pub(super) fn refresh(&mut self, interface: &BsbInterface, cx: &App) {
        self.discard();
        if !self.active {
            return;
        }
        let mut siblings = interface.widgets.as_slice();
        let mut depth = 0;
        for id in &self.path {
            let Some((_, children)) = group(siblings, id) else {
                break;
            };
            depth += 1;
            siblings = children;
        }
        self.path.truncate(depth);
        self.selection
            .retain(|id| siblings.iter().any(|w| &w.id == id));
        self.layout = Some(Rc::new(Layout::widgets(siblings, cx)));
    }

    pub(super) fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The line color picker belongs to the selection it was opened for.
    fn select(&mut self, selection: Vec<String>) {
        if self.selection != selection {
            self.line_color = None;
            self.selection = selection;
        }
    }

    fn selected(&self) -> Option<&Placed> {
        let [id] = self.selection.as_slice() else {
            return None;
        };
        self.layout
            .as_ref()?
            .items
            .iter()
            .find(|i| &i.widget.id == id)
    }

    fn hit(&self, siblings: &[BsbWidget], point: (f32, f32)) -> Option<&Placed> {
        self.layout
            .as_ref()?
            .items
            .iter()
            .rev()
            .find(|i| i.outer.contains(point) && siblings.iter().any(|w| w.id == i.widget.id))
    }
}

impl BsbSurface {
    fn siblings(&self) -> &[BsbWidget] {
        let Some(interface) = &self.interface else {
            return &[];
        };
        let mut widgets = &interface.widgets[..];
        for id in &self.designer.path {
            let Some((_, children)) = group(widgets, id) else {
                return &[];
            };
            widgets = children;
        }
        widgets
    }

    pub(super) fn edit_toggle(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let active = self.designer.active;
        let readonly = self.machine_readonly(cx);
        div()
            .id("bsb-edit-mode")
            .debug_selector(|| "bsb-edit-mode".into())
            .when(!readonly, |toggle| toggle.cursor_pointer())
            .when(readonly, |toggle| toggle.opacity(0.5))
            .flex_none()
            .flex()
            .items_center()
            .gap(unit(6.))
            .blue_text(TextRole::Body)
            .role(Role::CheckBox)
            .aria_label("Edit Mode")
            .aria_toggled(if active {
                Toggled::True
            } else {
                Toggled::False
            })
            .child(
                div()
                    .size(unit(13.))
                    .rounded(unit(2.))
                    .border_1()
                    .border_color(rgb(if active {
                        palette::PRIMARY
                    } else {
                        palette::MUTED
                    }))
                    .bg(rgb(if active {
                        palette::PRIMARY
                    } else {
                        palette::SIDEBAR
                    }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(active, |d| {
                        d.child(
                            Icon::new(IconName::Check)
                                .text_color(rgb(palette::ON_PRIMARY))
                                .size(unit(12.)),
                        )
                    }),
            )
            .child("Edit Mode")
            .on_click(cx.listener(|s, _, window, cx| {
                let Some(binding) = s.binding.clone() else {
                    return;
                };
                if !s.current(&binding, window, cx)
                    || s.settle_field_press(window, cx)
                    || s.file_pick.is_some()
                {
                    return;
                }
                s.cancel(cx);
                let active = !s.designer.active;
                if s.source.is_machine() {
                    if let Some(scope) = s.machine_scope(&binding, window, cx) {
                        let patch = scope.binding.patch(
                            blue_data::project::MachineEdit::SetInterfaceEditEnabled {
                                enabled: active,
                            },
                        );
                        s.emit_edit(
                            &binding,
                            blue_data::project::ProjectOperation::SoundObject(patch),
                            None,
                            window,
                            cx,
                        );
                    }
                    return;
                }
                if let Some(mode) = s.authored_instrument_modes.get_mut(&binding.target) {
                    *mode = active;
                }
                if let Some(track) = s.track.clone() {
                    s.project.update(cx, |project, _| {
                        let Some(document) = project.document() else {
                            return;
                        };
                        let key = (track.clone(), document.track_instrument_revision(&track));
                        if let Some(mode) = project.track_builder_modes.get_mut(&key) {
                            *mode = active;
                        }
                    });
                }
                s.designer.reset();
                s.designer.active = active;
                s.navigate(0, window, cx);
            }))
    }

    fn navigate(&mut self, depth: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.settle_field_press(window, cx) {
            return;
        }
        self.cancel(cx);
        self.frame.set(None);
        self.designer.path.truncate(depth);
        self.designer.selection.clear();
        self.designer.anchor = (0., 0.);
        if let Some(interface) = &self.interface {
            self.designer.refresh(interface, cx);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn design_edit(
        &mut self,
        binding: &Binding,
        edit: BsbEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.designer.active
            && self.current(binding, window, cx)
            && !self.settle_field_press(window, cx)
        {
            self.cancel(cx);
            self.submit(binding, edit, window, cx);
        }
    }

    fn show_grid(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.settle_field_press(window, cx) {
            return;
        }
        self.cancel(cx);
        self.designer.line_color = None;
        self.designer.grid_tab = show;
        cx.notify();
    }

    pub(super) fn design_press(
        &mut self,
        event: &MouseDownEvent,
        frame: Frame,
        binding: Binding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pos = frame.point(event.position);
        self.designer.line_color = None;
        window.prevent_default();
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        let handle = self.designer.selected().and_then(|item| {
            geometry::handles(item)
                .into_iter()
                .find(|(_, rect)| rect.contains(pos))
        });
        let action = if let Some((edge, _)) = handle {
            Action::Resize(edge)
        } else {
            let hit = self.designer.hit(self.siblings(), pos).map(|i| {
                (
                    i.widget.id.clone(),
                    matches!(i.widget.kind, BsbKind::Group { .. }),
                )
            });
            let Some((id, is_group)) = hit else {
                self.designer.anchor = pos;
                if event.modifiers.platform && self.clipboard_action("v", window, cx) {
                    return;
                }
                self.begin_design_drag(
                    frame,
                    binding,
                    pos,
                    Action::Marquee(event.modifiers.shift),
                    window,
                    cx,
                );
                return;
            };
            if is_group && event.click_count == 2 {
                self.designer.path.push(id);
                self.navigate(self.designer.path.len(), window, cx);
                return;
            }
            if event.modifiers.shift {
                selection::toggle(&mut self.designer.selection, id.clone());
                if !self.designer.selection.contains(&id) {
                    cx.notify();
                    return;
                }
            } else if !self.designer.selection.contains(&id) {
                self.designer.selection = vec![id];
            }
            Action::Move
        };
        self.begin_design_drag(frame, binding, pos, action, window, cx);
    }

    fn begin_design_drag(
        &mut self,
        frame: Frame,
        binding: Binding,
        start: (f32, f32),
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = if matches!(action, Action::Split { .. }) {
            &self.designer.sheet_focus
        } else {
            &self.focus
        };
        self.designer.drag = Some(Drag {
            frame,
            binding,
            start,
            action,
            preview: None,
            marquee: None,
            width: None,
            _guards: self.guards(frame, focus, window, cx),
        });
        cx.notify();
    }

    pub(super) fn advance_design(
        &mut self,
        p: Point<Pixels>,
        release: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self.designer.drag.take() else {
            return;
        };
        cx.notify();
        let focused = if matches!(drag.action, Action::Split { .. }) {
            self.designer.sheet_focus.is_focused(window)
        } else {
            self.focus.is_focused(window)
        };
        if !focused
            || !self.current(&drag.binding, window, cx)
            || !drag.frame.current(window, cx)
            || drag.canvas_changed(self.frame.get())
            || drag.outer_changed(self.designer.viewport.get())
        {
            return;
        }
        cx.stop_propagation();
        let pos = drag.frame.point(p);
        let delta = (pos.0 - drag.start.0, pos.1 - drag.start.1);
        let Some(grid) = self.interface.as_ref().map(|i| i.grid) else {
            return;
        };
        let edit = match drag.action {
            Action::Marquee(shift) => {
                let area = selection::marquee(drag.start, pos);
                if release {
                    self.finish_marquee(area, shift);
                } else {
                    drag.marquee = area;
                    self.designer.drag = Some(drag);
                }
                return;
            }
            Action::Move => {
                let positions =
                    geometry::movement(self.siblings(), &self.designer.selection, delta, grid);
                (!positions.is_empty()).then_some(BsbEdit::MoveWidgets { positions })
            }
            Action::Resize(edge) => self
                .designer
                .selected()
                .and_then(|item| geometry::resize(item, edge, delta, grid)),
            Action::Split { width, outer } => {
                let w = (width - delta.0).clamp(180., (outer.logical_size().0 - 212.).max(180.));
                if release {
                    if w != width {
                        self.designer.sheet_width = Some(w);
                        crate::window_layout::save_split(
                            crate::window_layout::SplitKey::BsbInterfaceProperties,
                            Some(w),
                            cx,
                        );
                    }
                } else {
                    drag.width = Some(w);
                    self.designer.drag = Some(drag);
                }
                return;
            }
        };
        if release {
            if let Some(edit) = edit {
                self.submit(&drag.binding, edit, window, cx);
            }
        } else {
            drag.preview = edit.map(|edit| {
                let mut preview = self.siblings().to_vec();
                geometry::apply_preview(&mut preview, &edit);
                Rc::new(Layout::widgets(&preview, cx))
            });
            self.designer.drag = Some(drag);
        }
    }
}
