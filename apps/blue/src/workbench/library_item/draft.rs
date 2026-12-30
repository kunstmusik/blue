//! A library draft owns only detached buffers. A hidden dirty item keeps its
//! baseline and typed values, never a GPUI input tied to an obsolete window.
mod knobs;
mod private;

// Recreating an editor gives its controls new focus handles. Never turn
// the next keystroke on a saved knob into a change to a different knob.
enum SurfaceFocus {
    Roll,
    Interface,
    Knob(String),
}

use super::{Content, Item, Origin, publish::ConflictKind};
use crate::csound::{self, completion};
use blue_data::project::{
    EditError, PianoRollEdit, ProjectOpcodeStyle, Resource, ResourceFieldKey as Key,
    ResourcePianoRoll,
};
use blue_host::libraries::{LibraryType, Node};
use gpui_kit::{
    component::{
        WindowExt,
        highlighter::LanguageRegistry,
        input::{EditorState, TextareaState},
    },
    *,
};
use knobs::Knobs;
pub(super) use private::Private;
use private::Snapshot;
use std::sync::Arc;

pub(super) struct Model {
    pub node: Option<Node>,
    pub resource: Arc<Resource>,
}

pub(super) struct Parked {
    pub content: Content,
    values: Values,
    private: Snapshot,
    knobs: Option<Knobs>,
    index: usize,
    roll: Option<ResourcePianoRoll>,
    roll_view: Option<super::roll_ui::RollView>,
    conflict: Option<ConflictKind>,
}

pub(super) type Values = Vec<(Key, String)>;

// The target is unique to one draft lifetime. A generation is never
// revisited, even when undo restores identical authored notes.
#[derive(PartialEq)]
pub(super) struct Submission {
    pub(super) fields: Values,
    roll: Option<(String, u32)>,
    knobs: Option<u32>,
    private: Snapshot,
}

pub(super) struct Draft {
    // A save changes the request and may remount the inputs. Keep the
    // viewport with the draft so a focused field stays on screen.
    pub viewport: ScrollHandle,
    // Only user BlueX7 instruments have this list. Automated values are
    // still part of the submitted baseline but have no manual edit path.
    pub automated_voice_fields: Option<Vec<Key>>,
    pub private: Option<Private>,
    pub knobs: Option<Knobs>,
    knob_mount: Option<knobs::Mount>,
    pub roll: Option<ResourcePianoRoll>,
    pub roll_view: Option<super::roll_ui::RollView>,
    pub kind: LibraryType,
    pub short: Vec<(Key, Entity<TextareaState>)>,
    pub long: Vec<(Key, Entity<EditorState>)>,
    pub index: usize,
    pub host: AnyWindowHandle,
    pub udo_style: Option<ProjectOpcodeStyle>,
    pub process_on_load: Option<bool>,
    baseline: Values,
    _subscriptions: Vec<Subscription>,
}

