use super::{
    Device, Session, State, UNSUPPORTED, device_labels, discover, preference_key, supported,
};
use crate::style::BlueButton;
use crate::style::popup;
use crate::{
    settings::{self, MidiPreferenceKey, MidiPreferences},
    style::{palette, unit},
    workbench::{
        PaneActivity,
        midi::{Midi, Scope, Stamp},
    },
};
use gpui_kit::{
    component::{Disableable, Sizable, Size, button::Button, menu::DropdownMenu},
    prelude::FluentBuilder,
    *,
};
use std::time::Duration;

mod startup;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(in crate::workbench::midi) struct Panel {
    host: Option<AnyWindowHandle>,
    activation: Option<Subscription>,
    scan: Option<Scan>,
    #[cfg(test)]
    simulated_scan: Option<Task<Result<Vec<Device>, String>>>,
    scan_id: u64,
    sources: Option<(Scope, Vec<Device>)>,
    notice: Option<String>,
    binding: Option<Binding>,
    preferences: MidiPreferences,
    epoch: u64,
}

struct Scan {
    scope: Scope,
    _activation: Subscription,
}

impl Panel {
    pub(in crate::workbench::midi) fn new(preferences: MidiPreferences) -> Self {
        Self {
            preferences,
            ..Self::default()
        }
    }

    fn update_preferences(&mut self, preferences: MidiPreferences) -> bool {
        if self.preferences == preferences {
            return false;
        }
        self.preferences = preferences;
        self.scan_id = self.scan_id.wrapping_add(1);
        self.sources = None;
        self.scan = None;
        true
    }

    fn scan_scope(&self) -> Option<&Scope> {
        self.scan.as_ref().map(|scan| &scan.scope)
    }

    fn retire_scan(&mut self, id: u64, scope: &Scope) -> bool {
        self.scan_id == id && self.scan_scope() == Some(scope) && self.scan.take().is_some()
    }

    fn sources(&self, scope: &Scope) -> &[Device] {
        self.sources
            .as_ref()
            .filter(|(origin, _)| origin == scope)
            .map_or(&[], |(_, devices)| devices)
    }

    fn current_menu(&self, scan_id: u64) -> bool {
        self.scan.is_none() && self.binding.is_none() && self.scan_id == scan_id
    }

    fn can_connect(&self, scan_id: u64, scope: &Scope, device: &Device) -> bool {
        self.current_menu(scan_id) && self.sources(scope).contains(device)
    }
}

struct Binding {
    scope: Scope,
    inputs: Vec<Input>,
    _subscriptions: [Subscription; 4],
    _observe: Task<()>,
}

struct Input {
    device: String,
    key: Option<MidiPreferenceKey>,
    session: Session,
    state: State,
}

impl Midi {
    pub(in crate::workbench::midi) fn refresh_device_preferences(
        &mut self,
        cx: &mut Context<Self>,
    ) {
        if !self
            .devices
            .update_preferences(settings::midi_preferences(cx))
        {
            return;
        }
        if let Some(binding) = &mut self.devices.binding {
            let count = binding.inputs.len();
            binding
                .inputs
                .retain(|input| self.devices.preferences.allows(input.key.as_ref()));
            if binding.inputs.len() != count {
                self.devices.notice = Some("MIDI input was disabled in Program Settings.".into());
                if binding.inputs.is_empty() {
                    self.devices.binding = None;
                }
            }
        }
        cx.notify();
    }

    pub(in crate::workbench::midi) fn stop_physical_input(
        &mut self,
        message: &str,
        cx: &mut Context<Self>,
    ) {
        if self.devices.binding.take().is_some() {
            self.devices.notice = Some(message.into());
            cx.notify();
        }
    }

    pub(in crate::workbench::midi) fn reconcile_physical_input(
        &mut self,
        stamp: Option<&Stamp>,
        player: &Entity<crate::engine::Player>,
        cx: &mut Context<Self>,
    ) {
        if self
            .devices
            .scan_scope()
            .is_some_and(|scope| Some(&scope.stamp) != stamp)
        {
            self.devices.scan = None;
        }
        if self
            .devices
            .sources
            .as_ref()
            .is_some_and(|(scope, _)| Some(&scope.stamp) != stamp)
        {
            self.devices.sources = None;
        }
        // Only a connected source may follow a compatible edit. Scans and
        // menu actions above still belong to their exact original revision.
        if let Some(binding) = &self.devices.binding
            && Some(&binding.scope.stamp) != stamp
        {
            if let Some(stamp) = stamp
                && stamp.prompt == binding.scope.stamp.prompt
                && self.device_matches_run(player, cx)
                && let Some(binding) = &mut self.devices.binding
            {
                binding.scope.stamp = stamp.clone();
            } else {
                self.stop_physical_input("MIDI input stopped when the project changed.", cx);
            }
        }
    }

