//! Machine drafts stay with the inspected placement and its private controls.
#[cfg(test)]
mod apply_tests;
mod automation;
mod opcodes;
mod view;

use super::*;
use crate::project::MachineBinding;
use crate::workbench::bsb::{BsbSurface, MachineMount};
use blue_data::project::{
    MachineAudioSource, MachineEdit, MachineLanguage, MachineOutput, MachineScoreMode,
    MachineTextChange, MachineTextField,
};
use gpui_kit::component::input::InputState;

#[derive(Clone)]
pub(in crate::workbench) struct Scope {
    pub(in crate::workbench) binding: Rc<MachineBinding>,
    host: AnyWindowHandle,
    root: EntityId,
    prompt: Option<u64>,
    presentation: u64,
}

pub(in crate::workbench) enum Action {
    Apply,
    SwitchTab(Tab),
    SelectOpcode(crate::workbench::opcodes::OpcodeRows),
    /// Send the committed Machine, with any open draft, to the running pass.
    ApplyAudio(Box<AudioPress>),
    Commit(MachineEdit),
    OpcodeList {
        edit: blue_data::project::ProjectOpcodeEdit,
        select: Option<usize>,
        cut: Option<blue_data::project::OpcodeDefinition>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::workbench) enum Tab {
    Interface,
    Score,
    Instrument,
    Automation,
    Udo,
    Comments,
}

impl Tab {
    fn visible(self, output: MachineOutput) -> bool {
        match self {
            Self::Interface | Self::Comments => true,
            Self::Score => output != MachineOutput::Audio,
            Self::Instrument | Self::Automation | Self::Udo => output != MachineOutput::Score,
        }
    }
}

const TEXT_FIELDS: [MachineTextField; 8] = [
    MachineTextField::Code,
    MachineTextField::NoteText,
    MachineTextField::CommandLine,
    MachineTextField::InstrumentText,
    MachineTextField::AlwaysOn,
    MachineTextField::GlobalOrc,
    MachineTextField::GlobalSco,
    MachineTextField::Comment,
];

struct CodeField {
    key: MachineTextField,
    input: Entity<EditorState>,
    clean: String,
    _observe: Subscription,
    _change: Subscription,
}

impl CodeField {
    fn changed(&self, cx: &App) -> bool {
        let input = self.input.read(cx);
        input.is_composing() || input.text() != self.clean.as_str()
    }
}

/// The actual draft to be settled, including non-audio fields. A release
/// must never settle another edit just because the button kept its ID.
pub(in crate::workbench) struct AudioPress {
    pass: Arc<AtomicBool>,
    inputs: Vec<EntityId>,
    draft: Result<Option<SoundObjectPatch>, String>,
}

fn can_apply(status: &crate::engine::MachineApplyStatus) -> bool {
    use crate::engine::MachineApplyStatus as Status;
    matches!(status, Status::Pending | Status::Failed(_))
}

pub(super) struct State {
    press: Option<(Option<KeyboardButton>, Scope, Box<AudioPress>)>,
    binding: Rc<MachineBinding>,
    tab: Tab,
    code: Vec<CodeField>,
    audio_source: Option<MachineAudioSource>,
    audio_text: Vec<MachineTextChange>,
    instrument_field: MachineTextField,
    automation: Option<automation::Draft>,
    opcodes: Option<opcodes::Mount>,
    /// The audio message the user closed. Another one is shown again.
    dismissed_audio: Option<String>,
}

impl State {
    fn field(&self, key: MachineTextField) -> &CodeField {
        self.code
            .iter()
            .find(|field| field.key == key)
            .expect("Machine field")
    }

    fn changed(&self, cx: &App) -> bool {
        self.code.iter().any(|field| field.changed(cx))
            || self
                .automation
                .as_ref()
                .is_some_and(|draft| draft.changed(cx))
            || self
                .opcodes
                .as_ref()
                .is_some_and(|mount| mount.panel.read(cx).dirty(cx))
    }

