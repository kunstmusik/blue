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
    MachineEdit, MachineLanguage, MachineOutput, MachineScoreMode, MachineTextChange,
    MachineTextField,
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
    /// Send the committed Machine, with any open draft, to the running pass.
    ApplyAudio,
    Commit(MachineEdit),
    OpcodeList {
        edit: blue_data::project::ProjectOpcodeEdit,
        select: Option<usize>,
        cut: Option<blue_data::project::OpcodeDefinition>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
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

pub(super) struct State {
    binding: Rc<MachineBinding>,
    tab: Tab,
    code: Vec<CodeField>,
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
        let binding = &self.machine.as_ref()?.binding;
        if binding.sound.output == MachineOutput::Score {
            return None;
        }
        let document = self.project.read(cx).history()?.document();
        Some(
            self.player
                .read(cx)
                .machine_apply_status(document, &binding.target),
        )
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
                    } else {
                        editor
                    }
                });
                let clean = input.read(cx).text().to_string();
                let id = input.entity_id();
                let change = cx.subscribe(&input, move |editor, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change)
                        && editor
                            .machine
                            .as_ref()
                            .is_some_and(|state| state.field(key).input.entity_id() == id)
                    {
                        editor.cancel_object_test(cx);
                    }
                });
                let observe = cx.observe(&input, |editor, input, cx| {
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
        self.machine = Some(State {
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
