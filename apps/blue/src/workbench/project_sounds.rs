//! Project history owns all mutations to this projection of the active project's shared SoundObject definitions.
#[cfg(test)]
mod tests;

use super::library_transfer::{self as transfers, ProjectDrag, Transfer};
use crate::style::{BlueTypography, TextRole};
use crate::{
    project::ProjectEditor,
    style::{palette, unit},
};
use blue_data::project::SelectionEdit;
use blue_data::project::{ProjectDocument, ProjectSoundObject};
use blue_host::libraries::LibraryType;
use gpui_kit::component::{
    input::{Copy, Cut, Paste},
    menu::{ContextMenuExt, PopupMenuItem},
};
use gpui_kit::{prelude::FluentBuilder, *};
use std::rc::Rc;

pub(super) struct Change {
    pub document: String,
    pub revision: u32,
    pub edit: SelectionEdit,
    pub cut: Option<Transfer>,
}
impl EventEmitter<Change> for ProjectSounds {}

#[derive(Clone, Copy)]
enum Action {
    Copy,
    Cut,
    Delete,
    Paste,
}

pub(super) struct Pick {
    pub document: String,
    pub id: String,
    pub revision: u32,
}

impl EventEmitter<Pick> for ProjectSounds {}

#[derive(PartialEq, Eq)]
struct Stamp {
    document: String,
    revision: u32,
}

struct Definitions {
    stamp: Rc<Stamp>,
    rows: Vec<ProjectSoundObject>,
}

pub(super) struct ProjectSounds {
    project: Entity<ProjectEditor>,
    pub(super) item: Option<WeakEntity<super::library_item::Item>>,
    definitions: Option<Definitions>,
    selected: Option<String>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _project_observation: Subscription,
}