    fn edit(&self, cx: &App) -> Result<MachineEdit, String> {
        let mut changes = Vec::new();
        for field in self.code.iter().filter(|field| field.changed(cx)) {
            let input = field.input.read(cx);
            if input.is_composing() {
                return Err("Finish composing the Machine text first.".into());
            }
            changes.push(MachineTextChange {
                field: field.key,
                value: input.text().to_string(),
            });
        }
        if !changes.is_empty() {
            return Ok(MachineEdit::SetTexts { changes });
        }
        if let Some(mount) = &self.opcodes
            && let Some(patch) = mount.panel.read(cx).prepare_draft(cx)?
        {
            return Ok(MachineEdit::Opcode { edit: patch.edit });
        }
        self.automation
            .as_ref()
            .filter(|draft| draft.changed(cx))
            .ok_or("No Machine edit is pending.")?
            .edit(cx)
    }
}

impl SoundObjectEditor {
    pub(in crate::workbench) fn machine_dirty(&self, cx: &App) -> bool {
        self.machine.as_ref().is_some_and(|state| state.changed(cx))
            || self.machine_surface.read(cx).pending_field(cx)
    }

    /// `None` without a Machine that sounds instruments.
    pub(super) fn machine_apply_status(
        &self,
        cx: &App,
    ) -> Option<crate::engine::MachineApplyStatus> {
        use crate::engine::MachineApplyStatus as Status;
        let state = self.machine.as_ref()?;
        let binding = &state.binding;
        if binding.sound.output == MachineOutput::Score {
            return None;
        }
        let project = self.project.read(cx);
        let document = project.history()?.document();
        if project
            .inspected_machine()
            .is_none_or(|current| !Rc::ptr_eq(&current, binding))
            || document.document_id() != binding.document
            || document.revision() != binding.revision
        {
            return Some(Status::Unavailable);
        }
        // Private UDO drafts include comments and IME preedit. Compare
        // rendered opcode definitions only once the editor commits them.
        if state
            .opcodes
            .as_ref()
            .is_some_and(|m| m.panel.read(cx).dirty(cx))
        {
            return Some(Status::Unavailable);
        }
        let source = state.audio_source.as_ref()?;
        Some(
            self.player
                .read(cx)
                .machine_source_status(document, &binding.target, source),
        )
    }

    // Cache the pure comparison on field changes. A playback tick, cursor
    // motion or IME preedit must not prepare an instrument.
    fn observe_machine_audio_text(&mut self, key: MachineTextField, id: EntityId, cx: &App) {
        use MachineTextField::*;
        if !matches!(key, InstrumentText | AlwaysOn | GlobalOrc | GlobalSco) {
            return;
        }
        let Some(state) = self.machine.as_mut() else {
            return;
        };
        let field = state.field(key);
        if field.input.entity_id() != id || state.binding.sound.output == MachineOutput::Score {
            return;
        }
        let previous = state
            .audio_text
            .iter()
            .find(|change| change.field == key)
            .map_or(field.clean.as_str(), |change| change.value.as_str());
        let input = field.input.read(cx);
        if input.is_composing() || input.text() == previous {
            return;
        }
        let value = (input.text() != field.clean.as_str()).then(|| input.text().to_string());
        state.audio_text.retain(|change| change.field != key);
        if let Some(value) = value {
            state
                .audio_text
                .push(MachineTextChange { field: key, value });
        }
        state.audio_source = self
            .project
            .read(cx)
            .document()
            .and_then(|doc| doc.machine_audio_source(&state.binding.target, &state.audio_text));
    }

    pub(in crate::workbench) fn machine_surface(&self) -> &Entity<BsbSurface> {
        &self.machine_surface
    }

    pub(super) fn sync_machine_mount(&self, cx: &mut Context<Self>) {
        let mount = self.machine.as_ref().map(|state| MachineMount {
            binding: state.binding.clone(),
            epoch: self.presentation,
            active: self.visible && state.tab == Tab::Interface && !self.inspector_pending,
        });
        self.machine_surface
            .update(cx, |surface, cx| surface.set_machine_mount(mount, cx));
    }

