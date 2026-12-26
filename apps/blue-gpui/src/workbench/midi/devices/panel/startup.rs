//! A saved request belongs to the application launch, not to every panel.
//! Wait for explicit Project Audio and a visible, active owner. A failed,
//! cancelled or stale attempt never rearms on activation or hot-plug.
use super::*;
use crate::engine::input::Port;

pub(super) fn matches(
    preferences: &MidiPreferences,
    devices: &[(Option<MidiPreferenceKey>, &str)],
) -> (Vec<usize>, Vec<String>) {
    let mut selected = Vec::new();
    let mut notices = Vec::new();
    for (key, name) in preferences.startup() {
        let mut found = devices
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| id.as_ref() == Some(key));
        match (found.next(), found.next()) {
            (None, _) => notices.push(format!("{name} is unavailable.")),
            (Some(_), Some(_)) => notices.push(format!("{name} has a duplicate MIDI identity.")),
            (Some((_, (_, label))), None)
                if *label != name || !MidiPreferences::startup_label(label) =>
            {
                notices.push(format!("{name} changed names. Check Program Settings."));
            }
            (Some((index, _)), None) => selected.push(index),
        }
    }
    (selected, notices)
}

impl Midi {
    pub(in crate::workbench::midi) fn schedule_midi_startup(&self, cx: &mut Context<Self>) {
        if !supported() || !settings::midi_startup_pending(cx) {
            return;
        }
        let Some(host) = self.devices.host else {
            return;
        };
        // The owning Workbench may still be moving tabs or changing windows.
        let view = cx.weak_entity();
        cx.defer(move |cx| {
            _ = host.update(cx, |_, window, cx| {
                _ = view.update(cx, |view, cx| {
                    if view.devices.host != Some(host) || !settings::midi_startup_pending(cx) {
                        return;
                    }
                    if view.devices.activation.is_none() {
                        view.devices.activation =
                            Some(cx.observe_window_activation(window, |view, window, cx| {
                                if window.is_window_active() {
                                    view.schedule_midi_startup(cx);
                                }
                            }));
                    }
                    view.try_midi_startup(window, cx);
                });
            });
        });
    }

    fn startup_port(&self, cx: &App) -> Option<Port> {
        let owner = self.owner.upgrade()?;
        let doc = self.project.read(cx).history()?.document();
        owner.read(cx).player.read(cx).input_port(doc)
    }

    fn try_midi_startup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.values.is_none()
            || self.devices.scan.is_some()
            || self.devices.binding.is_some()
            || !window.is_window_active()
            || !settings::midi_startup_pending(cx)
        {
            return;
        }
        let Some(scope) = self.scope(window, cx) else {
            return;
        };
        if !self.current(&scope, window, cx)
            || self.devices.preferences != settings::midi_preferences(cx)
        {
            return;
        }
        let Some(port) = self.startup_port(cx) else {
            return;
        };
        self.scan_midi_devices(&scope, Some(port), window, cx);
    }

    pub(super) fn restore_midi(
        &mut self,
        scope: &Scope,
        id: u64,
        port: Port,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.devices.current_menu(id)
            || !self.current(scope, window, cx)
            || !window.is_window_active()
        {
            return;
        }
        if self.devices.preferences != settings::midi_preferences(cx)
            || !self
                .startup_port(cx)
                .is_some_and(|current| port.same_run(&current))
        {
            self.devices.notice = Some("MIDI startup cancelled. Scan and connect manually.".into());
            return;
        }
        let sources = self.devices.sources(scope);
        let devices: Vec<_> = sources
            .iter()
            .map(|device| (preference_key(device), device.name.as_str()))
            .collect();
        let (selected, notices) = matches(&self.devices.preferences, &devices);
        let labels = device_labels(sources.iter().map(|device| device.name.as_str()));
        let inputs = selected
            .into_iter()
            .map(|index| (sources[index].clone(), labels[index].clone()))
            .collect();
        self.connect_midi(scope, id, inputs, Some((port, notices)), window, cx);
    }
}