impl Draft {
    fn new(
        model: &Model,
        values: Values,
        snapshot: Snapshot,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Item>,
    ) -> Self {
        let mut short = Vec::new();
        let mut long = Vec::new();
        let mut subscriptions = Vec::new();
        let private = model
            .node
            .as_ref()
            .filter(|node| {
                matches!(
                    node.library_type,
                    LibraryType::Instrument | LibraryType::Effect
                )
            })
            .and_then(|_| model.resource.bsb_opcodes())
            .map(|opcodes| Private::new(opcodes, snapshot, &mut subscriptions, window, cx));
        let baseline = model
            .resource
            .editor_fields()
            .into_iter()
            .map(|f| (f.key, f.value))
            .collect::<Values>();
        let automated_voice_fields = model.resource.blue_x7().map(|voice| {
            [
                ("common.algorithm", Key::BlueX7Algorithm),
                ("common.transpose", Key::BlueX7Transpose),
                ("common.feedback", Key::BlueX7Feedback),
            ]
            .into_iter()
            .filter_map(|(path, key)| {
                voice
                    .controls
                    .iter()
                    .find(|control| control.key == path)
                    .is_none_or(|control| control.automated)
                    .then_some(key)
            })
            .collect()
        });
        let mut udo_style = None;
        let mut process_on_load = None;
        let object_type = model.resource.preview().object_type;
        let syntax = values
            .iter()
            .chain(&baseline)
            .find(|(key, _)| *key == Key::ExternalSyntax)
            .map(|(_, syntax)| syntax.as_str());
        let source_language = crate::script_highlighting::library(&object_type, syntax);
        for (key, original) in &baseline {
            let text = values
                .iter()
                .find(|(k, _)| k == key)
                .map_or(original, |(_, v)| v)
                .clone();
            if *key == Key::UdoStyle {
                udo_style = ProjectOpcodeStyle::try_from(text).ok();
            } else if *key == Key::ProcessOnLoad {
                process_on_load = text.parse().ok();
            } else if key.is_multiline() {
                let item = cx.weak_entity();
                let recursive = *key == Key::Code
                    && (private.is_some()
                        || model
                            .node
                            .as_ref()
                            .is_some_and(|node| node.library_type == LibraryType::Udo));
                let editor = cx.new(|cx| {
                    let mut editor = EditorState::new(window, cx)
                        .line_number(true)
                        .soft_wrap(*key == Key::Comments)
                        .default_value(text);
                    let language = match key {
                        Key::Code => source_language,
                        Key::Comments => None,
                        _ => Some(csound::LANGUAGE),
                    };
                    if let Some(language) = language
                        && LanguageRegistry::singleton().language(language).is_some()
                    {
                        editor = editor.language(language);
                    }
                    if recursive {
                        let source = cx.entity_id();
                        completion::install(&mut editor, cx.weak_entity(), move |window, cx| {
                            item.upgrade()?
                                .read(cx)
                                .udo_completion_scope(source, window, cx)
                                .map(completion::Scope::definitions_only)
                        });
                    }
                    editor
                });
                subscriptions.push(cx.observe(&editor, |_, _, cx| cx.notify()));
                long.push((*key, editor));
            } else {
                let input = cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .rows(1)
                        .soft_wrap(false)
                        .default_value(text)
                });
                subscriptions.push(cx.observe(&input, |_, _, cx| cx.notify()));
                short.push((*key, input));
            }
        }
        // External syntax is editable independently of the source. Keep the
        // existing code buffer, its selections and local undo across changes.
        if let Some((_, syntax)) = short.iter().find(|(key, _)| *key == Key::ExternalSyntax)
            && let Some((_, editor)) = long.iter().find(|(key, _)| *key == Key::Code)
        {
            let editor = editor.clone();
            subscriptions.push(cx.observe(syntax, move |_, syntax, cx| {
                // Match EditorState::new's unnamed language, including its editing defaults.
                let language = crate::script_highlighting::external(&syntax.read(cx).value())
                    .unwrap_or_default();
                if editor.read(cx).language_name().as_ref() != language {
                    editor.update(cx, |state, cx| state.set_highlighter(language, cx));
                }
            }));
        }
        Self {
            viewport: ScrollHandle::new(),
            automated_voice_fields,
            private,
            knobs: None,
            knob_mount: None,
            roll: None,
            roll_view: None,
            kind: model
                .node
                .as_ref()
                .map_or(LibraryType::SoundObject, |n| n.library_type),
            index: index.min(long.len()),
            host: window.window_handle(),
            udo_style,
            process_on_load,
            short,
            long,
            baseline,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn voice_focus(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<(Key, std::ops::Range<usize>)> {
        self.short
            .iter()
            .find(|(_, input)| input.focus_handle(cx).is_focused(window))
            .map(|(key, input)| (*key, input.read(cx).selected_range()))
            .or_else(|| {
                let editor = self.visible_text()?;
                editor
                    .focus_handle(cx)
                    .is_focused(window)
                    .then(|| (Key::Comments, editor.read(cx).selected_range()))
            })
    }

    pub(super) fn restore_voice_focus(
        &self,
        key: Key,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((_, input)) = self.short.iter().find(|(field, _)| *field == key) {
            input.update(cx, |state, cx| state.set_selected_range(range, cx));
            window.focus(&input.focus_handle(cx), cx);
        } else if key == Key::Comments
            && let Some(editor) = self.visible_text()
        {
            editor.update(cx, |state, cx| state.set_selected_range(range, cx));
            window.focus(&editor.focus_handle(cx), cx);
        }
    }

    pub(super) fn structured(&self) -> bool {
        self.roll.is_some()
            || self.private.is_some()
            || self.knobs.is_some()
            || self.automated_voice_fields.is_some()
    }

    /// A same-item save preserves the tab and private declaration order.
    /// A remote reload can change both and must not reuse this selection.
    pub(super) fn visible_text(&self) -> Option<&Entity<EditorState>> {
        let index = self.source_index()?;
        if index == self.long.len() {
            self.private.as_ref()?.editor()
        } else {
            self.long.get(index).map(|(_, editor)| editor)
        }
    }

    pub(super) fn source_index(&self) -> Option<usize> {
        self.index
            .checked_sub(usize::from(self.roll.is_some() || self.knobs.is_some()))
    }

    fn last_tab(&self) -> usize {
        self.long.len()
            + usize::from(self.private.is_some())
            + usize::from(self.roll.is_some() || self.knobs.is_some())
    }

    pub(super) fn generation(&self) -> Option<u32> {
        self.roll
            .as_ref()
            .map(ResourcePianoRoll::generation)
            .or_else(|| {
                self.knobs
                    .as_ref()
                    .filter(|_| self.index == 0)
                    .map(Knobs::generation)
            })
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.composition_focus(cx).is_some()
    }

    fn composition_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.short
            .iter()
            .find(|(_, input)| input.read(cx).is_composing())
            .map(|(_, input)| input.focus_handle(cx))
            .or_else(|| {
                self.long
                    .iter()
                    .find(|(_, input)| input.read(cx).is_composing())
                    .map(|(_, input)| input.focus_handle(cx))
            })
            .or_else(|| self.private.as_ref()?.composition_focus(cx))
    }

    fn private_snapshot(&self, cx: &App) -> Snapshot {
        self.private
            .as_ref()
            .map(|p| p.snapshot(cx))
            .unwrap_or_default()
    }

    pub(super) fn private_edits(
        &self,
        submitted: &Submission,
    ) -> Vec<blue_data::project::ResourceOpcodeEdit> {
        self.private
            .as_ref()
            .map(|p| p.edits(&submitted.private))
            .unwrap_or_default()
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.composing(cx)
            || self.private.as_ref().is_some_and(|p| p.dirty(cx))
            || self.knobs.as_ref().is_some_and(Knobs::dirty)
            || self.roll.as_ref().is_some_and(ResourcePianoRoll::dirty)
            || self.baseline.iter().any(|(key, v)| {
                if *key == Key::SoundRepeat && !self.repeat_active(cx) {
                    return false;
                }
                if *key == Key::UdoStyle {
                    return self.udo_style.map(style_value) != Some(v.as_str());
                }
                if *key == Key::ProcessOnLoad {
                    return self.process_on_load.map(bool_text) != Some(v.as_str());
                }
                self.short
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, e)| e.read(cx).text())
                    .or_else(|| {
                        self.long
                            .iter()
                            .find(|(k, _)| k == key)
                            .map(|(_, e)| e.read(cx).text())
                    })
                    .is_some_and(|text| text != v.as_str())
            })
    }

    fn repeat_active(&self, cx: &App) -> bool {
        matches!(
            self.short_value(Key::SoundBehavior, cx).as_deref(),
            Some("Repeat" | "Repeat (Classic)")
        )
    }

    pub(super) fn values(&self, cx: &App) -> Values {
        let repeat = self.repeat_active(cx);
        self.short
            .iter()
            .filter(|(key, _)| repeat || *key != Key::SoundRepeat)
            .map(|(k, e)| (*k, e.read(cx).value().to_string()))
            .chain(
                self.long
                    .iter()
                    .map(|(k, e)| (*k, e.read(cx).value().to_string())),
            )
            .chain(
                self.udo_style
                    .map(|style| (Key::UdoStyle, style_value(style).into())),
            )
            .chain(
                self.process_on_load
                    .map(|checked| (Key::ProcessOnLoad, bool_text(checked).into())),
            )
            .collect()
    }

    pub(super) fn submission(&self, cx: &App) -> Submission {
        Submission {
            fields: self.values(cx),
            private: self.private_snapshot(cx),
            knobs: self.knobs.as_ref().map(Knobs::generation),
            roll: self
                .roll
                .as_ref()
                .map(|roll| (roll.target().to_owned(), roll.generation())),
        }
    }

    pub(super) fn short_value(&self, key: Key, cx: &App) -> Option<String> {
        let (_, field) = self.short.iter().find(|(field_key, _)| *field_key == key)?;
        Some(field.read(cx).value().to_string())
    }
}

fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

pub(super) fn style_value(style: ProjectOpcodeStyle) -> &'static str {
    match style {
        ProjectOpcodeStyle::Classic => "CLASSIC",
        ProjectOpcodeStyle::Modern => "MODERN",
    }
}

impl Content {
    pub(super) fn user_id(&self) -> Option<&str> {
        if let Origin::User { id, .. } = &self.origin {
            Some(id)
        } else {
            None
        }
    }
}

impl Item {
    pub(super) fn choose_algorithm(
        &mut self,
        request: u64,
        algorithm: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = &self.draft else { return };
        let key = Key::BlueX7Algorithm;
        if self.request != request
            || self.busy
            || draft.host != window.window_handle()
            || window.has_active_prompt()
            || window.has_active_dialog(cx)
            || !self.active_item_editor(cx)
            || draft.composing(cx)
            || draft
                .automated_voice_fields
                .as_ref()
                .is_none_or(|fields| fields.contains(&key))
            || !(1..=32).contains(&algorithm)
        {
            return;
        }
        if let Some((_, input)) = draft.short.iter().find(|(field, _)| *field == key) {
            input.update(cx, |state, cx| {
                state.set_value(algorithm.to_string(), window, cx)
            });
            // The chooser has no visible input of its own. Do not leave
            // Save or Undo routed to the tree that previewed this voice.
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    pub(super) fn convert_udo_style(
        &mut self,
        request: u64,
        style: ProjectOpcodeStyle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = &self.draft else { return };
        let Some(model) = self
            .content
            .as_ref()
            .and_then(|content| content.model.as_ref())
        else {
            return;
        };
        if self.request != request
            || self.busy
            || draft.host != window.window_handle()
            || !self.active_item_editor(cx)
            || draft.composing(cx)
            || draft.udo_style.is_none_or(|current| current == style)
        {
            return;
        }
        match model
            .resource
            .converted_udo_fields(&draft.values(cx), style)
        {
            Ok(fields) => {
                let values = fields
                    .into_iter()
                    .map(|field| (field.key, field.value))
                    .collect();
                self.draft = Some(Draft::new(
                    model,
                    values,
                    Snapshot::default(),
                    draft.index,
                    window,
                    cx,
                ));
                self.invalidate();
                self.notice = None;
            }
            Err(error) => self.notice = Some(error),
        }
        cx.notify();
    }

    pub(super) fn udo_completion_scope(
        &self,
        source: EntityId,
        window: &Window,
        cx: &App,
    ) -> Option<Vec<completion::Definition>> {
        let draft = self.draft.as_ref()?;
        if self.busy || draft.host != window.window_handle() || !self.active_item_editor(cx) {
            return None;
        }
        if let Some(private) = &draft.private
            && draft.source_index() == Some(draft.long.len())
        {
            return (!private.comments && private.editor()?.entity_id() == source)
                .then(|| private.scope(draft.kind));
        }
        let (key, editor) = draft.long.get(draft.source_index()?)?;
        if *key != Key::Code || editor.entity_id() != source {
            return None;
        }
        if let Some(private) = &draft.private {
            return Some(private.scope(draft.kind));
        }
        // The active library draft supplies its own signature for recursion.
        // It never borrows the open project's opcode list.
        Some(
            completion::Definition::new(
                &draft.short_value(Key::Name, cx)?,
                style_value(draft.udo_style?),
                &draft.short_value(Key::UdoInputs, cx)?,
                &draft.short_value(Key::UdoOutputs, cx)?,
                completion::Source::Code,
            )
            .into_iter()
            .collect(),
        )
    }

    pub(super) fn active_item_editor(&self, cx: &App) -> bool {
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let owner = owner.read(cx);
        owner.library_panels().is_some_and(|panels| {
            owner.active_panel(panels.item_id, cx)
                && self
                    .draft
                    .as_ref()
                    .is_some_and(|draft| owner.panel_window(panels.item_id, cx) == draft.host)
        })
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        // A late edit can restore the old baseline after a different value
        // was submitted. Only explicit resolution makes that revision safe.
        self.conflict_kind() == Some(ConflictKind::ChangedDuringSave)
            || self.draft.as_ref().is_some_and(|d| d.dirty(cx))
    }

    pub(in crate::workbench) fn holds(&self, id: &str, cx: &App) -> bool {
        (self.content.as_ref().and_then(Content::user_id) == Some(id)
            && (self.busy || self.dirty(cx)))
            || self.parked.iter().any(|p| p.content.user_id() == Some(id))
    }

    pub(super) fn edit_roll(
        &mut self,
        request: u64,
        target: &str,
        generation: u32,
        edit: PianoRollEdit,
        cx: &mut Context<Self>,
    ) -> bool {
        self.update_roll_draft(request, |roll| roll.apply(target, generation, edit), cx)
    }

    pub(super) fn replay_roll(
        &mut self,
        request: u64,
        target: &str,
        generation: u32,
        redo: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        self.update_roll_draft(
            request,
            |roll| {
                if redo {
                    roll.redo(target, generation)
                } else {
                    roll.undo(target, generation)
                }
            },
            cx,
        )
    }

    fn update_roll_draft(
        &mut self,
        request: u64,
        change: impl FnOnce(&mut ResourcePianoRoll) -> Result<bool, EditError>,
        cx: &mut Context<Self>,
    ) -> bool {
        if request != self.request || self.busy {
            return false;
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        if draft.index != 0 || draft.composing(cx) {
            return false;
        }
        let Some(roll) = draft.roll.as_mut() else {
            return false;
        };
        match change(roll) {
            Ok(true) => {
                cx.notify();
                true
            }
            Ok(false) => false,
            Err(error) => {
                self.notice = Some(error.to_string());
                cx.notify();
                false
            }
        }
    }

    fn can_park(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let draft = self.draft.as_ref();
        let composition = draft.and_then(|d| d.composition_focus(cx));
        let (message, focus) = if self.busy || composition.is_some() {
            (
                "Finish the current library edit before switching items.".into(),
                composition,
            )
        } else if let Some(draft) = draft
            && let Some(roll) = &draft.roll
            && draft.dirty(cx)
        {
            let values = draft.values(cx);
            let Err(error) = roll.edited_xml(&values) else {
                return true;
            };
            // Only on rejection, isolate a bad changed field with the
            // same validator. Domain errors need not name the field.
            let focus = draft
                .short
                .iter()
                .find(|(key, _)| {
                    values.iter().any(|edit| {
                        edit.0 == *key
                            && !draft.baseline.contains(edit)
                            && roll.edited_xml(std::slice::from_ref(edit)).is_err()
                    })
                })
                .map(|(_, input)| input.focus_handle(cx));
            (error, focus)
        } else {
            return true;
        };
        if let Some(focus) = focus
            && draft.is_some_and(|draft| draft.host == window.window_handle())
            && !window.has_active_dialog(cx)
        {
            window.activate_window();
            window.focus(&focus, cx);
        }
        self.notice = Some(message);
        cx.notify();
        false
    }

    fn park(&mut self, cx: &mut Context<Self>) {
        self.cancel_roll_ui(cx);
        if let Some(draft) = &mut self.draft {
            draft.retire_knobs(cx);
        }
        let conflict = self.conflict_kind();
        if self.dirty(cx)
            && let Some(draft) = self.draft.take()
            && let Some(content) = self.content.take()
        {
            self.parked.push(Parked {
                content,
                values: draft.values(cx),
                private: draft.private_snapshot(cx),
                knobs: draft.knobs,
                index: draft.index,
                roll: draft.roll,
                roll_view: draft.roll_view,
                conflict,
            });
        }
    }

    fn remembered_focus(&self, window: &Window, cx: &App) -> Option<SurfaceFocus> {
        if !self.surface_focus(window, cx)?.is_focused(window) {
            return None;
        }
        if let Some(editor) = self.knob_editor() {
            Some(
                editor
                    .read(cx)
                    .focused_widget(window)
                    .map_or(SurfaceFocus::Interface, |id| {
                        SurfaceFocus::Knob(id.to_owned())
                    }),
            )
        } else {
            self.roll_editor().map(|_| SurfaceFocus::Roll)
        }
    }

    fn restore_focus(&self, previous: Option<SurfaceFocus>, window: &mut Window, cx: &mut App) {
        let Some(previous) = previous else { return };
        let Some(draft) = &self.draft else { return };
        if draft.host != window.window_handle() || draft.index != 0 {
            return;
        }
        let focus = match previous {
            SurfaceFocus::Roll => self.roll_focus(window, cx),
            SurfaceFocus::Knob(id) if draft.knobs.is_some() => self
                .knob_editor()
                .and_then(|e| e.read(cx).widget_focus(&id))
                .or_else(|| Some(self.focus.clone())),
            SurfaceFocus::Interface if draft.knobs.is_some() => Some(self.focus.clone()),
            _ => None,
        };
        if let Some(focus) = focus {
            window.focus(&focus, cx);
        }
    }

    pub(super) fn surface_focus(&self, window: &Window, cx: &App) -> Option<FocusHandle> {
        self.roll_focus(window, cx).or_else(|| {
            let draft = self.draft.as_ref()?;
            if draft.host != window.window_handle() {
                return None;
            }
            if draft.automated_voice_fields.is_some() {
                return Some(self.focus.clone());
            }
            (draft.index == 0 && draft.knobs.is_some()).then(|| {
                self.knob_focus(window, cx)
                    .unwrap_or_else(|| self.focus.clone())
            })
        })
    }

    pub(super) fn switch(
        &mut self,
        content: Content,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_park(window, cx) {
            return false;
        }
        self.park(cx);
        self.notice = None;
        if let Some(at) = self
            .parked
            .iter()
            .position(|p| p.content.origin.same_target(&content.origin))
        {
            let mut previous = self.parked.remove(at);
            if previous.content.origin != content.origin {
                if previous.content.same_definition(&content) {
                    previous.content = content;
                } else {
                    self.notice =
                        Some("The saved item changed. Your earlier draft is still open.".into());
                }
            }
            self.restore(previous, window, cx);
        } else {
            self.mount(content, Vec::new(), 0, window, cx);
        }
        true
    }

    // A user request must move the visible selection and keyboard history
    // owner together. Save All also rotates drafts, without moving focus.
    pub(super) fn show_next_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.next_draft(window, cx) {
            return;
        }
        if let Some(Origin::Project { id, .. }) =
            self.content.as_ref().map(|content| &content.origin)
            && let Some(owner) = self.owner.upgrade()
            && let Some(panels) = owner.read(cx).library_panels()
        {
            let tree = panels.project.clone();
            tree.update(cx, |tree, cx| tree.select_definition(id, cx));
        } else if let Some(Origin::User { id, .. }) =
            self.content.as_ref().map(|content| &content.origin)
        {
            self.user
                .update(cx, |tree, cx| tree.restore_preview_selection(Some(id), cx));
        }
        if let Some(focus) = self.surface_focus(window, cx) {
            window.focus(&focus, cx);
        }
    }

    pub(super) fn next_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.parked.is_empty() || !self.can_park(window, cx) {
            return false;
        }
        let old = self.parked.remove(0);
        self.park(cx);
        self.notice = None;
        self.restore(old, window, cx);
        // A neighboring definition may have been published while this one
        // was parked. Only advance the origin for the same XML and clock.
        self.follow_definition(&self.project.clone(), window, cx);
        true
    }

    pub(super) fn select_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(d) = &mut self.draft
            && !self.busy
            && d.host == window.window_handle()
            && !d.composing(cx)
            && index <= d.last_tab()
            && index != d.index
        {
            self.score_test.cancel();
            d.index = index;
            if d.knobs.is_some() || d.private.is_some() {
                let focus = if d.source_index() == Some(d.long.len()) {
                    d.private
                        .as_ref()
                        .and_then(Private::editor)
                        .map(|e| e.focus_handle(cx))
                } else {
                    d.source_index()
                        .and_then(|i| d.long.get(i))
                        .map(|(_, e)| e.focus_handle(cx))
                };
                self.invalidate();
                self.sync_knobs(window, cx);
                let focus = focus.or_else(|| self.surface_focus(window, cx));
                window.focus(&focus.unwrap_or_else(|| self.focus.clone()), cx);
            } else if d.roll.is_some() {
                self.invalidate();
                self.sync_roll_ui(window, cx);
                if let Some(focus) = self.surface_focus(window, cx) {
                    window.focus(&focus, cx);
                }
            }
            cx.notify();
        }
    }

