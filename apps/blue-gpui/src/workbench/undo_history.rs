use super::{Command, PanelKey, Playback, ProjectEditor, Workbench};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    history::{HistoryEntry, HistoryPosition},
    style::{palette, unit},
    window_content_id,
};
use gpui_kit::{
    base::Disableable,
    component::{
        WindowExt,
        button::{Button, ButtonVariants},
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct UndoHistory {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<Workbench>,
    position: Option<HistoryPosition>,
    enabled: (bool, bool),
    scroll: UniformListScrollHandle,
    _project_observer: Subscription,
    _owner_observer: Option<Subscription>,
}

impl UndoHistory {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        let position = project.read(cx).history().map(|history| history.position());
        let project_observer = cx.observe(&project, |this, _, cx| this.refresh(cx));
        let owner_observer = owner
            .upgrade()
            .map(|owner| cx.observe(&owner, |this, _, cx| this.refresh(cx)));
        Self {
            project,
            owner,
            position,
            enabled: (false, false),
            scroll: UniformListScrollHandle::new(),
            _project_observer: project_observer,
            _owner_observer: owner_observer,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let position = project.history().map(|history| history.position());
        let enabled = self.owner.upgrade().map_or((false, false), |owner| {
            availability(owner.read(cx), project, cx)
        });
        if self.position != position || self.enabled != enabled {
            self.position = position;
            self.enabled = enabled;
            cx.notify();
        }
    }
}

fn availability(owner: &Workbench, project: &ProjectEditor, cx: &App) -> (bool, bool) {
    if project.prompt_active()
        || owner
            .timeline
            .as_ref()
            .is_some_and(|timeline| timeline.read(cx).manager_rename_pending(cx))
    {
        (false, false)
    } else {
        owner.history_actions(Some(project), cx)
    }
}

#[derive(Clone)]
struct Request {
    project: EntityId,
    document: String,
    revision: u32,
    prompt: Option<u64>,
    frame: AnyWindowHandle,
    root: EntityId,
}

impl Request {
    fn capture(project: &Entity<ProjectEditor>, window: &Window, cx: &App) -> Option<Self> {
        let editor = project.read(cx);
        let doc = editor.history()?.document();
        Some(Self {
            project: project.entity_id(),
            document: doc.document_id().into(),
            revision: doc.revision(),
            prompt: editor.prompt_epoch(),
            frame: window.window_handle(),
            root: window_content_id(window, cx)?,
        })
    }

    fn apply(&self, redo: bool, owner: &WeakEntity<Workbench>, window: &mut Window, cx: &mut App) {
        _ = owner.update(cx, |owner, cx| {
            if self.frame != window.window_handle()
                || window_content_id(window, cx) != Some(self.root)
                || !owner.owns_project_window(window, cx)
                || window.has_active_dialog(cx)
            {
                return;
            }
            let Some(pane) = owner.pane_for(PanelKey::UndoHistory, cx) else {
                return;
            };
            let id = pane.entity_id().into();
            if owner.panel_window(id, cx) != self.frame || !owner.performance_panel_visible(id, cx)
            {
                return;
            }
            let Playback::Project(project) = &owner.playback else {
                return;
            };
            let editor = project.read(cx);
            let Some(history) = editor.history() else {
                return;
            };
            let doc = history.document();
            if project.entity_id() != self.project
                || doc.document_id() != self.document
                || doc.revision() != self.revision
                || editor.prompt_epoch() != self.prompt
            {
                return;
            }
            let (can_undo, can_redo) = availability(owner, editor, cx);
            if if redo { can_redo } else { can_undo } {
                owner.apply_project_command(
                    if redo { Command::Redo } else { Command::Undo },
                    window,
                    cx,
                );
            }
        });
    }
}

impl Render for UndoHistory {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .debug_selector(|| "undo-history".into())
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::LIST_BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body);
        let Some(history) = self.project.read(cx).history() else {
            return panel.child(empty("No project loaded"));
        };
        let request = Request::capture(&self.project, window, cx);
        let toolbar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(unit(8.))
            .px(unit(8.))
            .py(unit(6.))
            .border_b_1()
            .border_color(rgba(palette::FAINT_DIVIDER))
            .child(history_button(
                "Undo",
                history.undo_label(),
                self.enabled.0,
                false,
                request.clone(),
                self.owner.clone(),
            ))
            .child(history_button(
                "Redo",
                history.redo_label(),
                self.enabled.1,
                true,
                request,
                self.owner.clone(),
            ));
        let panel = panel.child(toolbar);
        let Some(position) = self.position.as_ref().filter(|position| position.len != 0) else {
            return panel.child(empty("No edits yet."));
        };
        let undone = position.len - position.cursor;
        let divider = (undone != 0).then_some(undone);
        let row_count = position.len + usize::from(divider.is_some());
        let project = self.project.clone();
        let rows = uniform_list("undo-history-list", row_count, move |range, _, cx| {
            let Some(history) = project.read(cx).history() else {
                return Vec::new();
            };
            range
                .filter_map(|index| {
                    if divider == Some(index) {
                        Some(current_row().into_any_element())
                    } else {
                        let entry =
                            index - usize::from(divider.is_some_and(|divider| index > divider));
                        history
                            .entry(entry)
                            .map(|entry| history_row(entry).into_any_element())
                    }
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0()
        .min_w_0();
        panel.child(rows)
    }
}

fn history_button(
    label: &'static str,
    action: Option<&'static str>,
    enabled: bool,
    redo: bool,
    request: Option<Request>,
    owner: WeakEntity<Workbench>,
) -> impl IntoElement {
    let id = if redo {
        "undo-history-redo"
    } else {
        "undo-history-undo"
    };
    let tooltip = action.map_or_else(|| label.to_owned(), |action| format!("{label} {action}"));
    div().debug_selector(move || id.into()).child(
        Button::new(id)
            .secondary()
            .compact()
            .h(unit(24.))
            .px(unit(10.))
            .blue_text(TextRole::Callout)
            .blue_label_role(label, TextRole::Callout)
            .accessibility_label(tooltip.clone())
            .tooltip(tooltip)
            .disabled(!enabled || request.is_none())
            .on_click(move |_, window, cx| {
                if let Some(request) = &request {
                    request.apply(redo, &owner, window, cx);
                }
            }),
    )
}

fn empty(message: &'static str) -> Div {
    div()
        .flex()
        .flex_1()
        .justify_center()
        .px(unit(16.))
        .py(unit(16.))
        .text_color(rgb(palette::MUTED))
        .child(message)
}

fn row() -> Div {
    div()
        .h(unit(24.))
        .px(unit(8.))
        .flex()
        .items_center()
        .min_w_0()
}

fn current_row() -> Div {
    row()
        .debug_selector(|| "undo-history-current".into())
        .border_t_1()
        .border_color(rgba(palette::DIVIDER))
        .blue_text(TextRole::Callout)
        .text_color(rgb(palette::MUTED))
        .child("Current")
}

fn history_row(entry: HistoryEntry) -> impl IntoElement {
    let label = entry.label;
    row()
        .id(("undo-history-entry", entry.id as usize))
        .debug_selector(move || format!("undo-history-entry-{}", entry.id))
        .gap(unit(8.))
        .when(!entry.applied, |el| {
            el.text_color(rgb(palette::MUTED).opacity(0.7))
        })
        .child(
            div()
                .id("label")
                .min_w_0()
                .flex_1()
                .truncate()
                .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
                .child(label),
        )
        .when(entry.saved, |el| {
            el.child(
                div()
                    .debug_selector(|| "undo-history-saved".into())
                    .flex_none()
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgba(palette::DIVIDER))
                    .px(unit(4.))
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(palette::MUTED))
                    .child("Saved"),
            )
        })
        .child(
            div()
                .flex_none()
                .blue_text(TextRole::Callout)
                .text_color(rgb(palette::MUTED))
                .child(format_time(entry.committed_at)),
        )
}

fn format_time(time: SystemTime) -> String {
    let Ok(since) = time.duration_since(UNIX_EPOCH) else {
        return String::new();
    };
    let secs = since.as_secs() % 86_400;
    format!(
        "{:02}:{:02}:{:02} UTC",
        secs / 3_600,
        secs / 60 % 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::{PanelKey, Playback, ProjectEditor, Request, UNIX_EPOCH, Workbench, format_time};
    use crate::test_support::{TARGETS, open_score};
    use blue_data::project::{ProjectEdit, ProjectOperation};
    use gpui_kit as gpui;
    use gpui_kit::{App, Entity, Modifiers, TestAppContext, Window};
    use std::time::Duration;

    #[test]
    fn timestamps_roll_over_at_utc_midnight() {
        assert_eq!(
            format_time(UNIX_EPOCH + Duration::from_secs(86_399)),
            "23:59:59 UTC"
        );
        assert_eq!(
            format_time(UNIX_EPOCH + Duration::from_secs(86_400)),
            "00:00:00 UTC"
        );
    }

    fn project(shell: &Entity<Workbench>, cx: &App) -> Entity<ProjectEditor> {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        project.clone()
    }

    fn rename(shell: &Entity<Workbench>, title: &str, window: &mut Window, cx: &mut App) {
        let editor = project(shell, cx);
        let history = editor.read(cx).history().unwrap();
        let patch = history.document().patch(
            None,
            ProjectEdit {
                title: Some(title.to_owned()),
                ..Default::default()
            },
        );
        assert!(shell.update(cx, |owner, cx| {
            owner.apply_project_command(ProjectOperation::Text(patch).into(), window, cx)
        }));
    }

    #[gpui::test]
    fn edit_menu_and_standard_shortcuts_replay_one_project_step(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        view.dispatch_action(crate::ShowUndoHistory);
        view.run_until_parked();
        for title in ["First", "Second"] {
            view.update(|window, cx| rename(&shell, title, window, cx));
            view.run_until_parked();
        }
        let modifier = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        let cursor = |cx: &App| {
            project(&shell, cx)
                .read(cx)
                .history()
                .unwrap()
                .position()
                .cursor
        };
        for (keys, expected) in [("alt-z", 2), ("z", 1), ("alt-shift-z", 1), ("shift-z", 2)] {
            view.simulate_keystrokes(&format!("{modifier}-{keys}"));
            view.run_until_parked();
            assert_eq!(view.update(|_, cx| cursor(cx)), expected, "{keys}");
        }
        let menus = crate::menus::application();
        let edit = menus.iter().find(|menu| menu.name == "Edit").unwrap();
        let mut steps = Vec::new();
        for item in &edit.items {
            if let gpui::MenuItem::Action { name, action, .. } = item
                && (name.starts_with("Undo") || name.starts_with("Redo"))
            {
                view.update(|window, cx| window.dispatch_action(action.boxed_clone(), cx));
                view.run_until_parked();
                steps.push((name.to_string(), view.update(|_, cx| cursor(cx))));
            }
        }
        assert_eq!(steps, [("Undo".to_string(), 1), ("Redo".to_string(), 2)]);
    }

    #[gpui::test]
    fn undo_history_buttons_replay_through_the_workbench(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        assert!(view.debug_bounds("undo-history").is_none());
        view.dispatch_action(crate::ShowUndoHistory);
        view.run_until_parked();
        assert!(view.debug_bounds("undo-history").is_some());
        view.update(|window, cx| rename(&shell, "New title", window, cx));
        view.run_until_parked();
        for (button, expected) in [("undo-history-undo", (0, 1)), ("undo-history-redo", (1, 1))] {
            let button = view.debug_bounds(button).unwrap();
            view.simulate_click(button.center(), Modifiers::default());
            view.run_until_parked();
            let actual = view.update(|_, cx| {
                let project = project(&shell, cx);
                let position = project.read(cx).history().unwrap().position();
                (position.cursor, position.len)
            });
            assert_eq!(actual, expected);
            assert_eq!(
                view.debug_bounds("undo-history-current").is_some(),
                expected.0 == 0
            );
        }
    }

    #[gpui::test]
    fn stale_and_detached_history_requests_leave_the_branch_intact(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        view.dispatch_action(crate::ShowUndoHistory);
        view.run_until_parked();
        view.update(|window, cx| {
            rename(&shell, "First", window, cx);
            let editor = project(&shell, cx);
            let stale = Request::capture(&editor, window, cx).unwrap();
            rename(&shell, "Second", window, cx);
            stale.apply(false, &shell.downgrade(), window, cx);
            assert_eq!(editor.read(cx).history().unwrap().position().cursor, 2);

            let detached = Request::capture(&editor, window, cx).unwrap();
            let owner = shell.read(cx);
            let pane = owner.pane_for(PanelKey::UndoHistory, cx).unwrap();
            let area = owner.area.clone();
            area.update(cx, |area, cx| area.remove_panel(pane, window, cx));
            detached.apply(false, &shell.downgrade(), window, cx);
            assert_eq!(editor.read(cx).history().unwrap().position().cursor, 2);
        });
    }
}
