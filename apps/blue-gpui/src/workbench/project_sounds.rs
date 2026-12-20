//! Read-only projection of the active project's shared SoundObject definitions.
#[cfg(test)]
mod tests;

use crate::{
    project::ProjectEditor,
    style::{palette, unit},
};
use blue_data::project::{ProjectDocument, ProjectSoundObject};
use gpui_kit::{prelude::FluentBuilder, *};
use std::rc::Rc;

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
        self.selected = Some(id.to_owned());
        window.focus(&self.focus, cx);
        cx.emit(Pick {
            document: stamp.document.clone(),
            id: id.to_owned(),
            revision: stamp.revision,
        });
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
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
        let pane = div()
            .id("project-sound-objects")
            .debug_selector(|| "project-sound-objects".into())
            .role(Role::Tree)
            .aria_label("Project SoundObjects")
            .track_focus(&self.focus)
            .tab_index(0)
            .size_full()
            .text_size(unit(13.))
            .line_height(unit(16.))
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
                .child("No project loaded");
        };
        pane.bg(rgb(0))
            .p(unit(4.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_key_down(cx.listener(Self::key))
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
                        .text_size(unit(11.))
                        .text_color(rgb(palette::MUTED))
                        .child("No items"),
                )
            })
    }
}
