//! A column configuration edits a detached value in the Track Properties draft.
use super::{view::input, *};
use blue_data::project::MidiInputScale;
use gpui_kit::component::checkbox::Checkbox;

const KINDS: [(TrackerColumnKind, &str); 5] = [
    (TrackerColumnKind::Pitch, "PCH"),
    (TrackerColumnKind::BluePitch, "blue PCH"),
    (TrackerColumnKind::Midi, "MIDI"),
    (TrackerColumnKind::Text, "String"),
    (TrackerColumnKind::Numeric, "Number"),
];

pub(super) fn summary(column: &TrackerColumn) -> String {
    let kind = KINDS
        .iter()
        .find(|(kind, _)| *kind == column.kind)
        .expect("known column kind")
        .1;
    match column.kind {
        TrackerColumnKind::BluePitch => format!(
            "{kind} · {} · base {} · {}",
            column.scale.name,
            column.scale.base_frequency,
            if column.output_frequency {
                "frequency"
            } else {
                "blue PCH"
            },
        ),
        TrackerColumnKind::Numeric => {
            let number_type = if column.restricted_to_integer {
                "integer"
            } else {
                "float"
            };
            let range = if column.using_range {
                format!("range {}..{}", column.range_min, column.range_max)
            } else {
                "unbounded".into()
            };
            format!("{kind} · {number_type} · {range}")
        }
        _ => kind.into(),
    }
}

pub(super) struct ColumnConfiguration {
    parent: WeakEntity<TrackerColumns>,
    index: usize,
    original: TrackerColumn,
    column: TrackerColumn,
    minimum: Text,
    maximum: Text,
    base: Text,
    dialog: Option<DialogId>,
    scale_pick: Option<u64>,
    next_pick: u64,
    message: Option<String>,
}

