use super::{ProjectEditor, ScoreRevealed, Target};
use crate::style::{palette, unit};
use gpui_kit::{
    base::ElementExt,
    component::{ActiveTheme, input::Editor},
    prelude::FluentBuilder,
    *,
};
use std::{cell::Cell, path::PathBuf, rc::Rc};

type CaretLocation = (EntityId, usize, Size<Pixels>, Pixels);

pub(crate) struct ProjectDetails {
    project: Entity<ProjectEditor>,
    text: DetailsText,
    scroll: ScrollHandle,
    score_scroll: ScrollHandle,
    revealed: Rc<Cell<Option<CaretLocation>>>,
    _subscriptions: [Subscription; 2],
}

#[derive(Default)]
struct DetailsText {
    // One editor owns one document for the lifetime of this pane. Paths can
    // change on Save As without changing the document's committed revision.
    revision: Option<u32>,
    has_draft: bool,
    java_enabled: bool,
    audio_enabled: bool,
    path: Option<PathBuf>,
    fields: Vec<(&'static str, SharedString)>,
    score_rows: Vec<(String, SharedString)>,
    diagnostics: Vec<SharedString>,
}

impl DetailsText {
    fn refresh(&mut self, project: &ProjectEditor) {
        let document = project.session.document();
        let revision = document.map(|doc| doc.revision());
        let has_draft = project.draft.is_some();
        let java_enabled = project.java_enabled();
        let audio_enabled = project.session.audio_root.is_some();
        let path = project.path();
        if self.fields.is_empty()
            || self.revision != revision
            || self.has_draft != has_draft
            || self.java_enabled != java_enabled
            || self.audio_enabled != audio_enabled
            || self.path.as_deref() != path
        {
            let source = path.map_or_else(
                || SharedString::from("Untitled"),
                |p| p.display().to_string().into(),
            );
            self.fields.clear();
            self.fields.push(("FILE", source));
            if !has_draft && let Some(data) = document.and_then(|doc| doc.project()) {
                let view = data.view();
                self.fields.extend([
                    ("TITLE", view.title.into()),
                    (
                        "FIRST INSTRUMENT ASSIGNMENT",
                        view.arrangement_id.unwrap_or("None").into(),
                    ),
                    ("SCORE", view.score_text.into()),
                ]);
            }
            if java_enabled {
                self.fields.push((
                    "JAVA",
                    SharedString::new_static("Play runs project scripts with your permissions."),
                ));
            }
            self.path = path.map(PathBuf::from);
            self.java_enabled = java_enabled;
            self.audio_enabled = audio_enabled;
            if let Some(root) = project.session.audio_root.as_ref() {
                self.fields
                    .push(("AUDIO ROOT", root.display().to_string().into()));
            }
        }
        if self.revision != revision || self.has_draft != has_draft {
            self.score_rows.clear();
            if has_draft {
                self.score_rows
                    .extend(
                        project
                            .session
                            .targets
                            .iter()
                            .enumerate()
                            .map(|(index, target)| {
                                (
                                    target.id.clone(),
                                    format!("{} · {}", index + 1, target.name).into(),
                                )
                            }),
                    );
            }
            self.revision = revision;
            self.has_draft = has_draft;
        }
        if self.diagnostics != project.diagnostics() {
            self.diagnostics.clear();
            self.diagnostics
                .extend(project.diagnostics().iter().map(SharedString::from));
        }
    }
}

impl ProjectDetails {
    pub(crate) fn new(project: Entity<ProjectEditor>, cx: &mut Context<Self>) -> Self {
        let mut text = DetailsText::default();
        text.refresh(project.read(cx));
        let subscriptions = [
            cx.observe(&project, |view, project, cx| {
                view.text.refresh(project.read(cx));
                cx.notify();
            }),
            cx.subscribe(&project, |view, project, _: &ScoreRevealed, cx| {
                view.revealed.set(None);
                if let Some((index, _)) = project.read(cx).selected_phrase() {
                    view.score_scroll.scroll_to_item(index);
                }
                cx.notify();
            }),
        ];
        Self {
            project,
            text,
            scroll: Default::default(),
            score_scroll: Default::default(),
            revealed: Default::default(),
            _subscriptions: subscriptions,
        }
    }
}

impl Render for ProjectDetails {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The painted div owns its hitbox. Resolve row height just once per layout.
        let row_height = rems(2.).to_pixels(window.rem_size());
        let scroll = self.scroll.clone();
        let revealed = self.revealed.clone();
        let project = self.project.read(cx);
        let title = project.draft.as_ref().map(|d| d.title.clone());
        let editor = self.project.clone();
        div()
            .id("project-details")
            .debug_selector(|| "project-details".into())
            .track_scroll(&self.scroll)
            .size_full()
            .overflow_y_scroll()
            .p_3()
            .children(project.draft.as_ref().map(|draft| {
                div()
                    .child("TITLE")
                    .when_else(
                        project.title_in_project_properties(),
                        |panel| panel.child(div().child(draft.title.read(cx).value())),
                        |panel| {
                            panel.child(
                                div().debug_selector(|| "project-title".into()).child(
                                    Editor::new(&draft.title)
                                        .aria_label("Project title")
                                        .h(rems(3.5)),
                                ),
                            )
                        },
                    )
                    .child("GENERIC SCORES")
                    .child(
                        div()
                            .id("score-list")
                            .debug_selector(|| "score-list".into())
                            .track_scroll(&self.score_scroll)
                            .max_h(rems(8.))
                            .overflow_y_scroll()
                            .children(self.text.score_rows.iter().enumerate().map(
                                |(i, (id, label))| {
                                    let editor = editor.clone();
                                    let id = id.clone();
                                    let selected = draft.base.target.as_ref() == Some(&id);
                                    div()
                                        .id(id.clone())
                                        .debug_selector(|| format!("score-{i}"))
                                        .h(row_height)
                                        .line_height(row_height)
                                        .text_size(rems(0.875))
                                        .px(rems(0.5))
                                        .truncate()
                                        .cursor_pointer()
                                        .when(selected, |row| {
                                            row.bg(cx.theme().accent)
                                                .text_color(cx.theme().accent_foreground)
                                        })
                                        .hover(|row| row.bg(cx.theme().muted))
                                        .child(label.clone())
                                        .on_mouse_down(MouseButton::Left, |_, window, _| {
                                            window.prevent_default()
                                        })
                                        .on_click(move |_, window, cx| {
                                            editor.update(cx, |p, cx| {
                                                p.request_switch(
                                                    Target::Score(id.clone()),
                                                    window,
                                                    cx,
                                                )
                                            });
                                        })
                                },
                            )),
                    )
                    .when(self.text.score_rows.is_empty(), |el| {
                        el.child("No GenericScore to edit.")
                    })
                    .child(
                        div()
                            .text_color(rgb(palette::WARNING))
                            .child(project.message.clone()),
                    )
                    .child(if project.host_enabled() {
                        "Apply changes before Play. Save writes to disk."
                    } else {
                        "Apply to refresh playback. Save writes to disk."
                    })
            }))
            .children(self.text.fields.iter().cloned().map(|(label, value)| {
                div()
                    .pb_3()
                    .child(
                        div()
                            .text_size(unit(11.))
                            .text_color(cx.theme().muted_foreground)
                            .child(label),
                    )
                    .child(div().pt_1().child(value))
            }))
            .children(self.text.diagnostics.iter().map(|message| {
                div()
                    .pb_2()
                    .text_color(if project.session.csd.is_none() {
                        rgb(palette::DANGER)
                    } else {
                        rgb(palette::WARNING)
                    })
                    .child(message.clone())
            }))
            // The editor scrolls its own text. Reveal the caret in the outer
            // form only on navigation or reflow so manual scrolling still works.
            .on_prepaint(move |_, window, cx| {
                let Some(field) = title.filter(|e| e.focus_handle(cx).is_focused(window)) else {
                    revealed.set(None);
                    return;
                };
                let state = field.read(cx);
                let Some(layout) = state.prepaint_caret_geometry() else {
                    return;
                };
                let viewport = scroll.bounds();
                let key = (
                    field.entity_id(),
                    state.cursor(),
                    viewport.size,
                    window.rem_size(),
                );
                if revealed.replace(Some(key)) == Some(key) {
                    return;
                }
                let caret = layout.cursor_bounds();
                let margin = rems(0.25).to_pixels(window.rem_size());
                let delta = if caret.top() < viewport.top() {
                    viewport.top() - caret.top() + margin
                } else if caret.bottom() > viewport.bottom() {
                    viewport.bottom() - caret.bottom() - margin
                } else {
                    return;
                };
                let mut offset = scroll.offset();
                offset.y += delta;
                scroll.set_offset(offset);
                let view = window.current_view();
                cx.defer(move |cx| cx.notify(view));
            })
    }
}