impl ProjectSounds {
    pub(super) fn new(project: Entity<ProjectEditor>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&project, |panel, _, cx| panel.refresh(cx));
        let mut panel = Self {
            project,
            definitions: None,
            item: None,
            selected: None,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            _project_observation: observation,
        };
        panel.refresh(cx);
        panel
    }

    fn document(project: &ProjectEditor) -> Option<(&ProjectDocument, &str)> {
        Some((
            project.history()?.document(),
            &project.transport()?.patch.document,
        ))
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let current = Self::document(self.project.read(cx));
        let Some((document, id)) = current else {
            if self.definitions.take().is_some() {
                self.selected = None;
                self.scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            }
            return;
        };
        let same_document = self
            .definitions
            .as_ref()
            .is_some_and(|view| view.stamp.document == id);
        if same_document
            && self
                .definitions
                .as_ref()
                .is_some_and(|view| view.stamp.revision == document.revision())
        {
            return;
        }

        let rows = document.project_sound_objects();
        if !same_document
            || self
                .selected
                .as_ref()
                .is_some_and(|id| !rows.iter().any(|row| &row.id == id))
        {
            self.selected = None;
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        self.definitions = Some(Definitions {
            stamp: Rc::new(Stamp {
                document: id.to_owned(),
                revision: document.revision(),
            }),
            rows,
        });
        cx.notify();
    }

    fn current(&self, stamp: &Stamp, cx: &App) -> bool {
        Self::document(self.project.read(cx))
            .is_some_and(|(doc, id)| stamp.document == id && stamp.revision == doc.revision())
    }

    fn pick(&mut self, stamp: &Stamp, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(stamp, cx)
            || !self.definitions.as_ref().is_some_and(|view| {
                view.stamp.as_ref() == stamp && view.rows.iter().any(|row| row.id == id)
            })
        {
            return;
        }
        // A hosted editor can refuse the switch. Wait for its actual
        // definition before changing the highlight or taking field focus.
        if self.item.is_none() {
            self.select_definition(id, cx);
            window.focus(&self.focus, cx);
        }
        cx.emit(Pick {
            document: stamp.document.clone(),
            id: id.to_owned(),
            revision: stamp.revision,
        });
    }

    pub(super) fn select_definition(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.selected.as_deref() != Some(id)
            && self
                .definitions
                .as_ref()
                .is_some_and(|view| view.rows.iter().any(|row| row.id == id))
        {
            self.selected = Some(id.to_owned());
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(super) fn selected_id(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    fn transfer(&self, stamp: &Stamp, id: &str, cx: &App) -> Option<Transfer> {
        if !self.current(stamp, cx) {
            return None;
        }
        let (doc, _) = Self::document(self.project.read(cx))?;
        let row = self
            .definitions
            .as_ref()?
            .rows
            .iter()
            .find(|row| row.id == id)?;
        if self
            .item
            .as_ref()
            .and_then(|i| i.upgrade())
            .is_some_and(|i| i.read(cx).pending_definition(&stamp.document, id, cx))
        {
            return None;
        }
        let xml = doc
            .detached_project_sound_object_xml(id)
            .unwrap_or_default();
        let mut value = Transfer::detached(LibraryType::SoundObject, row.name.clone(), xml);
        value.project = Some((stamp.document.clone(), id.to_owned()));
        value.project_definition_xml = doc.project_sound_object_xml(id);
        if value.xml.is_empty() {
            value = value.restrict_project_paste(stamp.document.clone());
        }
        Some(value)
    }

    fn paste(&self, value: &Transfer, stamp: &Stamp, cx: &mut Context<Self>) {
        if value.kind == LibraryType::SoundObject
            && !value.xml.is_empty()
            && value.can_paste_into(&stamp.document)
            && value.valid(cx)
            && self.current(stamp, cx)
        {
            cx.emit(Change {
                document: stamp.document.clone(),
                revision: stamp.revision,
                edit: SelectionEdit::AddShared {
                    xml: value.xml.clone(),
                },
                cut: None,
            });
        }
    }

    fn action(&self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &self.definitions else {
            return;
        };
        let stamp = &view.stamp;
        if !self.current(stamp, cx) {
            return;
        }
        if matches!(action, Action::Paste) {
            if let Some(value) = transfers::current(cx) {
                self.paste(&value, stamp, cx)
            }
            return;
        }
        let Some(id) = self.selected.as_deref() else {
            return;
        };
        let mut cut = None;
        if !matches!(action, Action::Delete) {
            let Some(mut value) = self.transfer(stamp, id, cx) else {
                super::files::alert(
                    "Save or revert the shared definition before copying it.",
                    window,
                    cx,
                );
                return;
            };
            if matches!(action, Action::Copy) {
                transfers::copy(value, cx);
                return;
            }
            if value.xml.is_empty() {
                super::files::alert(
                    "This SoundObject can only be linked in its original project.",
                    window,
                    cx,
                );
                return;
            }
            value.project_definition_xml = None;
            value.project = None;
            cut = Some(value);
        }
        cx.emit(Change {
            document: stamp.document.clone(),
            revision: stamp.revision,
            edit: SelectionEdit::RemoveShared { id: id.to_owned() },
            cut,
        });
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        let command = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let action = match e.keystroke.key.as_str() {
            "delete" | "backspace" if m == Modifiers::default() => Some(Action::Delete),
            "c" if command && !m.shift && !m.alt => Some(Action::Copy),
            "x" if command && !m.shift && !m.alt => Some(Action::Cut),
            "v" if command && !m.shift && !m.alt => Some(Action::Paste),
            _ => None,
        };
        if let Some(action) = action {
            self.action(action, window, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if e.keystroke.modifiers != Modifiers::default() {
            return;
        }
        let Some(view) = self
            .definitions
            .as_ref()
            .filter(|v| !v.rows.is_empty() && self.current(&v.stamp, cx))
        else {
            return;
        };
        let selected = self
            .selected
            .as_ref()
            .and_then(|id| view.rows.iter().position(|row| &row.id == id));
        let target = match e.keystroke.key.as_str() {
            "up" => selected.map_or(0, |i| i.saturating_sub(1)),
            "down" => selected.map_or(0, |i| (i + 1).min(view.rows.len() - 1)),
            "home" => 0,
            "end" => view.rows.len() - 1,
            "enter" | "space" => {
                if let Some(index) = selected {
                    let stamp = view.stamp.clone();
                    let id = view.rows[index].id.clone();
                    self.pick(&stamp, &id, window, cx);
                }
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        self.selected = Some(view.rows[target].id.clone());
        self.scroll.scroll_to_item(target);
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn row(
        &self,
        index: usize,
        item: &ProjectSoundObject,
        stamp: &Rc<Stamp>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let owner = cx.weak_entity();
        let key = item.id.clone();
        let origin = stamp.clone();
        let drag = ProjectDrag::new(LibraryType::SoundObject, item.name.clone(), move |_, cx| {
            let panel = owner.upgrade()?;
            let transfer = panel.read(cx).transfer(&origin, &key, cx)?;
            let project = panel.read(cx).project.clone();
            let expected = origin.clone();
            Some(transfer.guarded(move |cx| {
                Self::document(project.read(cx)).is_some_and(|(doc, id)| {
                    id == expected.document && doc.revision() == expected.revision
                })
            }))
        });
        let right = item.id.clone();
        let target = item.id.clone();
        let stamp = stamp.clone();
        let selected = self.selected.as_deref() == Some(item.id.as_str());
        div()
            .id(SharedString::from(item.id.clone()))
            .debug_selector(move || format!("project-sound-object-{index}"))
            .role(Role::TreeItem)
            .aria_label(item.name.clone())
            .aria_selected(selected)
            .flex()
            .flex_none()
            .items_center()
            .h(unit(28.))
            .w_full()
            .min_w_0()
            .pl(unit(31.))
            .pr(unit(4.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgba(0))
            .when(selected, |row| {
                row.bg(rgba(palette::SELECTION))
                    .border_color(rgb(palette::FOCUS))
            })
            .when(!selected, |row| {
                row.hover(|style| style.bg(rgb(palette::BUTTON_HOVER)))
            })
            .cursor_pointer()
            .child(div().min_w_0().flex_1().truncate().child(item.name.clone()))
            .on_drag(drag, ProjectDrag::start)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, window, cx| {
                    this.selected = Some(right.clone());
                    window.focus(&this.focus, cx);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |panel, _, w, cx| panel.pick(&stamp, &target, w, cx)))
    }
}

impl Focusable for ProjectSounds {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ProjectSounds {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let stamp = self.definitions.as_ref().map(|v| v.stamp.clone());
        let apply =
            move |p: &mut Self, value: &Transfer, _: &mut Window, cx: &mut Context<Self>| {
                if let Some(stamp) = &stamp {
                    p.paste(value, stamp, cx)
                }
            };
        let dropped = apply.clone();
        let pane = div()
            .id("project-sound-objects")
            .debug_selector(|| "project-sound-objects".into())
            .role(Role::Tree)
            .aria_label("Project SoundObjects")
            .track_focus(&self.focus)
            .tab_index(0)
            .size_full()
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .flex()
            .flex_col()
            .min_h_0();
        let Some(view) = self.definitions.as_ref() else {
            return pane
                .items_center()
                .justify_center()
                .bg(rgb(palette::BACKGROUND))
                .px(unit(16.))
                .text_color(rgb(palette::MUTED))
                .child("No project loaded")
                .into_any_element();
        };
        pane.bg(rgb(0))
            .p(unit(4.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_key_down(cx.listener(Self::key))
            .on_action(cx.listener(|p, _: &Copy, w, cx| p.action(Action::Copy, w, cx)))
            .on_action(cx.listener(|p, _: &Cut, w, cx| p.action(Action::Cut, w, cx)))
            .on_action(cx.listener(|p, _: &Paste, w, cx| p.action(Action::Paste, w, cx)))
            .can_drop(|data, _, cx| {
                transfers::drag_value(data, cx)
                    .is_some_and(|v| v.kind == LibraryType::SoundObject && !v.xml.is_empty())
            })
            .on_drop(cx.listener(apply))
            .on_drop(cx.listener(move |p, d: &ProjectDrag, w, cx| {
                if let Some(v) = d.transfer() {
                    dropped(p, &v, w, cx)
                }
            }))
            .children(
                view.rows
                    .iter()
                    .enumerate()
                    .map(|(index, row)| self.row(index, row, &view.stamp, cx)),
            )
            .when(view.rows.is_empty(), |tree| {
                tree.child(
                    div()
                        .debug_selector(|| "project-sound-objects-empty".into())
                        .px(unit(12.))
                        .py(unit(8.))
                        .blue_text(TextRole::Subheadline)
                        .text_color(rgb(palette::MUTED))
                        .child("No items"),
                )
            })
            .context_menu(move |menu, window, cx| {
                let mut menu = crate::menus::bounded_popup(menu, window);
                let Some(entity) = owner.upgrade() else {
                    return menu;
                };
                let this = entity.read(cx);
                let Some(view) = &this.definitions else {
                    return menu;
                };
                let origin = window.window_handle();
                let generation = transfers::generation(cx);
                let selected = this.selected.clone();
                let stamp = view.stamp.clone();
                let linked = view
                    .rows
                    .iter()
                    .any(|row| Some(&row.id) == selected.as_ref() && row.linked_instance_count > 0);
                for (action, label) in [
                    (Action::Copy, "Copy"),
                    (Action::Cut, "Cut"),
                    (Action::Paste, "Paste"),
                    (Action::Delete, "Delete"),
                ] {
                    let enabled = match action {
                        Action::Paste => transfers::current(cx).is_some_and(|v| {
                            v.kind == LibraryType::SoundObject && !v.xml.is_empty()
                        }),
                        Action::Copy => selected.is_some(),
                        _ => selected.is_some() && !linked,
                    };
                    let owner = owner.clone();
                    let selected = selected.clone();
                    let stamp = stamp.clone();
                    menu = menu.item(
                        PopupMenuItem::element(move |_, _| crate::style::popup::label(label))
                            .accessibility_label(label)
                            .disabled(!enabled)
                            .on_click(move |_, window, cx| {
                                _ = owner.update(cx, |p, cx| {
                                    if origin == window.window_handle()
                                        && p.current(&stamp, cx)
                                        && (!matches!(action, Action::Paste)
                                            || generation == transfers::generation(cx))
                                        && p.selected == selected
                                    {
                                        p.action(action, window, cx)
                                    }
                                });
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }
}
