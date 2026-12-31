//! Realtime runtime preferences are staged. A probe observes a draft and never
//! changes either the saved settings or a working transport.
use super::{
    Settings, input, reset_input,
    view::{action, text_field},
};
use crate::style::BlueButton;
use crate::{
    engine::runtime::{RuntimeInspection, RuntimePreferences, inspect},
    style::{palette, unit},
};
use blue_host::engine::audio_io::{
    AudioOutputDevice, OutputIdentity, RealtimeOutput, RuntimeQuery, output_device_supported,
};
use gpui_kit::{
    base::A11yDisabledExt as _,
    component::{Sizable, Size, button::Button, input::InputState, menu::DropdownMenu},
    prelude::FluentBuilder as _,
    *,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

struct Pending {
    request: RuntimeQuery,
    cancelled: Arc<AtomicBool>,
}

type Inspection = Result<RuntimeInspection, String>;

pub(super) struct RuntimeFields {
    engine: Entity<InputState>,
    library: Entity<InputState>,
    output: RealtimeOutput,
    pending: Option<Pending>,
    check: Option<Inspection>,
    scan: Option<Inspection>,
}

impl Drop for RuntimeFields {
    fn drop(&mut self) {
        self.invalidate();
    }
}

impl RuntimeFields {
    pub(super) fn new(saved: &RuntimePreferences, window: &mut Window, cx: &mut App) -> Self {
        Self {
            engine: input(&saved.engine, window, cx),
            library: input(&saved.library, window, cx),
            output: saved.output.clone(),
            pending: None,
            check: None,
            scan: None,
        }
    }

    pub(super) fn inputs(&self) -> [&Entity<InputState>; 2] {
        [&self.engine, &self.library]
    }

    pub(super) fn value(&self, cx: &App) -> RuntimePreferences {
        RuntimePreferences {
            engine: self.engine.read(cx).value().to_string(),
            library: self.library.read(cx).value().to_string(),
            output: self.output.clone(),
        }
    }

    pub(super) fn reset(&mut self, saved: &RuntimePreferences, window: &mut Window, cx: &mut App) {
        self.invalidate();
        self.output = saved.output.clone();
        reset_input(&self.engine, &saved.engine, window, cx);
        reset_input(&self.library, &saved.library, window, cx);
    }

    fn cancel(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.cancelled.store(true, Ordering::Release);
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.cancel();
        self.check = None;
        self.scan = None;
    }

    fn start(&mut self, request: RuntimeQuery) -> Arc<AtomicBool> {
        self.cancel();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.pending = Some(Pending {
            request,
            cancelled: cancelled.clone(),
        });
        cancelled
    }

    fn finish(&mut self, token: &Arc<AtomicBool>, result: Inspection) -> bool {
        let Some(pending) = self
            .pending
            .as_ref()
            .filter(|p| Arc::ptr_eq(&p.cancelled, token))
        else {
            return false;
        };
        match pending.request {
            RuntimeQuery::Check => self.check = Some(result),
            RuntimeQuery::AudioDevices => self.scan = Some(result),
        }
        self.pending = None;
        true
    }

    fn scan_result(&self) -> Option<&RuntimeInspection> {
        self.scan.as_ref()?.as_ref().ok()
    }

    fn module_choices(&self) -> Vec<Choice> {
        let mut values = vec![Choice::Default];
        if let Some(scan) = self.scan_result() {
            values.extend(scan.report.audio_modules.iter().filter_map(|module| {
                let candidate = RealtimeOutput {
                    module: Some(module.name.clone()),
                    ..Default::default()
                };
                candidate.options().is_ok().then(|| Choice::Named {
                    id: module.name.clone(),
                    label: module_label(&module.name),
                    identity: None,
                })
            }));
        }
        values
    }

    fn device_choices(&self) -> Vec<Choice> {
        let mut values = vec![Choice::Default];
        if let Some(scan) = self.scan_result() {
            values.extend(
                scan.report
                    .audio_outputs
                    .iter()
                    .filter(|device| {
                        device.device_id != "dac"
                            && output_device_supported(&device.device_id)
                            && Some(device.module.as_str()) == self.output.module.as_deref()
                    })
                    .map(|device| Choice::Named {
                        id: device.device_id.clone(),
                        label: device_label(device),
                        identity: Some(OutputIdentity::from(device)),
                    }),
            );
        }
        values
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Choice {
    Default,
    Named {
        id: String,
        label: String,
        identity: Option<OutputIdentity>,
    },
}

impl Choice {
    fn id(&self) -> Option<&str> {
        match self {
            Self::Default => None,
            Self::Named { id, .. } => Some(id),
        }
    }

    fn identity(&self) -> Option<&OutputIdentity> {
        match self {
            Self::Named { identity, .. } => identity.as_ref(),
            Self::Default => None,
        }
    }
    fn label(&self) -> &str {
        match self {
            Self::Default => "System Default",
            Self::Named { label, .. } => label,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Module,
    Device,
}

fn module_label(name: &str) -> String {
    let friendly = match name {
        "auhal" | "coreaudio" => "CoreAudio",
        "pa_cb" => "PortAudio - Callback",
        "pa_bl" => "PortAudio - Blocking",
        "alsa" => "ALSA",
        "jack" => "JACK",
        "pulse" | "pulseaudio" => "PulseAudio",
        "wasapi" => "WASAPI",
        _ => return name.to_owned(),
    };
    format!("{friendly} ({name})")
}

fn device_label(device: &AudioOutputDevice) -> String {
    let name = if device.display_name.is_empty() {
        &device.device_id
    } else {
        &device.display_name
    };
    let mut label = format!("{name} ({})", device.device_id);
    if let Some(interface) = device
        .interface_name
        .as_ref()
        .filter(|value| *value != name)
    {
        label.push_str(&format!(" — {interface}"));
    }
    if let Some(channels) = device.max_channels {
        label.push_str(&format!(
            " — {channels} {}",
            if channels == 1 { "channel" } else { "channels" }
        ));
    }
    label
}

impl Settings {
    fn inspect_runtime(&mut self, kind: RuntimeQuery, window: &mut Window, cx: &mut Context<Self>) {
        let preferences = self.runtime.value(cx);
        let token = self.runtime.start(kind);
        let worker_token = token.clone();
        let owner = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { inspect(preferences, kind, worker_token) })
                    .await;
                let _ = cx.update(|window, cx| {
                    if crate::window_content_id(window, cx) != Some(owner.entity_id()) {
                        return;
                    }
                    let _ = owner.update(cx, |settings, cx| {
                        if settings.runtime.finish(&token, result) {
                            cx.notify();
                        }
                    });
                });
            })
            .detach();
        cx.notify();
    }

    fn select_output(
        &mut self,
        field: Field,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choices = match field {
            Field::Module => self.runtime.module_choices(),
            Field::Device => self.runtime.device_choices(),
        };
        if !choices.contains(&choice) {
            return;
        }
        match field {
            Field::Module if self.runtime.output.module.as_deref() != choice.id() => {
                self.runtime.output.module = choice.id().map(str::to_owned);
                self.runtime.output.device = "dac".into();
                self.runtime.output.identity = None;
                self.runtime.scan = None;
                self.inspect_runtime(RuntimeQuery::AudioDevices, window, cx);
            }
            Field::Module => return,
            Field::Device => {
                self.runtime.output.device = choice.id().unwrap_or("dac").into();
                self.runtime.output.identity = choice.identity().cloned();
            }
        }
        self.changed(cx);
    }

    fn audio_mode_choice(&self, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let selected = self.project_audio_mode;
        let button = Button::new("settings-project-audio-mode")
            .with_size(Size::Small)
            .outline()
            .blue_label(selected.label())
            .accessibility_label(format!("Project Audio Mode, {}", selected.label()))
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, window, _| {
                let menu = crate::menus::bounded_popup(menu, window);
                super::AudioMode::ALL.into_iter().fold(menu, |menu, mode| {
                    let owner = owner.clone();
                    menu.item(
                        crate::style::popup::item(mode.label())
                            .checked(mode == selected)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |settings, cx| {
                                    if settings.project_audio_mode == selected && selected != mode {
                                        settings.project_audio_mode = mode;
                                        settings.changed(cx);
                                    }
                                });
                            }),
                    )
                })
            });
        div().flex().flex_col().gap(unit(4.))
            .child(hint("Project Audio Mode"))
            .child(button)
            .child(hint("Applies to all projects. Always On keeps audio ready after Stop from the next compatible Play or Clip launch. Power stays independent."))
    }

    pub(super) fn runtime_engine_panel(&self, cx: &Context<Self>) -> Div {
        let busy = self.runtime.pending.is_some();
        let checking = self
            .runtime
            .pending
            .as_ref()
            .is_some_and(|p| p.request == RuntimeQuery::Check);
        div()
            .flex().flex_col().gap(unit(14.))
            .child(self.audio_mode_choice(cx))
            .child(heading("Blue Engine"))
            .child(hint("Optional overrides for realtime playback. Blank fields use the installed runtime or environment."))
            .child(text_field("settings-engine-path", "External Engine Path", &self.runtime.engine, 400.))
            .child(text_field("settings-csound-library", "Csound Library Override", &self.runtime.library, 400.))
            .child(
                div().flex().flex_wrap().gap(unit(8.))
                    .child(action("settings-runtime-bundled", "Use Default Engine", false,
                        !self.runtime.engine.read(cx).value().is_empty(),
                    ).on_click(cx.listener(|this, _, window, cx| {
                        reset_input(&this.runtime.engine, "", window, cx);
                        this.runtime.invalidate();
                        this.changed(cx);
                    })))
                    .child(action("settings-runtime-check",
                        if checking { "Checking…" } else { "Check Engine and Csound" }, true, !busy,
                    ).on_click(cx.listener(|this, _, window, cx| {
                        if this.runtime.pending.is_none() {
                            this.inspect_runtime(RuntimeQuery::Check, window, cx);
                        }
                    })).a11y_disabled(busy)),
            )
            .when_some(self.runtime.check.as_ref(), |panel, result| panel.child(check_status(result)))
    }

    pub(super) fn runtime_output_panel(&self, cx: &Context<Self>) -> Div {
        let pending = self
            .runtime
            .pending
            .as_ref()
            .is_some_and(|p| p.request == RuntimeQuery::AudioDevices);
        let busy = self.runtime.pending.is_some();
        let scan = self.runtime.scan_result();
        let module = self.runtime.output.module.as_deref();
        let device = self.runtime.output.device.as_str();
        let module_choices = self.runtime.module_choices();
        let device_choices = self.runtime.device_choices();
        let saved_missing = self.runtime.scan.is_some()
            && module.is_some()
            && (!module_choices.iter().any(|row| row.id() == module)
                || (device != "dac"
                    && !device_choices.iter().any(|row| {
                        row.id() == Some(device)
                            && row.identity() == self.runtime.output.identity.as_ref()
                    })));
        let device_name = device_choices
            .iter()
            .find(|row| {
                row.id() == Some(device) && row.identity() == self.runtime.output.identity.as_ref()
            })
            .map_or_else(
                || {
                    if device == "dac" {
                        "System Default".into()
                    } else {
                        self.runtime.output.identity.as_ref().map_or_else(
                            || device.to_owned(),
                            |id| format!("{} ({device})", id.display_name),
                        )
                    }
                },
                |row| row.label().to_owned(),
            );
        let module_name = module.map_or_else(|| "System Default".to_owned(), module_label);
        div()
            .flex().flex_col().gap(unit(12.))
            .child(heading("Audio Output"))
            .child(hint("Applies to the next managed project playback. Standalone CSD and file playback use their own output."))
            .child(
                div().flex().flex_wrap().items_center().gap(unit(8.))
                    .child(self.output_choice(Field::Module, module_name, module_choices, cx))
                    .child(self.output_choice(Field::Device, device_name, device_choices, cx)),
            )
            .child(action("settings-rescan-audio",
                if pending { "Scanning Audio Devices…" } else { "Rescan Audio Devices" }, false, !busy,
            ).on_click(cx.listener(|this, _, window, cx| {
                if this.runtime.pending.is_none() {
                    this.inspect_runtime(RuntimeQuery::AudioDevices, window, cx);
                }
            })).a11y_disabled(busy))
            .when(saved_missing, |panel| panel.child(status(
                "settings-audio-unavailable",
                "The saved module or device is unavailable. Select an available route before playing.".into(),
                true,
            )))
            .when_some(scan, |panel, report| panel.child(status(
                "settings-audio-scan-results",
                if report.report.ready {
                    format!("{} audio modules, {} output devices.", report.report.audio_modules.len(), report.report.audio_outputs.len())
                } else { report.report.message() }, !report.report.ready,
            )))
            .when_some(self.runtime.scan.as_ref().and_then(|result| result.as_ref().err()),
                |panel, error| panel.child(status("settings-audio-scan-error", error.clone(), true)))
    }

    fn output_choice(
        &self,
        field: Field,
        selected: String,
        choices: Vec<Choice>,
        cx: &Context<Self>,
    ) -> Div {
        let (id, title) = match field {
            Field::Module => ("settings-audio-module", "Audio Module"),
            Field::Device => ("settings-audio-device", "Output Device"),
        };
        let owner = cx.weak_entity();
        let value = self.runtime.value(cx);
        let accessible = format!("{title}, {selected}");
        let button = Button::new(id)
            .with_size(Size::Small)
            .outline()
            .blue_label(selected)
            .accessibility_label(accessible)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                choices.iter().fold(menu, |menu, choice| {
                    let owner = owner.clone();
                    let expected = value.clone();
                    let choice = choice.clone();
                    menu.item(
                        crate::style::popup::item(choice.label().to_owned()).on_click(
                            move |_, window, cx| {
                                let _ = owner.update(cx, |settings, cx| {
                                    if settings.runtime.value(cx) == expected {
                                        settings.select_output(field, choice.clone(), window, cx);
                                    }
                                });
                            },
                        ),
                    )
                })
            });
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(unit(4.))
            .child(hint(title))
            .child(button)
    }
}