    pub(super) fn mount(
        &mut self,
        content: Content,
        values: Values,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let roll = content.model.as_ref().and_then(|model| {
            // A Libraries entity owns one store for its lifetime. Never
            // derive item identity from a display name or project key.
            let owner = cx.entity_id().as_u64();
            let request = self.request;
            let target = match (&content.origin, &model.node) {
                (Origin::Project { .. }, None) => format!("definition:{owner}:{request}"),
                (Origin::User { id, revision }, Some(node))
                    if node.library_type == LibraryType::SoundObject
                        && node.id == *id
                        && node.revision == *revision =>
                {
                    let store = self.user.entity_id().as_u64();
                    format!("user:{store}:{owner}:{request}:{revision}:{id}")
                }
                _ => return None,
            };
            model.resource.piano_roll_draft(target).ok()
        });
        let knobs = if let (Origin::User { id, revision }, Some(model)) =
            (&content.origin, &content.model)
            && let Some(node) = &model.node
            && matches!(
                node.library_type,
                LibraryType::Instrument | LibraryType::Effect
            )
            && node.id == *id
            && node.revision == *revision
        {
            match model.resource.bsb_interface() {
                // Keep Code first for effects without an authored interface.
                Ok(interface) => interface
                    .filter(|i| node.library_type != LibraryType::Effect || !i.widgets.is_empty())
                    .map(Knobs::new),
                Err(error) => {
                    self.notice = Some(format!("Interface unavailable. {error}"));
                    None
                }
            }
        } else {
            None
        };
        self.restore(
            Parked {
                knobs,
                content,
                values,
                index,
                roll,
                private: Snapshot::default(),
                roll_view: None,
                conflict: None,
            },
            window,
            cx,
        );
    }

