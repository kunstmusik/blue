//! Virtual Keyboard input is local to this panel. A press owns its engine
//! release token until key-up, mouse-up, cancellation, blur or detachment.
mod controls;
mod piano;
#[cfg(test)]
mod tests;

use crate::style::{BlueTypography, TextRole};
use crate::{
    engine::{
        Player,
        input::{
            Port, Press,
            routing::{FocusedTarget, Mode},
        },
    },
    project::ProjectEditor,
    style::palette,
};
use blue_data::project::ProjectDocument;
pub(super) use controls::RoutingSelector;
use controls::{Controls, Field};
use gpui_kit::*;
use std::{collections::HashMap, sync::Arc};

const COMPUTER_KEYS: &str = "zsxdcvgbhnjmq2w3er5t6y7ui9o0p";

pub(super) struct Keyboard {
    project: Entity<ProjectEditor>,
    player: Entity<Player>,
    focus: FocusHandle,
    host: Option<Controls>,
    port: Option<Port>,
    routing_view: (Mode, String),
    channel: u8,
    velocity: u8,
    velocity_override: bool,
    octave: u8,
    computer: HashMap<String, Held>,
    mouse: Option<Pointer>,
    notice: Option<String>,
    _observers: [Subscription; 2],
}

struct Held {
    note: u8,
    _release: Arc<Press>,
}

struct Pointer {
    layout: Bounds<Pixels>,
    note: Option<u8>,
    held: Option<Held>,
}

