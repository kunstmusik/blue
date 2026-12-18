//! A score context menu captures a keyed target and revision at the press.
//! Only its current choice can publish; navigation and competing presses
//! revoke it. GPUI Kit owns the popup, dismissal, and focus restoration.
use super::*;
use blue_data::project::{StructureEdit, StructurePatch};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use std::{cell::Cell, rc::Rc};

pub(in crate::workbench) struct SetStructure(pub StructurePatch);
impl EventEmitter<SetStructure> for Timeline {}

#[derive(Clone)]
pub(super) struct StructureScope {
    document: String,
    revision: u32,
    path: Vec<PlacementKey>,
    axis: Axis,
}

pub(super) enum StructureMenu {
    Layer { layer: String },
    Object { target: String },
}

enum Choices {
    Create(StructureEdit),
    Object(String),
}

pub(super) struct OpenMenu {
    popup: WeakEntity<PopupMenu>,
    pub(super) target: Option<String>,
    scope: StructureScope,
    bounds: Bounds<Pixels>,
    offset: Point<Pixels>,
    rem: Pixels,
    previous: Option<FocusHandle>,
    _dismiss: Subscription,
}

impl Timeline {
    // Keep the trigger in place during playback. An external scroll, zoom,
    // layout or project change must also revoke a hidden Kit popup.
    pub(super) fn open_menu_axis(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Axis> {
        let open = self.structure_popup.as_ref()?;
        if open.popup.upgrade().is_some()
            && self.structure_current(&open.scope, cx)
            && open.rem == window.rem_size()
            && open.bounds == self.scroll.bounds()
            && open.offset == self.scroll.offset()
        {
            return Some(open.scope.axis);
        }
        let open = self.structure_popup.take()?;
        self.structure_generation += 1;
        window.defer(cx, move |window, cx| {
            let _ = open.popup.update(cx, |menu, cx| {
                if menu.focus_handle(cx).contains_focused(window, cx)
                    && let Some(previous) = open.previous
                {
                    window.focus(&previous, cx);
                }
                cx.emit(DismissEvent);
            });
        });
        None
    }

    pub(super) fn structure_scope(
        &self,
        allowed: bool,
        axis: Axis,
        cx: &Context<Self>,
    ) -> Option<StructureScope> {
        if !allowed {
            return None;
        }
        let project = self.project.read(cx);
        let transport = project.transport().filter(|_| project.can_set_range(cx))?;
        Some(StructureScope {
            document: transport.patch.document.clone(),
            revision: transport.patch.revision,
            path: self.path.clone(),
            axis,
        })
    }

    fn structure_current(&self, scope: &StructureScope, cx: &App) -> bool {
        let project = self.project.read(cx);
        self.path == scope.path
            && self.gesture.is_none()
            && self.marker_activity.is_none()
            && self.placement.is_none()
            && project.can_set_range(cx)
            && project.transport().is_some_and(|t| {
                t.patch.document == scope.document && t.patch.revision == scope.revision
            })
    }

    fn choose_structure(
        &mut self,
        scope: &StructureScope,
        generation: u64,
        op: StructureEdit,
        cx: &mut Context<Self>,
    ) {
        if self.structure_generation != generation || !self.structure_current(scope, cx) {
            return;
        }
        self.structure_generation += 1;
        if let Some(history) = self.project.read(cx).history() {
            cx.emit(SetStructure(history.document().structure_patch(op)));
        }
    }

    pub(super) fn structure_menu(
        &self,
        el: Stateful<Div>,
        scope: &StructureScope,
        target: StructureMenu,
        cx: &Context<Self>,
    ) -> AnyElement {
        // Capture the beat before GPUI defers menu construction. Store a
        // single-use request on this trigger so keyboard/other triggers can't
        // accidentally reuse a previous pointer position.
        let request = Rc::new(Cell::new(None));
        let pressed = request.clone();
        let menu_scope = scope.clone();
        let scope = scope.clone();
        let timeline = cx.weak_entity();
        let preview = self.placement.is_some();
        el.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |s, event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                let _ = pressed.take();
                s.structure_generation += 1;
                let had_placement = s.placement.is_some();
                s.cancel_placement(cx);
                if s.gesture.take().is_some() {
                    cx.notify();
                }
                if s.settle_marker_rename_on_click(window, cx) {
                    return;
                }
                if s.marker_activity.take().is_some() {
                    cx.notify();
                }
                if had_placement || preview || !s.structure_current(&scope, cx) {
                    return;
                }
                let choices = match &target {
                    StructureMenu::Layer { layer } => {
                        let axis = scope.axis;
                        let Some(t) = s.project.read(cx).transport() else {
                            return;
                        };
                        let raw = s.pointer_beat(axis, event.position.x, window);
                        let start = t.snap_creation_beat_at_scale(raw, axis.pixels_per_beat());
                        Choices::Create(StructureEdit::Create {
                            layer: layer.clone(),
                            start,
                        })
                    }
                    StructureMenu::Object { target } => Choices::Object(target.clone()),
                };
                pressed.set(Some((s.structure_generation, choices)));
            }),
        )
        .context_menu(move |menu, window, cx| {
            let Some((generation, choices)) = request.take() else {
                return menu;
            };
            if !timeline.upgrade().is_some_and(|timeline| {
                let timeline = timeline.read(cx);
                timeline.structure_generation == generation
                    && timeline.structure_current(&menu_scope, cx)
            }) {
                return menu;
            }
            let popup = cx.entity();
            let _ = timeline.update(cx, |s, cx| {
                let dismiss = cx.subscribe(&popup, |s, menu, _: &DismissEvent, cx| {
                    if s.structure_popup
                        .as_ref()
                        .is_some_and(|m| m.popup.entity_id() == menu.entity_id())
                    {
                        s.structure_popup = None;
                        s.structure_generation += 1;
                        cx.notify();
                    }
                });
                s.structure_popup = Some(OpenMenu {
                    popup: popup.downgrade(),
                    target: match &choices {
                        Choices::Create(_) => None,
                        Choices::Object(id) => Some(id.clone()),
                    },
                    scope: menu_scope.clone(),
                    bounds: s.scroll.bounds(),
                    offset: s.scroll.offset(),
                    rem: window.rem_size(),
                    previous: window.focused(cx),
                    _dismiss: dismiss,
                });
                cx.notify();
            });
            let item = |label, op| {
                structure_item(label, op, timeline.clone(), menu_scope.clone(), generation)
            };
            let menu = menu.min_w(window.rem_size() * 11.);
            match choices {
                Choices::Create(op) => {
                    let timeline = timeline.clone();
                    let scope = menu_scope.clone();
                    menu.submenu("Add SoundObject", window, cx, move |menu, _, _| {
                        menu.item(structure_item(
                            "GenericScore",
                            op.clone(),
                            timeline.clone(),
                            scope.clone(),
                            generation,
                        ))
                    })
                }
                Choices::Object(target) => menu
                    .item(item(
                        "Duplicate",
                        StructureEdit::Duplicate {
                            target: target.clone(),
                        },
                    ))
                    .separator()
                    .item(item("Remove", StructureEdit::Delete { target })),
            }
        })
        .occlude(true)
        .into_any_element()
    }
}

fn structure_item(
    label: &'static str,
    op: StructureEdit,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
) -> PopupMenuItem {
    PopupMenuItem::new(label).on_click(move |_, _, cx| {
        let _ = timeline.update(cx, |s, cx| {
            s.choose_structure(&scope, generation, op.clone(), cx);
        });
    })
}
