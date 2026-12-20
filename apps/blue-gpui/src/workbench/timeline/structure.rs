//! A score context menu captures a keyed target and revision at the press.
//! Only its current choice can publish; navigation and competing presses
//! revoke it. GPUI Kit owns the popup, dismissal, and focus restoration.
use super::*;
use blue_data::project::StructureEdit;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub(super) struct StructureScope {
    document: String,
    revision: u32,
    path: Vec<PlacementKey>,
    axis: Axis,
    selection: Rc<[String]>,
}

pub(super) enum StructureMenu {
    Layer { layer: String },
    Object { target: String, eligible: bool },
}

enum Choices {
    Create(StructureEdit, Option<ScoreClipboardRequest>),
    Object {
        targets: Vec<String>,
        eligible: bool,
    },
}

pub(super) struct OpenMenu {
    popup: WeakEntity<PopupMenu>,
    pub(super) targets: Vec<String>,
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
        selection: &Rc<[String]>,
        cx: &Context<Self>,
    ) -> Option<StructureScope> {
        if !self.placement_mode() || !allowed {
            return None;
        }
        let project = self.project.read(cx);
        let transport = project.transport().filter(|_| project.can_set_range(cx))?;
        Some(StructureScope {
            document: transport.patch.document.clone(),
            revision: transport.patch.revision,
            path: self.path.clone(),
            axis,
            selection: selection.clone(),
        })
    }

    fn structure_current(&self, scope: &StructureScope, cx: &App) -> bool {
        let project = self.project.read(cx);
        self.placement_mode()
            && self.path == scope.path
            && self.gesture.is_none()
            && self.marker_activity.is_none()
            && self.placement.is_none()
            && self.layer_activity.is_none()
            && project.score_selection() == scope.selection.as_ref()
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
            cx.emit(ProjectOperation::Structure(
                history.document().structure_patch(op),
            ));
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
                if s.settle_timeline_draft_on_press(window, cx) {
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
                        let paste =
                            s.paste_point(axis, layer.clone(), event.position.x, window, cx);
                        let request = paste.as_ref().and_then(|point| s.paste_command(point, cx));
                        Choices::Create(
                            StructureEdit::Create {
                                layer: layer.clone(),
                                start,
                            },
                            request,
                        )
                    }
                    StructureMenu::Object { target, eligible } => {
                        let selected = s.visible_selection(cx);
                        let targets = if selected.contains(target) {
                            selected
                        } else {
                            vec![target.clone()]
                        };
                        Choices::Object {
                            targets,
                            eligible: *eligible,
                        }
                    }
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
                    targets: match &choices {
                        Choices::Create(..) => vec![],
                        Choices::Object { targets, .. } => targets.clone(),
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
            let clipboard = |label, request, targets: &[String]| {
                clipboard_item(
                    label,
                    request,
                    targets.to_vec(),
                    timeline.clone(),
                    menu_scope.clone(),
                    generation,
                )
            };
            let menu = menu.min_w(window.rem_size() * 11.);
            match choices {
                Choices::Create(op, paste) => {
                    let menu = menu.submenu("Add SoundObject", window, cx, {
                        let timeline = timeline.clone();
                        let scope = menu_scope.clone();
                        move |menu, _, _| {
                            menu.item(structure_item(
                                "GenericScore",
                                op.clone(),
                                timeline.clone(),
                                scope.clone(),
                                generation,
                            ))
                        }
                    });
                    match paste {
                        Some(request) => menu.separator().item(clipboard("Paste", request, &[])),
                        None => menu,
                    }
                }
                Choices::Object { targets, eligible } => {
                    let menu = if targets.len() == 1 {
                        let target = targets[0].clone();
                        menu.item(item(
                            "Duplicate",
                            StructureEdit::Duplicate {
                                target: target.clone(),
                            },
                        ))
                        .separator()
                        .item(item("Remove", StructureEdit::Delete { target }))
                    } else {
                        menu.item(clipboard("Remove", ScoreClipboardRequest::Delete, &targets))
                    };
                    if eligible {
                        menu.separator()
                            .item(clipboard("Copy", ScoreClipboardRequest::Copy, &targets))
                            .item(clipboard("Cut", ScoreClipboardRequest::Cut, &targets))
                    } else {
                        menu
                    }
                }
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

fn clipboard_item(
    label: &'static str,
    request: ScoreClipboardRequest,
    targets: Vec<String>,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
) -> PopupMenuItem {
    PopupMenuItem::new(label).on_click(move |_, _, cx| {
        let _ = timeline.update(cx, |s, cx| {
            if s.structure_generation == generation && s.structure_current(&scope, cx) {
                s.structure_generation += 1;
                s.clipboard_command(request.clone(), targets.clone(), cx);
            }
        });
    })
}
