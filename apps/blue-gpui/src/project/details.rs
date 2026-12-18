use super::{Preview, ScoreRevealed, Target};
use gpui_kit::{
    base::ElementExt,
    component::{ActiveTheme, input::Editor},
    prelude::FluentBuilder,
    *,
};
use std::{cell::Cell, rc::Rc};

type CaretLocation = (EntityId, usize, Size<Pixels>, Pixels);

pub(crate) struct ProjectDetails {
    project: Entity<Preview>,
    scroll: ScrollHandle,
    score_scroll: ScrollHandle,
    revealed: Rc<Cell<Option<CaretLocation>>>,
    _subscriptions: [Subscription; 2],
}

impl ProjectDetails {
    pub(crate) fn new(project: Entity<Preview>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&project, |_, _, cx| cx.notify()),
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
            scroll: Default::default(),
            score_scroll: Default::default(),
            revealed: Default::default(),
            _subscriptions: subscriptions,
        }
    }

    fn fields(project: &Preview) -> Vec<(&'static str, String)> {
        let source = project
            .path()
            .map_or_else(|| "Untitled".into(), |p| p.display().to_string());
        let mut fields = vec![("FILE", source)];
        if project.draft.is_none()
            && let Some(document) = project.session.document()
            && let Some(data) = document.project()
        {
            let view = data.view();
            fields.extend([
                ("TITLE", view.title.into()),
                (
                    "FIRST INSTRUMENT ASSIGNMENT",
                    view.arrangement_id.unwrap_or("None").into(),
                ),
                ("SCORE", view.score_text.into()),
            ]);
        }
        if project.java_enabled() {
            fields.push((
                "JAVA",
                "Play runs project scripts with your permissions.".into(),
            ));
        }
        fields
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
        let fields = Self::fields(project);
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
                    .child(
                        div().debug_selector(|| "project-title".into()).child(
                            Editor::new(&draft.title)
                                .aria_label("Project title")
                                .h(rems(3.5)),
                        ),
                    )
                    .child("GENERIC SCORES")
                    .child(
                        div()
                            .id("score-list")
                            .debug_selector(|| "score-list".into())
                            .track_scroll(&self.score_scroll)
                            .max_h(rems(8.))
                            .overflow_y_scroll()
                            .children(project.session.targets.iter().enumerate().map(|(i, t)| {
                                let editor = editor.clone();
                                let id = t.id.clone();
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
                                    .child(format!("{} · {}", i + 1, t.name))
                                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                                        window.prevent_default()
                                    })
                                    .on_click(move |_, window, cx| {
                                        editor.update(cx, |p, cx| {
                                            p.request_switch(Target::Score(id.clone()), window, cx)
                                        });
                                    })
                            })),
                    )
                    .when(project.session.targets.is_empty(), |el| {
                        el.child("No GenericScore to edit.")
                    })
                    .child(
                        div()
                            .text_color(rgb(0xfac875))
                            .child(project.message.clone()),
                    )
                    .child(if project.java_enabled() {
                        "Apply changes before Play. Save writes to disk."
                    } else {
                        "Apply to refresh playback. Save writes to disk."
                    })
            }))
            .children(fields.into_iter().map(|(label, value)| {
                div()
                    .pb_3()
                    .child(
                        div()
                            .text_size(rems(11. / 16.))
                            .text_color(cx.theme().muted_foreground)
                            .child(label),
                    )
                    .child(div().pt_1().child(value))
            }))
            .children(project.diagnostics().iter().map(|message| {
                div()
                    .pb_2()
                    .text_color(if project.session.csd.is_none() {
                        rgb(0xf87171)
                    } else {
                        rgb(0xfac875)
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

pub struct Unavailable(pub Entity<Preview>);

impl Render for Unavailable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = self.0.read(cx);
        let waiting =
            preview.java_enabled() && preview.diagnostics().len() == preview.session.warnings;
        div()
            .id("project-error")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .bg(rgb(0x0d0d1a))
            .child(
                div()
                    .text_size(rems(1.))
                    .text_color(if waiting { cx.theme().foreground } else { rgb(0xf87171).into() })
                    .child(if waiting {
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
    use super::{Preview, ProjectDetails};
    use gpui_kit::{
        self as gpui, AppContext, Focusable, TestAppContext,
        component::{Root, Theme},
        px, size,
    };
    use std::path::PathBuf;

    #[gpui::test]
    fn constrained_project_reveals_the_title_caret_after_reflow(cx: &mut TestAppContext) {
        cx.update(gpui::init);
        let mut editor = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let project = cx.new(|cx| {
                let mut preview = Preview::open(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../rust/crates/blue-data/tests/targets.blue"),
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
