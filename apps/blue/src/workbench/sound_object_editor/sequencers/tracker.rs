mod columns;
mod keyboard;

use crate::style::popup;
pub(in crate::workbench) use columns::TrackerColumns;
pub(super) use keyboard::KeyboardState;

use super::*;
use blue_data::project::{TrackerContent, TrackerRow, TrackerTrack};
use gpui_kit::component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};

const STEP_WIDTH: f32 = 44.;
const STATUS_WIDTH: f32 = 32.;
const CELL_WIDTH: f32 = 64.;
const ROW_HEIGHT: f32 = 22.;

pub(super) fn fields(grid: &TrackerContent) -> Vec<(Field, String)> {
    vec![
        (Field::Steps, grid.steps.to_string()),
        (Field::StepsPerBeat, grid.steps_per_beat.to_string()),
    ]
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
        let add = compact_action("tracker-add")
            .child(action_icon(ActionIcon::Plus))
            .blue_label("TRACK")
            .accessibility_label("Add track")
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
                    .child(keyboard::toolbar_controls(state, &scope, editable, cx))
                    .child(div().flex_1())
                    .child(controls),
            )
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
        let Some(track_data) = grid.tracks.get(track) else {
            return;
        };
        let Some(row) = track_data.notes.get(step) else {
            return;
        };
        if row.off || column >= track_data.columns.len() {
            return;
        }
        let initial = row.cells.get(column).cloned().unwrap_or_default();
        if let Some(keyboard) = self
            .sequencer
            .as_mut()
            .and_then(|state| state.tracker_keyboard.as_mut())
        {
            keyboard.cursor = keyboard::Cell {
                track,
                step,
                column: Some(column),
            };
        }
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
    let keyboard = state.tracker_keyboard.as_ref().expect("Tracker keyboard");
    let cursor = keyboard.cursor;
    let notes = keyboard.notes_enabled();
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
            .map(|step| {
                row(
                    grid,
                    step,
                    &active,
                    &scope,
                    (editable, buttons),
                    &owner,
                    (cursor, notes),
                )
            })
            .collect()
    })
    .track_scroll(&state.tracker_scroll)
    .flex_1()
    .min_h_0();
    div()
        .id("tracker-grid")
        .debug_selector(|| "tracker-grid".into())
        .track_focus(&keyboard.focus)
        .tab_index(0)
        .track_scroll(&keyboard.horizontal)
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
    let items = move |menu: PopupMenu| {
        let owner = owner.clone();
        let scope = menu_scope.clone();
        let properties = popup::identified("Edit Track Properties...", "tracker-edit-properties")
            .on_click({
                let owner = owner.clone();
                let scope = scope.clone();
                move |_, window, cx| {
                    if let Some(scope) = &scope {
                        _ = owner.update(cx, |view, cx| {
                            view.edit_tracker_columns(index, scope, window, cx)
                        });
                    }
                }
            });
        let menu = menu
            .item(track_action(
                "Duplicate",
                scope.clone(),
                owner.clone(),
                move |grid| {
                    grid.tracks.insert(index + 1, grid.tracks[index].clone());
                },
            ))
            .item(track_action(
                "Clear",
                scope.clone(),
                owner.clone(),
                move |grid| {
                    for row in &mut grid.tracks[index].notes {
                        row.off = false;
                        row.tied = false;
                        for cell in &mut row.cells {
                            cell.clear();
                        }
                    }
                },
            ))
            .item(track_action(
                "Remove",
                scope.clone(),
                owner.clone(),
                move |grid| {
                    grid.tracks.remove(index);
                },
            ))
            .separator()
            .item(properties);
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
    };
    let dropdown = items.clone();
    let action = div().child(
        button(("tracker-track", index), label)
            .w_full()
            .debug_selector(move || format!("tracker-track-{index}"))
            .disabled(!editable)
            .dropdown_menu(move |menu, window, _| {
                dropdown(crate::menus::bounded_popup(menu, window))
            }),
    );
    let action = if editable {
        action
            .context_menu(move |menu, window, _| items(crate::menus::bounded_popup(menu, window)))
            .into_any_element()
    } else {
        action.into_any_element()
    };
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
    popup::item(label).on_click(move |_, window, cx| {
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
    editability: (bool, bool),
    owner: &WeakEntity<SoundObjectEditor>,
    keyboard: (keyboard::Cell, bool),
) -> Div {
    let (cursor, notes) = keyboard;
    let (editable, buttons) = editability;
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
            let status_position = keyboard::Cell {
                track,
                step,
                column: None,
            };
            let status_cell = grid_cell(STATUS_WIDTH)
                .when(cursor == status_position, |cell| {
                    cell.bg(rgb(palette::SELECTED_TAB))
                })
                .child(
                    Button::new(SharedString::from(format!("tracker-status-{track}-{step}")))
                        .debug_selector(move || format!("tracker-status-{track}-{step}"))
                        .ghost()
                        .compact()
                        .px_0()
                        .size_full()
                        .child(
                            crate::style::control_text(status).debug_selector(move || {
                                format!("tracker-indicator-{track}-{step}")
                            }),
                        )
                        .accessibility_label(format!(
                            "Track {}, step {} status {}",
                            track + 1,
                            step,
                            match status {
                                "OFF" => "off",
                                "-" => "tied",
                                _ => "normal",
                            }
                        ))
                        .tooltip("Cycle note status: normal, tied, off")
                        .disabled(!buttons)
                        .on_click(move |_, window, cx| {
                            if let Some(scope) = &status_scope {
                                _ = status_owner.update(cx, |view, cx| {
                                    view.tracker_select(status_position, scope, window, cx);
                                    view.change_sequence(scope, window, cx, |content| {
                                        if let SoundObjectContent::TrackerObject { grid } = content
                                        {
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
                let position = keyboard::Cell {
                    track,
                    step,
                    column: Some(column),
                };
                let cell = grid_cell(CELL_WIDTH)
                    .when(cursor == position, |cell| {
                        cell.bg(rgb(palette::SELECTED_TAB))
                    })
                    .debug_selector(move || debug_id.clone());
                let direct = notes && keyboard::is_pitch(col);
                if let Some((_, field)) = active.as_ref().filter(|(active, _)| *active == key) {
                    return cell.child(crate::style::compact_textarea(
                        Textarea::new(field)
                            .readonly(!editable)
                            .aria_label(col.name.clone()),
                        ROW_HEIGHT,
                    ));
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
                let note_off = note.off;
                cell.child(
                    Button::new(SharedString::from(id))
                        .ghost()
                        .compact()
                        .size_full()
                        .disabled(!buttons)
                        .accessibility_label(format!(
                            "Track {}, step {}, {}",
                            track + 1,
                            step,
                            col.name
                        ))
                        .child(
                            crate::style::control_text(display.to_owned())
                                .w_full()
                                .truncate(),
                        )
                        .on_click(move |_, window, cx| {
                            if let Some(scope) = &cell_scope {
                                _ = owner.update(cx, |view, cx| {
                                    if direct || note_off {
                                        view.tracker_select(position, scope, window, cx);
                                    } else {
                                        view.begin_cell(key, scope, window, cx);
                                    }
                                });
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
