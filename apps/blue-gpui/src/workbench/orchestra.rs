//! The draft owns the body editor. This dock only selects and displays it.
use crate::panels::CodeViewport;
use crate::project::{ProjectEditor, Target};
use crate::style::palette;
use gpui_kit::{
    component::{ActiveTheme, tooltip::Tooltip},
    prelude::FluentBuilder,
    *,
};

pub(super) struct Orchestra {
    project: Entity<ProjectEditor>,
    viewport: CodeViewport,
}

impl Orchestra {
    pub(super) fn new(project: Entity<ProjectEditor>, cx: &mut Context<Self>) -> Self {
        cx.subscribe(&project, |_, _, _: &crate::project::DraftReplaced, cx| {
            cx.notify()
        })
        .detach();
        Self {
            project,
            viewport: Default::default(),
        }
    }
}

impl Render for Orchestra {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.project.read(cx);
        let selected = p.selected_instrument();
        let current = p
            .instruments()
            .iter()
            .find(|i| Some(i.id.as_str()) == selected);
        let body = p.draft.as_ref().and_then(|d| d.body.as_ref());
        let bg = cx.theme().background;
        let border = cx.theme().border;
        let muted = cx.theme().muted_foreground;

        div()
            .size_full()
            .flex()
            .bg(bg)
            .debug_selector(|| "orchestra".into())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(relative(0.32))
                    .max_w(rems(15.))
                    .min_w_0()
                    .bg(rgb(palette::SIDEBAR))
                    .border_r_1()
                    .border_color(border)
                    .child(
                        div()
                            .px_2()
                            .py_2()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Arrangement"),
                    )
                    .child(
                        div()
                            .id("assignments")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .children(p.instruments().iter().enumerate().map(|(i, assignment)| {
                                let id = assignment.id.clone();
                                let kind = assignment
                                    .kind
                                    .rsplit('.')
                                    .next()
                                    .unwrap_or(assignment.kind);
                                let enabled = if assignment.enabled { "" } else { "Off  ·  " };
                                let name =
                                    format!("{}   {}", assignment.arrangement_id, assignment.name);
                                let detail = format!("{enabled}{kind}");
                                let tip = format!("{name}\n{detail}");
                                div()
                                    .id(("instrument", i))
                                    .debug_selector(|| format!("instrument-{i}"))
                                    .px_2()
                                    .py_2()
                                    .cursor_pointer()
                                    .overflow_hidden()
                                    .border_l_2()
                                    .border_color(rgb(palette::SIDEBAR))
                                    .when(selected == Some(id.as_str()), |row| {
                                        row.bg(rgb(palette::SELECTED_TAB)).border_color(cx.theme().primary)
                                    })
                                    .hover(|row| row.bg(rgb(palette::BUTTON_HOVER)))
                                    .child(div().truncate().child(name))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_color(muted)
                                            .text_size(rems(0.75))
                                            .child(detail),
                                    )
                                    .tooltip(move |window, cx| {
                                        Tooltip::new(tip.clone()).build(window, cx)
                                    })
                                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                                        window.prevent_default()
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.project.update(cx, |p, cx| {
                                            p.request_switch(
                                                Target::Instrument(id.clone()),
                                                window,
                                                cx,
                                            )
                                        });
                                    }))
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .bg(rgb(palette::CANVAS))
                    .when_some(current, |el, item| {
                        el.child(
                            div()
                                .px_3()
                                .py_2()
                                .truncate()
                                .bg(rgb(palette::PANEL_HEADER))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!(
                                    "{}   {}  ·  {}",
                                    item.arrangement_id,
                                    item.name,
                                    if body.is_some() {
                                        "Instrument body"
                                    } else {
                                        "Read only"
                                    }
                                )),
                        )
                    })
                    .when_some(body, |el, editor| {
                        el.child(
                            self.viewport
                                .element(editor, "GenericInstrument body")
                                .debug_selector(|| "instrument-body".into()),
                        )
                    })
                    .when(body.is_none(), |el| {
                        let guidance = match current {
                            None => "This project has no assigned instruments.".to_string(),
                            Some(i) => {
                                let kind = i.kind.rsplit('.').next().unwrap_or(i.kind);
                                format!("{kind} editing is unavailable. Its data is preserved. Select a GenericInstrument to edit Csound text.")
                            }
                        };
                        el.child(div().id("instrument-info").debug_selector(|| "instrument-info".into())
                            .flex_1().min_h_0().overflow_y_scroll().p_3().text_color(muted).child(guidance))
                    }),
            )
    }
}