impl Keyboard {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let doc = document(&project, cx);
        let channel = doc
            .and_then(|doc| project.read(cx).midi_routing.qualified_voice(doc).ok())
            .map(|(_, instrument)| instrument)
            .filter(|&target| (1..=16).contains(&target))
            .or_else(|| {
                project
                    .read(cx)
                    .instruments()
                    .iter()
                    .filter(|row| row.enabled)
                    .find_map(|row| {
                        row.arrangement_id
                            .parse::<u32>()
                            .ok()
                            .filter(|target| (1..=16).contains(target))
                    })
            })
            .unwrap_or(1) as u8;
        let port = ready_port(&player, doc, cx);
        let initial_routing = routing_view(project.read(cx));
        let observers = [
            cx.observe(&project, |this, _, cx| {
                let routing = routing_view(this.project.read(cx));
                if this.routing_view != routing {
                    this.routing_view = routing;
                    this.notice = None;
                    cx.notify();
                }
                this.refresh_run(cx);
            }),
            cx.observe(&player, |this, _, cx| this.refresh_run(cx)),
        ];
        Self {
            project,
            player,
            focus: cx.focus_handle().tab_stop(true),
            host: None,
            port,
            routing_view: initial_routing,
            channel,
            velocity: 127,
            velocity_override: false,
            octave: 5,
            computer: HashMap::new(),
            mouse: None,
            notice: None,
            _observers: observers,
        }
    }

    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        let active = !self.computer.is_empty() || self.mouse.is_some();
        self.computer.clear();
        self.mouse = None;
        if active {
            cx.notify();
        }
    }

    fn refresh_run(&mut self, cx: &mut Context<Self>) {
        let port = ready_port(&self.player, document(&self.project, cx), cx);
        let unchanged = match (&self.port, &port) {
            (Some(prior), Some(next)) => prior.same_run(next),
            (None, None) => true,
            _ => false,
        };
        let count = self.computer.len();
        self.computer.retain(|_, held| held._release.active());
        let rejected = self
            .mouse
            .as_ref()
            .and_then(|m| m.held.as_ref())
            .is_some_and(|h| !h._release.active());
        if rejected {
            self.mouse = None;
        }
        if count != self.computer.len() || rejected {
            cx.notify();
        }
        if !unchanged {
            self.cancel(cx);
            self.port = port;
            self.notice = None;
            cx.notify();
        }
    }

    fn panic(&mut self, cx: &mut Context<Self>) {
        if let Some(port) = ready_port(&self.player, document(&self.project, cx), cx) {
            port.all_notes_off();
        }
        self.cancel(cx);
    }

    fn press(&mut self, note: u8, cx: &mut Context<Self>) -> Option<Held> {
        self.refresh_run(cx);
        let result = self.trigger(note, cx);
        self.notice = result.as_ref().err().cloned();
        cx.notify();
        result.ok()
    }

    fn trigger(&mut self, note: u8, cx: &App) -> Result<Held, String> {
        let doc = document(&self.project, cx)
            .ok_or_else(|| "Open an editable project to use the keyboard.".to_owned())?;
        let port = ready_port(&self.player, Some(doc), cx)
            .ok_or_else(|| "Turn on Project Audio and wait for it to be ready.".to_owned())?;
        let routing = &self.project.read(cx).midi_routing;
        let target = routing.resolve_active(doc, &port, self.channel)?;
        let velocity = if self.velocity_override {
            self.velocity
        } else {
            127
        };
        let (pitch, velocity) = doc
            .map_midi_input(note, velocity)
            .map_err(|error| error.to_string())?;
        Ok(Held {
            note,
            _release: port.press_midi(target, note, pitch, velocity)?,
        })
    }

    fn in_host(&self, window: &Window) -> bool {
        self.host
            .as_ref()
            .is_some_and(|host| host.window == window.window_handle())
            && window.is_window_active()
    }

    fn active_in(&self, window: &Window) -> bool {
        self.in_host(window) && self.focus.is_focused(window)
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active_in(window) {
            return;
        }
        self.refresh_run(cx);
        let code = event.keystroke.key.to_ascii_lowercase();
        let modifiers = event.keystroke.modifiers;
        if code == "escape" && (!self.computer.is_empty() || self.mouse.is_some()) {
            self.cancel(cx);
        } else if modifiers != Modifiers::default() && modifiers != Modifiers::shift() {
            return;
        } else if code == "up" || code == "down" {
            let change = if code == "up" { 1 } else { -1 };
            let field = if modifiers.shift {
                if self.routing_view.0 != Mode::Direct {
                    return;
                }
                Field::Channel
            } else {
                Field::Octave
            };
            self.change(field, i32::from(self.value(field)) + change, window, cx);
        } else if let Some(note) = computer_note(&code, self.octave) {
            if !event.is_held
                && !self.computer.contains_key(&code)
                && let Some(held) = self.press(note, cx)
            {
                self.computer.insert(code, held);
            }
        } else {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn key_up(&mut self, event: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        // macOS can deliver a shifted symbol even when the digit started unshifted.
        let key = event.keystroke.key.to_ascii_lowercase();
        let original = match key.as_str() {
            "@" => "2",
            "#" => "3",
            "%" => "5",
            "^" => "6",
            "&" => "7",
            "(" => "9",
            ")" => "0",
            _ => &key,
        };
        if self.active_in(window) && self.computer.remove(original).is_some() {
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn move_pointer(
        &mut self,
        layout: piano::Layout,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut pointer) = self.mouse.take() else {
            return;
        };
        if pointer.layout != layout.bounds {
            cx.notify();
            return;
        }
        let note = layout.note_at(position);
        if pointer.note != note {
            pointer.held = None;
            pointer.note = note;
            pointer.held = note.and_then(|note| self.press(note, cx));
            cx.notify();
        }
        self.mouse = Some(pointer);
    }

    fn end_pointer(&mut self, cx: &mut Context<Self>) {
        if self.mouse.take().is_some() {
            cx.notify();
        }
    }

    fn pressed(&self) -> [bool; 128] {
        let mut notes = [false; 128];
        for held in self
            .computer
            .values()
            .chain(self.mouse.as_ref().and_then(|mouse| mouse.held.as_ref()))
        {
            notes[usize::from(held.note)] = true;
        }
        notes
    }
}

pub(super) fn routing_view(project: &ProjectEditor) -> (Mode, String) {
    let mode = project.midi_routing.mode();
    let label = match project.midi_routing.target() {
        Some(FocusedTarget::Orchestra(key)) => {
            let id = key.to_opaque_id();
            project
                .instruments()
                .iter()
                .find(|row| row.id == id)
                .map(|row| {
                    let disabled = if row.enabled { "" } else { " (disabled)" };
                    format!("Orchestra: {} — {}{disabled}", row.arrangement_id, row.name)
                })
        }
        Some(FocusedTarget::Track(key)) => project
            .history()
            .and_then(|history| history.document().midi_track_details(&key))
            .map(|(name, enabled)| {
                let name = if name.is_empty() {
                    "Untitled Track"
                } else {
                    name
                };
                if enabled {
                    format!("Track: {name}")
                } else {
                    format!("Track: {name} (No enabled instrument)")
                }
            }),
        None => None,
    };
    (
        mode,
        label.unwrap_or_else(|| "No focused instrument".into()),
    )
}

fn document<'a>(project: &'a Entity<ProjectEditor>, cx: &'a App) -> Option<&'a ProjectDocument> {
    Some(project.read(cx).history()?.document())
}

fn ready_port(player: &Entity<Player>, doc: Option<&ProjectDocument>, cx: &App) -> Option<Port> {
    player.read(cx).input_port(doc?).filter(Port::ready)
}

fn computer_note(key: &str, octave: u8) -> Option<u8> {
    if key.len() != 1 {
        return None;
    }
    let offset = COMPUTER_KEYS
        .bytes()
        .position(|candidate| key.as_bytes()[0].to_ascii_lowercase() == candidate)?;
    (octave * 12)
        .checked_add(offset as u8)
        .filter(|&note| note <= 127)
}

impl Focusable for Keyboard {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Keyboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.bind_controls(window, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body)
            .child(self.toolbar(window, cx))
            .child(self.piano(cx))
    }
}
