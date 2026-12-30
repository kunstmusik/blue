//! One local draft for both project rulers. No object or marker conversions.
use super::*;
use crate::style::BlueButton;
use crate::{
    settings::SmpteFormatChoice,
    style::{BlueTypography, TextRole},
    workbench::transport::FORMATS,
};
use gpui_kit::component::{
    Icon, IconName,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    menu::DropdownMenu,
};

#[derive(Clone, Copy)]
struct Values {
    units: [&'static str; 2],
    enabled: bool,
    format: SmpteFormatChoice,
}

impl Values {
    fn edit(self) -> ScoreTimingEdit {
        ScoreTimingEdit::SetRuler {
            primary: self.units[0].into(),
            secondary: self.units[1].into(),
            secondary_enabled: self.enabled,
            frame_rate: self.format.frame_rate(),
            drop_frame: self.format.drop_frame(),
        }
    }
}

struct Ruler {
    values: Values,
    scope: Scope,
    source: WeakEntity<Timeline>,
    dialog: Option<DialogId>,
    error: Option<String>,
    cancel: FocusHandle,
    save: FocusHandle,
}

impl Timeline {
    pub(in crate::workbench::timeline) fn show_ruler_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.marker_renaming() || window.has_active_dialog(cx) || !self.curve_host(window, cx) {
            return;
        }
        let project = self.project.read(cx);
        if !project.can_set_range(cx) {
            return;
        }
        let (Some(history), Some(t)) = (project.history(), project.transport()) else {
            return;
        };
        let Some(format) = SmpteFormatChoice::ALL.into_iter().find(|f| {
            f.frame_rate() == t.smpte_frame_rate() && f.drop_frame() == t.smpte_drop_frame()
        }) else {
            return;
        };
        let values = Values {
            units: t.ruler_formats(),
            enabled: t.secondary_ruler_enabled(),
            format,
        };
        let Some(request) = TimingRequest::new(
            history.document().score_timing_patch(values.edit()),
            window,
            cx,
        ) else {
            return;
        };
        let scope = Scope {
            request,
            path: self.path.clone(),
            prompt: project.prompt_epoch(),
        };
        self.prepare_timing_modal(cx);
        let source = cx.entity();
        let form = cx.new(|cx: &mut Context<Ruler>| {
            cx.observe_in(&source, window, |form, _, window, cx| {
                form.retire_stale(window, cx)
            })
            .detach();
            cx.observe_in(&self.project, window, |form, _, window, cx| {
                form.retire_stale(window, cx)
            })
            .detach();
            Ruler {
                values,
                scope,
                source: source.downgrade(),
                dialog: None,
                error: None,
                cancel: cx.focus_handle().tab_stop(true),
                save: cx.focus_handle().tab_stop(true),
            }
        });
        let view = form.clone();
        window.focus(&self.focus, cx);
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let key = view.downgrade();
            let closed = view.downgrade();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(448.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.94))
                .p_0()
                .rounded(unit(8.))
                .bg(rgb(palette::POPOVER))
                .border_color(rgba(palette::MENU_BORDER))
                .close_button(false)
                .on_ok(move |_, window, cx| {
                    let _ = key.update(cx, |form, cx| {
                        if form.cancel.is_focused(window) {
                            form.close(window, cx);
                        } else if form.save.is_focused(window) {
                            form.apply(window, cx);
                        }
                    });
                    false
                })
                .on_close(move |_, _, cx| {
                    let _ = closed.update(cx, |form, _| form.dialog = None);
                })
                .child(view.clone())
        });
        form.update(cx, |form, _| form.dialog = Some(id));
        cx.notify();
    }
}

