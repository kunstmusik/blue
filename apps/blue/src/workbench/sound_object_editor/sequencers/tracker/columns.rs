//! Track properties and column cells are prepared and published together.
mod configuration;
mod view;

#[cfg(test)]
mod tests;

use super::*;
use blue_data::project::{TrackerColumn, TrackerColumnKind};
use configuration::ColumnConfiguration;
use gpui_kit::component::dialog::{DialogEntrance, DialogId};

pub(in crate::workbench) struct TrackerColumns {
    editor: WeakEntity<SoundObjectEditor>,
    scope: Scope,
    track: usize,
    name: Text,
    instrument: Text,
    template: Text,
    columns: Vec<Slot>,
    next_key: usize,
    configuration: Option<EntityId>,
    dialog: Option<DialogId>,
    saving: bool,
    message: Option<String>,
    column_scroll: UniformListScrollHandle,
    details_scroll: ScrollHandle,
}

struct Slot {
    key: usize,
    source: Option<usize>,
    column: TrackerColumn,
    name: Option<Text>,
}

struct Text {
    state: Entity<TextareaState>,
    original: String,
    clean: String,
}

impl Text {
    fn new<T: 'static>(
        original: &str,
        rows: usize,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Self {
        let state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(rows)
                .soft_wrap(rows > 1)
                .default_value(original.to_owned())
        });
        let clean = state.read(cx).text().to_string();
        Self {
            state,
            original: original.into(),
            clean,
        }
    }

    fn value(&self, cx: &App) -> String {
        let text = self.state.read(cx).text().to_string();
        if text == self.clean {
            self.original.clone()
        } else {
            text
        }
    }

    fn composing(&self, cx: &App) -> bool {
        self.state.read(cx).is_composing()
    }
}

impl Slot {
    fn name(&self, cx: &App) -> String {
        self.name
            .as_ref()
            .map_or_else(|| self.column.name.clone(), |name| name.value(cx))
    }
}

impl SoundObjectEditor {
    pub(super) fn edit_tracker_columns(
        &mut self,
        index: usize,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || !self.current(scope, window, cx) || self.has_draft(cx) {
            return;
        }
        let SoundObjectContent::TrackerObject { grid } = &scope.binding.content else {
            return;
        };
        let Some(track) = grid.tracks.get(index) else {
            return;
        };
        let editor = cx.weak_entity();
        let form = cx.new(|cx: &mut Context<TrackerColumns>| {
            cx.observe_in(&self.project, window, |_, _, _, cx| cx.notify())
                .detach();
            let columns: Vec<_> = track
                .columns
                .iter()
                .cloned()
                .enumerate()
                .map(|(source, column)| Slot {
                    key: source,
                    source: Some(source),
                    column,
                    name: None,
                })
                .collect();
            TrackerColumns {
                editor,
                scope: scope.clone(),
                track: index,
                name: Text::new(&track.name, 1, window, cx),
                instrument: Text::new(&track.instrument_id, 1, window, cx),
                template: Text::new(&track.note_template, 3, window, cx),
                configuration: None,
                next_key: columns.len(),
                columns,
                dialog: None,
                saving: false,
                message: None,
                column_scroll: UniformListScrollHandle::new(),
                details_scroll: ScrollHandle::new(),
            }
        });
        let focus = form.read(cx).name.state.focus_handle(cx);
        let child = form.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let cancel = child.clone();
            let rem = window.rem_size();
            crate::style::dialog(dialog)
                .title("Track Properties")
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(760.)
                    .to_pixels(rem)
                    .min(window.viewport_size().width * 0.94))
                .h(crate::window_frame::dialog_height(
                    unit(490.)
                        .to_pixels(rem)
                        .min(window.viewport_size().height * 0.94),
                    px(0.),
                    window,
                ))
                .rounded(unit(8.))
                .p(unit(12.))
                .bg(rgb(palette::POPOVER))
                .border_color(rgba(palette::MENU_BORDER))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, cx| {
                    cancel.update(cx, |form, cx| {
                        if form.saving || form.configuration.is_some() || form.composing(cx) {
                            return false;
                        }
                        form.dialog = None;
                        true
                    })
                })
                .child(child.clone())
        });
        form.update(cx, |form, _| form.dialog = Some(id));
        window.focus(&focus, cx);
    }
}

impl TrackerColumns {
    fn current(&self, window: &Window, cx: &App) -> bool {
        self.editor.upgrade().is_some_and(|editor| {
            let view = editor.read(cx);
            let project = view.project.read(cx);
            view.current(&self.scope, window, cx)
                && !view.has_draft(cx)
                && project.history().is_some_and(|history| {
                    history.document().revision() == self.scope.binding.revision
                })
        })
    }

    pub(in crate::workbench) fn ready(&self, window: &Window, cx: &App) -> bool {
        self.dialog.is_some() && self.saving && self.current(window, cx)
    }

    fn composing(&self, cx: &App) -> bool {
        [&self.name, &self.instrument, &self.template]
            .iter()
            .any(|field| field.composing(cx))
            || self
                .columns
                .iter()
                .any(|slot| slot.name.as_ref().is_some_and(|name| name.composing(cx)))
    }

    fn editing(&self, window: &Window, cx: &App) -> bool {
        self.dialog.is_some()
            && self.configuration.is_none()
            && !self.saving
            && !self.composing(cx)
            && self.current(window, cx)
    }

