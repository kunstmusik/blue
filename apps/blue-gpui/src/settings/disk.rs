//! Disk Render output, message and Render and Open controls.
use super::{
    Settings, input, reset_input,
    view::{checkbox, text_field},
};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    engine::offline::command::{Container, DiskOutput, SampleFormat},
    style::{palette, unit},
};
use gpui_kit::{
    component::{Sizable, Size, button::Button, input::InputState, menu::DropdownMenu},
    *,
};

pub(super) struct DiskFields {
    /// Toggle and select values; the two text values live in the inputs.
    choices: DiskOutput,
    advanced: Entity<InputState>,
    open_command: Entity<InputState>,
}

impl DiskFields {
    pub(super) fn new(saved: &DiskOutput, window: &mut Window, cx: &mut App) -> Self {
        Self {
            choices: saved.clone(),
            advanced: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Additional Csound command-line options")
                    .default_value(saved.advanced.clone())
            }),
            open_command: input(&saved.open_command, window, cx),
        }
    }

    pub(super) fn inputs(&self) -> [&Entity<InputState>; 2] {
        [&self.advanced, &self.open_command]
    }

    pub(super) fn value(&self, cx: &App) -> DiskOutput {
        DiskOutput {
            advanced: self.advanced.read(cx).value().to_string(),
            open_command: self.open_command.read(cx).value().to_string(),
            ..self.choices.clone()
        }
    }

    pub(super) fn reset(&mut self, saved: &DiskOutput, window: &mut Window, cx: &mut App) {
        self.choices = saved.clone();
        reset_input(&self.advanced, &saved.advanced, window, cx);
        reset_input(&self.open_command, &saved.open_command, window, cx);
    }
}

pub(super) fn heading(text: &'static str) -> Div {
    div()
        .mt(unit(6.))
        .pb(unit(4.))
        .border_b_1()
        .border_color(rgb(palette::BORDER))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(palette::EMPHASIS))
        .child(text)
}

impl Settings {
    fn disk_toggle(
        &self,
        id: &'static str,
        label: &'static str,
        field: fn(&mut DiskOutput) -> &mut bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let checked = *field(&mut self.output.choices.clone());
        checkbox(id, label, checked).on_click(cx.listener(move |this, value, _, cx| {
            *field(&mut this.output.choices) = *value;
            this.changed(cx);
        }))
    }

    fn disk_select<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        title: &'static str,
        choices: &'static [T],
        label: fn(T) -> &'static str,
        field: fn(&mut DiskOutput) -> &mut T,
        cx: &Context<Self>,
    ) -> Div {
        let owner = cx.weak_entity();
        let value = self.output.value(cx);
        let selected = label(*field(&mut value.clone()));
        let button = Button::new(id)
            .with_size(Size::Small)
            .outline()
            .blue_label(selected)
            .accessibility_label(format!("{title}, {selected}"))
            .dropdown_caret(true)
            .w(unit(140.))
            .h(unit(30.))
            .px(unit(10.))
            .blue_text(TextRole::Body)
            .bg(rgb(palette::CANVAS))
            .border_color(rgb(palette::SURFACE_EDGE))
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                choices.iter().fold(menu, |menu, &choice| {
                    let owner = owner.clone();
                    let expected = value.clone();
                    menu.item(
                        crate::style::popup::item(label(choice)).on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |settings, cx| {
                                if settings.output.value(cx) == expected {
                                    *field(&mut settings.output.choices) = choice;
                                    settings.changed(cx);
                                }
                            });
                        }),
                    )
                })
            });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(unit(4.))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette::MUTED))
                    .child(title),
            )
            .child(div().debug_selector(move || id.into()).child(button))
    }

    pub(super) fn disk_panel(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(unit(14.))
            .child(heading("File Output Settings"))
            .child(self.disk_toggle(
                "settings-disk-format-enabled",
                "File Format Enabled",
                |o| &mut o.format_enabled,
                cx,
            ))
            .child(self.disk_select(
                "settings-disk-format",
                "File Format",
                &Container::ALL,
                Container::label,
                |o| &mut o.format,
                cx,
            ))
            .child(self.disk_toggle(
                "settings-disk-sample-enabled",
                "Sample Format Enabled",
                |o| &mut o.sample_enabled,
                cx,
            ))
            .child(self.disk_select(
                "settings-disk-sample",
                "Sample Format",
                &SampleFormat::ALL,
                SampleFormat::label,
                |o| &mut o.sample,
                cx,
            ))
            .child(self.disk_toggle(
                "settings-disk-peak",
                "Save Peak Information in Header",
                |o| &mut o.peak,
                cx,
            ))
            .child(self.disk_toggle(
                "settings-disk-dither",
                "Dither Output",
                |o| &mut o.dither,
                cx,
            ))
            .child(self.disk_toggle(
                "settings-disk-rewrite-header",
                "Rewrite Header While Rendering",
                |o| &mut o.rewrite_header,
                cx,
            ))
            .child(heading("Message Level"))
            .child(self.disk_toggle(
                "settings-disk-note-amps",
                "Note Amplitudes",
                |o| &mut o.note_amps,
                cx,
            ))
            .child(self.disk_toggle(
                "settings-disk-out-of-range",
                "Out-of-Range Messages",
                |o| &mut o.out_of_range,
                cx,
            ))
            .child(self.disk_toggle(
                "settings-disk-warnings",
                "Warnings",
                |o| &mut o.warnings,
                cx,
            ))
            .child(self.disk_toggle(
                "settings-disk-benchmark",
                "Benchmark Information",
                |o| &mut o.benchmark,
                cx,
            ))
            .child(heading("Other Settings"))
            .child(self.disk_toggle(
                "settings-disk-displays",
                "Disable Displays",
                |o| &mut o.displays_disabled,
                cx,
            ))
            .child(text_field(
                "settings-disk-advanced",
                "Advanced Settings",
                &self.output.advanced,
                400.,
            ))
            .child(heading("Render and Open"))
            .child(text_field(
                "settings-disk-open-command",
                "Render and Open Command",
                &self.output.open_command,
                400.,
            ))
            .child(
                div()
                    .debug_selector(|| "settings-disk-note".into())
                    .rounded(unit(6.))
                    .border_1()
                    .border_color(rgb(palette::WARNING).opacity(0.3))
                    .bg(rgb(palette::WARNING).opacity(0.1))
                    .px(unit(12.))
                    .py(unit(8.))
                    .text_color(rgb(palette::WARNING))
                    .child("These settings are used by Render to Disk, Render and Play, and Render and Open. Project settings supply the CSD header and advanced disk options. Message Level and Advanced Settings are defaults for new projects."),
            )
    }
}
