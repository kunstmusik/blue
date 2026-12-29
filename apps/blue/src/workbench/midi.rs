//! The MIDI Input pane publishes finalized field changes through project history.
//! Menus, temporary inputs and Scala requests are bound to their presentation.
mod devices;
#[cfg(test)]
pub(in crate::workbench) use devices::simulate_input_termination;
pub(crate) use devices::{
    MidiDeviceSummary, device_labels, discover_midi_preferences,
    supported as midi_discovery_supported,
};
mod scale;

pub(super) use scale::read as read_scala_scale;
mod view;

#[cfg(test)]
mod tests;

use super::{PanelKey, Workbench};
use crate::project::ProjectEditor;
use blue_data::project::{MidiInputEdit, MidiInputPatch, MidiInputSnapshot, ProjectOperation};
use gpui_kit::{
    component::input::{InputEvent, TextareaState},
    *,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    document: String,
    revision: u32,
    prompt: Option<u64>,
}

impl Stamp {
    fn read(project: &ProjectEditor) -> Option<Self> {
        let patch = &project.transport()?.patch;
        Some(Self {
            document: patch.document.clone(),
            revision: patch.revision,
            prompt: project.prompt_epoch(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Scope {
    stamp: Stamp,
    host: AnyWindowHandle,
    root: EntityId,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Constant {
    Pitch,
    Amplitude,
}

impl Constant {
    fn value(self, snapshot: &MidiInputSnapshot) -> &str {
        match self {
            Self::Pitch => &snapshot.pitch_constant,
            Self::Amplitude => &snapshot.amp_constant,
        }
    }

    fn edit(self, value: String) -> MidiInputEdit {
        match self {
            Self::Pitch => MidiInputEdit {
                pitch_constant: Some(value),
                ..Default::default()
            },
            Self::Amplitude => MidiInputEdit {
                amp_constant: Some(value),
                ..Default::default()
            },
        }
    }
}

struct Field {
    kind: Constant,
    scope: Scope,
    input: Entity<TextareaState>,
    _events: Subscription,
    _keys: Subscription,
}

pub(super) struct Midi {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<Workbench>,
    stamp: Option<Stamp>,
    values: Option<MidiInputSnapshot>,
    field: Option<Field>,
    error: Option<String>,
    pick: Option<(u64, Scope)>,
    last_pick: u64,
    devices: devices::Panel,
    physical_routing_status: Option<String>,
    _project: Subscription,
    _player: Subscription,
    _device_preferences: Subscription,
}

fn describe_physical_routing(
    project: &ProjectEditor,
    player: &crate::engine::Player,
) -> Option<String> {
    let document = project.history()?.document();
    let port = player.input_port(document);
    Some(
        project
            .midi_routing
            .physical_status(document, port.as_ref()),
    )
}

impl Midi {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        player: Entity<crate::engine::Player>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = project.read(cx);
        let stamp = Stamp::read(current);
        let values = snapshot(current);
        let physical_routing_status = describe_physical_routing(current, player.read(cx));
        let subscription = cx.observe(&project, {
            let player = player.clone();
            move |view, _, cx| {
                let stamp = Stamp::read(view.project.read(cx));
                view.reconcile_physical_input(stamp.as_ref(), &player, cx);
                view.physical_routing_status =
                    describe_physical_routing(view.project.read(cx), player.read(cx));
                if stamp != view.stamp {
                    view.refresh(cx);
                    view.field = None;
                    view.error = None;
                    view.pick = None;
                    view.schedule_midi_startup(cx);
                }
                cx.notify();
            }
        });
        let player_subscription = cx.observe(&player, |view, player, cx| {
            view.schedule_midi_startup(cx);
            view.physical_routing_status =
                describe_physical_routing(view.project.read(cx), player.read(cx));
            cx.notify();
        });
        let preferences = crate::settings::midi_preferences(cx);
        let device_preferences =
            crate::settings::observe_midi(cx, Self::refresh_device_preferences);
        Self {
            project,
            owner,
            stamp,
            values,
            field: None,
            error: None,
            pick: None,
            last_pick: 0,
            devices: devices::Panel::new(preferences),
            physical_routing_status,
            _project: subscription,
            _player: player_subscription,
            _device_preferences: device_preferences,
        }
    }

    fn refresh(&mut self, cx: &App) {
        let project = self.project.read(cx);
        self.stamp = Stamp::read(project);
        self.values = snapshot(project);
    }

    fn scope(&self, window: &Window, cx: &App) -> Option<Scope> {
        Some(Scope {
            stamp: self.stamp.clone()?,
            host: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
        })
    }

    fn current(&self, scope: &Scope, window: &Window, cx: &App) -> bool {
        let project = self.project.read(cx);
        scope.host == window.window_handle()
            && crate::window_content_id(window, cx) == Some(scope.root)
            && !project.prompt_active()
            && Stamp::read(project).as_ref() == Some(&scope.stamp)
            && self.owner.upgrade().is_some_and(|owner| {
                let owner = owner.read(cx);
                owner.pane_for(PanelKey::MidiInput, cx).is_some_and(|pane| {
                    let panel = pane.entity_id().into();
                    owner.performance_panel_visible(panel, cx)
                        && owner.panel_window(panel, cx) == scope.host
                })
            })
    }

    pub(super) fn presentation_changed(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        self.reconcile_device_host(host, cx);
        if self
            .pick
            .as_ref()
            .is_some_and(|(_, scope)| Some(scope.host) != host)
        {
            self.pick = None;
            cx.notify();
        }
    }

    fn apply(
        &mut self,
        scope: &Scope,
        edit: MidiInputEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.dirty(cx) {
            self.report("Finish the MIDI constant or press Escape first.".into(), cx);
            return false;
        }
        self.publish(scope, edit, window, cx)
    }

    fn publish(
        &mut self,
        scope: &Scope,
        edit: MidiInputEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.current(scope, window, cx) {
            return false;
        }
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let project = self.project.read(cx);
        if project.pending(cx) {
            self.report(
                "Apply or discard the pending project edit before changing MIDI Input.".into(),
                cx,
            );
            return false;
        }
        let Some(history) = project.history() else {
            return false;
        };
        let document = history.document();
        let patch = document.midi_input_patch(edit);
        if let Err(error) = document.validate_midi_input(&patch) {
            self.report(error.to_string(), cx);
            return false;
        }
        let main = owner.read(cx).main_window;
        let publish = |window: &mut Window, cx: &mut App| {
            if crate::window_content_id(window, cx) != Some(owner.entity_id()) {
                return false;
            }
            owner.update(cx, |workbench, cx| {
                workbench.run_prepared_project_command(
                    ProjectOperation::MidiInput(patch).into(),
                    super::EditOwner::MidiInput,
                    window,
                    cx,
                )
            })
        };
        let accepted = if main == window.window_handle() {
            publish(window, cx)
        } else {
            main.update(cx, |_, window, cx| publish(window, cx))
                .unwrap_or(false)
        };
        if accepted {
            self.refresh(cx);
            self.error = None;
            self.pick = None;
            cx.notify();
        } else {
            self.report("The MIDI Input change could not be applied.".into(), cx);
        }
        accepted
    }

    pub(super) fn report(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    fn open_constant(
        &mut self,
        kind: Constant,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx) {
            return;
        }
        if self.dirty(cx) {
            if let Some(field) = &self.field {
                field.input.update(cx, |input, cx| input.focus(window, cx));
            }
            return;
        }
        let Some(values) = self.values.as_ref() else {
            return;
        };
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(1)
                .soft_wrap(false)
                .submit_on_enter(true)
                .default_value(kind.value(values).to_owned())
        });
        let id = input.entity_id();
        let events = super::listeners::listen(
            cx,
            &input,
            window,
            move |view, editor, event, window, cx| {
                if !view.field.as_ref().is_some_and(|field| {
                    field.input.entity_id() == id && view.current(&field.scope, window, cx)
                }) || editor.read(cx).is_composing()
                {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        view.error = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { shift: true, .. } => {}
                    InputEvent::PressEnter { .. } | InputEvent::Blur
                        if view.apply_constant(id, window, cx) =>
                    {
                        view.finish(cx);
                    }
                    _ => {}
                }
            },
        );
        let view = cx.weak_entity();
        let origin = scope.clone();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if !matches!(event.keystroke.key.as_str(), "escape" | "enter")
                || event.keystroke.modifiers != Modifiers::default()
                || window.window_handle() != origin.host
                || crate::window_content_id(window, cx) != Some(origin.root)
            {
                return;
            }
            _ = view.update(cx, |view, cx| {
                if view.field.as_ref().is_some_and(|field| {
                    field.input.entity_id() == id
                        && field.input.focus_handle(cx).is_focused(window)
                        && !field.input.read(cx).is_composing()
                }) {
                    cx.stop_propagation();
                    if event.keystroke.key == "enter" && !view.apply_constant(id, window, cx) {
                        return;
                    }
                    view.field = None;
                    view.error = None;
                    window.blur(cx);
                    cx.notify();
                }
            });
        });
        self.field = Some(Field {
            kind,
            scope: scope.clone(),
            input: input.clone(),
            _events: events,
            _keys: keys,
        });
        self.error = None;
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.field.as_ref().is_some_and(|field| {
            let input = field.input.read(cx);
            input.is_composing()
                || self
                    .values
                    .as_ref()
                    .is_some_and(|values| input.text() != field.kind.value(values))
        })
    }

    pub(super) fn prepare(&self, cx: &App) -> Result<Option<MidiInputPatch>, String> {
        let Some(field) = self.field.as_ref().filter(|_| self.dirty(cx)) else {
            return Ok(None);
        };
        let input = field.input.read(cx);
        if input.is_composing() {
            return Err("Finish entering the MIDI constant before applying it.".into());
        }
        let project = self.project.read(cx);
        if project.prompt_active() || Stamp::read(project).as_ref() != Some(&field.scope.stamp) {
            return Err(
                "The project changed. Reopen the MIDI constant to edit the current value.".into(),
            );
        }
        let document = project
            .history()
            .ok_or("Open an editable project to change MIDI Input.")?
            .document();
        let patch = document.midi_input_patch(field.kind.edit(input.text().to_string()));
        document
            .validate_midi_input(&patch)
            .map_err(|error| error.to_string())?;
        Ok(Some(patch))
    }

    pub(super) fn finish(&mut self, cx: &mut Context<Self>) {
        if self.field.take().is_some() {
            self.error = None;
            cx.notify();
        }
    }

    fn apply_constant(
        &mut self,
        id: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(field) = self
            .field
            .as_ref()
            .filter(|field| field.input.entity_id() == id)
        else {
            return false;
        };
        let scope = field.scope.clone();
        match self.prepare(cx) {
            Ok(Some(patch)) => self.publish(&scope, patch.edit, window, cx),
            Ok(None) => true,
            Err(error) => {
                self.report(error, cx);
                false
            }
        }
    }
}

fn snapshot(project: &ProjectEditor) -> Option<MidiInputSnapshot> {
    project.history()?.document().midi_input().ok()
}
