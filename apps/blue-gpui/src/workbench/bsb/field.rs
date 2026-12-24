//! An inline draft and a native picker only have authority in the surface
//! that opened them. Keep rejected text available for correction.
use super::{
    Binding, BsbSurface,
    layout::{Placed, Rect},
};
use crate::style::{palette, unit};
use crate::workbench::orchestra::FinishField;
use blue_data::project::{BsbEdit, BsbKind, BsbResolution, ProjectDocument, ProjectOperation};
use gpui_kit::{
    component::{
        ActiveTheme, Sizable, Size as InputSize,
        input::{InputEvent, Textarea, TextareaState},
    },
    prelude::FluentBuilder,
    *,
};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

#[cfg(test)]
mod tests;

const INVALID_NUMBER: &str = "Enter a finite number.";
const COMPOSING: &str = "Finish composing the BlueSynthBuilder value before continuing.";
const STALE_EFFECT: &str = "The project changed during this effect edit. Focus the edited field and press Escape to discard it.";

struct Scope {
    binding: Binding,
    machine_phase: Option<f64>,
    host: AnyWindowHandle,
    root: EntityId,
}

impl Scope {
    fn in_window(&self, window: &Window, cx: &App) -> bool {
        self.host == window.window_handle()
            && Some(self.root) == crate::window_content_id(window, cx)
    }
}

pub(super) struct Field {
    scope: Scope,
    entry: Entry,
    input: Entity<TextareaState>,
    announced_dirty: bool,
    invalid: bool,
    _input: Subscription,
    _keys: Subscription,
}

pub(super) struct FilePick {
    scope: Scope,
    widget: String,
    project_path: Option<PathBuf>,
}

use super::designer::SheetEntry;

enum EntryKind {
    Property(Box<SheetEntry>),
    Text,
    Path,
    Number {
        index: Option<usize>,
        min: f64,
        max: f64,
        value: f64,
        resolution: BsbResolution,
    },
}

struct Entry {
    rect: Rect,
    widget: String,
    original: String,
    kind: EntryKind,
}

impl Entry {
    fn edit(&self, text: &str) -> Result<Option<BsbEdit>, &'static str> {
        if text == self.original {
            return Ok(None);
        }
        let widget = self.widget.clone();
        let edit = match self.kind {
            EntryKind::Property(ref entry) => return entry.edit(text),
            EntryKind::Text | EntryKind::Path => BsbEdit::SetText {
                widget,
                value: text.into(),
            },
            EntryKind::Number {
                index,
                min,
                max,
                value,
                ref resolution,
            } => {
                let next = text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|num| num.is_finite())
                    .ok_or(INVALID_NUMBER)?;
                let next = super::numeric::slider_value(next, min, max, resolution)
                    .ok_or(INVALID_NUMBER)?;
                if next == value {
                    return Ok(None);
                }
                match index {
                    Some(index) => BsbEdit::SetSlider {
                        widget,
                        index,
                        value: next,
                    },
                    None => BsbEdit::SetValue {
                        widget,
                        value: next,
                    },
                }
            }
        };
        Ok(Some(edit))
    }
}

enum Hit {
    Entry(Entry),
    Browse,
}

fn hit(item: &Placed, pos: (f32, f32), click_count: usize) -> Option<Hit> {
    let entry = |rect, original, kind| {
        Some(Hit::Entry(Entry {
            rect,
            widget: item.widget.id.clone(),
            original,
            kind,
        }))
    };
    let number = |rect, index, min: f64, max: f64, value: f64, resolution: &BsbResolution| {
        if !min.is_finite() || !max.is_finite() || min > max || !value.is_finite() {
            return None;
        }
        entry(
            rect,
            value.to_string(),
            EntryKind::Number {
                index,
                min,
                max,
                value,
                resolution: resolution.clone(),
            },
        )
    };
    match &item.widget.kind {
        BsbKind::TextField {
            value, lock: None, ..
        } if item.body.contains(pos) => entry(item.body, value.clone(), EntryKind::Text),
        BsbKind::FileSelector {
            path, lock: None, ..
        } => {
            if item.value.is_some_and(|rect| rect.contains(pos)) {
                Some(Hit::Browse)
            } else if item.body.contains(pos) {
                entry(item.body, path.clone(), EntryKind::Path)
            } else {
                None
            }
        }
        BsbKind::Slider {
            min,
            max,
            value,
            resolution,
            binding,
            ..
        } if click_count == 2 && binding.lock.is_none() => {
            let rect = item.value.filter(|rect| rect.contains(pos))?;
            number(rect, None, *min, *max, *value, resolution)
        }
        BsbKind::SliderBank {
            min,
            max,
            sliders,
            resolution,
            ..
        } if click_count == 2 => {
            item.sliders
                .iter()
                .zip(sliders)
                .enumerate()
                .find_map(|(index, (geometry, slider))| {
                    let rect = geometry.value?.clipped_to(item.body);
                    if !rect.contains(pos) {
                        return None;
                    }
                    if slider.binding.lock.is_some() {
                        return None;
                    }
                    number(rect, Some(index), *min, *max, slider.value, resolution)
                })
        }
        _ => None,
    }
}

