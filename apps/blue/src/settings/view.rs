use super::{AudioFields, CloseWindow, Section, Settings, store};
use crate::controls::Service;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use crate::window_frame::content_size;
use gpui_kit::{
    base::A11yDisabledExt as _,
    component::{
        ActiveTheme as _,
        checkbox::Checkbox,
        input::{Input, InputState},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};

impl Section {
    const ALL: [Self; 9] = [
        Self::General,
        Self::Project,
        Self::Playback,
        Self::Realtime,
        Self::Disk,
        Self::Midi,
        Self::Osc,
        Self::Mcp,
        Self::Scripts,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Project => "Project Defaults",
            Self::Playback => "Playback",
            Self::Realtime => "Realtime Render",
            Self::Disk => "Disk Render",
            Self::Midi => "MIDI",
            Self::Osc => "OSC",
            Self::Mcp => "MCP",
            Self::Scripts => "Scripts",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::General => "settings-general",
            Self::Project => "settings-project",
            Self::Playback => "settings-playback",
            Self::Realtime => "settings-realtime",
            Self::Disk => "settings-disk",
            Self::Midi => "settings-midi",
            Self::Osc => "settings-osc",
            Self::Mcp => "settings-mcp",
            Self::Scripts => "settings-scripts",
        }
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dirty = self.draft(cx) != self.saved || self.composing(cx);
        let rail_width = unit(180.)
            .to_pixels(window.rem_size())
            .min(content_size(window).width * 0.34);
        let focus_width = unit(2.).to_pixels(window.rem_size());
        let warning = store::warning(cx);
        let body = div()
            .id("settings")
            .debug_selector(|| "settings".into())
            .size_full()
            .flex()
            .tab_group()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .font_family(cx.theme().font_family.clone())
            .blue_text(TextRole::Body)
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .child(
                div()
                    .w(rail_width)
                    .flex_none()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .bg(rgb(palette::LIST_BACKGROUND))
                    .border_r_1()
                    .border_color(rgb(palette::BORDER))
                    .py(unit(12.))
                    .children(
                        Section::ALL.map(|section| self.section_link(section, focus_width, cx)),
                    )
                    .overflow_y_scrollbar()
                    .id("settings-navigation"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(self.section.label())
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(unit(18.))
                            .p(unit(24.))
                            .child(
                                div()
                                    .id("settings-section-title")
                                    .role(accesskit::Role::Heading)
                                    .aria_level(1)
                                    .aria_label(self.section.label())
                                    .font_weight(FontWeight::BOLD)
                                    .blue_text(TextRole::Title2)
                                    .text_color(rgb(palette::EMPHASIS))
                                    .child(self.section.label()),
                            )
                            .child(self.panel(content_size(window).width - rail_width, window, cx))
                            .overflow_y_scrollbar()
                            .id("settings-form-scroll"),
                    )
                    .when_some(warning, |content, warning| {
                        content.child(message(warning, palette::WARNING))
                    })
                    .when_some(self.error.clone(), |content, error| {
                        content.child(message(error, palette::DANGER))
                    })
                    .child(self.footer(dirty, cx)),
            );
        let this = cx.entity();
        crate::window_frame::frame(
            body,
            move |window, cx| this.update(cx, |this, cx| this.close(window, cx)),
            window,
            cx,
        )
    }
}

