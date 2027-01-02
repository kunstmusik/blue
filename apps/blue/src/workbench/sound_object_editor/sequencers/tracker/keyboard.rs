//! Tracker grid cursor and scoped commands. Key layout and note values follow
//! Electron's TrackerScoreObjectEditor and tracker-editor-utils.
use super::*;
use blue_data::project::{TrackerColumn, TrackerColumnKind};
use gpui_kit::base::Selectable;

pub(in crate::workbench::sound_object_editor::sequencers) struct KeyboardState {
    pub focus: FocusHandle,
    pub(super) horizontal: ScrollHandle,
    pub(super) cursor: Cell,
    notes: bool,
    octave: i32,
    copied: Option<TrackerRow>,
    _keys: Subscription,
}

impl KeyboardState {
    pub fn new(cx: &mut Context<SoundObjectEditor>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let grid_focus = focus.clone();
        let owner = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if grid_focus.is_focused(window) || event.keystroke.key == "escape" {
                _ = owner.update(cx, |editor, cx| {
                    editor.tracker_key(&event.keystroke, window, cx);
                });
            }
        });
        Self {
            focus,
            horizontal: ScrollHandle::new(),
            cursor: Cell::default(),
            notes: false,
            octave: 0,
            copied: None,
            _keys: keys,
        }
    }

    pub(super) fn notes_enabled(&self) -> bool {
        self.notes
    }

    pub(super) fn enters_pitch(&self, column: &TrackerColumn) -> bool {
        self.notes && is_pitch(column)
    }

    pub fn clamp(&mut self, grid: &TrackerContent) {
        self.cursor = self.cursor.clamp(grid).unwrap_or_default();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cell {
    pub track: usize,
    pub step: usize,
    pub column: Option<usize>,
}

impl Cell {
    fn clamp(self, grid: &TrackerContent) -> Option<Self> {
        let track = self.track.min(grid.tracks.len().checked_sub(1)?);
        let row = grid.tracks.get(track)?;
        let step = self.step.min(row.notes.len().checked_sub(1)?);
        let column = self
            .column
            .zip(row.columns.len().checked_sub(1))
            .map(|(column, last)| column.min(last));
        Some(Self {
            track,
            step,
            column,
        })
    }

    pub(super) fn field(self) -> Option<Field> {
        Some(Field::Cell {
            track: self.track,
            step: self.step,
            column: self.column?,
        })
    }

    fn across(self, grid: &TrackerContent, reverse: bool, wrap: bool) -> Option<Self> {
        let mut next = self;
        let track = &grid.tracks[self.track];
        if reverse {
            if let Some(column) = self.column {
                next.column = column.checked_sub(1);
            } else if self.track > 0 {
                next.track -= 1;
                next.column = grid.tracks[next.track].columns.len().checked_sub(1);
            } else if wrap && self.step > 0 {
                next.step -= 1;
                next.track = grid.tracks.len() - 1;
                next.column = grid.tracks[next.track].columns.len().checked_sub(1);
            } else {
                return None;
            }
        } else {
            let slot = self.column.map_or(0, |column| column + 1);
            if slot < track.columns.len() {
                next.column = Some(slot);
            } else if self.track + 1 < grid.tracks.len() {
                next.track += 1;
                next.column = None;
            } else if wrap && self.step + 1 < track.notes.len() {
                next.step += 1;
                next.track = 0;
                next.column = None;
            } else {
                return None;
            }
        }
        next.clamp(grid)
    }

    fn vertical(self, grid: &TrackerContent, delta: isize) -> Option<Self> {
        Self {
            step: self.step.saturating_add_signed(delta),
            ..self
        }
        .clamp(grid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Vertical(isize),
    Across { reverse: bool, wrap: bool },
    Edit,
    Escape,
    Help,
    ToggleNotes,
    Octave(i32),
    Adjust(i64),
    Tie,
    Off,
    ClearOrDuplicate,
    Delete,
    Cut,
    Copy,
    Paste,
    Note(i32),
}

fn command(key: &Keystroke, cell: Cell, pitch_entry: bool) -> Option<Command> {
    let mods = key.modifiers;
    if mods.alt || mods.function || (mods.control && mods.platform) {
        return None;
    }
    let name = key.key.as_str();
    if mods.control || mods.platform {
        return match (name, mods.shift) {
            ("k", false) => Some(Command::ToggleNotes),
            ("up", true) => Some(Command::Octave(1)),
            ("down", true) => Some(Command::Octave(-1)),
            ("up", false) if cell.column.is_some() => Some(Command::Adjust(1)),
            ("down", false) if cell.column.is_some() => Some(Command::Adjust(-1)),
            ("t", false) => Some(Command::Tie),
            ("space", true) => Some(Command::Off),
            ("space", false) => Some(Command::ClearOrDuplicate),
            ("x", false) => Some(Command::Cut),
            ("c", false) => Some(Command::Copy),
            ("v", false) => Some(Command::Paste),
            _ => None,
        };
    }
    match (name, mods.shift) {
        ("up", false) => Some(Command::Vertical(-1)),
        ("down", false) => Some(Command::Vertical(1)),
        ("left", false) => Some(Command::Across {
            reverse: true,
            wrap: false,
        }),
        ("right", false) => Some(Command::Across {
            reverse: false,
            wrap: false,
        }),
        ("tab", reverse) => Some(Command::Across {
            reverse,
            wrap: true,
        }),
        ("enter", false) if cell.column.is_some() => Some(Command::Edit),
        ("escape", false) => Some(Command::Escape),
        // Electron also handles Shift + "/" at the window boundary.
        // Some platforms fold Shift into the character. Never infer it from "/".
        _ if matches!(
            (key.key_char.as_deref(), mods.shift),
            (Some("?"), _) | (Some("/"), true)
        ) =>
        {
            Some(Command::Help)
        }
        ("space", _) if cell.column.is_none() => Some(Command::Tie),
        ("delete", false) => Some(Command::Delete),
        _ if pitch_entry => {
            // GPUI's binding key can be an ASCII fallback on another layout.
            // Only the typed character identifies a note. Do not manufacture
            // one when a dead key or composition produced no text.
            let character = key.key_char.as_deref()?;
            let semitone = [
                "z", "s", "x", "d", "c", "v", "g", "b", "h", "n", "j", "m", "q", "2", "w", "3",
                "e", "r", "5", "t", "6", "y", "7", "u", "i", "9", "o", "0", "p",
            ]
            .iter()
            .position(|&mapped| mapped.eq_ignore_ascii_case(character))?;
            Some(Command::Note(semitone as i32))
        }
        _ => None,
    }
}

impl SoundObjectEditor {
    pub(super) fn tracker_select(
        &mut self,
        cell: Cell,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx) || self.has_draft(cx) {
            return;
        }
        let SoundObjectContent::TrackerObject { grid } = &scope.binding.content else {
            return;
        };
        let Some(cell) = cell.clamp(grid) else { return };
        let Some(state) = &mut self.sequencer else {
            return;
        };
        let Some(keyboard) = &mut state.tracker_keyboard else {
            return;
        };
        keyboard.cursor = cell;
        keyboard.focus.focus(window, cx);
        state
            .fields
            .retain(|field| !matches!(field.key, Field::Cell { .. }));
        state
            .tracker_scroll
            .scroll_to_item(cell.step, ScrollStrategy::Nearest);
        scroll_horizontal(keyboard, grid, cell, window);
        cx.notify();
    }

    fn tracker_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let Some(scope) = self
            .scope(window, cx)
            .filter(|scope| self.current(scope, window, cx))
        else {
            return;
        };
        let SoundObjectContent::TrackerObject { grid } = &scope.binding.content else {
            return;
        };
        let Some(state) = &mut self.sequencer else {
            return;
        };
        let dirty = state.changed(cx);
        let Some(keyboard) = &mut state.tracker_keyboard else {
            return;
        };
        if !keyboard.focus.is_focused(window) {
            // An actual cell text editor keeps its cursor keys, clipboard,
            // undo, and IME. Escape can cancel its own draft.
            if key.key == "escape"
                && !key.modifiers.modified()
                && state.fields.iter().any(|field| {
                    matches!(field.key, Field::Cell { .. })
                        && field.input.focus_handle(cx).is_focused(window)
                        && !field.input.read(cx).is_composing()
                })
            {
                state
                    .fields
                    .retain(|field| !matches!(field.key, Field::Cell { .. }));
                keyboard.focus.focus(window, cx);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if dirty {
            return;
        }
        let Some(cell) = keyboard.cursor.clamp(grid) else {
            return;
        };
        let pitch_entry = cell
            .column
            .is_some_and(|column| keyboard.enters_pitch(&grid.tracks[cell.track].columns[column]));
        let Some(action) = command(key, cell, pitch_entry) else {
            return;
        };
        if let Command::Across {
            reverse,
            wrap: true,
        } = action
            && cell.across(grid, reverse, true).is_none()
        {
            // Respect the normal pane focus order at either end of the grid.
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        match action {
            Command::Vertical(delta) => {
                if let Some(next) = cell.vertical(grid, delta) {
                    self.tracker_select(next, &scope, window, cx);
                }
            }
            Command::Across { reverse, wrap } => {
                if let Some(next) = cell.across(grid, reverse, wrap) {
                    self.tracker_select(next, &scope, window, cx);
                }
            }
            Command::Edit => {
                if let Some(field) = cell.field() {
                    self.begin_cell(field, &scope, window, cx);
                }
            }
            Command::Escape => window.focus_prev(cx),
            Command::Help => shortcut_help(window, cx),
            Command::ToggleNotes => {
                state
                    .fields
                    .retain(|field| !matches!(field.key, Field::Cell { .. }));
                keyboard.notes = !keyboard.notes;
                cx.notify();
            }
            Command::Octave(delta) => {
                keyboard.octave = (keyboard.octave + delta).clamp(-8, 8);
                cx.notify();
            }
            Command::Copy | Command::Cut => {
                keyboard.copied = Some(grid.tracks[cell.track].notes[cell.step].clone());
                if action == Command::Cut {
                    self.tracker_edit(&scope, cell, Command::Cut, window, cx);
                }
            }
            _ => {
                self.tracker_edit(&scope, cell, action, window, cx);
            }
        }
    }

    fn tracker_edit(
        &mut self,
        scope: &Scope,
        cell: Cell,
        action: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let SoundObjectContent::TrackerObject { grid } = &scope.binding.content else {
            return;
        };
        let track = &grid.tracks[cell.track];
        let original = &track.notes[cell.step];
        let Some(keyboard) = self
            .sequencer
            .as_ref()
            .and_then(|state| state.tracker_keyboard.as_ref())
        else {
            return;
        };
        let Some(note) = edited_note(
            track,
            cell,
            action,
            keyboard.octave,
            keyboard.copied.as_ref(),
        ) else {
            return;
        };
        if &note != original {
            self.change_sequence(scope, window, cx, |content| {
                if let SoundObjectContent::TrackerObject { grid } = content {
                    grid.tracks[cell.track].notes[cell.step] = note;
                }
                Ok(())
            });
        }
        if matches!(action, Command::Note(_) | Command::Delete)
            && let Some(next) = cell.vertical(grid, 1)
            // The final row is often an OFF. As in Electron, require explicit
            // navigation so a repeating note or Delete cannot overwrite it.
            && next.step + 1 < track.notes.len()
        {
            self.tracker_select(next, scope, window, cx);
        }
    }
}

fn scroll_horizontal(keyboard: &KeyboardState, grid: &TrackerContent, cell: Cell, window: &Window) {
    let track_offset = grid
        .tracks
        .iter()
        .take(cell.track)
        .map(|track| STATUS_WIDTH + CELL_WIDTH * track.columns.len() as f32)
        .sum::<f32>();
    let mut start = STEP_WIDTH + track_offset;
    let width = if let Some(column) = cell.column {
        start += STATUS_WIDTH + CELL_WIDTH * column as f32;
        CELL_WIDTH
    } else {
        STATUS_WIDTH
    };
    let left = unit(start).to_pixels(window.rem_size());
    let right = unit(start + width).to_pixels(window.rem_size());
    let viewport = keyboard.horizontal.bounds().size.width;
    let offset = keyboard.horizontal.offset();
    if viewport > px(0.) {
        let scroll = (-offset.x).max(right - viewport).min(left);
        keyboard.horizontal.set_offset(point(-scroll, offset.y));
    }
}

pub(super) fn toolbar_controls(
    state: &State,
    scope: &Option<Scope>,
    editable: bool,
    cx: &Context<SoundObjectEditor>,
) -> Div {
    let Some(keyboard) = &state.tracker_keyboard else {
        return div();
    };
    let buttons = editable && !state.changed(cx);
    let toggle_scope = scope.clone();
    let octave = keyboard.octave;
    let octave_button = |delta: i32, id: &'static str, icon, accessibility| {
        let scope = scope.clone();
        compact_action(id)
            .child(action_icon(icon))
            .debug_selector(move || id.into())
            .accessibility_label(accessibility)
            .disabled(!buttons || !(-8..=8).contains(&(octave + delta)))
            .on_click(cx.listener(move |view, _, window, cx| {
                if let Some(scope) = &scope
                    && view.current(scope, window, cx)
                    && !view.has_draft(cx)
                    && let Some(keyboard) = view
                        .sequencer
                        .as_mut()
                        .and_then(|state| state.tracker_keyboard.as_mut())
                {
                    keyboard.octave = (keyboard.octave + delta).clamp(-8, 8);
                    cx.notify();
                }
            }))
    };
    div()
        .flex()
        .items_center()
        .gap(unit(4.))
        .child(
            button("tracker-keyboard-notes", "Use Keyboard Notes")
                .selected(keyboard.notes)
                .debug_selector(|| "tracker-keyboard-notes".into())
                .disabled(!buttons)
                .on_click(cx.listener(move |view, _, window, cx| {
                    if let Some(scope) = &toggle_scope
                        && view.current(scope, window, cx)
                        && !view.has_draft(cx)
                        && let Some(state) = &mut view.sequencer
                        && !state.changed(cx)
                        && let Some(keyboard) = &mut state.tracker_keyboard
                    {
                        state
                            .fields
                            .retain(|field| !matches!(field.key, Field::Cell { .. }));
                        keyboard.notes = !keyboard.notes;
                        keyboard.focus.focus(window, cx);
                        cx.notify();
                    }
                })),
        )
        .child("Octave")
        .child(octave_button(
            -1,
            "tracker-octave-down",
            ActionIcon::Minus,
            "Lower octave",
        ))
        .child(div().w(unit(20.)).text_center().child(octave.to_string()))
        .child(octave_button(
            1,
            "tracker-octave-up",
            ActionIcon::Plus,
            "Raise octave",
        ))
        .child(
            compact_action("tracker-shortcuts")
                .child(action_icon(ActionIcon::CircleQuestionMark))
                .debug_selector(|| "tracker-shortcuts".into())
                .accessibility_label("Keyboard Shortcuts")
                .on_click(|_, window, cx| shortcut_help(window, cx)),
        )
}

fn shortcut_help(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let modifier = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    window.open_dialog(cx, move |dialog, window, _| {
        let viewport = window.viewport_size();
        crate::style::dialog(dialog)
            .centered()
            .title("Tracker Keyboard Shortcuts")
            .w(unit(480.)
                .to_pixels(window.rem_size())
                .min(viewport.width * 0.92))
            .content(move |body, window, _| {
                body.child(
                    div()
                        .id("tracker-shortcuts-list")
                        .max_h(crate::window_frame::dialog_height(
                            window.viewport_size().height * 0.66,
                            unit(80.),
                            window,
                        ))
                        .overflow_y_scroll()
                        .children(
                            [
                                ("Arrows", "Move between steps and columns"),
                                (
                                    "Tab / Shift+Tab",
                                    "Move across cells and exit at the grid edges",
                                ),
                                ("Enter / Escape", "Edit a cell or leave the grid"),
                                ("Space (status cell)", "Toggle the note tie"),
                                ("Delete", "Clear the step"),
                                ("Z–M / Q–P", "Enter notes when Keyboard Notes is enabled"),
                                ("?", "Show keyboard shortcuts"),
                            ]
                            .into_iter()
                            .map(|(key, meaning)| shortcut_row(key, meaning)),
                        )
                        .children(
                            [
                                ("K", "Toggle Keyboard Notes"),
                                ("Shift+↑/↓", "Raise or lower the keyboard octave"),
                                ("↑/↓", "Increment or decrement the cell value"),
                                ("T", "Toggle the note tie"),
                                ("Space", "Clear or duplicate the preceding note"),
                                ("Shift+Space", "Toggle note off"),
                                ("X/C/V", "Cut, copy, or paste a note"),
                            ]
                            .into_iter()
                            .map(|(key, meaning)| {
                                shortcut_row(format!("{modifier}+{key}"), meaning)
                            }),
                        ),
                )
            })
    });
}

fn shortcut_row(key: impl Into<SharedString>, meaning: &'static str) -> Div {
    div()
        .flex()
        .gap(unit(8.))
        .py(unit(3.))
        .child(
            div()
                .w(unit(144.))
                .flex_none()
                .text_color(rgb(palette::FOREGROUND))
                .child(key.into()),
        )
        .child(
            div()
                .flex_1()
                .text_color(rgb(palette::MUTED))
                .child(meaning),
        )
}

pub(super) fn is_pitch(column: &TrackerColumn) -> bool {
    matches!(
        column.kind,
        TrackerColumnKind::Pitch | TrackerColumnKind::BluePitch | TrackerColumnKind::Midi
    )
}

fn note_value(semitone: i32, octave: i32, column: &TrackerColumn) -> Option<String> {
    let octave = i64::from(octave);
    let semitone = i64::from(semitone);
    match column.kind {
        TrackerColumnKind::Pitch => Some(pitch((8 + octave) * 12 + semitone, 12, true)),
        TrackerColumnKind::BluePitch => {
            let degrees = degrees(column);
            Some(pitch((8 + octave) * degrees + semitone, degrees, false))
        }
        TrackerColumnKind::Midi => {
            let note = 60 + octave * 12 + semitone;
            (0..=127).contains(&note).then(|| note.to_string())
        }
        _ => None,
    }
}

fn pitch(value: i64, degrees: i64, padded: bool) -> String {
    let octave = value.div_euclid(degrees);
    let degree = value.rem_euclid(degrees);
    if padded {
        format!("{octave}.{degree:02}")
    } else {
        format!("{octave}.{degree}")
    }
}

fn degrees(column: &TrackerColumn) -> i64 {
    if column.scale.ratios.is_empty() {
        12
    } else {
        column.scale.ratios.len() as i64
    }
}

fn active(row: &TrackerRow) -> bool {
    row.cells.iter().any(|value| !value.is_empty())
}

fn clear(row: &mut TrackerRow) {
    row.tied = false;
    row.off = false;
    row.cells.iter_mut().for_each(String::clear);
}

fn edited_note(
    track: &TrackerTrack,
    cell: Cell,
    action: Command,
    octave: i32,
    copied: Option<&TrackerRow>,
) -> Option<TrackerRow> {
    let mut result = track.notes.get(cell.step)?.clone();
    let prior = || {
        track.notes[..cell.step]
            .iter()
            .rev()
            .find(|row| active(row) && !row.off)
    };
    match action {
        Command::Tie if active(&result) && !result.off => result.tied = !result.tied,
        Command::Off => {
            let off = !result.off;
            clear(&mut result);
            result.off = off;
        }
        Command::ClearOrDuplicate if !result.off && !active(&result) => result = prior()?.clone(),
        Command::ClearOrDuplicate | Command::Delete | Command::Cut => clear(&mut result),
        Command::Paste => {
            // Preserve historical surplus fields on same-width cut/paste.
            // An incompatible wider paste must fail model validation, never truncate.
            let destination = result.cells.len();
            result = copied?.clone();
            if result.cells.len() != destination && result.cells.len() < track.columns.len() {
                result.cells.resize(track.columns.len(), String::new());
            }
        }
        Command::Note(semitone) => {
            let index = cell.column?;
            let value = note_value(semitone, octave, track.columns.get(index)?)?;
            if !active(&result) {
                result = prior().cloned().unwrap_or_else(|| TrackerRow {
                    cells: track.columns.iter().map(default_cell).collect(),
                    ..Default::default()
                });
            }
            result
                .cells
                .resize(result.cells.len().max(track.columns.len()), String::new());
            result.off = false;
            result.cells[index] = value;
        }
        Command::Adjust(amount) if !result.off => {
            let index = cell.column?;
            let column = track.columns.get(index)?;
            let text = result.cells.get_mut(index)?;
            *text = adjust_cell(text, column, amount)?;
        }
        _ => return None,
    }
    Some(result)
}

fn default_cell(column: &TrackerColumn) -> String {
    match column.kind {
        TrackerColumnKind::Pitch => "8.00".into(),
        TrackerColumnKind::BluePitch => "8.0".into(),
        TrackerColumnKind::Midi => "60".into(),
        TrackerColumnKind::Numeric => (if column.restricted_to_integer {
            column.range_max.floor()
        } else {
            column.range_max
        })
        .to_string(),
        TrackerColumnKind::Text => String::new(),
    }
}

fn adjust_cell(text: &str, column: &TrackerColumn, amount: i64) -> Option<String> {
    let text = text.trim();
    match column.kind {
        TrackerColumnKind::Pitch | TrackerColumnKind::BluePitch => {
            let (octave, degree) = text.split_once('.')?;
            let octave = octave.parse::<i64>().ok()?;
            let pch = column.kind == TrackerColumnKind::Pitch;
            // Csound PCH uses hundredths. Blue PCH uses an integer scale degree.
            let degree = if pch {
                let digits = degree.trim_end_matches('0');
                if digits.len() > 2 || !digits.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                match digits.len() {
                    0 => 0,
                    1 => digits.parse::<i64>().ok()? * 10,
                    _ => digits.parse::<i64>().ok()?,
                }
            } else {
                degree.parse::<i64>().ok()?
            };
            let degrees = if pch { 12 } else { degrees(column) };
            let position = octave
                .checked_mul(degrees)?
                .checked_add(degree)?
                .checked_add(amount)?;
            Some(pitch(position, degrees, pch))
        }
        TrackerColumnKind::Midi => {
            let value = text.parse::<i64>().ok()?.checked_add(amount)?;
            (0..=127).contains(&value).then(|| value.to_string())
        }
        TrackerColumnKind::Numeric => {
            let value = text.parse::<f64>().ok()? + amount as f64;
            if !value.is_finite() {
                return None;
            }
            let value = if column.using_range && amount > 0 {
                value.min(column.range_max)
            } else if column.using_range {
                value.max(column.range_min)
            } else {
                value
            };
            Some(
                (if column.restricted_to_integer {
                    value.floor()
                } else {
                    value
                })
                .to_string(),
            )
        }
        TrackerColumnKind::Text => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, command, note_value};
    use blue_data::project::{
        SoundObjectContent, TrackerColumn, TrackerColumnKind, TrackerContent, TrackerTrack,
    };
    use gpui_kit::{self as gpui, App, Keystroke, Modifiers, TestAppContext, VisualTestContext};

    #[test]
    fn tracker_keyboard_preserves_surplus_and_distinguishes_pitch_formats() {
        let mut track = TrackerTrack::authored(1).unwrap();
        track.notes[0].cells = vec!["8.01".into(), "11".into(), "surplus".into()];
        let original = track.notes[0].clone();
        let cell = Cell::default();
        track.notes[0] = super::edited_note(&track, cell, super::Command::Cut, 0, None).unwrap();
        assert_eq!(
            super::edited_note(&track, cell, super::Command::Paste, 0, Some(&original)),
            Some(original)
        );
        let pitch = &mut track.columns[0];
        assert_eq!(super::adjust_cell("8.1", pitch, 1).as_deref(), Some("8.11"));
        assert_eq!(
            super::adjust_cell("8.010", pitch, 1).as_deref(),
            Some("8.02")
        );
        pitch.kind = TrackerColumnKind::BluePitch;
        assert_eq!(super::adjust_cell("8.1", pitch, 1).as_deref(), Some("8.2"));
    }

    #[test]
    fn tracker_keyboard_playing_over_off_preserves_other_authored_cells() {
        let mut track = TrackerTrack::authored(1).unwrap();
        track.notes[0].cells = vec!["8.00".into(), "37".into()];
        track.notes[0].off = true;
        let cell = Cell {
            track: 0,
            step: 0,
            column: Some(0),
        };
        let result = super::edited_note(&track, cell, super::Command::Note(2), 0, None).unwrap();
        assert!(!result.off);
        assert_eq!(result.cells, ["8.02", "37"]);
    }

    #[test]
    fn tracker_keyboard_tabs_across_rows_and_leaves_the_grid_at_the_edges() {
        let mut grid = TrackerContent {
            steps_per_beat: 4,
            steps: 70,
            tracks: vec![
                TrackerTrack::authored(70).unwrap(),
                TrackerTrack::authored(70).unwrap(),
            ],
        };
        grid.tracks[1].columns.truncate(1);
        let initial = Cell::default();
        assert_eq!(initial.across(&grid, true, true), None);
        let last_column = Cell {
            track: 1,
            step: 63,
            column: Some(0),
        };
        let next = Cell {
            track: 0,
            step: 64,
            column: None,
        };
        assert_eq!(last_column.across(&grid, false, false), None);
        assert_eq!(last_column.across(&grid, false, true), Some(next));
        assert_eq!(next.across(&grid, true, true), Some(last_column));
        assert_eq!(
            Cell {
                step: 69,
                ..last_column
            }
            .across(&grid, false, true),
            None
        );
    }

    #[test]
    fn tracker_keyboard_maps_pitch_families_and_rejects_out_of_range_midi() {
        let mut column = TrackerColumn {
            kind: TrackerColumnKind::Pitch,
            ..Default::default()
        };
        assert_eq!(note_value(11, -1, &column).as_deref(), Some("7.11"));
        assert_eq!(note_value(28, 1, &column).as_deref(), Some("11.04"));
        column.kind = TrackerColumnKind::BluePitch;
        column.scale.ratios = vec![1.; 5];
        assert_eq!(note_value(12, 1, &column).as_deref(), Some("11.2"));
        column.kind = TrackerColumnKind::Midi;
        assert_eq!(note_value(0, 1, &column).as_deref(), Some("72"));
        assert_eq!(note_value(28, 8, &column), None);
        assert_eq!(note_value(0, -8, &column), None);
        column.kind = TrackerColumnKind::Text;
        assert_eq!(note_value(0, 0, &column), None);
        let cell = Cell {
            column: Some(0),
            ..Default::default()
        };
        assert_eq!(command(&Keystroke::parse("z").unwrap(), cell, false), None);
        assert_eq!(
            command(&Keystroke::parse("ctrl-z").unwrap(), cell, true),
            None
        );
        assert_eq!(
            command(&Keystroke::parse("alt-z").unwrap(), cell, true),
            None
        );
    }

    #[test]
    fn tracker_keyboard_routes_printable_characters_separately_from_named_keys() {
        use super::Command::*;
        let pitch = Cell {
            column: Some(0),
            ..Default::default()
        };
        let typed = |binding: &'static str, character: Option<&str>| {
            let mut key = Keystroke::parse(binding).unwrap();
            key.key_char = character.map(str::to_owned);
            command(&key, pitch, true)
        };
        assert_eq!(typed("y", Some("y")), Some(Note(21)));
        assert_eq!(typed("z", Some("z")), Some(Note(0)));
        assert_eq!(typed("z", Some("y")), Some(Note(21)));
        assert_eq!(typed("shift-y", Some("Z")), Some(Note(0)));
        assert_eq!(typed("shift-2", Some("\"")), None);
        assert_eq!(typed("shift-7", Some("/")), Some(Help));
        assert_eq!(typed("/", Some("/")), None);
        assert_eq!(typed("shift-ß", Some("?")), Some(Help));
        assert_eq!(typed("z", None), None);
        assert_eq!(typed("z", Some("ж")), None);
        assert_eq!(typed("ctrl-alt-z", Some("z")), None);
        assert_eq!(typed("ctrl-shift-up", None), Some(Octave(1)));
        assert_eq!(typed("ctrl-shift-down", None), Some(Octave(-1)));
        assert_eq!(typed("ctrl-shift-space", None), Some(Off));
        assert_eq!(typed("ctrl-space", None), Some(ClearOrDuplicate));
        assert_eq!(typed("shift-space", Some(" ")), None);
        for key in ["space", "shift-space"] {
            assert_eq!(
                command(&Keystroke::parse(key).unwrap(), Cell::default(), false),
                Some(Tie)
            );
        }
    }

    #[gpui::test]
    fn tracker_keyboard_layout_and_repeat_follow_the_focused_frame(cx: &mut TestAppContext) {
        use crate::{project::ProjectEditor, test_support, workbench::Playback};
        use gpui::{EntityInputHandler as _, Focusable as _, KeyDownEvent};

        let (head, _) = test_support::TARGETS.split_once("<score>").unwrap();
        let rows = r#"<trackerNote><field val=""/><field val=""/></trackerNote>"#.repeat(4);
        let xml = format!(
            r#"{head}<score><soundObject type="PolyObject"><soundLayer name="Keys">
              <soundObject type="TrackerObject"><stepsPerBeat>2</stepsPerBeat>
                <trackList><steps>4</steps><track><name>Voices</name>
                  <columns><column><name>pitch</name><type>1</type><outputFrequency>true</outputFrequency>
                    <scale><baseFrequency>220</baseFrequency><ratios><ratio>1</ratio><ratio>1.5</ratio></ratios></scale>
                  </column><column><name>gain</name><type>4</type><rangeMax>1</rangeMax></column></columns>
                  <trackerNotes>{rows}</trackerNotes>
                </track></trackList>
              </soundObject></soundLayer></soundObject></score></blueData>"#
        );
        let (dir, shell, mut main) = test_support::open_score(cx, &xml, true);
        let click = |view: &mut VisualTestContext, id: &'static str| {
            let bounds = view
                .debug_bounds(id)
                .unwrap_or_else(|| panic!("missing {id}"));
            view.simulate_click(bounds.center(), Modifiers::default());
            view.run_until_parked();
        };
        main.update(|window, _| window.activate_window());
        click(&mut main, "timeline-block-0-0-0");
        let (project, editor, panel) = cx.read(|cx| {
            let shell = shell.read(cx);
            let Playback::Project(project) = &shell.playback else {
                panic!("project")
            };
            let panel = shell.score_panel().unwrap();
            (project.clone(), panel.sound_object.clone(), panel.id)
        });
        main.update(|window, cx| {
            shell.update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
        });
        main.run_until_parked();
        let host = cx.read(|cx| shell.read(cx).frames.host(panel).unwrap().0);
        let mut view = VisualTestContext::from_window(host, cx);
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        click(&mut view, "tracker-keyboard-notes");
        click(&mut view, "tracker-cell-0-0-0");
        let send = |view: &mut VisualTestContext, key: &str, character: &str, held| {
            view.simulate_event(KeyDownEvent {
                keystroke: Keystroke {
                    key: key.into(),
                    key_char: Some(character.into()),
                    ..Default::default()
                },
                is_held: held,
                prefer_character_input: false,
            });
            view.run_until_parked();
        };
        let content = |cx: &App| {
            project
                .read(cx)
                .inspected_sound_object()
                .unwrap()
                .content
                .clone()
        };
        let pitches = |cx: &App| {
            let SoundObjectContent::TrackerObject { grid } = content(cx) else {
                panic!("Tracker")
            };
            grid.tracks[0]
                .notes
                .iter()
                .map(|row| row.cells[0].clone())
                .collect::<Vec<_>>()
        };
        let step = |cx: &App| {
            editor
                .read(cx)
                .sequencer
                .as_ref()
                .unwrap()
                .tracker_keyboard
                .as_ref()
                .unwrap()
                .cursor
                .step
        };
        send(&mut main, "y", "z", false);
        assert_eq!(cx.read(pitches), ["", "", "", ""]);
        send(&mut view, "z", "y", false);
        assert_eq!(cx.read(step), 1);
        send(&mut view, "z", "y", true);
        assert_eq!(cx.read(step), 2);
        assert_eq!(cx.read(pitches), ["18.1", "18.1", "", ""]);
        // Note entry stops on the penultimate step even with a blank final row.
        send(&mut view, "y", "z", false);
        assert_eq!(cx.read(step), 2);
        view.simulate_keystrokes("down");
        view.run_until_parked();
        assert_eq!(cx.read(step), 3);
        send(&mut view, "z", "y", false);
        assert_eq!(cx.read(step), 3);
        assert_eq!(cx.read(pitches), ["18.1", "18.1", "8.0", "18.1"]);
        let entered = cx.read(content);
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(step), 3);
        assert_eq!(cx.read(pitches), ["18.1", "18.1", "8.0", ""]);
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        assert_eq!(cx.read(content), entered);
        assert_eq!(cx.read(step), 3);
        view.dispatch_action(crate::SaveProject);
        view.run_until_parked();
        let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
        let document = reopened.history().unwrap().document();
        let key = document.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        assert_eq!(document.sound_object_content(&key).unwrap(), entered);

        click(&mut view, "tracker-cell-0-1-1");
        let input = cx.read(|cx| {
            editor
                .read(cx)
                .sequencer
                .as_ref()
                .unwrap()
                .fields
                .iter()
                .find(|field| matches!(field.key, super::Field::Cell { .. }))
                .unwrap()
                .input
                .clone()
        });
        view.update(|window, cx| {
            input.update(cx, |input, cx| {
                input.replace_and_mark_text_in_range(None, "試", None, window, cx);
            });
            assert!(input.read(cx).is_composing());
            assert!(input.focus_handle(cx).is_focused(window));
        });
        view.simulate_keystrokes("ctrl-shift-up");
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| editor
                .read(cx)
                .sequencer
                .as_ref()
                .unwrap()
                .tracker_keyboard
                .as_ref()
                .unwrap()
                .octave),
            0
        );
        assert_eq!(cx.read(content), entered);

        // Cursor and keyboard mode are view state, not part of the saved notes.
        let (shell, mut fresh) = test_support::open(cx, crate::Input::from(reopened));
        fresh.update(|window, _| window.activate_window());
        fresh.run_until_parked();
        click(&mut fresh, "timeline-block-0-0-0");
        let editor = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
        let step = |cx: &App| {
            editor
                .read(cx)
                .sequencer
                .as_ref()
                .unwrap()
                .tracker_keyboard
                .as_ref()
                .unwrap()
                .cursor
                .step
        };
        assert_eq!(cx.read(step), 0);
        click(&mut fresh, "tracker-keyboard-notes");
        click(&mut fresh, "tracker-cell-0-0-0");
        fresh.update(|window, cx| {
            let state = editor.read(cx).sequencer.as_ref().unwrap();
            assert!(
                state
                    .tracker_keyboard
                    .as_ref()
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
            assert_eq!(state.binding.content, entered);
        });
        fresh.simulate_keystrokes("delete");
        fresh.run_until_parked();
        assert_eq!(cx.read(step), 1);
        click(&mut fresh, "tracker-cell-0-3-0");
        fresh.simulate_keystrokes("ctrl-shift-space up");
        fresh.run_until_parked();
        assert_eq!(cx.read(step), 2);
        let last_off = |cx: &App| {
            let state = editor.read(cx).sequencer.as_ref().unwrap();
            let SoundObjectContent::TrackerObject { grid } = &state.binding.content else {
                panic!("Tracker")
            };
            grid.tracks[0].notes[3].off
        };
        assert!(cx.read(last_off));
        send(&mut fresh, "z", "y", false);
        send(&mut fresh, "z", "y", true);
        assert_eq!(cx.read(step), 2);
        assert!(cx.read(last_off));
        fresh.simulate_keystrokes("delete delete");
        fresh.run_until_parked();
        assert_eq!(cx.read(step), 2);
        assert!(cx.read(last_off));
        fresh.simulate_keystrokes("down z");
        fresh.run_until_parked();
        assert_eq!(cx.read(step), 3);
        assert!(!cx.read(last_off));
    }

    #[gpui::test]
    fn tracker_keyboard_focus_commands_apply_once_and_leave_text_editing_alone(
        cx: &mut TestAppContext,
    ) {
        use crate::{test_support, workbench::Playback};

        let (head, _) = test_support::TARGETS.split_once("<score>").unwrap();
        let rows = r#"<trackerNote><field val=""/><field val=""/></trackerNote>"#.repeat(8);
        let xml = format!(
            r#"{head}<score><soundObject type="PolyObject"><soundLayer name="Keys">
              <soundObject type="TrackerObject"><stepsPerBeat>4</stepsPerBeat>
                <trackList><steps>8</steps><track><name>Lead</name>
                  <columns><column><name>pch</name><type>0</type></column><column><name>db</name><type>4</type><rangeMax>90</rangeMax></column></columns>
                  <trackerNotes>{rows}</trackerNotes>
                </track></trackList>
              </soundObject></soundLayer></soundObject></score></blueData>"#
        );
        let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
        view.update(|window, _| window.activate_window());
        let click = |view: &mut VisualTestContext, id: &'static str| {
            let bounds = view
                .debug_bounds(id)
                .unwrap_or_else(|| panic!("missing {id}"));
            view.simulate_click(bounds.center(), Modifiers::default());
            view.run_until_parked();
        };
        let keys = |view: &mut VisualTestContext, pattern: &str| {
            view.simulate_keystrokes(pattern);
            view.run_until_parked();
        };
        click(&mut view, "timeline-block-0-0-0");
        // Enter the clean text editor first. Toggling notes must retire it.
        click(&mut view, "tracker-cell-0-0-0");
        click(&mut view, "tracker-keyboard-notes");
        click(&mut view, "tracker-cell-0-0-0");

        let notes = |cx: &App| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("project")
            };
            let binding = project.read(cx).inspected_sound_object().unwrap();
            let SoundObjectContent::TrackerObject { grid } = &binding.content else {
                panic!("Tracker")
            };
            grid.tracks[0].notes.clone()
        };

        keys(&mut view, "z");
        assert_eq!(cx.read(notes)[0].cells, ["8.00", "90"]);
        let octave_up = if cfg!(target_os = "macos") {
            "cmd-shift-up"
        } else {
            "ctrl-shift-up"
        };
        keys(&mut view, octave_up);
        keys(&mut view, "x");
        assert_eq!(cx.read(notes)[1].cells, ["9.02", "90"]);
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(cx.read(notes)[0].cells, ["8.00", "90"]);
        assert_eq!(cx.read(notes)[1].cells, ["", ""]);
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        let entered = cx.read(notes);
        assert_eq!(entered[1].cells, ["9.02", "90"]);

        click(&mut view, "tracker-cell-0-1-1");
        keys(&mut view, "z");
        assert!(cx.read(|cx| shell.read(cx).sound_object_draft(cx)));
        assert_eq!(cx.read(notes), entered);
        keys(&mut view, "escape");
        assert!(!cx.read(|cx| shell.read(cx).sound_object_draft(cx)));
        assert_eq!(cx.read(notes), entered);
    }
}
