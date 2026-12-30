use super::dialog::{MidiImportDialog, PAGE_SIZE};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_host::midi_import::{MidiImportLayerGroup, NOTE_PLACEHOLDERS};
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, IconName, Sizable, Size,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        checkbox::Checkbox,
        input::Textarea,
        radio::Radio,
    },
    prelude::*,
    *,
};

// Share preferred and minimum widths across headers and rows. The default
// 42-character template needs 336 units of mono text plus field and cell insets.
// Below the combined minima keep the table scrollable rather than squeezing inputs.
const COLUMNS: [(&str, f32, f32); 6] = [
    ("Source", 121., 115.),
    ("Channel", 72., 64.),
    ("Notes / range", 144., 118.),
    ("Instrument ID", 116., 100.),
    ("Note template", 0., 368.),
    ("Trim", 56., 44.),
];

fn columns() -> impl Iterator<Item = Div> {
    COLUMNS.into_iter().map(|(_, width, minimum)| {
        let cell = div().px(unit(5.)).min_w(unit(minimum));
        if width == 0. {
            cell.flex_1()
        } else {
            cell.w(unit(width))
        }
    })
}

fn beat(value: f64) -> String {
    let shown = format!("{value:.4}");
    let shortened = shown.trim_end_matches('0');
    if shortened.ends_with('.') {
        format!("{shortened}0")
    } else {
        shortened.to_owned()
    }
}

