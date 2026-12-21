use super::*;
use blue_data::project::{TrackerContent, TrackerRow, TrackerTrack};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};

const STEP_WIDTH: f32 = 44.;
const STATUS_WIDTH: f32 = 32.;
const CELL_WIDTH: f32 = 64.;
const ROW_HEIGHT: f32 = 22.;

pub(super) fn fields(grid: &TrackerContent, track: Option<usize>) -> Vec<(Field, String)> {
    let mut fields = vec![
        (Field::Steps, grid.steps.to_string()),
        (Field::StepsPerBeat, grid.steps_per_beat.to_string()),
    ];
    if let Some(index) = track
        && let Some(track) = grid.tracks.get(index)
    {
        fields.extend([
            (Field::TrackName(index), track.name.clone()),
            (Field::Instrument(index), track.instrument_id.clone()),
            (Field::Template(index), track.note_template.clone()),
        ]);
    }
    fields
}

pub(super) fn write_field(
    grid: &mut TrackerContent,
    key: Field,
    value: &str,
) -> Result<(), String> {
    let bounded = |max, label| {
        value
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=max).contains(n))
            .ok_or_else(|| format!("Enter {label} between 1 and {max}."))
    };
    match key {
        Field::Steps => {
            let steps = bounded(2048, "a step count")?;
            grid.check_growth(steps, false).map_err(|e| e.to_string())?;
            for track in &mut grid.tracks {
                track.notes.resize_with(steps as usize, || TrackerRow {
                    cells: vec![String::new(); track.columns.len()],
                    ..Default::default()
                });
            }
            grid.steps = steps;
        }
        Field::StepsPerBeat => grid.steps_per_beat = bounded(64, "steps per beat")?,
        Field::TrackName(index) => grid.tracks[index].name = value.into(),
        Field::Instrument(index) => grid.tracks[index].instrument_id = value.into(),
        Field::Template(index) => grid.tracks[index].note_template = value.into(),
        Field::Cell {
            track,
            step,
            column,
        } => {
            let track = &mut grid.tracks[track];
            let row = track
                .notes
                .get_mut(step)
                .ok_or("The Tracker step no longer exists.")?;
            if row.off || column >= track.columns.len() {
                return Err("This cell is read-only.".into());
            }
            if row.cells.len() < track.columns.len() && column >= row.cells.len() {
                row.cells.resize(track.columns.len(), String::new());
            }
            row.cells[column] = value.into();
        }
        _ => return Err("The Tracker field changed.".into()),
    }
    Ok(())
}

impl SoundObjectEditor {
    pub(super) fn tracker_view(
        &self,
        grid: &TrackerContent,
        state: &State,
        scope: Option<Scope>,
        editable: bool,
        controls: Div,
        cx: &Context<Self>,
    ) -> Div {
        let buttons = editable && !state.changed(cx);
        let add_scope = scope.clone();
        let add = button("tracker-add", "+ TRACK")
            .debug_selector(|| "tracker-add".into())
            .disabled(!buttons)
            .on_click(cx.listener(move |view, _, window, cx| {
                if let Some(scope) = &add_scope {
                    view.change_sequence(scope, window, cx, |content| {
                        if let SoundObjectContent::TrackerObject { grid } = content {
                            grid.check_growth(grid.steps, true)
                                .map_err(|e| e.to_string())?;
                            let mut next =
                                TrackerTrack::authored(grid.steps).map_err(|e| e.to_string())?;
                            let number = (1..)
                                .find(|index| {
                                    let name = format!("track{index}");
                                    grid.tracks.iter().all(|track| track.name != name)
                                })
                                .expect("some track name is unused");
                            next.name = format!("track{number}");
                            grid.tracks.push(next);
                        }
                        Ok(())
                    });
                }
            }));
        let close_scope = scope.clone();
        let properties = state.track_properties.map(|index| {
            toolbar()
                .child(control(
                    state,
                    Field::TrackName(index),
                    "tracker-track-name",
                    "Name",
                    110.,
                    editable,
                ))
                .child(control(
                    state,
                    Field::Instrument(index),
                    "tracker-instrument",
                    "Instrument ID",
                    84.,
                    editable,
                ))
                .child(control(
                    state,
                    Field::Template(index),
                    "tracker-template",
                    "Note Template",
                    220.,
                    editable,
                ))
                .child(
                    button("tracker-close-properties", "Close")
                        .disabled(!buttons)
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if let Some(scope) = &close_scope {
                                view.show_track_properties(None, scope, window, cx);
                            }
                        })),
                )
        });
        surface(self.notice.as_deref())
            .debug_selector(|| "tracker-editor".into())
            .child(
                toolbar()
                    .child(add)
                    .child(control(
                        state,
                        Field::Steps,
                        "tracker-steps",
                        "Steps",
                        56.,
                        editable,
                    ))
                    .child(control(
                        state,
                        Field::StepsPerBeat,
                        "tracker-steps-per-beat",
                        "Steps per beat",
                        52.,
                        editable,
                    ))
                    .child(div().flex_1())
                    .child(controls),
            )
            .children(properties)
            .child(if grid.tracks.is_empty() {
                div()
                    .id("tracker-empty")
                    .flex_1()
                    .min_h_0()
                    .bg(rgb(palette::LIST_BACKGROUND))
                    .child(
                        div()
                            .min_h(unit(88.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(palette::MUTED))
                            .child("No tracks — click “+ TRACK” to add one"),
                    )
            } else {
                tracker_grid(grid, state, scope, editable, buttons, cx)
            })
    }

    fn show_track_properties(
        &mut self,
        index: Option<usize>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current(scope, window, cx)
            && !self.has_draft(cx)
            && let Some(state) = &mut self.sequencer
        {
            state.track_properties = index;
            self.reset(window, cx, None);
        }
    }

    fn begin_cell(
        &mut self,
        key: Field,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx) || self.has_draft(cx) {
            return;
        }
        let Field::Cell {
            track,
            step,
            column,
        } = key
        else {
            return;
        };
        let SoundObjectContent::TrackerObject { grid } = &scope.binding.content else {
            return;
        };
        let Some(track) = grid.tracks.get(track) else {
            return;
        };
        let Some(row) = track.notes.get(step) else {
            return;
        };
        if row.off || column >= track.columns.len() {
            return;
        }
        let initial = row.cells.get(column).cloned().unwrap_or_default();
        let field = Self::sequence_input(key, initial, window, cx);
        field.input.focus_handle(cx).focus(window, cx);
        if let Some(state) = &mut self.sequencer {
            state
                .fields
                .retain(|field| !matches!(field.key, Field::Cell { .. }));
            state.fields.push(field);
            cx.notify();
        }
    }
}

