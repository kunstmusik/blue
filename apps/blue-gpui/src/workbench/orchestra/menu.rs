//! Kit owns popup lifetime and focus. Each choice keeps the document and host
//! that supplied its stable assignment, even if the table is later reordered.
use super::Orchestra;
use crate::style::{palette, unit};
use blue_data::project::{ArrangementEdit, ArrangementPatch, ProjectOperation};
use gpui_kit::{
    component::{
        button::{Button, ButtonRounded, ButtonVariants},
        menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    },
    *,
};

#[derive(Clone)]
struct Scope {
    window: AnyWindowHandle,
    root: EntityId,
    envelope: ArrangementPatch,
}

impl Scope {
    fn owns_panel(owner: &super::super::Workbench, window: &Window, cx: &App) -> bool {
        let Some(pane) = owner.pane_for(super::super::PanelKey::Orchestra, cx) else {
            return false;
        };
        let id = pane.entity_id().into();
        owner.panel_window(id, cx) == window.window_handle() && owner.active_panel(id, cx)
    }

    // Kit builds the popup before moving focus. Settle the active cell
    // first so that its eventual blur cannot invalidate a fresh menu.
    fn open(entity: &Entity<Orchestra>, window: &mut Window, cx: &mut App) -> Option<Self> {
        let owner = entity.read(cx).owner.upgrade()?;
        let ready = owner.update(cx, |w, cx| {
            w.owns_project_window(window, cx)
                && Self::owns_panel(w, window, cx)
                && w.settle_arrangement(window, cx)
        });
        if !ready {
            return None;
        }
        Self::new(entity.read(cx), window, cx)
    }

    fn new(orchestra: &Orchestra, window: &Window, cx: &App) -> Option<Self> {
        let document = orchestra.project.read(cx).history()?.document();
        Some(Self {
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            envelope: document.arrangement_patch(ArrangementEdit::Add {}),
        })
    }

    fn current(&self, orchestra: &Orchestra, window: &Window, cx: &App) -> bool {
        let Some(owner) = orchestra.owner.upgrade() else {
            return false;
        };
        Self::owns_panel(owner.read(cx), window, cx)
            && Self::new(orchestra, window, cx).is_some_and(|current| {
                current.window == self.window
                    && current.root == self.root
                    && current.envelope.document == self.envelope.document
                    && current.envelope.revision == self.envelope.revision
            })
    }

    fn operation(&self, op: ArrangementEdit) -> ProjectOperation {
        let mut patch = self.envelope.clone();
        patch.op = op;
        ProjectOperation::Arrangement(patch)
    }
}

enum Choice {
    Edit(ArrangementEdit),
    Copy(String),
}

