use super::super::{Input, ProjectEditor, Workbench};
use crate::project::ProjectSession;
use blue_host::midi_import::{MidiImportLayerGroup, MidiImportPreview, MidiImportSettings};
use gpui_kit::{
    component::{WindowExt, dialog::DialogId, input::TextareaState},
    *,
};
use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc};

pub(super) const PAGE_SIZE: usize = 8;

#[derive(Clone)]
pub(super) struct Origin {
    owner: WeakEntity<Workbench>,
    window: AnyWindowHandle,
    open: Rc<Cell<bool>>,
}

impl Origin {
    pub(super) fn new(owner: WeakEntity<Workbench>, window: &Window) -> Self {
        Self {
            owner,
            window: window.window_handle(),
            open: Rc::new(Cell::new(true)),
        }
    }

    pub(super) fn current(&self, window: &Window, cx: &App) -> bool {
        self.open.get()
            && self.window == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.owner.entity_id())
    }

    pub(super) fn release(&self, cx: &mut impl AppContext) {
        if self.open.replace(false) {
            let _ = self.owner.update(cx, |owner, _| owner.picking = false);
        }
    }
}

pub(super) struct StreamFields {
    pub(super) instrument: Entity<TextareaState>,
    pub(super) template: Entity<TextareaState>,
}

pub(super) struct MidiImportDialog {
    pub(super) origin: Origin,
    pub(super) preview: Arc<MidiImportPreview>,
    directory: PathBuf,
    id: Option<DialogId>,
    focus: FocusHandle,
    pub(super) rows: Vec<MidiImportSettings>,
    pub(super) fields: Vec<StreamFields>,
    pub(super) page: usize,
    pub(super) group: MidiImportLayerGroup,
    pub(super) busy: bool,
    pub(super) help: bool,
    pub(super) error: Option<String>,
    _release: Subscription,
}

impl MidiImportDialog {
    pub(super) fn new(
        origin: Origin,
        preview: Arc<MidiImportPreview>,
        directory: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut dialog = Self {
            origin,
            rows: preview.default_settings(),
            preview,
            directory,
            id: None,
            focus: cx.focus_handle(),
            fields: Vec::new(),
            page: 0,
            group: if crate::settings::current(cx).midi_import_sound_object {
                MidiImportLayerGroup::SoundObject
            } else {
                MidiImportLayerGroup::Track
            },
            busy: false,
            help: false,
            error: None,
            _release: cx.on_release(|dialog, cx| dialog.origin.release(cx)),
        };
        dialog.load_page(window, cx);
        dialog
    }

    pub(super) fn opened(&mut self, id: DialogId, window: &mut Window, cx: &mut Context<Self>) {
        self.id = Some(id);
        self.focus.focus(window, cx);
    }

    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn load_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Only this page owns input entities. Off-page drafts are ordinary values.
        let start = self.page * PAGE_SIZE;
        self.fields = self
            .rows
            .iter()
            .skip(start)
            .take(PAGE_SIZE)
            .map(|row| {
                // Single-line inputs remove tabs on paste, joining Csound tokens.
                let mut field = |text: &str| {
                    cx.new(|cx| {
                        TextareaState::new(window, cx)
                            .rows(1)
                            .soft_wrap(false)
                            .submit_on_enter(true)
                            .default_value(text.to_owned())
                    })
                };
                let instrument = field(&row.instrument_id);
                let template = field(&row.note_template);
                StreamFields {
                    instrument,
                    template,
                }
            })
            .collect();
    }

    pub(super) fn show_page(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy
            || page == self.page
            || page >= self.rows.len().div_ceil(PAGE_SIZE)
            || !self.capture(cx)
        {
            return;
        }
        self.page = page;
        self.load_page(window, cx);
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn composing(&self, cx: &App) -> bool {
        self.fields.iter().any(|field| {
            field.instrument.read(cx).is_composing() || field.template.read(cx).is_composing()
        })
    }

    pub(super) fn include(&mut self, index: usize, selected: bool, cx: &mut Context<Self>) {
        if !self.busy && !self.composing(cx) {
            if !selected && !self.validate_length(index % PAGE_SIZE, cx) {
                return;
            }
            self.rows[index].selected = selected;
            cx.notify();
        }
    }

    fn validate_length(&mut self, slot: usize, cx: &mut Context<Self>) -> bool {
        use blue_host::midi_import::{MAX_INSTRUMENT_BYTES, MAX_TEMPLATE_BYTES};
        let fields = &self.fields[slot];
        for (label, field, limit) in [
            ("Instrument ID", &fields.instrument, MAX_INSTRUMENT_BYTES),
            ("Note template", &fields.template, MAX_TEMPLATE_BYTES),
        ] {
            if field.read(cx).text().len() > limit {
                let key = &self.rows[self.page * PAGE_SIZE + slot].stream_key;
                self.error = Some(format!(
                    "{label} for stream {key} must be at most {limit} bytes."
                ));
                cx.notify();
                return false;
            }
        }
        true
    }

    fn capture(&mut self, cx: &mut Context<Self>) -> bool {
        if self.composing(cx) || !(0..self.fields.len()).all(|slot| self.validate_length(slot, cx))
        {
            return false;
        }
        self.error = None;
        for (row, fields) in self
            .rows
            .iter_mut()
            .skip(self.page * PAGE_SIZE)
            .zip(&self.fields)
        {
            row.instrument_id = fields.instrument.read(cx).value().to_string();
            row.note_template = fields.template.read(cx).value().to_string();
        }
        true
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.origin.release(cx);
        if let Some(id) = self.id.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(super) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.composing(cx) {
            self.close(window, cx);
        }
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.origin.current(window, cx) || !self.capture(cx) {
            return;
        }
        if !self.rows.iter().any(|row| row.selected) {
            self.error = Some("Select at least one stream to import.".into());
            cx.notify();
            return;
        }
        self.error = None;
        self.busy = true;
        cx.notify();
        let preview = self.preview.clone();
        let directory = self.directory.clone();
        let rows = self.rows.clone();
        let group = self.group;
        let task = cx.background_executor().spawn(async move {
            let imported = preview.build(&rows, group)?;
            ProjectSession::from_source(imported.xml, directory)
        });
        let origin = self.origin.clone();
        cx.spawn_in(window, async move |dialog, cx| {
            let result = task.await;
            let updated = dialog.update_in(cx, |dialog, window, cx| {
                if !origin.current(window, cx) {
                    origin.release(cx);
                    return;
                }
                dialog.busy = false;
                match result {
                    Ok(session) => {
                        dialog.close(window, cx);
                        crate::open_workbench(Input::from(ProjectEditor::new(session)), cx);
                    }
                    Err(error) => {
                        dialog.error = Some(error);
                        cx.notify();
                    }
                }
            });
            if updated.is_err() {
                origin.release(cx);
            }
        })
        .detach();
    }
}
