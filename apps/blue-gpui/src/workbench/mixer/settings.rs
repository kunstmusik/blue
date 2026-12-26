//! The host window owns modal focus. The form is a projection of the
//! document, and each setting is an independent history operation.
use super::{MixerPanel, inserts::Scope};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::MixerEdit;
use gpui_kit::{
    base::{Checkbox, CheckboxState},
    component::{
        Icon, IconName, WindowExt,
        button::Button,
        dialog::{DialogEntrance, DialogId},
    },
    prelude::FluentBuilder,
    *,
};

const TITLE: &str = "Mixer Settings";
const LAWS: [(f64, &str, &str); 4] = [
    (0., "0 dB", "mixer-pan-law-0"),
    (-3., "−3 dB (Default)", "mixer-pan-law-3"),
    (-4.5, "−4.5 dB", "mixer-pan-law-4.5"),
    (-6., "−6 dB", "mixer-pan-law-6"),
];

pub(super) struct SettingsDialog {
    id: DialogId,
    host: AnyWindowHandle,
    root: EntityId,
    form: EntityId,
}

struct SettingsForm {
    panel: WeakEntity<MixerPanel>,
    meters_focus: FocusHandle,
    enable_focus: FocusHandle,
    law_focus: [FocusHandle; LAWS.len()],
}

impl MixerPanel {
    pub(super) fn settings_gear(scope: &Scope, rem: Pixels, cx: &Context<Self>) -> Div {
        let scope = scope.clone();
        let view = cx.weak_entity();
        div()
            .debug_selector(|| "mixer-settings-gear".into())
            .ml_auto()
            .flex_none()
            .child(
                Button::new("mixer-settings-gear")
                    .compact()
                    .outline()
                    .w(unit(24.))
                    .h(unit(24.))
                    .px_0()
                    .py_0()
                    .rounded(unit(6.).to_pixels(rem))
                    .border_color(rgb(palette::BORDER))
                    .bg(rgb(palette::SURFACE_EDGE))
                    .text_color(rgb(palette::BRIGHT))
                    .accessibility_label(TITLE)
                    .tooltip(TITLE)
                    .child(Icon::empty().path("icons/settings.svg").size(unit(14.)))
                    .on_click(move |_, window, cx| {
                        let Some(panel) = view.upgrade() else { return };
                        if MixerPanel::prepare_popup(&panel, &scope, window, cx).is_some() {
                            panel.update(cx, |panel, cx| panel.open_settings(window, cx));
                        }
                    }),
            )
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_dialog.is_some()
            || window.has_active_dialog(cx)
            || !self.owns_panel(window, cx)
            || self.project.read(cx).prompt_active()
        {
            return;
        }
        let Some(root) = crate::window_content_id(window, cx) else {
            return;
        };
        self.cancel_slider_drag(cx);
        let view = cx.entity();
        let form = cx.new(|cx: &mut Context<SettingsForm>| {
            cx.observe(&self.project, |_, _, cx| cx.notify()).detach();
            SettingsForm {
                panel: view.downgrade(),
                meters_focus: cx.focus_handle(),
                enable_focus: cx.focus_handle(),
                law_focus: std::array::from_fn(|_| cx.focus_handle()),
            }
        });
        let form_id = form.entity_id();
        let initial_focus = form.read(cx).meters_focus.clone();
        let panel = view.downgrade();
        let quit = panel.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let panel = panel.clone();
            let quit = quit.clone();
            crate::style::dialog(dialog)
                .title(TITLE)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(512.).to_pixels(window.rem_size()))
                .p(unit(16.))
                .bg(rgb(palette::BACKGROUND))
                .border_color(rgba(palette::DIVIDER))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| {
                    let _ = panel.update(cx, |panel, cx| {
                        if panel
                            .settings_dialog
                            .as_ref()
                            .is_some_and(|dialog| dialog.form == form_id)
                        {
                            panel.settings_dialog = None;
                            cx.notify();
                        }
                    });
                })
                .footer(
                    div().flex().justify_end().child(
                        div()
                            .debug_selector(|| "mixer-settings-close".into())
                            .child(
                                Button::new("mixer-settings-close")
                                    .outline()
                                    .compact()
                                    .blue_label("Close")
                                    .on_click(move |_, window, cx| {
                                        let id = quit
                                            .update(cx, |panel, cx| {
                                                if panel.settings_dialog.as_ref().is_some_and(
                                                    |dialog| {
                                                        dialog.form == form_id
                                                            && dialog.host == window.window_handle()
                                                            && crate::window_content_id(window, cx)
                                                                == Some(dialog.root)
                                                    },
                                                ) {
                                                    panel
                                                        .settings_dialog
                                                        .take()
                                                        .map(|dialog| dialog.id)
                                                } else {
                                                    None
                                                }
                                            })
                                            .ok()
                                            .flatten();
                                        if let Some(id) = id {
                                            window.close_dialog_by_id(id, cx);
                                        }
                                    }),
                            ),
                    ),
                )
                .child(form.clone())
        });
        initial_focus.focus(window, cx);
        self.settings_dialog = Some(SettingsDialog {
            id,
            host: window.window_handle(),
            root,
            form: form_id,
        });
        cx.notify();
    }

    pub(super) fn dismiss_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.settings_dialog.take() {
            cx.defer(move |cx| {
                let _ = dialog.host.update(cx, |_, window, cx| {
                    if crate::window_content_id(window, cx) == Some(dialog.root) {
                        window.close_dialog_by_id(dialog.id, cx);
                    }
                });
            });
        }
    }
}