impl Orchestra {
    pub(super) fn add_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        div()
            .flex_none()
            .debug_selector(|| "orchestra-add".into())
            .child(
                Button::new("orchestra-add")
                    .ghost()
                    .compact()
                    .h(unit(26.))
                    .px(unit(10.))
                    .py_0()
                    .rounded(ButtonRounded::Small)
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(palette::SURFACE))
                    .text_size(unit(13.))
                    .text_color(rgb(palette::BRIGHT))
                    .accessibility_label("Add an instrument")
                    .child("+ Add")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                        let Some(scope) = view
                            .upgrade()
                            .and_then(|view| Scope::open(&view, window, cx))
                        else {
                            return menu;
                        };
                        add_generic(menu, &view, scope, window)
                    }),
            )
    }

    pub(super) fn arrangement_menu(
        &self,
        row: Stateful<Div>,
        target: String,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        row.context_menu(move |menu, window, cx| {
            let Some(entity) = view.upgrade() else {
                return menu;
            };
            let Some(scope) = Scope::open(&entity, window, cx) else {
                return menu;
            };
            let orchestra = entity.read(cx);
            let project = orchestra.project.read(cx);
            let Some(row) = project.instruments().iter().find(|row| row.id == target) else {
                return menu;
            };
            let enabled = row.enabled;
            let copy_allowed =
                row.text.is_some() && row.always_on.is_none() && orchestra.copy_ready(&target, cx);
            let paste = orchestra.paste_edit(Some(&target), cx);
            let remove = ArrangementEdit::Remove {
                target: target.clone(),
            };
            let enable = ArrangementEdit::SetEnabled {
                target: target.clone(),
                enabled: !enabled,
            };
            let add_view = view.clone();
            let add_scope = scope.clone();
            menu.min_w(window.rem_size() * 11.)
                .item(item(
                    "orchestra-toggle-enabled",
                    if enabled { "Disable" } else { "Enable" },
                    &view,
                    &scope,
                    Some(Choice::Edit(enable)),
                ))
                .separator()
                .submenu("Add Instrument", window, cx, move |menu, window, _| {
                    add_generic(menu, &add_view, add_scope.clone(), window)
                })
                .item(item(
                    "orchestra-copy",
                    "Copy",
                    &view,
                    &scope,
                    copy_allowed.then(|| Choice::Copy(target.clone())),
                ))
                .item(item(
                    "orchestra-paste",
                    "Paste",
                    &view,
                    &scope,
                    paste.map(Choice::Edit),
                ))
                .separator()
                .item(item(
                    "orchestra-remove",
                    "Remove",
                    &view,
                    &scope,
                    Some(Choice::Edit(remove)),
                ))
        })
    }

    pub(super) fn toggle_assignment(
        &mut self,
        target: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        let Some(row) = project.instruments().iter().find(|row| row.id == target) else {
            return;
        };
        let Some(scope) = Scope::new(self, window, cx) else {
            return;
        };
        cx.emit(scope.operation(ArrangementEdit::SetEnabled {
            target,
            enabled: !row.enabled,
        }));
    }

    pub(super) fn paste_from_table(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        let primary = if cfg!(target_os = "macos") {
            modifiers.platform && !modifiers.control
        } else {
            modifiers.control && !modifiers.platform
        };
        if !primary || modifiers.alt || modifiers.shift || event.keystroke.key != "v" {
            return;
        }
        if self.paste_selected(window, cx) {
            cx.stop_propagation();
        }
    }

    pub(super) fn paste_selected(&self, window: &Window, cx: &mut Context<Self>) -> bool {
        if !self.table_focus.is_focused(window) || self.clipboard.is_none() {
            return false;
        }
        let selected = self.project.read(cx).selected_instrument();
        if let Some(edit) = self.paste_edit(selected, cx)
            && let Some(scope) = Scope::new(self, window, cx)
        {
            cx.emit(scope.operation(edit));
        }
        true
    }

    fn paste_edit(&self, insert_after: Option<&str>, cx: &App) -> Option<ArrangementEdit> {
        let clipboard = self.clipboard.as_ref()?;
        let document = self.project.read(cx).history()?.document();
        document
            .can_insert_instrument_after(insert_after)
            .then(|| ArrangementEdit::Paste {
                insert_after: insert_after.map(str::to_owned),
                clipboard: clipboard.clone(),
            })
    }

    fn copy_ready(&self, target: &str, cx: &App) -> bool {
        let local = self.opcodes.read(cx);
        self.project.read(cx).can_set_range(cx)
            && !(local.instrument_target() == Some(target) && local.dirty(cx))
    }

    fn choose(&mut self, scope: &Scope, choice: &Choice, window: &Window, cx: &mut Context<Self>) {
        if !scope.current(self, window, cx) {
            return;
        }
        match choice {
            Choice::Edit(op) => cx.emit(scope.operation(op.clone())),
            Choice::Copy(target) => {
                let project = self.project.read(cx);
                if self.copy_ready(target, cx)
                    && let Some(history) = project.history()
                    && let Ok(copy) = history.document().copy_instrument(target)
                {
                    self.clipboard = Some(copy);
                    cx.notify();
                }
            }
        }
    }
}

fn add_generic(
    menu: PopupMenu,
    view: &WeakEntity<Orchestra>,
    scope: Scope,
    window: &Window,
) -> PopupMenu {
    menu.min_w(window.rem_size() * (180. / 16.)).item(item(
        "orchestra-add-generic",
        "Generic Instrument",
        view,
        &scope,
        Some(Choice::Edit(ArrangementEdit::Add {})),
    ))
}

fn item(
    selector: &'static str,
    label: &'static str,
    view: &WeakEntity<Orchestra>,
    scope: &Scope,
    choice: Option<Choice>,
) -> PopupMenuItem {
    let view = view.clone();
    let scope = scope.clone();
    PopupMenuItem::element(move |_, _| div().debug_selector(move || selector.into()).child(label))
        .accessibility_label(label)
        .disabled(choice.is_none())
        .on_click(move |_, window, cx| {
            if let Some(choice) = choice.as_ref() {
                let _ = view.update(cx, |orchestra, cx| {
                    orchestra.choose(&scope, choice, window, cx)
                });
            }
        })
}