    pub(in crate::workbench) fn machine_bsb_scope(
        &self,
        binding: &Rc<MachineBinding>,
        epoch: u64,
        window: &Window,
        cx: &App,
    ) -> Option<Scope> {
        let state = self.machine.as_ref()?;
        if self.presentation != epoch
            || !Rc::ptr_eq(&state.binding, binding)
            || state.tab != Tab::Interface
            || state.changed(cx)
        {
            return None;
        }
        track_scope(self, window, cx)
    }

    pub(in crate::workbench) fn machine_bsb_apply_scope(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<Scope> {
        let state = self.machine.as_ref()?;
        self.machine_bsb_scope(&state.binding, self.presentation, window, cx)
    }

    pub(super) fn automation_field_focused(&self, window: &Window, cx: &App) -> bool {
        self.machine
            .as_ref()
            .and_then(|state| state.automation.as_ref())
            .is_some_and(|draft| draft.focused(window, cx))
    }

    pub(super) fn sync_machine(
        &mut self,
        editable_changed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(state) = &self.machine else {
            return false;
        };
        let next = self.project.read(cx).inspected_machine();
        if next
            .as_ref()
            .is_some_and(|next| Rc::ptr_eq(next, &state.binding))
            && self.inputs_host == window.window_handle()
        {
            if editable_changed {
                self.cancel_machine_automation_drag();
                self.presentation += 1;
                self.sync_machine_mount(cx);
                cx.notify();
            }
        } else {
            self.cancel_machine_automation_drag();
            if self.machine_dirty(cx) {
                // A competing edit never silently retargets or destroys the draft.
                cx.notify();
            } else {
                self.reset(window, cx, None);
            }
        }
        true
    }

    pub(super) fn reset_machine(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let previous = self.machine.take();
        let Some(binding) = self.project.read(cx).inspected_machine() else {
            return false;
        };
        let previous = previous.filter(|last| {
            last.binding.document == binding.document && last.binding.target == binding.target
        });
        let tab = previous.as_ref().map_or(Tab::Interface, |last| last.tab);
        let tab = if tab.visible(binding.sound.output) {
            tab
        } else {
            Tab::Interface
        };
        let instrument_field = previous
            .as_ref()
            .map_or(MachineTextField::InstrumentText, |last| {
                last.instrument_field
            });
        let automated = previous.as_ref().and_then(|last| {
            last.automation
                .as_ref()
                .map(|draft| draft.parameter.id.as_str())
        });
        let automation = binding
            .sound
            .parameters
            .iter()
            .find(|parameter| automated == Some(parameter.id.as_str()))
            .map(|parameter| automation::Draft::new(parameter, window, cx))
            .or_else(|| {
                binding
                    .sound
                    .parameters
                    .first()
                    .map(|parameter| automation::Draft::new(parameter, window, cx))
            });
        let code = TEXT_FIELDS
            .into_iter()
            .map(|key| {
                use MachineTextField::*;
                let sound = &binding.sound;
                let (text, csound) = match key {
                    Code => (&sound.code, false),
                    NoteText => (&sound.note_text, true),
                    CommandLine => (&sound.command_line, false),
                    InstrumentText => (&sound.instrument_text, true),
                    AlwaysOn => (&sound.always_on, true),
                    GlobalOrc => (&sound.global_orc, true),
                    GlobalSco => (&sound.global_sco, true),
                    Comment => (&sound.comment, false),
                };
                let input = cx.new(|cx| {
                    let editor = EditorState::new(window, cx)
                        .line_number(key != Comment)
                        .soft_wrap(key == Comment)
                        .default_value(text.clone());
                    if csound {
                        editor.language(crate::csound::LANGUAGE)
                    } else if key == Code && sound.score_mode == MachineScoreMode::Script {
                        match sound.language {
                            MachineLanguage::Python => editor.language("python"),
                            MachineLanguage::JavaScript => editor.language("javascript"),
                            MachineLanguage::Clojure | MachineLanguage::External => editor,
                        }
                    } else {
                        editor
                    }
                });
                let clean = input.read(cx).text().to_string();
                let id = input.entity_id();
                let change = crate::workbench::listeners::listen(
                    cx,
                    &input,
                    window,
                    move |editor, _, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::Change | InputEvent::Focus)
                            && editor
                                .machine
                                .as_ref()
                                .is_some_and(|state| state.field(key).input.entity_id() == id)
                        {
                            if matches!(event, InputEvent::Change) {
                                editor.cancel_object_test(cx);
                            } else if !editor.has_draft(cx) {
                                return;
                            }
                            editor.schedule_edit(window, cx);
                        }
                    },
                );
                let observe = cx.observe(&input, move |editor, input, cx| {
                    editor.observe_machine_audio_text(key, id, cx);
                    if input.read(cx).is_composing() {
                        editor.cancel_object_test(cx);
                    }
                    cx.notify();
                });
                CodeField {
                    key,
                    input,
                    clean,
                    _observe: observe,
                    _change: change,
                }
            })
            .collect();
        let dismissed_audio = previous
            .as_ref()
            .and_then(|last| last.dismissed_audio.clone());
        let selected_udo = previous
            .as_ref()
            .and_then(|last| last.opcodes.as_ref())
            .map(|mount| mount.panel.read(cx).selected_rows().clone());
        self.presentation += 1;
        let audio_source = self
            .project
            .read(cx)
            .document()
            .filter(|_| binding.sound.output != MachineOutput::Score)
            .and_then(|doc| doc.machine_audio_source(&binding.target, &[]));
        self.machine = Some(State {
            press: None,
            audio_source,
            audio_text: Vec::new(),
            binding,
            tab,
            code,
            instrument_field,
            automation,
            opcodes: None,
            dismissed_audio,
        });
        self.sync_machine_opcodes(selected_udo.as_ref(), window, cx);
        true
    }