impl ColumnConfiguration {
    pub(super) fn open(
        index: usize,
        column: TrackerColumn,
        window: &mut Window,
        cx: &mut Context<TrackerColumns>,
    ) -> EntityId {
        let parent = cx.entity();
        let form = cx.new(|cx| {
            cx.observe_in(&parent, window, |_, _, _, cx| cx.notify())
                .detach();
            Self {
                parent: parent.downgrade(),
                index,
                original: column.clone(),
                minimum: Text::new(&column.range_min.to_string(), 1, window, cx),
                maximum: Text::new(&column.range_max.to_string(), 1, window, cx),
                base: Text::new(&column.scale.base_frequency.to_string(), 1, window, cx),
                column,
                dialog: None,
                scale_pick: None,
                next_pick: 0,
                message: None,
            }
        });
        let child = form.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let cancel = child.clone();
            let rem = window.rem_size();
            dialog
                .title("Column Configuration")
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(520.)
                    .to_pixels(rem)
                    .min(window.viewport_size().width * 0.94))
                .h(crate::window_frame::dialog_height(
                    unit(590.)
                        .to_pixels(rem)
                        .min(window.viewport_size().height * 0.94),
                    px(0.),
                    window,
                ))
                .p(unit(12.))
                .rounded(unit(8.))
                .bg(rgb(palette::POPOVER))
                .border_color(rgba(palette::MENU_BORDER))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, cx| {
                    cancel.update(cx, |form, cx| {
                        if form.composing(cx) {
                            return false;
                        }
                        form.dismiss(None, cx);
                        true
                    })
                })
                .child(child.clone())
        });
        form.update(cx, |form, _| form.dialog = Some(id));
        form.entity_id()
    }

    fn current(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.dialog.is_some()
            && self.parent.upgrade().is_some_and(|parent| {
                let form = parent.read(cx);
                form.configuration == Some(cx.entity_id()) && form.current(window, cx)
            })
    }

    fn composing(&self, cx: &App) -> bool {
        [&self.minimum, &self.maximum, &self.base]
            .iter()
            .any(|input| input.composing(cx))
    }

    fn prepare(&self, cx: &App) -> Result<TrackerColumn, String> {
        let mut column = self.column.clone();
        let base = self.base.value(cx);
        if column.kind == TrackerColumnKind::BluePitch || base != self.base.original {
            let value = finite(&base, "base frequency")?;
            if value <= 0. {
                return Err("Base frequency must be greater than zero.".into());
            }
            column.scale.base_frequency = value;
        }
        let minimum = self.minimum.value(cx);
        let maximum = self.maximum.value(cx);
        let integer_changed = column.restricted_to_integer != self.original.restricted_to_integer;
        let range_enabled = column.kind == TrackerColumnKind::Numeric && column.using_range;
        if range_enabled
            || integer_changed
            || minimum != self.minimum.original
            || maximum != self.maximum.original
        {
            let minimum = finite(&minimum, "range minimum")?;
            let maximum = finite(&maximum, "range maximum")?;
            if minimum != self.original.range_min
                || maximum != self.original.range_max
                || (column.using_range && !self.original.using_range)
                || integer_changed
            {
                let mut range = (minimum.min(maximum), minimum.max(maximum));
                if column.restricted_to_integer {
                    range = (range.0.trunc(), range.1.trunc());
                }
                (column.range_min, column.range_max) = range;
            }
        }
        Ok(column)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) || self.scale_pick.is_some() || self.composing(cx) {
            return;
        }
        match self.prepare(cx) {
            Ok(column) => self.close(Some(column), window, cx),
            Err(error) => {
                self.message = Some(error);
                cx.notify();
            }
        }
    }

    fn dismiss(
        &mut self,
        column: Option<TrackerColumn>,
        cx: &mut Context<Self>,
    ) -> Option<DialogId> {
        self.scale_pick = None;
        let id = cx.entity_id();
        _ = self.parent.update(cx, |form, cx| {
            if form.configuration == Some(id) {
                form.configuration = None;
                if let Some(column) = column
                    && let Some(slot) = form.columns.get_mut(self.index)
                {
                    slot.column = column;
                }
                cx.notify();
            }
        });
        self.dialog.take()
    }

    fn close(
        &mut self,
        column: Option<TrackerColumn>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.composing(cx)
            && let Some(id) = self.dismiss(column, cx)
        {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn load_scale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.column.kind != TrackerColumnKind::BluePitch
            || self.scale_pick.is_some()
            || !self.current(window, cx)
            || self.composing(cx)
        {
            return;
        }
        self.next_pick += 1;
        let token = self.next_pick;
        self.scale_pick = Some(token);
        self.message = None;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load .scl scale file".into()),
        });
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |form, cx| {
            let result = match selection
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result.map_err(|error| error.to_string()))
            {
                Ok(Some(paths)) if paths.len() == 1 => {
                    executor
                        .spawn(async move {
                            crate::workbench::midi::read_scala_scale(&paths[0]).map(Some)
                        })
                        .await
                }
                Ok(_) => Ok(None),
                Err(error) => Err(error),
            };
            _ = form.update_in(cx, |form, window, cx| {
                form.finish_scale(token, result, window, cx)
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_scale(
        &mut self,
        token: u64,
        result: Result<Option<MidiInputScale>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.scale_pick != Some(token) || self.dialog.is_none() {
            return;
        }
        self.scale_pick = None;
        if self.current(window, cx) && self.column.kind == TrackerColumnKind::BluePitch {
            match result {
                Ok(Some(scale)) => {
                    self.base = Text::new(&scale.base_frequency.to_string(), 1, window, cx);
                    self.column.scale = scale;
                }
                Ok(None) => {}
                Err(error) => self.message = Some(error),
            }
        }
        cx.notify();
    }

    fn kinds(&self, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(unit(5.))
            .child(div().text_color(rgb(palette::MUTED)).child("Type"))
            .children(KINDS.chunks(2).enumerate().map(|(row, options)| {
                div()
                    .flex()
                    .gap(unit(6.))
                    .children(options.iter().copied().enumerate().map(
                        move |(slot, (kind, label))| {
                            let index = 2 * row + slot;
                            let selected = kind == self.column.kind;
                            button(("tracker-column-kind", index), label)
                                .debug_selector(move || format!("tracker-column-kind-{index}"))
                                .w(relative(0.49))
                                .h(unit(28.))
                                .justify_start()
                                .toggled(selected)
                                .when(selected, |element| element.bg(rgba(palette::SELECTION)))
                                .on_click(cx.listener(move |form, _, window, cx| {
                                    if form.current(window, cx) && !form.composing(cx) {
                                        if kind != form.column.kind {
                                            form.scale_pick = None;
                                        }
                                        form.column.kind = kind;
                                        form.message = None;
                                        cx.notify();
                                    }
                                }))
                        },
                    ))
            }))
    }

    fn blue_pitch(&self, cx: &Context<Self>) -> Div {
        let active = self.column.kind == TrackerColumnKind::BluePitch;
        section("blue PCH", active)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(div().w(unit(82.)).child("Scale"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(self.column.scale.name.clone()),
                    )
                    .child(
                        button("tracker-column-scala", "Load Scala…")
                            .debug_selector(|| "tracker-column-scala".into())
                            .disabled(!active || self.scale_pick.is_some())
                            .on_click(
                                cx.listener(|form, _, window, cx| form.load_scale(window, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(div().w(unit(82.)).child("Base Freq"))
                    .child(div().flex_1().child(input(
                        "tracker-column-base",
                        "Base frequency",
                        &self.base,
                        26.,
                        !active || self.scale_pick.is_some(),
                    ))),
            )
            .child(toggle(
                "tracker-column-frequency",
                "Output Frequencies",
                self.column.output_frequency,
                !active,
                cx.listener(|form, checked, _, cx| {
                    form.column.output_frequency = *checked;
                    cx.notify();
                }),
            ))
    }

    fn number(&self, cx: &Context<Self>) -> Div {
        let active = self.column.kind == TrackerColumnKind::Numeric;
        let range = active && self.column.using_range;
        section("Number", active)
            .child(toggle(
                "tracker-column-integer",
                "Restrict to Integer",
                self.column.restricted_to_integer,
                !active,
                cx.listener(|form, checked, _, cx| {
                    form.column.restricted_to_integer = *checked;
                    cx.notify();
                }),
            ))
            .child(toggle(
                "tracker-column-range",
                "Use Range",
                self.column.using_range,
                !active,
                cx.listener(|form, checked, _, cx| {
                    form.column.using_range = *checked;
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(div().w(unit(28.)).child("Min"))
                    .child(div().w(unit(88.)).child(input(
                        "tracker-column-minimum",
                        "Minimum",
                        &self.minimum,
                        26.,
                        !range,
                    ))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(div().w(unit(28.)).child("Max"))
                    .child(div().w(unit(88.)).child(input(
                        "tracker-column-maximum",
                        "Maximum",
                        &self.maximum,
                        26.,
                        !range,
                    ))),
            )
    }
}

impl Render for ColumnConfiguration {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stale = !self.current(window, cx);
        div()
            .debug_selector(|| "tracker-column-configuration".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(unit(8.))
            .text_size(unit(13.))
            .child(
                div()
                    .id("tracker-column-configuration-fields")
                    .overflow_y_scroll()
                    .min_h_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(unit(8.))
                    .p(unit(2.))
                    .child(self.kinds(cx))
                    .child(self.blue_pitch(cx))
                    .child(self.number(cx)),
            )
            .children(
                if stale {
                    Some("The selected Tracker changed. Reopen Track Properties to apply an edit.")
                } else {
                    self.message.as_deref()
                }
                .map(view::error),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap(unit(8.))
                    .child(
                        button("tracker-column-config-cancel", "Cancel")
                            .debug_selector(|| "tracker-column-config-cancel".into())
                            .on_click(
                                cx.listener(|form, _, window, cx| form.close(None, window, cx)),
                            ),
                    )
                    .child(
                        button("tracker-column-config-save", "Save")
                            .primary()
                            .debug_selector(|| "tracker-column-config-save".into())
                            .disabled(stale || self.scale_pick.is_some())
                            .on_click(cx.listener(|form, _, window, cx| form.save(window, cx))),
                    ),
            )
    }
}

fn finite(text: &str, label: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("Enter a finite {label}."))
}

fn section(label: &'static str, active: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .flex_col()
        .gap(unit(4.))
        .p(unit(8.))
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(palette::BORDER))
        .bg(rgb(palette::LIST_BACKGROUND))
        .when(!active, |section| section.text_color(rgb(palette::MUTED)))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
}

fn toggle(
    id: &'static str,
    label: &'static str,
    checked: bool,
    disabled: bool,
    on_click: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    div().debug_selector(move || id.into()).child(
        Checkbox::new(id)
            .label(label)
            .checked(checked)
            .disabled(disabled)
            .on_click(on_click),
    )
}