impl Settings {
    fn section_link(
        &self,
        section: Section,
        focus_width: Pixels,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let selected = self.section == section;
        div()
            .id(section.id())
            .debug_selector(move || section.id().into())
            .role(accesskit::Role::Button)
            .aria_label(section.label())
            .aria_selected(selected)
            .tab_index(0)
            .flex_none()
            .cursor_pointer()
            .border_l(unit(2.))
            .border_color(if selected {
                rgb(palette::PRIMARY).into()
            } else {
                transparent_black()
            })
            .px(unit(16.))
            .py(unit(7.))
            .text_color(rgb(if selected {
                palette::EMPHASIS
            } else {
                palette::MUTED
            }))
            .when(selected, |link| link.bg(rgba(palette::PROPERTY_SELECTED)))
            .hover(|style| style.bg(rgba(palette::PROPERTY_SELECTED)))
            .focus_visible(move |style| {
                style.bg(rgba(palette::SELECTION)).shadow(vec![
                    BoxShadow::new(px(0.), px(0.), rgb(palette::FOCUS).into())
                        .spread_radius(focus_width)
                        .inset(),
                ])
            })
            .child(section.label())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.section = section;
                if section == Section::Midi {
                    this.discover_midi(window, cx);
                }
                cx.notify();
            }))
    }

    fn panel(&self, width: Pixels, window: &Window, cx: &Context<Self>) -> Div {
        let panel = div().flex().flex_col().gap(unit(14.));
        match self.section {
            Section::General => panel
                .child(text_field(
                    "settings-work-directory",
                    "Work Directory",
                    &self.work_directory,
                    400.,
                ))
                .child(div().text_color(rgb(palette::MUTED)).child(
                    "Default folder for opening and saving Blue projects.",
                ))
                .child(text_field(
                    "settings-manual-url",
                    "Csound Manual URL",
                    &self.manual_url,
                    400.,
                ))
                .child(div().text_color(rgb(palette::MUTED)).child(
                    "Base URL for Csound 7 manual documentation (https: or local file: URL).",
                ))
                .when_some(
                    super::manual::normalize(&self.saved.manual_url).err(),
                    |panel, reason| {
                        panel.child(
                            div()
                                .debug_selector(|| "settings-manual-invalid".into())
                                .text_color(rgb(palette::WARNING))
                                .child(format!("The saved address is not used. {reason}")),
                        )
                    },
                )
                .child(
                    checkbox(
                        "settings-manual-help",
                        "Read Opcode Help from the Manual",
                        self.read_opcode_help_from_manual,
                    )
                    .on_click(cx.listener(|this, value, _, cx| {
                        this.read_opcode_help_from_manual = *value;
                        this.changed(cx);
                    })),
                )
                .child(div().text_color(rgb(palette::MUTED)).child(
                    "Reads opcode manual pages when help is requested. When off, only generated information is shown.",
                )),
            Section::Project => self.project_panel(panel, cx),
            Section::Playback => panel
                .child(
                    checkbox("settings-follow", "Follow Playback", self.follow).on_click(
                        cx.listener(|this, value, _, cx| {
                            this.follow = *value;
                            this.changed(cx);
                        }),
                    ),
                )
                .child(
                    checkbox(
                        "settings-follow-on-start",
                        "Follow Playback on Start",
                        self.follow_on_start,
                    )
                    .on_click(cx.listener(|this, value, _, cx| {
                        this.follow_on_start = *value;
                        this.changed(cx);
                    })),
                ),
            section @ (Section::Realtime | Section::Disk) => {
                let audio = if section == Section::Realtime {
                    &self.realtime
                } else {
                    &self.disk
                };
                let toggle = checkbox("settings-use-zero-dbfs", "Use 0dbfs", audio.use_zero_dbfs)
                    .on_click(cx.listener(move |this, value, _, cx| {
                        let audio = if section == Section::Realtime {
                            &mut this.realtime
                        } else {
                            &mut this.disk
                        };
                        audio.use_zero_dbfs = *value;
                        this.changed(cx);
                    }));
                if section == Section::Realtime {
                    panel
                        .child(self.runtime_engine_panel(cx))
                        .child(
                            div()
                                .text_color(rgb(palette::MUTED))
                                .font_weight(FontWeight::MEDIUM)
                                .child("Defaults for New Projects"),
                        )
                        .child(audio.panel(toggle))
                        .child(self.runtime_output_panel(cx))
                } else {
                    panel
                        .child(div().text_color(rgb(palette::MUTED)).child(
                            "Disk rendering runs through the managed Blue Engine Csound runtime.",
                        ))
                        .child(super::disk::heading("Project Setting Defaults"))
                        .child(audio.panel(toggle))
                        .child(self.disk_panel(cx))
                }
            }
            Section::Midi => panel.child(self.midi_panel(width >= unit(460.).to_pixels(window.rem_size()), cx)).child(
                checkbox(
                    "settings-midi-import-sound-object",
                    "Import MIDI into SoundObject layers by default",
                    self.midi_import_sound_object,
                )
                .on_click(cx.listener(|this, value, _, cx| {
                    this.midi_import_sound_object = *value;
                    this.changed(cx);
                })),
            ),
            Section::Osc => self.control_panel(
                Service::Osc,
                width >= unit(440.).to_pixels(window.rem_size()),
                cx,
            ),
            Section::Mcp => self.control_panel(Service::Mcp, false, cx),
            Section::Scripts => self.scripts_panel(panel, &self.java_helper, cx),
        }
    }

    fn footer(&self, dirty: bool, cx: &Context<Self>) -> Div {
        let reset = !matches!(self.section, Section::Osc | Section::Mcp);
        div()
            .flex()
            .flex_wrap()
            .flex_none()
            .justify_end()
            .gap(unit(8.))
            .px(unit(24.))
            .py(unit(12.))
            .border_t_1()
            .border_color(rgb(palette::BORDER))
            .child(
                action("settings-reset", "Reset Panel", false, reset)
                    .when(reset, |button| {
                        button.on_click(
                            cx.listener(|this, _, window, cx| this.reset_panel(window, cx)),
                        )
                    })
                    .a11y_disabled(!reset),
            )
            .child(
                action("settings-cancel", "Cancel", false, dirty)
                    .when(dirty, |button| {
                        button.on_click(cx.listener(|this, _, window, cx| this.cancel(window, cx)))
                    })
                    .a11y_disabled(!dirty),
            )
            .child(
                action("settings-apply", "Apply", true, dirty)
                    .when(dirty, |button| {
                        button.on_click(cx.listener(|this, _, window, cx| {
                            this.apply(window, cx);
                        }))
                    })
                    .a11y_disabled(!dirty),
            )
    }
}

