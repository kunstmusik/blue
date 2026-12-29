//! Device state belongs to the application. Only this small view subscribes
//! to activity edges. Read routing and audio from the project on menu open.
use super::{Playback, Workbench, button};
use crate::{
    engine::input::routing::Mode,
    settings,
    style::{BlueButton, BlueTypography, TextRole, palette, popup, unit},
    workbench::{
        MidiState, PanelKey, device_labels, keyboard, midi_activity, midi_discovery_supported,
        midi_state, observe_midi_service,
    },
};
use gpui_kit::{
    component::menu::{DropdownMenu, PopupMenu},
    prelude::FluentBuilder,
    *,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Off,
    Connected,
    Connecting,
    Attention,
}

impl Status {
    fn from_inputs(states: impl Iterator<Item = Option<MidiState>>) -> Self {
        let mut status = Self::Off;
        for state in states {
            match state {
                Some(MidiState::Listening) if status == Self::Off => status = Self::Connected,
                Some(MidiState::Listening) => {}
                Some(MidiState::Connecting) => status = Self::Connecting,
                Some(MidiState::Rejected(_) | MidiState::Ended(_)) | None => {
                    return Self::Attention;
                }
            }
        }
        status
    }

    fn description(self) -> &'static str {
        match self {
            Self::Off => "No MIDI inputs enabled",
            Self::Connected => "MIDI connected",
            Self::Connecting => "Connecting MIDI inputs…",
            Self::Attention => "MIDI input needs attention",
        }
    }

    fn lamp(self, active: bool) -> Div {
        let color = rgb(match self {
            Self::Off => palette::MUTED,
            Self::Connected => palette::SYNTAX_VALID,
            Self::Connecting | Self::Attention => palette::WARNING,
        });
        let lamp = div()
            .flex()
            .items_center()
            .justify_center()
            .size(unit(14.))
            .when(active, |lamp| {
                lamp.debug_selector(|| "blue-midi-pulse".into())
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(palette::BRIGHT))
            });
        match self {
            Self::Attention => lamp.child(
                div()
                    .blue_text(TextRole::Callout)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child("!"),
            ),
            Self::Connecting => lamp.child(div().w(unit(8.)).h(unit(2.)).bg(color)),
            Self::Off | Self::Connected => lamp.child(
                div()
                    .size(unit(8.))
                    .rounded_full()
                    .border_1()
                    .border_color(color)
                    .when(self == Self::Connected, |dot| dot.bg(color)),
            ),
        }
    }
}

fn indicator(cx: &App) -> (Status, bool) {
    let settings = settings::midi_preferences(cx);
    let status = Status::from_inputs(settings.enabled().map(|(key, _)| midi_state(key, cx)));
    (status, status != Status::Off && midi_activity(cx))
}

pub(in crate::workbench) struct MidiMonitor {
    owner: WeakEntity<Workbench>,
    indicator: (Status, bool),
    _service: Subscription,
}

impl MidiMonitor {
    pub(in crate::workbench) fn new(owner: WeakEntity<Workbench>, cx: &mut Context<Self>) -> Self {
        Self {
            owner,
            indicator: indicator(cx),
            _service: observe_midi_service(cx, |this, cx| {
                this.update_indicator(indicator(cx), cx);
            }),
        }
    }

    fn update_indicator(&mut self, next: (Status, bool), cx: &mut Context<Self>) {
        if self.indicator != next {
            self.indicator = next;
            cx.notify();
        }
    }
}

impl Render for MidiMonitor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (status, active) = self.indicator;
        let description = if active {
            format!("{} · Receiving MIDI", status.description())
        } else {
            status.description().to_owned()
        };
        let owner = self.owner.clone();
        div()
            .flex()
            .flex_none()
            .debug_selector(|| "blue-midi".into())
            .child(
                button("MIDI input", false, cx)
                    .w(unit(58.))
                    .h(unit(super::BUTTON))
                    .px_0()
                    .gap(unit(4.))
                    .child(status.lamp(active))
                    .blue_label_role("MIDI", TextRole::Callout)
                    .accessibility_label(description.clone())
                    .tooltip(description)
                    .dropdown_menu(move |menu, window, cx| build_menu(&owner, menu, window, cx)),
            )
    }
}