impl Ruler {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take()
            && self.scope.request.in_frame(window, cx)
        {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn retire_stale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some()
            && !self
                .source
                .upgrade()
                .is_some_and(|source| self.scope.current(source.read(cx), window, cx))
        {
            self.close(window, cx);
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.retire_stale(window, cx);
        if self.dialog.is_none() {
            return;
        }
        let mut request = self.scope.request.clone();
        let new = self.values.edit();
        if new == request.patch.edit {
            self.close(window, cx);
            return;
        }
        request.patch.edit = new;
        let Some(owner) = self
            .source
            .upgrade()
            .and_then(|source| source.read(cx).owner.upgrade())
        else {
            self.close(window, cx);
            return;
        };
        match owner.update(cx, |owner, cx| {
            owner.apply_timing_request(&request, window, cx)
        }) {
            Ok(()) => self.close(window, cx),
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    fn selector<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        label: &'static str,
        selected: T,
        choices: [(T, &'static str); N],
        change: fn(&mut Values, T),
        cx: &Context<Self>,
    ) -> Div {
        let owner = cx.weak_entity();
        let title = choices
            .iter()
            .find(|(v, _)| *v == selected)
            .map_or("—", |(_, label)| *label);
        div()
            .flex()
            .items_center()
            .gap(unit(8.))
            .child(
                div()
                    .w(unit(64.))
                    .text_color(rgb(palette::MUTED))
                    .child("Format:"),
            )
            .child(
                div()
                    .debug_selector(move || id.into())
                    .flex_1()
                    .min_w_0()
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgba(palette::DIVIDER))
                    .bg(rgb(palette::SURFACE))
                    .child(
                        Button::new(id)
                            .ghost()
                            .compact()
                            .w_full()
                            .h(unit(26.))
                            .px(unit(8.))
                            .py_0()
                            .min_w_0()
                            .accessibility_label(format!("{label}, {title}"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .min_w_0()
                                    .blue_text(TextRole::Body)
                                    .font_weight(FontWeight::NORMAL)
                                    .child(
                                        div().truncate().child(crate::style::observed(id, title)),
                                    )
                                    .child(
                                        Icon::new(IconName::ChevronDown)
                                            .size(unit(14.))
                                            .text_color(rgb(palette::MUTED)),
                                    ),
                            )
                            .dropdown_menu(move |menu, popup_window, _| {
                                let mut menu = crate::menus::bounded_popup(menu, popup_window);
                                for (value, label) in choices {
                                    let owner = owner.clone();
                                    menu = menu.item(
                                        crate::style::popup::item(label)
                                            .checked(value == selected)
                                            .on_click(move |_, window, cx| {
                                                let _ = owner.update(cx, |form, cx| {
                                                    form.retire_stale(window, cx);
                                                    if form.dialog.is_some() {
                                                        change(&mut form.values, value);
                                                        cx.notify();
                                                    }
                                                });
                                            }),
                                    );
                                }
                                menu
                            }),
                    ),
            )
    }
}

impl Render for Ruler {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let heading = |title: &'static str| {
            div()
                .blue_text(TextRole::Headline)
                .font_weight(FontWeight::BOLD)
                .child(crate::style::measured(title))
        };
        let formats = FORMATS.map(|(unit, label, _)| (unit, label));
        div()
            .debug_selector(|| "score-ruler-editor".into())
            .flex()
            .flex_col()
            .p(unit(16.))
            .gap(unit(12.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .child(
                crate::style::dialog_heading("Ruler Configuration")
                    .pb(unit(8.))
                    .border_b_1()
                    .border_color(rgba(palette::DIVIDER)),
            )
            .child(
                div()
                    .id("score-ruler-fields")
                    .max_h(crate::window_frame::dialog_height(
                        unit(300.).to_pixels(window.rem_size()),
                        unit(130.),
                        window,
                    ))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(unit(8.))
                    .child(heading("Primary Ruler"))
                    .child(self.selector(
                        "score-ruler-primary",
                        "Primary ruler format",
                        self.values.units[0],
                        formats,
                        |values, v| values.units[0] = v,
                        cx,
                    ))
                    .child(heading("Secondary Ruler"))
                    .child(
                        Checkbox::new("score-ruler-enabled")
                            .blue_label("Enabled")
                            .accessibility_label("Secondary ruler enabled")
                            .checked(self.values.enabled)
                            .on_change(cx.listener(|form, &enabled, _, cx| {
                                form.values.enabled = enabled;
                                cx.notify();
                            })),
                    )
                    .children(self.values.enabled.then(|| {
                        self.selector(
                            "score-ruler-secondary",
                            "Secondary ruler format",
                            self.values.units[1],
                            formats,
                            |values, v| values.units[1] = v,
                            cx,
                        )
                    }))
                    .child(heading("SMPTE Settings"))
                    .child(self.selector(
                        "score-ruler-smpte",
                        "SMPTE format",
                        self.values.format,
                        SmpteFormatChoice::ALL.map(|f| (f, f.label())),
                        |values, v| values.format = v,
                        cx,
                    ))
                    .children(self.error.clone()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .pt(unit(8.))
                    .border_t_1()
                    .border_color(rgba(palette::DIVIDER))
                    .child(
                        view::button("score-ruler-cancel", "Cancel")
                            .track_focus(&self.cancel)
                            .on_click(cx.listener(|form, _, window, cx| form.close(window, cx))),
                    )
                    .child(
                        view::button("score-ruler-ok", "OK")
                            .track_focus(&self.save)
                            .on_click(cx.listener(|form, _, window, cx| form.apply(window, cx))),
                    ),
            )
    }
}