impl AudioFields {
    fn panel(&self, toggle: Checkbox) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(unit(14.))
            .child(text_field(
                "settings-sample-rate",
                "Default Sample Rate (sr)",
                &self.sample_rate,
                120.,
            ))
            .child(text_field(
                "settings-ksmps",
                "Default ksmps",
                &self.ksmps,
                120.,
            ))
            .child(text_field(
                "settings-channels",
                "Default nchnls",
                &self.channels,
                120.,
            ))
            .child(toggle)
            .child(text_field(
                "settings-zero-dbfs",
                "0dbfs Value",
                &self.zero_dbfs,
                120.,
            ))
    }
}

fn message(text: String, color: u32) -> Stateful<Div> {
    div()
        .id(("settings-message", color as usize))
        .role(accesskit::Role::Alert)
        .text_color(rgb(color))
        .border_t_1()
        .border_color(rgb(color).opacity(0.3))
        .bg(rgb(color).opacity(0.10))
        .px(unit(16.))
        .py(unit(8.))
        .child(text)
}

pub(super) fn text_field(
    id: &'static str,
    label: &'static str,
    value: &Entity<InputState>,
    width: f32,
) -> Div {
    div()
        .w(unit(width))
        .max_w_full()
        .flex()
        .flex_col()
        .gap(unit(4.))
        .child(
            div()
                .blue_text(TextRole::Body)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(palette::MUTED))
                .child(label),
        )
        .child(
            div().id(id).debug_selector(move || id.into()).child(
                // Kit’s inherent Input::h only sets the multiline height.
                Styled::h(Input::new(value), unit(30.))
                    .aria_label(label)
                    .px(unit(10.))
                    .py(unit(4.))
                    .w_full()
                    .blue_text(TextRole::Body)
                    .rounded(unit(6.))
                    .bg(rgb(palette::FIELD_BACKGROUND))
                    .border_1()
                    .border_color(rgb(palette::CONTROL_EDGE)),
            ),
        )
}

pub(super) fn checkbox(id: &'static str, label: &'static str, checked: bool) -> Checkbox {
    Checkbox::new(id)
        .debug_selector(move || id.into())
        .accessibility_label(label)
        .checked(checked)
        .flex()
        .items_center()
        .gap(unit(8.))
        .blue_text(TextRole::Body)
        .focus_visible(|style| style.bg(rgba(palette::SELECTION)))
        .child(label)
}

pub(super) fn action(
    id: &'static str,
    label: &'static str,
    primary: bool,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(accesskit::Role::Button)
        .aria_label(label)
        .flex()
        .items_center()
        .justify_center()
        .rounded(unit(6.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .px(unit(16.))
        .py(unit(5.))
        .child(label)
        .when(primary, |button| {
            button
                .bg(rgb(if enabled {
                    palette::PRIMARY
                } else {
                    palette::SIDEBAR
                }))
                .border_color(transparent_black())
                .text_color(rgb(if enabled {
                    palette::ON_PRIMARY
                } else {
                    palette::MUTED
                }))
        })
        .when(!enabled && !primary, |button| button.opacity(0.4))
        .when(enabled, |button| {
            button
                .tab_index(0)
                .cursor_pointer()
                .hover(move |style| {
                    if primary {
                        style.bg(rgb(palette::PRIMARY_HOVER))
                    } else {
                        style.border_color(rgb(palette::PRIMARY))
                    }
                })
                .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
        })
}

#[cfg(test)]
mod tests {
    use super::{TextRole, unit};
    use gpui_kit::{self as gpui, Focusable, Modifiers, TestAppContext};

    #[gpui::test]
    fn single_line_field_keeps_body_metrics_and_editor_focus(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let (mut view, settings) = super::super::tests::open(cx);
        for selector in ["settings-general", "settings-manual-url"] {
            let bounds = view.debug_bounds(selector).unwrap();
            view.simulate_click(bounds.center(), Modifiers::default());
            view.run_until_parked();
        }
        let field = view.debug_bounds("settings-manual-url").unwrap();
        view.update(|window, cx| {
            let input = &settings.read(cx).manual_url;
            assert!(input.focus_handle(cx).is_focused(window));
            let rem = window.rem_size();
            assert_eq!(field.size.height, unit(30.).to_pixels(rem));
            let caret = input.read(cx).prepaint_caret_geometry().unwrap();
            assert_eq!(
                caret.line_height(),
                unit(TextRole::Body.line_height()).to_pixels(rem)
            );
        });
    }
}