fn build_menu(
    owner: &WeakEntity<Workbench>,
    menu: PopupMenu,
    window: &Window,
    cx: &App,
) -> PopupMenu {
    let Some(shell) = owner
        .upgrade()
        .filter(|shell| crate::window_content_id(window, cx) == Some(shell.entity_id()))
    else {
        return menu;
    };
    let shell = shell.read(cx);
    let Playback::Project(project) = &shell.playback else {
        return menu;
    };
    let editor = project.read(cx);
    let Some(document) = editor.history().map(|history| history.document()) else {
        return menu;
    };
    let player = shell.player.read(cx);
    let port = player.input_port(document);
    let audio = if port.is_some() {
        "Project Audio ready"
    } else if player.preparing() {
        "Preparing Project Audio…"
    } else if player.input_run().is_some() {
        "Project Audio not ready for input"
    } else if player.active() {
        "Stop playback before enabling Project Audio"
    } else {
        "Project Audio off · Press Power to enable input"
    };
    let (mode, target) = keyboard::routing_view(editor);
    let routing = editor.midi_routing.physical_status(document, port.as_ref());
    let mut menu = crate::menus::popup_with_minimum(menu, window, 260.)
        .item(popup::identified(audio, "blue-midi-audio").disabled(true))
        .item(popup::identified(routing, "blue-midi-routing").disabled(true));
    if mode == Mode::Focused {
        menu = menu.item(popup::identified(target, "blue-midi-target").disabled(true));
    }
    menu = menu.separator();
    let preferences = settings::midi_preferences(cx);
    let enabled: Vec<_> = preferences.enabled().collect();
    let labels = device_labels(enabled.iter().map(|(_, name)| *name));
    if labels.is_empty() {
        let info = if midi_discovery_supported() {
            "No inputs enabled · Choose devices in MIDI Settings"
        } else {
            "Physical MIDI input is unavailable on this platform"
        };
        menu = menu.item(popup::identified(info, "blue-midi-empty").disabled(true));
    }
    for ((key, _), label) in enabled.into_iter().zip(labels) {
        let status = match midi_state(key, cx) {
            Some(MidiState::Listening) => "Connected".into(),
            Some(MidiState::Connecting) => "Connecting…".into(),
            Some(MidiState::Rejected(error)) => format!("Connected · {error}"),
            Some(MidiState::Ended(error)) => format!("Stopped · {error}"),
            None => "Unavailable".into(),
        };
        menu = menu.item(popup::item(format!("{label} · {status}")).disabled(true));
    }
    let prompt = editor.prompt_epoch();
    menu = menu.separator();
    for (label, selector, settings) in [
        ("MIDI Settings…", "blue-midi-settings", true),
        ("MIDI Mapping", "blue-midi-mapping", false),
    ] {
        let owner = owner.clone();
        menu = menu.item(
            popup::identified(label, selector).on_click(move |_, window, cx| {
                let _ = owner.update(cx, |shell, cx| {
                    let Playback::Project(project) = &shell.playback else {
                        return;
                    };
                    let editor = project.read(cx);
                    if shell.retired
                        || !Workbench::owns_window(window, cx)
                        || editor.prompt_active()
                        || prompt != editor.prompt_epoch()
                    {
                        return;
                    }
                    if settings {
                        settings::show_midi(cx);
                    } else {
                        shell.activate_panel(PanelKey::MidiInput, window, cx);
                    }
                });
            }),
        );
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::{MidiState, Status};
    use gpui_kit::{self as gpui, TestAppContext};
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn connection_state_keeps_faults_visible_alongside_healthy_inputs() {
        use MidiState::{Connecting, Ended, Listening, Rejected};
        let status = |states: Vec<_>| Status::from_inputs(states.into_iter().map(Some));
        assert_eq!(status(vec![]), Status::Off);
        assert_eq!(status(vec![Listening, Listening]), Status::Connected);
        assert_eq!(status(vec![Connecting, Listening]), Status::Connecting);
        assert_eq!(
            status(vec![Listening, Ended("Disconnected".into())]),
            Status::Attention
        );
        assert_eq!(
            status(vec![Rejected("Invalid target".into()), Listening]),
            Status::Attention
        );
        assert_eq!(Status::from_inputs([None].into_iter()), Status::Attention);
    }

    #[gpui::test]
    fn activity_only_notifies_the_monitor_and_preserves_its_bounds(cx: &mut TestAppContext) {
        let (_dir, owner, mut view) =
            crate::test_support::open_score(cx, crate::test_support::SINE, true);
        let monitor = view.read(|cx| owner.read(cx).midi_monitor.clone().unwrap());
        let bounds = view.debug_bounds("blue-midi").unwrap();
        let changes = Rc::new(Cell::new(0));
        let _watch = cx.update(|cx| {
            let changes = changes.clone();
            cx.observe(&owner, move |_, _| changes.set(changes.get() + 1))
        });
        for active in [true, false] {
            view.update(|_, cx| {
                monitor.update(cx, |monitor, cx| {
                    monitor.update_indicator((Status::Connected, active), cx)
                })
            });
            view.run_until_parked();
            assert_eq!(view.debug_bounds("blue-midi-pulse").is_some(), active);
            assert_eq!(view.debug_bounds("blue-midi").unwrap(), bounds);
        }
        assert_eq!(changes.get(), 0);
    }
}