fn settings_checkbox(id: &'static str, label: &'static str, checked: bool) -> Checkbox {
    Checkbox::new(id)
        .accessibility_label(label)
        .checked(checked)
        .flex()
        .items_center()
        .gap(unit(8.))
        .blue_text(TextRole::Body)
        .focus_visible(|style| style.bg(rgba(palette::SELECTION)).rounded(unit(2.)))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(unit(13.))
                .rounded(unit(2.))
                .border_1()
                .border_color(rgb(palette::MUTED))
                .bg(rgb(palette::PANEL_HEADER))
                .when(checked, |indicator| {
                    indicator
                        .bg(rgb(palette::PRIMARY))
                        .border_color(rgb(palette::PRIMARY))
                        .child(
                            Icon::new(IconName::Check)
                                .size(unit(12.))
                                .text_color(rgb(palette::ON_PRIMARY)),
                        )
                }),
        )
        .child(label)
}

impl SettingsForm {
    fn law_choices(&self, law: f64, scope: &Scope, cx: &Context<Self>) -> impl IntoElement {
        let selected = LAWS.iter().position(|(db, _, _)| *db == law).unwrap_or(1);
        let keys = scope.clone();
        div()
            .id("mixer-pan-law-choices")
            .role(Role::RadioGroup)
            .aria_label("Mixer pan law")
            .flex()
            .flex_wrap()
            .gap(unit(8.))
            .mt(unit(6.))
            .on_key_down(cx.listener(move |form, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.modifiers.platform || key.modifiers.control || key.modifiers.alt {
                    return;
                }
                let next = match key.key.as_str() {
                    "right" | "down" => (selected + 1) % LAWS.len(),
                    "left" | "up" => (selected + LAWS.len() - 1) % LAWS.len(),
                    _ => return,
                };
                window.prevent_default();
                cx.stop_propagation();
                form.law_focus[next].focus(window, cx);
                form.apply(&keys, MixerEdit::SetPanLaw { db: LAWS[next].0 }, window, cx);
            }))
            .children(
                LAWS.into_iter()
                    .enumerate()
                    .map(|(index, (db, label, id))| {
                        let scope = scope.clone();
                        let checked = index == selected;
                        div()
                            .id(id)
                            .debug_selector(move || id.into())
                            .role(Role::RadioButton)
                            .aria_label(label)
                            .aria_toggled(if checked {
                                Toggled::True
                            } else {
                                Toggled::False
                            })
                            .track_focus(
                                &self.law_focus[index].clone().tab_index(0).tab_stop(checked),
                            )
                            .flex()
                            .items_center()
                            .h(unit(26.))
                            .px(unit(12.))
                            .rounded(unit(4.))
                            .border_1()
                            .border_color(rgba(palette::DIVIDER))
                            .text_color(rgb(palette::MUTED))
                            .cursor_pointer()
                            .when(checked, |choice| {
                                choice
                                    .border_color(rgb(palette::PRIMARY))
                                    .bg(rgba(palette::SELECTION))
                                    .text_color(rgb(palette::FOREGROUND))
                            })
                            .when(!checked, |choice| {
                                choice.hover(|style| {
                                    style
                                        .bg(rgb(palette::PANEL_HEADER))
                                        .text_color(rgb(palette::FOREGROUND))
                                })
                            })
                            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
                            .on_click(cx.listener(move |form, _, window, cx| {
                                form.law_focus[index].focus(window, cx);
                                form.apply(&scope, MixerEdit::SetPanLaw { db }, window, cx);
                            }))
                            .child(label)
                    }),
            )
    }

    fn apply(&self, scope: &Scope, op: MixerEdit, window: &Window, cx: &mut Context<Self>) {
        let form = cx.entity_id();
        let _ = self.panel.update(cx, |panel, cx| {
            if panel
                .settings_dialog
                .as_ref()
                .is_some_and(|dialog| dialog.form == form)
            {
                panel.publish(scope, op, window, cx);
            }
        });
    }
}