fn tracker_grid(
    grid: &TrackerContent,
    state: &State,
    scope: Option<Scope>,
    editable: bool,
    buttons: bool,
    cx: &Context<SoundObjectEditor>,
) -> Stateful<Div> {
    let width = STEP_WIDTH
        + grid
            .tracks
            .iter()
            .map(|track| STATUS_WIDTH + CELL_WIDTH * track.columns.len() as f32)
            .sum::<f32>();
    let headers = div()
        .flex()
        .flex_none()
        .child(grid_label(STEP_WIDTH, "Step"))
        .children(grid.tracks.iter().enumerate().map(|(index, track)| {
            track_header(index, grid.tracks.len(), track, &scope, buttons, cx)
        }));
    let active = state
        .fields
        .iter()
        .find(|field| matches!(field.key, Field::Cell { .. }))
        .map(|field| (field.key, field.input.clone()));
    let binding = state.binding.clone();
    let owner = cx.weak_entity();
    let steps = grid.steps as usize;
    let rows = uniform_list("tracker-step-list", steps, move |range, _, _| {
        let SoundObjectContent::TrackerObject { grid } = &binding.content else {
            return vec![];
        };
        range
            .map(|step| row(grid, step, &active, &scope, editable, buttons, &owner))
            .collect()
    })
    .track_scroll(&state.tracker_scroll)
    .flex_1()
    .min_h_0();
    div()
        .id("tracker-grid")
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_x_scroll()
        .bg(rgb(palette::LIST_BACKGROUND))
        .child(
            div()
                .h_full()
                .w(unit(width))
                .flex()
                .flex_col()
                .child(headers)
                .child(rows),
        )
}

fn track_header(
    index: usize,
    count: usize,
    track: &TrackerTrack,
    scope: &Option<Scope>,
    editable: bool,
    cx: &Context<SoundObjectEditor>,
) -> Div {
    let menu_scope = scope.clone();
    let owner = cx.weak_entity();
    let label = if track.name.is_empty() {
        format!("Track {}", index + 1)
    } else {
        track.name.clone()
    };
    let action = button(("tracker-track", index), label)
        .w_full()
        .debug_selector(move || format!("tracker-track-{index}"))
        .disabled(!editable)
        .dropdown_menu(move |menu, _, _| {
            let owner = owner.clone();
            let scope = menu_scope.clone();
            let properties = PopupMenuItem::new("Track Properties").on_click({
                let owner = owner.clone();
                let scope = scope.clone();
                move |_, window, cx| {
                    if let Some(scope) = &scope {
                        _ = owner.update(cx, |view, cx| {
                            view.show_track_properties(Some(index), scope, window, cx)
                        });
                    }
                }
            });
            let menu = menu.item(properties).item(track_action(
                "Remove Track",
                scope.clone(),
                owner.clone(),
                move |grid| {
                    grid.tracks.remove(index);
                },
            ));
            let menu = if index > 0 {
                menu.item(track_action(
                    "Move Track Left",
                    scope.clone(),
                    owner.clone(),
                    move |grid| {
                        grid.tracks.swap(index, index - 1);
                    },
                ))
            } else {
                menu
            };
            if index + 1 < count {
                menu.item(track_action(
                    "Move Track Right",
                    scope,
                    owner,
                    move |grid| {
                        grid.tracks.swap(index, index + 1);
                    },
                ))
            } else {
                menu
            }
        });
    div()
        .w(unit(STATUS_WIDTH + CELL_WIDTH * track.columns.len() as f32))
        .flex_none()
        .flex()
        .flex_col()
        .child(action)
        .child(
            div().flex().child(grid_label(STATUS_WIDTH, "T")).children(
                track
                    .columns
                    .iter()
                    .map(|column| grid_label(CELL_WIDTH, column.name.clone())),
            ),
        )
}