    fn restore(&mut self, parked: Parked, window: &mut Window, cx: &mut Context<Self>) {
        let Parked {
            content,
            values,
            index,
            roll,
            roll_view,
            knobs,
            private,
            conflict,
        } = parked;
        let focused = self.remembered_focus(window, cx);
        self.cancel_roll_ui(cx);
        self.draft = content.model.as_ref().map(|m| {
            let mut draft = Draft::new(m, values, private, index, window, cx);
            draft.knobs = knobs;
            draft.roll = roll;
            draft.index = index.min(draft.last_tab());
            draft.roll_view = roll_view;
            draft
        });
        self.display(content, window, cx);
        self.sync_knobs(window, cx);
        self.restore_focus(focused, window, cx);
        if let Some(kind) = conflict {
            self.note_library_conflict(kind, window, cx, false);
        }
    }

    pub(super) fn remount(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.draft
            && draft.host != window.window_handle()
        {
            self.rebind_fields(draft.values(cx), window, cx);
        }
    }

    // Rebuild frame-local inputs while preserving local note history and
    // selection. Pass no overrides for equivalent scalar spellings on Save.
    pub(super) fn rebind_fields(
        &mut self,
        values: Values,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = self
            .roll_editor()
            .and_then(|editor| editor.read(cx).resource_view());
        let conflict = self.conflict_kind();
        // Capture before taking the draft. Both the Piano Roll and the
        // Interface own their focus handles through the mounted document.
        let focused = self.remembered_focus(window, cx);
        if let Some(mut draft) = self.draft.take()
            && let Some(content) = self.content.take()
        {
            draft.retire_knobs(cx);
            let state = Parked {
                content,
                values,
                private: draft.private_snapshot(cx),
                knobs: draft.knobs,
                index: draft.index,
                roll: draft.roll,
                roll_view: view.or(draft.roll_view),
                conflict,
            };
            self.restore(state, window, cx);
            self.restore_focus(focused, window, cx);
        }
    }

    pub(super) fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.draft.as_ref().is_none_or(|d| d.composing(cx)) {
            return;
        }
        if self.user.read(cx).source().is_some()
            || self
                .content
                .as_ref()
                .is_some_and(|c| matches!(c.origin, Origin::Project { .. }))
        {
            self.publish(true, window, cx);
            return;
        }
        if let Some(content) = self.content.take() {
            let index = self.draft.as_ref().map_or(0, |d| d.index);
            self.notice = None;
            self.mount(content, Vec::new(), index, window, cx);
        }
    }
}