    pub(in crate::workbench) fn machine_scope(&self, window: &Window, cx: &App) -> Option<Scope> {
        if !self.visible || self.host != window.window_handle() {
            return None;
        }
        let project = self.project.read(cx);
        Some(Scope {
            binding: project.inspected_machine()?,
            host: self.host,
            root: crate::window_content_id(window, cx)?,
            prompt: project.prompt_epoch(),
            presentation: self.presentation,
        })
    }

    pub(in crate::workbench) fn machine_scope_current(
        &self,
        scope: &Scope,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.machine_scope(window, cx).is_some_and(|current| {
            Rc::ptr_eq(&current.binding, &scope.binding)
                && current.host == scope.host
                && current.root == scope.root
                && current.prompt == scope.prompt
                && current.presentation == scope.presentation
                && self
                    .machine
                    .as_ref()
                    .is_some_and(|state| Rc::ptr_eq(&state.binding, &current.binding))
                && !self.inspector_pending
                && self.project.read(cx).can_set_range(cx)
        })
    }

    fn capture_machine_apply(
        &mut self,
        key: Option<KeyboardButton>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let press = self.machine_scope(window, cx).and_then(|scope| {
            if !self.machine_scope_current(&scope, window, cx)
                || window.has_active_dialog(cx)
                || !can_apply(&self.machine_apply_status(cx)?)
            {
                return None;
            }
            let state = self.machine.as_ref()?;
            let request = AudioPress {
                pass: self.player.read(cx).machine_apply_run()?,
                inputs: state
                    .code
                    .iter()
                    .map(|field| field.input.entity_id())
                    .collect(),
                draft: self.prepare_machine(state, cx),
            };
            Some((key, scope, Box::new(request)))
        });
        if let Some(state) = &mut self.machine {
            state.press = press;
        }
    }