fn track_action(
    label: &'static str,
    scope: Option<Scope>,
    owner: WeakEntity<SoundObjectEditor>,
    action: impl Fn(&mut TrackerContent) + 'static,
) -> PopupMenuItem {
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        if let Some(scope) = &scope {
            _ = owner.update(cx, |view, cx| {
                view.change_sequence(scope, window, cx, |content| {
                    if let SoundObjectContent::TrackerObject { grid } = content {
                        action(grid);
                    }
                    Ok(())
                })
            });
        }
    })
}

fn row(
    grid: &TrackerContent,
    step: usize,
    active: &Option<(Field, Entity<TextareaState>)>,
    scope: &Option<Scope>,
    editable: bool,
    buttons: bool,
    owner: &WeakEntity<SoundObjectEditor>,
) -> Div {
    let beat = step.is_multiple_of(grid.steps_per_beat.max(1) as usize);
    div()
        .flex()
        .h(unit(ROW_HEIGHT))
        .text_color(rgb(palette::FOREGROUND))
        .when(beat, |row| row.bg(rgb(palette::ACTIVE_LINE)))
        .child(grid_label(STEP_WIDTH, format!("{step:02}")))
        .children(grid.tracks.iter().enumerate().flat_map(|(track, data)| {
            let Some(note) = data.notes.get(step) else {
                return Vec::new();
            };
            let status = if note.off {
                "OFF"
            } else if note.tied {
                "-"
            } else {
                "."
            };
            let status_scope = scope.clone();
            let status_owner = owner.clone();
            let status_cell = grid_cell(STATUS_WIDTH).child(
                Button::new(SharedString::from(format!("tracker-status-{track}-{step}")))
                    .debug_selector(move || format!("tracker-status-{track}-{step}"))
                    .ghost()
                    .compact()
                    .size_full()
                    .label(status)
                    .accessibility_label(format!("Track {}, step {} status", track + 1, step))
                    .tooltip("Cycle note status: normal, tied, off")
                    .disabled(!buttons)
                    .on_click(move |_, window, cx| {
                        if let Some(scope) = &status_scope {
                            _ = status_owner.update(cx, |view, cx| {
                                view.change_sequence(scope, window, cx, |content| {
                                    if let SoundObjectContent::TrackerObject { grid } = content {
                                        let note = &mut grid.tracks[track].notes[step];
                                        (note.tied, note.off) = if note.off {
                                            (false, false)
                                        } else if note.tied {
                                            (false, true)
                                        } else {
                                            (true, false)
                                        };
                                    }
                                    Ok(())
                                })
                            });
                        }
                    }),
            );
            let mut cells = vec![status_cell];
            cells.extend(data.columns.iter().enumerate().map(|(column, col)| {
                let key = Field::Cell {
                    track,
                    step,
                    column,
                };
                let id = format!("tracker-cell-{track}-{step}-{column}");
                let debug_id = id.clone();
                let cell = grid_cell(CELL_WIDTH).debug_selector(move || debug_id.clone());
                if let Some((_, field)) = active.as_ref().filter(|(active, _)| *active == key) {
                    return cell.child(
                        Textarea::new(field)
                            .readonly(!editable)
                            .h(unit(ROW_HEIGHT))
                            .aria_label(col.name.clone()),
                    );
                }
                let value = note.cells.get(column).map_or("", String::as_str);
                let display = if note.off {
                    "OFF"
                } else if value.is_empty() {
                    if column == 0 { "..." } else { "---" }
                } else {
                    value
                };
                let cell_scope = scope.clone();
                let owner = owner.clone();
                cell.child(
                    Button::new(SharedString::from(id))
                        .ghost()
                        .compact()
                        .size_full()
                        .disabled(!buttons || note.off)
                        .accessibility_label(format!(
                            "Track {}, step {}, {}",
                            track + 1,
                            step,
                            col.name
                        ))
                        .child(div().w_full().truncate().child(display.to_owned()))
                        .on_click(move |_, window, cx| {
                            if let Some(scope) = &cell_scope {
                                _ = owner
                                    .update(cx, |view, cx| view.begin_cell(key, scope, window, cx));
                            }
                        }),
                )
            }));
            cells
        }))
}

fn grid_cell(width: f32) -> Div {
    div()
        .w(unit(width))
        .h(unit(ROW_HEIGHT))
        .flex_none()
        .border_r_1()
        .border_b_1()
        .border_color(rgb(palette::BORDER))
}

fn grid_label(width: f32, text: impl Into<SharedString>) -> Div {
    grid_cell(width)
        .px(unit(3.))
        .text_color(rgb(palette::MUTED))
        .bg(rgb(palette::PANEL_HEADER))
        .text_center()
        .truncate()
        .child(text.into())
}