    fn edit_name(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing(window, cx)
            && let Some(slot) = self.columns.get_mut(index)
        {
            let name = slot
                .name
                .get_or_insert_with(|| Text::new(&slot.column.name, 1, window, cx));
            window.focus(&name.state.focus_handle(cx), cx);
            cx.notify();
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editing(window, cx) {
            return;
        }
        let len = self.columns.len();
        if let Err(error) = self.original().check_column_growth(len + 1) {
            self.message = Some(error.to_string());
            cx.notify();
            return;
        }
        let name = ((len + 1)..)
            .map(|index| format!("col{index}"))
            .find(|name| self.columns.iter().all(|slot| slot.name(cx) != *name))
            .expect("some Tracker column name is unused");
        self.columns.push(Slot {
            key: self.next_key,
            source: None,
            column: TrackerColumn {
                name,
                kind: TrackerColumnKind::Numeric,
                ..TrackerColumn::default()
            },
            name: None,
        });
        self.next_key += 1;
        self.column_scroll
            .scroll_to_item(len, ScrollStrategy::Nearest);
        self.message = None;
        cx.notify();
    }

    fn remove(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        if self.editing(window, cx) && index < self.columns.len() {
            self.columns.remove(index);
            self.message = None;
            cx.notify();
        }
    }

    fn move_column(&mut self, index: usize, by: isize, window: &Window, cx: &mut Context<Self>) {
        if self.editing(window, cx)
            && index < self.columns.len()
            && let Some(next) = index.checked_add_signed(by)
            && next < self.columns.len()
        {
            self.columns.swap(index, next);
            self.column_scroll
                .scroll_to_item(next, ScrollStrategy::Nearest);
            self.message = None;
            cx.notify();
        }
    }

    fn configure(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing(window, cx)
            && let Some(slot) = self.columns.get(index)
        {
            self.configuration = Some(ColumnConfiguration::open(
                index,
                slot.column.clone(),
                window,
                cx,
            ));
            self.message = None;
            cx.notify();
        }
    }

    fn original(&self) -> &TrackerTrack {
        let SoundObjectContent::TrackerObject { grid } = &self.scope.binding.content else {
            unreachable!("the form captures one Tracker binding");
        };
        &grid.tracks[self.track]
    }

    fn candidate(&self, cx: &App) -> Result<SoundObjectContent, String> {
        let original = self.original();
        let columns = self
            .columns
            .iter()
            .map(|slot| {
                let mut column = slot.column.clone();
                column.name = slot.name(cx);
                column
            })
            .collect();
        let sources: Vec<_> = self.columns.iter().map(|slot| slot.source).collect();
        let remapped = remap_rows(original, &sources)?;
        let mut content = self.scope.binding.content.clone();
        let SoundObjectContent::TrackerObject { grid } = &mut content else {
            unreachable!("the form captures one Tracker binding");
        };
        let track = &mut grid.tracks[self.track];
        if let Some(rows) = remapped {
            track.notes = rows;
        }
        track.name = self.name.value(cx);
        track.instrument_id = self.instrument.value(cx);
        track.note_template = self.template.value(cx);
        track.columns = columns;
        Ok(content)
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none()
            || self.configuration.is_some()
            || self.saving
            || self.composing(cx)
        {
            return;
        }
        let result = if self.current(window, cx) {
            self.candidate(cx)
        } else {
            Err("The selected Tracker changed. Reopen Track Properties to apply an edit.".into())
        };
        match result {
            Ok(content) if content == self.scope.binding.content => self.close(window, cx),
            Ok(content) => {
                let Some(editor) = self.editor.upgrade() else {
                    return;
                };
                self.saving = true;
                self.message = None;
                let scope = self.scope.clone();
                let form = cx.weak_entity();
                editor.update(cx, |_, cx| {
                    cx.emit(Request::CommitTrackerColumns {
                        scope,
                        content,
                        form,
                    });
                });
                cx.notify();
            }
            Err(error) => {
                self.message = Some(error);
                cx.notify();
            }
        }
    }

    pub(in crate::workbench) fn published(
        &mut self,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.saving || self.dialog.is_none() {
            return;
        }
        self.saving = false;
        match result {
            Ok(()) => self.close(window, cx),
            Err(message) => {
                self.message = Some(message);
                cx.notify();
            }
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }
}

fn remap_rows(
    old: &TrackerTrack,
    sources: &[Option<usize>],
) -> Result<Option<Vec<TrackerRow>>, String> {
    let old_width = old.columns.len();
    if sources.iter().copied().eq((0..old_width).map(Some)) {
        return Ok(None);
    }
    old.check_column_growth(sources.len())
        .map_err(|error| error.to_string())?;
    Ok(Some(
        old.notes
            .iter()
            .map(|row| {
                let mut cells = sources
                    .iter()
                    .map(|source| {
                        source
                            .and_then(|index| row.cells.get(index))
                            .cloned()
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>();
                // Historical cells beyond the defined columns are retained.
                cells.extend_from_slice(row.cells.get(old_width..).unwrap_or_default());
                TrackerRow {
                    tied: row.tied,
                    off: row.off,
                    cells,
                }
            })
            .collect(),
    ))
}