fn stored_path(path: &Path, project: Option<&Path>) -> Result<String, &'static str> {
    if !path.is_absolute() || path.file_name().is_none() {
        return Err("Choose a file for the BlueSynthBuilder control.");
    }
    let path = project
        .and_then(Path::parent)
        .and_then(|dir| path.strip_prefix(dir).ok())
        .filter(|path| path.file_name().is_some())
        .unwrap_or(path);
    let text = path
        .to_str()
        .ok_or("The selected file path cannot be stored as Unicode text.")?;
    // The BSB replacement contract writes backslashes as path separators.
    // A literal backslash in a POSIX filename would select a different file.
    if cfg!(unix) && text.contains('\\') {
        return Err(
            "The selected filename contains a backslash that Csound would read as a path separator.",
        );
    }
    let portable = cfg!(windows) && !text.starts_with("\\\\?\\") && !text.starts_with("\\\\.\\");
    Ok(if portable {
        text.replace('\\', "/")
    } else {
        text.into()
    })
}

impl EventEmitter<FinishField> for BsbSurface {}

impl BsbSurface {
    pub(in crate::workbench) fn field_id(&self) -> Option<EntityId> {
        self.field.as_ref().map(|field| field.input.entity_id())
    }

    pub(in crate::workbench) fn dock_changed(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        if self
            .file_pick
            .as_ref()
            .is_some_and(|p| Some(p.scope.host) != host)
        {
            // The native request still owns the project-wide picker lock
            // until it completes. Only revoke its right to publish.
            self.file_pick = None;
            cx.notify();
        }
        if host.is_none()
            || self
                .drag
                .as_ref()
                .is_some_and(|drag| Some(drag.frame.host) != host)
        {
            self.cancel(cx);
        }
    }

    pub(in crate::workbench) fn has_field(&self) -> bool {
        self.field.is_some()
    }