    pub(in crate::workbench::midi) fn reconcile_device_host(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        if self.devices.host != host {
            self.devices.host = host;
            self.devices.activation = None;
            self.schedule_midi_startup(cx);
        }
        if self
            .devices
            .scan_scope()
            .is_some_and(|s| Some(s.host) != host)
        {
            self.devices.scan = None;
            cx.notify();
        }
        if self
            .devices
            .sources
            .as_ref()
            .is_some_and(|(scope, _)| Some(scope.host) != host)
        {
            self.devices.sources = None;
            cx.notify();
        }
        if self
            .devices
            .binding
            .as_ref()
            .is_some_and(|b| Some(b.scope.host) != host)
        {
            self.stop_physical_input("MIDI input stopped when its panel was hidden.", cx);
        }
    }

    fn scan_midi_devices(
        &mut self,
        scope: &Scope,
        startup: Option<crate::engine::input::Port>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !supported()
            || !self.current(scope, window, cx)
            || !window.is_window_active()
            || self.devices.scan_scope() == Some(scope)
        {
            return;
        }
        // A manual scan also supersedes any outstanding launch preference.
        if !settings::take_midi_startup(cx) && startup.is_some() {
            return;
        }
        self.devices.activation = None;
        self.devices.scan_id = self.devices.scan_id.wrapping_add(1);
        let id = self.devices.scan_id;
        let origin = scope.clone();
        let activation = cx.observe_window_activation(window, move |view, window, cx| {
            if !window.is_window_active() && view.devices.retire_scan(id, &origin) {
                cx.notify();
            }
        });
        self.devices.scan = Some(Scan {
            scope: scope.clone(),
            _activation: activation,
        });
        self.devices.sources = None;
        self.devices.notice = None;
        let scope = scope.clone();
        #[cfg(test)]
        let task = self
            .devices
            .simulated_scan
            .take()
            .unwrap_or_else(|| discover(cx.background_executor()));
        #[cfg(not(test))]
        let task = discover(cx.background_executor());
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            _ = view.update_in(cx, |view, window, cx| {
                if !view.devices.retire_scan(id, &scope) {
                    return;
                }
                if view.current(&scope, window, cx) && window.is_window_active() {
                    match result {
                        Ok(devices) => {
                            if devices.is_empty() {
                                view.devices.notice = Some("No MIDI input devices found.".into());
                            }
                            view.devices.sources = Some((scope.clone(), devices));
                            if let Some(port) = startup {
                                view.restore_midi(&scope, id, port, window, cx);
                            }
                        }
                        Err(error) => {
                            view.devices.notice = Some(error);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn connect_midi(
        &mut self,
        scope: &Scope,
        scan_id: u64,
        sources: Vec<(Device, String)>,
        startup: Option<(crate::engine::input::Port, Vec<String>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx)
            || !window.is_window_active()
            || !self.devices.current_menu(scan_id)
            || sources
                .iter()
                .any(|(device, _)| !self.devices.can_connect(scan_id, scope, device))
        {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let player = owner.read(cx).player.clone();
        let Some(document) = self
            .project
            .read(cx)
            .history()
            .map(|history| history.document())
        else {
            return;
        };
        let automatic = startup.is_some();
        let (port, mut notices) = if let Some(startup) = startup {
            // Never acquire a newer lease after qualifying the scan.
            startup
        } else if let Some(port) = player.read(cx).input_port(document) {
            (port, Vec::new())
        } else {
            self.devices.notice =
                Some("Turn on Project Audio before connecting MIDI input.".into());
            cx.notify();
            return;
        };
        let routing = self.project.read(cx).midi_routing.clone();
        let preferences = settings::midi_preferences(cx);
        let mut inputs = Vec::new();
        for (device, label) in sources {
            let key = preference_key(&device);
            if !preferences.allows(key.as_ref()) {
                notices.push(format!("{label} is disabled in Program Settings."));
                continue;
            }
            match Session::start(
                device,
                document.clone(),
                port.clone(),
                routing.clone(),
                automatic,
            ) {
                Ok(session) => inputs.push(Input {
                    device: label,
                    key,
                    session,
                    state: State::Connecting,
                }),
                Err(error) => notices.push(format!("{label} — {error}")),
            }
        }
        self.devices.notice = (!notices.is_empty()).then(|| notices.join(" "));
        if !inputs.is_empty() {
            self.bind_session(scope, inputs, &owner, window, cx);
        }
        cx.notify();
    }

    fn bind_session(
        &mut self,
        scope: &Scope,
        inputs: Vec<Input>,
        owner: &Entity<crate::workbench::Workbench>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let player = owner.read(cx).player.clone();
        let Some(pane) = owner
            .read(cx)
            .pane_for(crate::workbench::PanelKey::MidiInput, cx)
        else {
            return;
        };
        self.devices.epoch += 1;
        let epoch = self.devices.epoch;
        let host = scope.host;
        let subscriptions = [
            cx.observe_window_activation(window, move |view, window, cx| {
                if !window.is_window_active() && view.binding_epoch(epoch) {
                    view.stop_physical_input("MIDI input stopped when its window lost focus.", cx);
                }
            }),
            cx.subscribe(&pane, move |view, _, activity: &PaneActivity, cx| {
                if !activity.0 && view.binding_epoch(epoch) {
                    view.stop_physical_input("MIDI input stopped when its panel was hidden.", cx);
                }
            }),
            cx.observe(&player, move |view, player, cx| {
                if view.binding_epoch(epoch) && !view.device_matches_run(&player, cx) {
                    view.stop_physical_input("MIDI input stopped when Project Audio changed.", cx);
                }
            }),
            cx.on_window_closed({
                let view = cx.weak_entity();
                move |cx, id| {
                    if id == host.window_id() {
                        _ = view.update(cx, |view, cx| {
                            if view.binding_epoch(epoch) {
                                view.stop_physical_input(
                                    "MIDI input stopped when its window closed.",
                                    cx,
                                );
                            }
                        });
                    }
                }
            }),
        ];
        let timer = cx.background_executor().clone();
        let watch = cx.spawn(async move |view, cx| {
            loop {
                timer.timer(Duration::from_millis(100)).await;
                let active = cx.update(|cx| {
                    let current = host.update(cx, |_, window, cx| {
                        view.update(cx, |view, cx| view.poll_midi(epoch, window, cx))
                    });
                    if !matches!(current, Ok(Ok(true))) {
                        _ = view.update(cx, |view, cx| {
                            if view.binding_epoch(epoch) {
                                view.stop_physical_input(
                                    "MIDI input presentation is unavailable.",
                                    cx,
                                );
                            }
                        });
                        false
                    } else {
                        true
                    }
                });
                if !active {
                    break;
                }
            }
        });
        self.devices.binding = Some(Binding {
            scope: scope.clone(),
            inputs,
            _subscriptions: subscriptions,
            _observe: watch,
        });
        cx.notify();
    }

    fn binding_epoch(&self, epoch: u64) -> bool {
        self.devices.epoch == epoch && self.devices.binding.is_some()
    }

    fn device_matches_run(&self, player: &Entity<crate::engine::Player>, cx: &App) -> bool {
        let Some(binding) = self.devices.binding.as_ref() else {
            return false;
        };
        let Some(doc) = self
            .project
            .read(cx)
            .history()
            .map(|history| history.document())
        else {
            return false;
        };
        player.read(cx).input_port(doc).is_some_and(|port| {
            binding
                .inputs
                .iter()
                .all(|input| input.session.matches(doc, &port))
        })
    }

    fn poll_midi(&mut self, epoch: u64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(binding) = self
            .devices
            .binding
            .as_ref()
            .filter(|_| self.binding_epoch(epoch))
        else {
            return false;
        };
        if !self.current(&binding.scope, window, cx) || !window.is_window_active() {
            self.stop_physical_input(
                "MIDI input stopped when its panel presentation changed.",
                cx,
            );
            return false;
        }
        let Some(binding) = &mut self.devices.binding else {
            return false;
        };
        let mut changed = false;
        binding.inputs.retain_mut(|input| {
            let state = input.session.state();
            changed |= input.state != state;
            if let State::Ended(message) = &state {
                // A removed incarnation cannot be reconnected from old results.
                self.devices.scan = None;
                self.devices.sources = None;
                let notice = self.devices.notice.get_or_insert_default();
                if !notice.is_empty() {
                    notice.push(' ');
                }
                notice.push_str(&format!("{} — {message}", input.device));
                return false;
            }
            input.state = state;
            true
        });
        if changed {
            cx.notify();
        }
        if binding.inputs.is_empty() {
            self.devices.binding = None;
            return false;
        }
        true
    }

    pub(in crate::workbench::midi) fn physical_input_view(
        &self,
        scope: &Scope,
        enabled: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let panel = div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .pt(unit(12.))
            .border_t_1()
            .border_color(rgba(palette::DIVIDER))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Physical MIDI Input"),
            )
            .when_some(self.physical_routing_status.clone(), |panel, message| {
                panel.child(
                    status(message)
                        .id("midi-physical-routing-status")
                        .role(Role::Status)
                        .debug_selector(|| "midi-physical-routing-status".into()),
                )
            });
        if !supported() {
            return panel.child(status(UNSUPPORTED));
        }
        let scan = scope.clone();
        let scanning = self.devices.scan_scope() == Some(scope);
        let panel = panel.child(
            Button::new("midi-input-scan")
                .with_size(Size::Small)
                .outline()
                .blue_label(if scanning {
                    "Scanning…"
                } else {
                    "Scan MIDI Inputs"
                })
                .disabled(!enabled || scanning)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.scan_midi_devices(&scan, None, window, cx)
                })),
        );
        if let Some(binding) = &self.devices.binding {
            return panel
                .children(binding.inputs.iter().map(|input| {
                    status(match input.state {
                        State::Listening => format!("Listening to {}", input.device),
                        _ => format!("Connecting to {}", input.device),
                    })
                }))
                .when_some(self.devices.notice.as_ref(), |panel, notice| {
                    panel.child(status(notice.clone()))
                })
                .child(
                    Button::new("midi-input-disconnect")
                        .with_size(Size::Small)
                        .outline()
                        .blue_label("Disconnect")
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.stop_physical_input("MIDI input disconnected.", cx);
                        })),
                );
        }
        let sources = self.devices.sources(scope);
        let labels = device_labels(sources.iter().map(|device| device.name.as_str()));
        let devices: Vec<_> = sources
            .iter()
            .zip(labels)
            .filter(|(device, _)| {
                self.devices
                    .preferences
                    .allows(preference_key(device).as_ref())
            })
            .map(|(device, label)| (device.clone(), label))
            .collect();
        panel
            .when(!sources.is_empty() && devices.is_empty(), |panel| {
                panel.child(status(
                    "Scanned MIDI inputs are disabled in Program Settings.",
                ))
            })
            .when(!devices.is_empty(), |panel| {
                let view = cx.weak_entity();
                let scope = scope.clone();
                let scan_id = self.devices.scan_id;
                panel.child(
                    Button::new("midi-input-connect")
                        .with_size(Size::Small)
                        .outline()
                        .blue_label("Connect MIDI Input")
                        .disabled(!enabled)
                        .dropdown_menu_with_anchor(
                            Anchor::TopRight,
                            move |menu, popup_window, _| {
                                let menu = crate::menus::bounded_popup(menu, popup_window);
                                devices.iter().fold(menu, |menu, source| {
                                    let view = view.clone();
                                    let scope = scope.clone();
                                    let source = source.clone();
                                    menu.item(popup::item(source.1.clone()).on_click(
                                        move |_, window, cx| {
                                            _ = view.update(cx, |view, cx| {
                                                view.connect_midi(
                                                    &scope,
                                                    scan_id,
                                                    vec![source.clone()],
                                                    None,
                                                    window,
                                                    cx,
                                                );
                                            });
                                        },
                                    ))
                                })
                            },
                        ),
                )
            })
            .when_some(self.devices.notice.as_ref(), |panel, notice| {
                panel.child(status(notice.clone()))
            })
    }
}

fn status(message: impl Into<SharedString>) -> Div {
    div().text_color(rgb(palette::MUTED)).child(message.into())
}