fn heading(text: &'static str) -> Div {
    div()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(palette::EMPHASIS))
        .child(text)
}

fn hint(text: &'static str) -> Div {
    div().text_color(rgb(palette::MUTED)).child(text)
}

fn status(id: &'static str, text: String, error: bool) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(accesskit::Role::Status)
        .text_color(rgb(if error {
            palette::DANGER
        } else {
            palette::FOREGROUND
        }))
        .child(text)
}

fn check_status(result: &Inspection) -> Stateful<Div> {
    match result {
        Ok(probe) => {
            let report = &probe.report;
            let library = report
                .csound
                .loaded_path
                .as_deref()
                .or(report.csound.requested_path.as_deref())
                .map(str::to_owned)
                .or_else(|| {
                    probe
                        .library
                        .as_ref()
                        .map(|path| path.display().to_string())
                })
                .unwrap_or_else(|| "auto-discovery".into());
            let version = report.csound.major.map_or_else(
                || "unavailable".into(),
                |major| {
                    format!(
                        "{major}.{}.{}",
                        report.csound.minor.unwrap_or(0),
                        report.csound.patch.unwrap_or(0)
                    )
                },
            );
            status(
                "settings-runtime-check-result",
                format!(
                    "{}\nEngine {} · protocol {} · {}\nCsound {version} · {library}",
                    report.message(),
                    report.engine.engine_version,
                    report.engine.protocol_version,
                    probe.engine.display(),
                ),
                !report.ready,
            )
        }
        Err(error) => status("settings-runtime-check-result", error.clone(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::RuntimeQuery;
    use gpui_kit::{self as gpui, TestAppContext};
    use std::sync::atomic::Ordering;

    #[gpui::test]
    fn late_runtime_checks_cannot_replace_a_newer_report_or_reset(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let (mut view, settings) = super::super::tests::open(cx);
        view.update(|_, cx| {
            settings.update(cx, |settings, _| {
                let state = &mut settings.runtime;
                let stale = state.start(RuntimeQuery::AudioDevices);
                let current = state.start(RuntimeQuery::Check);
                assert!(stale.load(Ordering::Acquire));
                assert!(!state.finish(&stale, Err("stale scan".into())));
                assert!(state.scan.is_none());
                assert!(state.finish(&current, Err("current check".into())));
                assert!(matches!(&state.check, Some(Err(message)) if message == "current check"));
                let scan = state.start(RuntimeQuery::AudioDevices);
                state.invalidate();
                assert!(scan.load(Ordering::Acquire));
                assert!(!state.finish(&scan, Err("late after settings changed".into())));
                assert!(state.check.is_none() && state.scan.is_none());
            });
        });
    }
}