pub struct Unavailable(pub Entity<ProjectEditor>);

impl Render for Unavailable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = self.0.read(cx);
        let waiting =
            preview.host_enabled() && preview.diagnostics().len() == preview.session.warnings;
        div()
            .id("project-error")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .bg(rgb(palette::CANVAS))
            .child(
                div()
                    .text_size(rems(1.))
                    .text_color(if waiting { cx.theme().foreground } else { rgb(palette::DANGER).into() })
                    .child(if waiting && !preview.java_enabled() {
                        "Press Play to generate the CSD using the selected audio folder."
                    } else if waiting {
                        "Java enabled for this project. Play runs scripts with your permissions and generates the CSD."
                    } else { "Project playback unavailable" }),
            )
            .children(
                self.0
                    .read(cx)
                    .diagnostics()
                    .iter()
                    .map(|message| div().pt_3().child(message.clone())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{DetailsText, ProjectDetails, ProjectEditor};
    use gpui_kit::{
        self as gpui, AppContext, Focusable, TestAppContext,
        component::{Root, Theme},
        px, size,
    };
    use std::path::PathBuf;

    #[test]
    fn details_reuse_shared_strings_until_the_project_projection_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a long project name for shared text.blue");
        let mut preview = ProjectEditor::load(path.clone());
        let mut text = DetailsText::default();
        text.refresh(&preview);
        let file = text.fields[0].1.clone();
        let failure = text.diagnostics[0].clone();
        text.refresh(&preview);
        assert_eq!(file.as_ptr(), text.fields[0].1.as_ptr());
        assert_eq!(failure.as_ptr(), text.diagnostics[0].as_ptr());

        std::fs::write(&path, crate::test_support::UNTITLED).unwrap();
        preview = ProjectEditor::load(path);
        text.refresh(&preview);
        assert!(text.diagnostics.is_empty());
        assert!(text.fields.iter().any(|(label, _)| *label == "TITLE"));
    }

    #[gpui::test]
    fn constrained_project_reveals_the_title_caret_after_reflow(cx: &mut TestAppContext) {
        cx.update(gpui::init);
        let mut editor = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let project = cx.new(|cx| {
                let mut preview = ProjectEditor::open(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../rust/fixtures/targets.blue"),
                    true,
                );
                preview.reset_draft(window, cx);
                let draft = preview.draft.as_ref().unwrap();
                editor = Some(draft.title.clone());
                preview
            });
            Root::new(cx.new(|cx| ProjectDetails::new(project, cx)), window, cx)
        });
        let field = editor.unwrap();
        cx.simulate_resize(size(px(450.), px(230.)));
        for factor in [1., 3., 0.5] {
            cx.update(|window, cx| {
                Theme::update(cx, |theme| {
                    theme.font_size = px(16. * factor);
                    theme.mono_font_size = px(13. * factor);
                });
                field.update(cx, |editor, cx| editor.focus(window, cx));
            });
            cx.run_until_parked();
            let viewport = cx.debug_bounds("project-details").unwrap();
            cx.update(|window, cx| {
                assert!(field.focus_handle(cx).is_focused(window));
                let caret = field
                    .read(cx)
                    .prepaint_caret_geometry()
                    .unwrap()
                    .cursor_bounds();
                assert!(
                    caret.top() >= viewport.top() && caret.bottom() <= viewport.bottom(),
                    "caret {caret:?} outside {viewport:?} at {factor}"
                );
            });
        }
    }
}