    pub(in crate::workbench) fn machine_apply_current(&self, press: &AudioPress, cx: &App) -> bool {
        self.player
            .read(cx)
            .machine_apply_run()
            .is_some_and(|pass| Arc::ptr_eq(&pass, &press.pass))
            && self
                .machine_apply_status(cx)
                .as_ref()
                .is_some_and(can_apply)
            && self.machine.as_ref().is_some_and(|state| {
                state
                    .code
                    .iter()
                    .map(|field| field.input.entity_id())
                    .eq(press.inputs.iter().copied())
                    && self.prepare_machine(state, cx) == press.draft
            })
    }

    // Only acknowledge the synchronous SetTexts publication for this placement.
    // Rebuilding the editors here would lose local undo, focus and selections.
    pub(super) fn accept_machine_text(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.machine.as_mut() else {
            return;
        };
        let Some(binding) = self.project.read(cx).inspected_machine() else {
            return;
        };
        if binding.document != state.binding.document
            || binding.target != state.binding.target
            || !state.code.iter().any(|field| field.changed(cx))
        {
            return;
        }
        for field in &mut state.code {
            if field.changed(cx) {
                field.clean = field.input.read(cx).text().to_string();
            }
        }
        state.binding = binding;
        state.press = None;
        state.audio_text.clear();
        state.audio_source = self
            .project
            .read(cx)
            .document()
            .filter(|_| state.binding.sound.output != MachineOutput::Score)
            .and_then(|doc| doc.machine_audio_source(&state.binding.target, &[]));
        self.notice = None;
        self.sync_machine_mount(cx);
        cx.notify();
    }

    pub(in crate::workbench) fn switch_machine_tab(
        &mut self,
        tab: Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &mut self.machine else {
            return;
        };
        if let Some(draft) = &mut state.automation {
            draft.cancel_drag();
        }
        state.tab = tab;
        self.presentation += 1;
        self.cancel_object_test(cx);
        self.sync_machine_mount(cx);
        self.sync_machine_opcodes(None, window, cx);
        cx.notify();
    }

    pub(super) fn prepare_machine(
        &self,
        state: &State,
        cx: &App,
    ) -> Result<Option<SoundObjectPatch>, String> {
        let surface = self.machine_surface.read(cx);
        if !self.machine_dirty(cx) {
            return Ok(None);
        }
        let project = self.project.read(cx);
        if self.inspector_pending
            || !project.can_set_range(cx)
            || !project
                .inspected_machine()
                .is_some_and(|binding| Rc::ptr_eq(&binding, &state.binding))
        {
            return Err("The Machine placement changed. Cancel the edit to reload it.".into());
        }
        let edit = if surface.pending_field(cx) {
            if state.changed(cx) {
                return Err(
                    "Finish the pending Machine edit before applying an interface value.".into(),
                );
            }
            let Some(edit) = surface.prepare_machine_field(cx)? else {
                return Ok(None);
            };
            edit
        } else {
            state.edit(cx)?
        };
        Ok(Some(state.binding.patch(edit)))
    }

    pub(super) fn cancel_machine_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.visible || self.host != window.window_handle() {
            return false;
        }
        if self.cancel_focused_machine_automation(window, cx) {
            return true;
        }
        let Some(state) = &self.machine else {
            return false;
        };
        let focused = state.code.iter().any(|field| {
            field.input.focus_handle(cx).is_focused(window) && !field.input.read(cx).is_composing()
        }) || state
            .automation
            .as_ref()
            .is_some_and(|draft| draft.focused(window, cx));
        if !focused {
            return false;
        }
        // Escape retires the detached Test first. Keep even an unsaved
        // draft intact so a second Test can use it after cancellation.
        if self.score_test.object_running() {
            self.cancel_object_test(cx);
            return true;
        }
        if !state.changed(cx) {
            return false;
        }
        self.reset(window, cx, None);
        true
    }
}

fn track_scope(owner: &SoundObjectEditor, window: &Window, cx: &App) -> Option<Scope> {
    owner
        .machine_scope(window, cx)
        .filter(|scope| owner.machine_scope_current(scope, window, cx))
}