    pub(in crate::workbench) fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.field
            .as_ref()
            .is_some_and(|field| field.input.focus_handle(cx).is_focused(window))
    }

    pub(in crate::workbench) fn field_dirty(&self, cx: &App) -> bool {
        self.field
            .as_ref()
            .is_some_and(|field| field.input.read(cx).text() != field.entry.original.as_str())
    }

    pub(in crate::workbench) fn pending_field(&self, cx: &App) -> bool {
        self.field_dirty(cx)
            || self
                .field
                .as_ref()
                .is_some_and(|field| field.input.read(cx).is_composing())
    }

    pub(in crate::workbench) fn cancel_field(&mut self, cx: &mut Context<Self>) -> bool {
        let draft = self.field.take().is_some();
        let picker = self.file_pick.take().is_some();
        if draft || picker {
            cx.notify();
        }
        draft || picker
    }

    /// Called by Workbench in the surface's own window,
    /// including when it already holds the Workbench update borrow.
    pub(in crate::workbench) fn prepare_field(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<ProjectOperation>, &'static str> {
        let live = self.live_binding(cx);
        let Some((binding, edit)) = self.prepare_field_edit(live.as_ref(), window, cx)? else {
            return Ok(None);
        };
        Ok(self
            .document(cx)
            .map(|document| self.bound_operation(document, &binding, edit)))
    }

    /// The score editor can prepare this input for Apply, Save or Test
    /// without publishing it or changing the field's focus.
    pub(in crate::workbench) fn prepare_machine_field(
        &self,
        cx: &App,
    ) -> Result<Option<blue_data::project::MachineEdit>, &'static str> {
        let Some(field) = &self.field else {
            return Ok(None);
        };
        if !self.source.is_machine() || !self.pending_field(cx) {
            return Ok(None);
        }
        if !self.matches_binding(&field.scope.binding, cx) {
            return Err("The Machine interface changed. Cancel the edit to reload it.");
        }
        let input = field.input.read(cx);
        if input.is_composing() {
            return Err(COMPOSING);
        }
        Ok(field.entry.edit(&input.text().to_string())?.map(|edit| {
            blue_data::project::MachineEdit::Bsb {
                phase: super::machine::supports_phase(&edit)
                    .then_some(field.scope.machine_phase)
                    .flatten(),
                edit: Box::new(edit),
            }
        }))
    }

    /// Draft supplies its candidate while holding its update borrow.
    pub(in crate::workbench) fn prepare_definition_field(
        &mut self,
        document: &ProjectDocument,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<ProjectOperation>, &'static str> {
        if !self.source.is_definition() {
            return Ok(None);
        }
        let live = self.source.binding(self.project.read(cx), document, None);
        Ok(self
            .prepare_field_edit(live.as_ref(), window, cx)?
            .map(|(binding, edit)| self.bound_operation(document, &binding, edit)))
    }

    fn prepare_field_edit(
        &mut self,
        live: Option<&Binding>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<(Binding, BsbEdit)>, &'static str> {
        let Some(field) = &self.field else {
            return Ok(None);
        };
        if !field.scope.in_window(window, cx) {
            self.cancel_field(cx);
            return Ok(None);
        }
        if self.binding.as_ref() != Some(&field.scope.binding) || live != Some(&field.scope.binding)
        {
            if self.source.is_effect() && self.pending_field(cx) {
                return Err(STALE_EFFECT);
            }
            self.cancel_field(cx);
            return Ok(None);
        }
        let input = field.input.read(cx);
        if input.is_composing() {
            return Err(COMPOSING);
        }
        let edit = match field.entry.edit(&input.text().to_string()) {
            Ok(edit) => edit,
            Err(error) => {
                self.field.as_mut().unwrap().invalid = true;
                cx.notify();
                return Err(error);
            }
        };
        Ok(edit.map(|edit| (field.scope.binding.clone(), edit)))
    }

    /// A click outside the input first settles any visible draft. A changed
    /// draft consumes that press so it cannot also start a revision-bound edit.
    pub(in crate::workbench) fn settle_field_press(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.finish_field(false, window, cx)
    }

    /// Take focus back after a press whose target refused to act. A draft still
    /// pending keeps its input, before any frame can report a second blur.
    pub(super) fn reclaim_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = &self.field else {
            window.focus(&self.focus, cx);
            return;
        };
        field.input.focus_handle(cx).focus(window, cx);
        // The host accepts or rejects the draft after at most two deferrals. An
        // accepted one is gone, and not every host moves focus off its input.
        cx.defer_in(window, |_, window, cx| {
            cx.defer_in(window, |view, window, cx| {
                if view.field.is_none() {
                    window.focus(&view.focus, cx);
                }
            });
        });
    }

    fn finish_field(
        &mut self,
        from_blur: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(field) = &self.field else {
            return false;
        };
        if !field.scope.in_window(window, cx) || (from_blur && !window.is_window_active()) {
            return false;
        }
        // Workbench arbitrates simultaneous edits and may decline to commit.
        // Retain the actual input until that decision, even on focus loss.
        if self.pending_field(cx) {
            cx.emit(FinishField(field.input.entity_id()));
            return true;
        }
        let focused = self.field_focused(window, cx);
        self.cancel_field(cx);
        if focused {
            window.focus(&self.focus, cx);
        }
        false
    }

    pub(super) fn press_field(
        &mut self,
        item: &Placed,
        pos: (f32, f32),
        event: &MouseDownEvent,
        machine_phase: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(hit) = hit(item, pos, event.click_count) else {
            return false;
        };
        if self.field.is_some() || self.file_pick.is_some() {
            return true;
        }
        if !self.can_edit_controls(cx) {
            if !self.project.read(cx).prompt_active() {
                crate::workbench::files::alert(
                    if self.source.is_effect() {
                        "Apply or discard pending project edits before changing the effect."
                    } else {
                        "Apply or discard pending project edits before changing the instrument."
                    },
                    window,
                    cx,
                );
            }
            return true;
        }
        let (Some(binding), Some(root)) =
            (self.binding.clone(), crate::window_content_id(window, cx))
        else {
            return true;
        };
        if !self.current(&binding, window, cx) {
            return true;
        }
        window.prevent_default();
        cx.stop_propagation();
        let scope = Scope {
            machine_phase,
            binding,
            host: window.window_handle(),
            root,
        };
        match hit {
            Hit::Entry(entry) => self.begin_field(scope, entry, window, cx),
            Hit::Browse => {
                let current_path = match &item.widget.kind {
                    BsbKind::FileSelector { path, .. } => path.clone(),
                    _ => String::new(),
                };
                self.browse(scope, item.widget.id.clone(), current_path, window, cx);
            }
        }
        true
    }

    fn property_field(&self, id: &str) -> Option<&Field> {
        self.field
            .as_ref()
            .filter(|f| matches!(&f.entry.kind,EntryKind::Property(entry) if entry.id==id))
    }

    pub(super) fn property_input(&self, id: &str) -> Option<Entity<TextareaState>> {
        self.property_field(id).map(|f| f.input.clone())
    }

    pub(super) fn property_invalid(&self, id: &str) -> bool {
        self.property_field(id).is_some_and(|f| f.invalid)
    }

    pub(super) fn start_property(
        &mut self,
        property: SheetEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(binding), Some(root)) =
            (self.binding.clone(), crate::window_content_id(window, cx))
        else {
            return;
        };
        if !self.designer.active
            || !self.current(&binding, window, cx)
            || self.file_pick.is_some()
            || self.settle_field_press(window, cx)
            || !self.can_edit_controls(cx)
        {
            return;
        }
        self.cancel(cx);
        self.begin_field(
            Scope {
                machine_phase: None,
                binding,
                root,
                host: window.window_handle(),
            },
            Entry {
                rect: Rect::default(),
                widget: String::new(),
                original: property.value.clone(),
                kind: EntryKind::Property(Box::new(property)),
            },
            window,
            cx,
        );
    }

    fn begin_field(
        &mut self,
        scope: Scope,
        entry: Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The performance field and a Score rename both commit on blur.
        // Keep the original owner until it finishes or the user cancels.
        if matches!(
            self.source,
            super::Source::Effect { .. } | super::Source::Machine { .. }
        ) && self
            .owner
            .upgrade()
            .is_some_and(|owner| owner.read(cx).timeline_renaming(cx))
        {
            return;
        }
        let input = cx.new(|cx| {
            // InputState strips tabs and line breaks. A one-row textarea
            // keeps the complete authored value while matching field height.
            let mut input = TextareaState::new(window, cx)
                .rows(1)
                .soft_wrap(false)
                .submit_on_enter(true)
                .default_value(entry.original.clone());
            input.set_scrollbar_renderer(Some(Rc::new(|_, _, _| div().into_any_element())));
            input
        });
        let id = input.entity_id();
        let input_events = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            move |this, _, event, window, cx| {
                let Some(field) = this.field.as_ref() else {
                    return;
                };
                if field.input.entity_id() != id || !field.scope.in_window(window, cx) {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        let dirty = this.field_dirty(cx);
                        let field = this.field.as_mut().unwrap();
                        if this.source.is_machine()
                            || field.announced_dirty != dirty
                            || field.invalid
                        {
                            field.announced_dirty = dirty;
                            field.invalid = false;
                            cx.notify();
                        }
                    }
                    InputEvent::PressEnter { .. } => {
                        this.finish_field(false, window, cx);
                    }
                    InputEvent::Blur => {
                        this.finish_field(true, window, cx);
                    }
                    _ => {}
                }
            },
        );

        let view = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            let mods = event.keystroke.modifiers;
            if mods.platform
                || mods.control
                || mods.alt
                || !matches!(
                    (key, mods.shift),
                    ("escape", false) | ("tab", _) | ("enter", _)
                )
            {
                return;
            }
            let _ = view.update(cx, |this, cx| {
                let Some(field) = &this.field else {
                    return;
                };
                if field.input.entity_id() != id
                    || !field.scope.in_window(window, cx)
                    || !this.field_focused(window, cx)
                {
                    return;
                }
                if field.input.read(cx).is_composing() {
                    // Escape remains available to the IME. Tab and Shift+Enter
                    // must not replace marked text with indentation or a newline.
                    if key == "tab" || (key == "enter" && mods.shift) {
                        cx.stop_propagation();
                    }
                    return;
                }
                cx.stop_propagation();
                match key {
                    "escape" => {
                        this.cancel_field(cx);
                        window.focus(&this.focus, cx);
                    }
                    "tab" if mods.shift => window.focus_prev(cx),
                    "tab" => window.focus_next(cx),
                    _ => {
                        this.finish_field(false, window, cx);
                    }
                }
            });
        });
        self.field = Some(Field {
            scope,
            entry,
            input: input.clone(),
            announced_dirty: false,
            invalid: false,
            _input: input_events,
            _keys: keys,
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..input.text().len(), cx);
        });
        cx.notify();
    }

    fn browse(
        &mut self,
        scope: Scope,
        widget: String,
        current_path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if owner.read(cx).picking {
            return;
        }
        owner.update(cx, |owner, cx| {
            owner.picking = true;
            cx.notify();
        });
        let owner = owner.downgrade();
        let token = Rc::new(FilePick {
            scope,
            widget,
            project_path: self.project.read(cx).path().map(Path::to_path_buf),
        });
        self.file_pick = Some(token.clone());
        let project_folder = self.project.read(cx).directory().map(Path::to_path_buf);
        let starting_folder =
            crate::file_dialog::resolve_current_path(&current_path, project_folder.as_deref());
        let picker = crate::file_dialog::open_paths(
            crate::file_dialog::specs::BSB_FILE
                .request()
                .starting_folder(starting_folder)
                .project_folder(project_folder),
            window,
            cx,
        );
        cx.spawn(async move |surface, cx| {
            let result = picker.await.map_err(|error| error.to_string());
            let _ = owner.update(cx, |owner, cx| {
                owner.picking = false;
                cx.notify();
            });
            if token
                .scope
                .host
                .update(cx, |_, window, cx| {
                    let _ = surface.update(cx, |surface, cx| {
                        surface.finish_browse(&token, result, window, cx);
                    });
                })
                .is_err()
            {
                let _ = surface.update(cx, |surface, cx| {
                    surface.release_picker(&token, cx);
                });
            }
        })
        .detach();
    }

    fn release_picker(&mut self, token: &Rc<FilePick>, cx: &mut Context<Self>) -> bool {
        if !self
            .file_pick
            .as_ref()
            .is_some_and(|active| Rc::ptr_eq(active, token))
        {
            return false;
        }
        self.file_pick = None;
        cx.notify();
        true
    }

    fn finish_browse(
        &mut self,
        token: &Rc<FilePick>,
        result: Result<Option<Vec<PathBuf>>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.release_picker(token, cx) {
            return;
        }
        if !token.scope.in_window(window, cx)
            || !self.current(&token.scope.binding, window, cx)
            || !self.can_edit_controls(cx)
            || self.project.read(cx).path() != token.project_path.as_deref()
        {
            return;
        }
        match result {
            Ok(Some(paths)) => {
                let [path] = paths.as_slice() else {
                    return;
                };
                match stored_path(path, token.project_path.as_deref()) {
                    Ok(value) => self.submit(
                        &token.scope.binding,
                        BsbEdit::SetText {
                            widget: token.widget.clone(),
                            value,
                        },
                        window,
                        cx,
                    ),
                    Err(error) => crate::workbench::files::alert(error, window, cx),
                }
            }
            Err(error) => crate::workbench::files::alert(&error, window, cx),
            Ok(None) => {}
        }
    }

    fn can_edit_controls(&self, cx: &App) -> bool {
        self.source.is_definition() || self.project.read(cx).can_set_range(cx)
    }

    pub(super) fn render_field(&self, cx: &App) -> Option<AnyElement> {
        let field = self.field.as_ref()?;
        let rect = field.entry.rect;
        let numeric = matches!(field.entry.kind, EntryKind::Number { .. });
        let (label, background, padding, font_size, line_height) = match field.entry.kind {
            EntryKind::Property(_) => return None,
            EntryKind::Text => (
                "BlueSynthBuilder text",
                crate::style::palette::FIELD_BACKGROUND,
                7.,
                13.,
                17.,
            ),
            EntryKind::Path => (
                "BlueSynthBuilder file path",
                crate::style::palette::FIELD_BACKGROUND,
                5.,
                13.,
                17.,
            ),
            EntryKind::Number { .. } => (
                "BlueSynthBuilder value",
                crate::style::palette::BSB_NUMBER,
                3.,
                12.,
                14.,
            ),
        };
        let label = if field.invalid { INVALID_NUMBER } else { label };
        Some(
            div()
                .id("bsb-inline-field")
                .debug_selector(|| "bsb-inline-field".into())
                .absolute()
                .left(unit(rect.x))
                .top(unit(rect.y))
                .w(unit(rect.w))
                .h(unit(rect.h))
                .flex()
                .items_center()
                .overflow_hidden()
                .rounded(unit(3.))
                .bg(rgb(background))
                .border_1()
                .border_color(rgb(if field.invalid {
                    palette::WARNING
                } else {
                    palette::FOCUS
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Textarea::new(&field.input)
                        .with_size(InputSize::XSmall)
                        .aria_label(label)
                        .h(unit(line_height))
                        .w_full()
                        .px(unit(padding))
                        .py_0()
                        .text_size(unit(font_size))
                        .line_height(unit(line_height))
                        .text_color(rgb(palette::FOREGROUND))
                        .appearance(false)
                        .when(numeric, |input| {
                            input.font_family(cx.theme().mono_font_family.clone())
                        }),
                )
                .into_any_element(),
        )
    }
}