impl Render for MidiImportDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.origin.current(window, cx);
        let disabled = self.busy || !current;
        let pages = self.rows.len().div_ceil(PAGE_SIZE);
        let table_height =
            (window.viewport_size().height * 0.36).min(unit(340.).to_pixels(window.rem_size()));
        let details_height = crate::window_frame::dialog_height(
            window.viewport_size().height * 0.62,
            unit(150.),
            window,
        );
        let import_label = if self.busy { "Importing…" } else { "Import" };
        let focus = self.focus().clone();

        let heading = div()
            .flex()
            .justify_between()
            .items_center()
            .gap(unit(12.))
            .pb(unit(8.))
            .child(
                div()
                    .truncate()
                    .text_color(rgb(palette::MUTED))
                    .child(format!(
                        "{} · format {} · {} PPQ",
                        self.preview.file_name(),
                        self.preview.format(),
                        self.preview.ticks_per_beat()
                    )),
            )
            .child(
                Button::new("midi-import-close")
                    .ghost()
                    .with_size(Size::Small)
                    .icon(IconName::Close)
                    .accessibility_label("Close MIDI Import Settings")
                    .on_click(cx.listener(|dialog, _, window, cx| dialog.dismiss(window, cx))),
            );

        let table = div()
            .id("midi-import-stream-scroll")
            .debug_selector(|| "midi-import-stream-scroll".into())
            .max_h(table_height)
            .overflow_scroll()
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::DIALOG_DIVIDER))
            .bg(rgb(palette::LIST_BACKGROUND))
            .child(
                div()
                    .w_full()
                    .min_w(unit(COLUMNS.iter().map(|column| column.2).sum()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .bg(rgb(palette::SURFACE))
                            .py(unit(8.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(palette::MUTED))
                            .children(
                                columns()
                                    .zip(COLUMNS)
                                    .map(|(cell, (label, ..))| cell.child(label)),
                            ),
                    )
                    .children(
                        self.fields
                            .iter()
                            .enumerate()
                            .map(|(slot, _)| self.stream(slot, disabled, cx)),
                    ),
            );

        let page_controls = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(unit(8.))
            .child(div().text_color(rgb(palette::MUTED)).child(format!(
                "Streams {}–{} of {}",
                self.page * PAGE_SIZE + 1,
                self.page * PAGE_SIZE + self.fields.len(),
                self.rows.len(),
            )))
            .child(
                div()
                    .flex()
                    .gap(unit(6.))
                    .child(
                        Button::new("midi-import-prev")
                            .outline()
                            .with_size(Size::Small)
                            .debug_selector(|| "midi-import-prev".into())
                            .blue_label("Previous")
                            .disabled(disabled || self.page == 0)
                            .on_click(cx.listener(|dialog, _, window, cx| {
                                dialog.show_page(dialog.page.saturating_sub(1), window, cx)
                            })),
                    )
                    .child(
                        Button::new("midi-import-next")
                            .outline()
                            .with_size(Size::Small)
                            .debug_selector(|| "midi-import-next".into())
                            .blue_label("Next")
                            .disabled(disabled || self.page + 1 >= pages)
                            .on_click(cx.listener(|dialog, _, window, cx| {
                                dialog.show_page(dialog.page + 1, window, cx)
                            })),
                    ),
            );

        let settings = div()
            .id("midi-import-body")
            .max_h(details_height)
            .overflow_y_scroll()
            .flex().flex_col().gap(unit(9.))
            .when_some(self.error.clone(), |content, error| content.child(
                div().debug_selector(|| "midi-import-error".into()).px(unit(8.)).py(unit(6.))
                    .border_1().border_color(rgb(palette::WARNING)).rounded(unit(4.))
                    .text_color(rgb(palette::WARNING)).child(error)
            ))
            .child(table)
            .when(pages > 1, |content| content.child(page_controls))
            .child(div().text_color(rgb(palette::MUTED)).child(
                "Trim removes leading silence for that stream: its layer starts at the first note, while the first note is written at beat 0."
            ))
            .child(div().flex().flex_wrap().items_center().gap(unit(12.))
                .child(div().text_color(rgb(palette::MUTED)).child("Layer group"))
                .children([
                    (MidiImportLayerGroup::Track, "midi-import-track", "Track"),
                    (MidiImportLayerGroup::SoundObject, "midi-import-sound-object", "SoundObject"),
                ].into_iter().map(|(group, id, label)| {
                    div().debug_selector(move || id.into()).child(
                        Radio::new(id).accessibility_label(label).checked(self.group == group).disabled(disabled)
                            .child(crate::style::control_text(label).when(disabled, |text| text.text_color(cx.theme().muted_foreground)))
                            .on_click(cx.listener(move |dialog, _, _, cx| {
                                if !dialog.busy {
                                    dialog.group = group;
                                    cx.notify();
                                }
                            }))
                    )
                })))
            .child(div().child(Button::new("midi-import-help").ghost().with_size(Size::Small)
                .debug_selector(|| "midi-import-help".into())
                .icon(if self.help { IconName::ChevronDown } else { IconName::ChevronRight })
                .blue_label("Template placeholders")
                .aria_expanded(self.help)
                .on_click(cx.listener(|dialog, _, _, cx| {
                    dialog.help = !dialog.help;
                    cx.notify();
                }))))
            .when(self.help, |content| content.child(
                div().text_color(rgb(palette::MUTED)).child(format!(
                    "Use {}.", NOTE_PLACEHOLDERS.join(", ")
                ))
            ));

        div()
            .track_focus(&focus)
            .debug_selector(|| "midi-import-settings".into())
            .flex()
            .flex_col()
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body)
            .child(heading)
            .child(settings)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .py(unit(16.))
                    .child(
                        Button::new("midi-import-cancel")
                            .outline()
                            .blue_label("Cancel")
                            .debug_selector(|| "midi-import-cancel".into())
                            .on_click(
                                cx.listener(|dialog, _, window, cx| dialog.dismiss(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("midi-import-submit")
                            .custom(
                                ButtonCustomVariant::new(cx)
                                    .foreground(rgb(palette::EMPHASIS).into())
                                    .hover(rgb(palette::BUTTON_HOVER).into())
                                    .active(rgb(palette::BUTTON_HOVER).into()),
                            )
                            .bg(rgb(palette::SELECTED_TAB))
                            .debug_selector(|| "midi-import-submit".into())
                            .blue_label(import_label)
                            .disabled(disabled || !self.rows.iter().any(|row| row.selected))
                            .on_click(
                                cx.listener(|dialog, _, window, cx| dialog.submit(window, cx)),
                            ),
                    ),
            )
    }
}

impl MidiImportDialog {
    fn stream(&self, slot: usize, disabled: bool, cx: &Context<Self>) -> Div {
        let index = self.page * PAGE_SIZE + slot;
        let stream = &self.preview.streams()[index];
        let row = &self.rows[index];
        let fields = &self.fields[slot];
        let name = stream
            .track_name
            .clone()
            .unwrap_or_else(|| format!("Track {}", stream.track_index));
        let source = div()
            .flex()
            .items_start()
            .gap(unit(5.))
            .child(
                Checkbox::new(("midi-import-include", index))
                    .debug_selector(move || format!("midi-import-include-{index}"))
                    .accessibility_label(format!("Include {}", stream.stream_key))
                    .checked(row.selected)
                    .disabled(disabled || stream.note_count == 0)
                    .on_click(cx.listener(move |dialog, checked, _, cx| {
                        dialog.include(index, *checked, cx);
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name))
                    .child(
                        div()
                            .text_color(rgb(palette::MUTED))
                            .child(format!("#{}", stream.track_index)),
                    ),
            );
        let range = format!(
            "{} · {}–{} beats",
            stream.note_count,
            beat(stream.first_beat),
            beat(stream.last_beat),
        );
        let notes = div()
            .text_color(rgb(palette::MUTED))
            .child(range)
            .when(stream.unmatched_note_offs != 0, |info| {
                info.child(div().text_color(rgb(palette::WARNING)).child(format!(
                    "{} unmatched note-offs",
                    stream.unmatched_note_offs
                )))
            })
            .when(stream.closed_note_ons != 0, |info| {
                info.child(
                    div()
                        .text_color(rgb(palette::WARNING))
                        .child(format!("{} held notes closed", stream.closed_note_ons)),
                )
            });
        let instrument = div()
            .debug_selector(move || format!("midi-import-instrument-{index}"))
            .child(crate::style::compact_textarea(
                Textarea::new(&fields.instrument)
                    .aria_label(format!("Instrument ID for {}", stream.stream_key))
                    .disabled(disabled || !row.selected)
                    .w_full(),
                26.,
            ));
        let template = div()
            .debug_selector(move || format!("midi-import-template-{index}"))
            .child(crate::style::compact_textarea(
                Textarea::new(&fields.template)
                    .aria_label(format!("Note template for {}", stream.stream_key))
                    .disabled(disabled || !row.selected)
                    .w_full()
                    .font_family(cx.theme().mono_font_family.clone()),
                26.,
            ));
        let trim = div().flex().justify_center().child(
            Checkbox::new(("midi-import-trim", index))
                .debug_selector(move || format!("midi-import-trim-{index}"))
                .accessibility_label(format!("Trim time for {}", stream.stream_key))
                .checked(row.trim_time)
                .disabled(disabled || !row.selected)
                .on_click(cx.listener(move |dialog, checked, _, cx| {
                    dialog.rows[index].trim_time = *checked;
                    cx.notify();
                })),
        );
        div()
            .flex()
            .items_start()
            .py(unit(8.))
            .border_t_1()
            .border_color(rgb(palette::DIALOG_DIVIDER))
            .children(
                columns()
                    .zip([
                        source,
                        div().child((u16::from(stream.channel) + 1).to_string()),
                        notes,
                        instrument,
                        template,
                        trim,
                    ])
                    .map(|(cell, item)| cell.child(item)),
            )
    }
}