impl Render for SettingsForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = div()
            .debug_selector(|| "mixer-settings-form".into())
            .flex()
            .flex_col()
            .gap(unit(16.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND));
        let Some(panel) = self.panel.upgrade() else {
            return form;
        };
        let panel = panel.read(cx);
        let Some(state) = &panel.state else {
            return form;
        };
        let Some(scope) = Scope::new(panel, window, cx) else {
            return form;
        };
        let meters = state.mixer.meters_enabled;
        let enabled = state.mixer.panning_enabled;
        let boost = state.mixer.pan_off_center_boost;
        let law = state.mixer.pan_law_db;
        let meters_scope = scope.clone();
        let set_meters = cx.listener(move |form, checked: &bool, window, cx| {
            form.apply(
                &meters_scope,
                MixerEdit::SetMetersEnabled { enabled: *checked },
                window,
                cx,
            );
        });
        let enabled_scope = scope.clone();
        let boost_scope = scope.clone();
        let set_enabled = cx.listener(move |form, checked: &bool, window, cx| {
            form.apply(
                &enabled_scope,
                MixerEdit::SetPanningEnabled { enabled: *checked },
                window,
                cx,
            );
        });
        let set_boost = cx.listener(move |form, checked: &bool, window, cx| {
            form.apply(
                &boost_scope,
                MixerEdit::SetPanBoost { enabled: *checked },
                window,
                cx,
            );
        });
        let note = |message: &'static str| {
            div()
                .blue_text(TextRole::Callout)
                .text_color(rgb(palette::MUTED))
                .child(message)
        };
        form.child(note("Settings apply to this project and persist in the project file."))
            .child(
                div().debug_selector(|| "mixer-meters-enabled".into()).child(
                    settings_checkbox("mixer-meters-enabled", "Enable Meters", meters)
                        .track_focus(&self.meters_focus)
                        .on_change(move |state, _, window, cx| set_meters(&(state == CheckboxState::Checked), window, cx)),
                ),
            )
            .child(div()
                .flex()
                .items_center()
                .gap(unit(5.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Panning")
                .child(div().flex_1().h(px(1.)).bg(rgba(palette::DIVIDER))))
            .child(div()
                .flex()
                .flex_col()
                .gap(unit(4.))
                .child(div().debug_selector(|| "mixer-panning-enabled".into()).child(
                    settings_checkbox("mixer-panning-enabled", "Enable Panning", enabled)
                        .track_focus(&self.enable_focus)
                        .on_change(move |state, _, window, cx| set_enabled(&(state == CheckboxState::Checked), window, cx)),
                ))
                .child(note("Show Pan and Balance controls and enable panning-aware audio routing.")))
            .child(div()
                .flex()
                .flex_col()
                .gap(unit(2.))
                .child(div().font_weight(FontWeight::MEDIUM).child("Pan Law"))
                .child(note("Sets center attenuation for Mono Pan, Stereo Pan and Dual Pan. Balance is unaffected. −3 dB is the default equal-power law."))
                .child(self.law_choices(law, &scope, cx)))
            .child(div()
                .flex()
                .flex_col()
                .gap(unit(6.))
                .child(div().debug_selector(|| "mixer-pan-boost".into()).child(
                    settings_checkbox("mixer-pan-boost", "Off-center boost", boost)
                        .on_change(move |state, _, window, cx| set_boost(&(state == CheckboxState::Checked), window, cx)),
                ))
                .child(note("Boosts endpoints by the center depth magnitude while leaving center attenuation unchanged."))
                .when(boost && law != 0., |row| row.child(div()
                    .id("mixer-pan-boost-warning")
                        .debug_selector(|| "mixer-pan-boost-warning".into())
                    .role(Role::Status)
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(palette::WARNING))
                    .child(format!("Warning: Off-center boost raises endpoint gains up to {} dB above unity. Boosted signals may clip.", law.abs())))))
            .when(!enabled, |form| form.child(note("Panning is disabled. Pan law and boost take effect when Enable Panning is turned on.").italic()))
    }
}
