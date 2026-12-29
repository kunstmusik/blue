//! One explicit device choice grants connection at Apply and on future launches.
//! Discovery only updates the settings draft. The application owns the ports.
use super::{Section, Settings, view::action};
use crate::{
    style::{palette, unit},
    workbench::{
        MidiDeviceSummary, MidiState, device_labels, discover_midi_preferences,
        midi_discovery_supported, midi_state, retry_midi,
    },
};
use gpui_kit::{
    base::A11yDisabledExt as _,
    component::{Disableable, checkbox::Checkbox},
    prelude::FluentBuilder as _,
    *,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct MidiPreferenceKey(String);

impl MidiPreferenceKey {
    pub(crate) fn core_midi(id: u32) -> Option<Self> {
        (id != 0).then(|| Self(format!("coremidi:{id}")))
    }

    pub(crate) fn from_backend(id: &str) -> Option<Self> {
        if cfg!(target_os = "macos") {
            return Self::core_midi(id.parse().ok()?);
        }
        let backend = if cfg!(target_os = "windows") {
            "winmm"
        } else {
            "alsa"
        };
        let key = Self(format!("{backend}:{id}"));
        key.valid().then_some(key)
    }

    fn valid(&self) -> bool {
        if let Some(id) = self
            .0
            .strip_prefix("winmm:")
            .or_else(|| self.0.strip_prefix("alsa:"))
        {
            return !id.trim().is_empty() && id.len() <= 1024 && !id.contains(char::is_control);
        }
        self.0
            .strip_prefix("coremidi:")
            .and_then(|id| id.parse().ok())
            .and_then(Self::core_midi)
            .as_ref()
            == Some(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    name: String,
    enabled: bool,
    // Version 1 profiles enabled all discovered devices by default. Only an
    // explicit startup choice grants permission to listen. Keep wire compatibility.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    startup: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct MidiPreferences(
    #[serde(deserialize_with = "unique_devices")] BTreeMap<MidiPreferenceKey, Choice>,
);

fn unique_devices<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<MidiPreferenceKey, Choice>, D::Error> {
    struct Devices;
    impl<'de> serde::de::Visitor<'de> for Devices {
        type Value = BTreeMap<MidiPreferenceKey, Choice>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("MIDI preferences with unique device IDs")
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut devices = BTreeMap::new();
            while let Some((key, choice)) = map.next_entry()? {
                if devices.insert(key, choice).is_some() {
                    return Err(serde::de::Error::custom(
                        "Duplicate MIDI preference identity",
                    ));
                }
            }
            Ok(devices)
        }
    }
    deserializer.deserialize_map(Devices)
}

impl MidiPreferences {
    pub(crate) fn eligible_label(name: &str) -> bool {
        !name.eq_ignore_ascii_case("MIDI Input") && device_name(name) == name
    }

    // Bound simultaneous native workers.
    pub(crate) const MAX_ENABLED: usize = 8;

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.enabled().count() > Self::MAX_ENABLED {
            return Err(format!("Choose at most {} MIDI inputs.", Self::MAX_ENABLED));
        }
        if self.0.iter().all(|(key, choice)| {
            key.valid()
                && (!choice.startup || (choice.enabled && Self::eligible_label(&choice.name)))
                && !choice.name.trim().is_empty()
                && !choice.name.contains(char::is_control)
        }) {
            Ok(())
        } else {
            Err("MIDI settings include an invalid device identity or label.".into())
        }
    }

    pub(crate) fn enabled(&self) -> impl Iterator<Item = (&MidiPreferenceKey, &str)> {
        self.0
            .iter()
            .filter(|(_, choice)| choice.enabled && choice.startup)
            .map(|(key, choice)| (key, choice.name.as_str()))
    }
}

enum Discovery {
    Unscanned,
    Scanning,
    Available(Vec<MidiDeviceSummary>),
    Failed(String),
}

struct Row {
    key: MidiPreferenceKey,
    name: String,
    enabled: bool,
    available: bool,
    selectable: bool,
}

pub(super) struct MidiFields {
    preferences: MidiPreferences,
    discovery: Discovery,
    rows: Vec<Row>,
}

impl MidiFields {
    pub(super) fn new(preferences: &MidiPreferences) -> Self {
        let mut fields = Self {
            preferences: preferences.clone(),
            discovery: Discovery::Unscanned,
            rows: Vec::new(),
        };
        fields.refresh_rows();
        fields
    }

    pub(super) fn value(&self) -> MidiPreferences {
        self.preferences.clone()
    }

    pub(super) fn reset(&mut self, preferences: &MidiPreferences) {
        self.preferences = preferences.clone();
        self.refresh_rows();
    }

    fn scanning(&self) -> bool {
        matches!(self.discovery, Discovery::Scanning)
    }

    fn begin_scan(&mut self) {
        self.discovery = Discovery::Scanning;
    }

    fn finish_scan(&mut self, result: Result<Vec<MidiDeviceSummary>, String>) {
        self.discovery = match result {
            Ok(devices)
                if {
                    let mut ids = std::collections::BTreeSet::new();
                    devices.iter().any(|device| !ids.insert(&device.key))
                } =>
            {
                Discovery::Failed(
                    "Duplicate MIDI input identity. Reconnect the devices and scan again.".into(),
                )
            }
            Ok(devices) => Discovery::Available(devices),
            Err(error) => Discovery::Failed(error),
        };
        self.refresh_rows();
    }

    fn set_enabled(&mut self, key: MidiPreferenceKey, enabled: bool) {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else {
            return;
        };
        if row.enabled == enabled || (enabled && !row.selectable) {
            return;
        }
        self.preferences.0.insert(
            key,
            Choice {
                name: row.name.clone(),
                enabled,
                startup: enabled,
            },
        );
        self.refresh_rows();
    }

    fn refresh_rows(&mut self) {
        let devices: &[_] = match &self.discovery {
            Discovery::Available(devices) => devices,
            _ => &[],
        };
        let mut missing = self.preferences.0.clone();
        let mut rows = Vec::with_capacity(devices.len() + missing.len());
        for device in devices {
            let saved = missing.remove(&device.key);
            let name = device_name(&device.name);
            rows.push(Row {
                key: device.key.clone(),
                selectable: MidiPreferences::eligible_label(&device.name),
                name,
                enabled: saved.is_some_and(|choice| choice.enabled && choice.startup),
                available: true,
            });
        }
        for (key, choice) in missing {
            rows.push(Row {
                key,
                name: choice.name,
                enabled: choice.enabled && choice.startup,
                available: false,
                selectable: false,
            });
        }
        self.rows = rows;
    }

    // Reserve the exact labels shown in the transport, including missing
    // inputs, before numbering any additional devices discovered in Settings.
    fn labels(&self, committed: &MidiPreferences) -> Vec<String> {
        let enabled: Vec<_> = committed.enabled().collect();
        let labels = device_labels(enabled.iter().map(|(_, name)| *name));
        let mut used: std::collections::BTreeSet<_> = labels.iter().cloned().collect();
        let assigned: BTreeMap<_, _> = enabled.into_iter().zip(labels).collect();
        let candidates = device_labels(self.rows.iter().map(|row| row.name.as_str()));
        self.rows
            .iter()
            .zip(candidates)
            .map(|(row, candidate)| {
                if let Some(label) = assigned.get(&(&row.key, row.name.as_str())) {
                    return label.clone();
                }
                if used.insert(candidate.clone()) {
                    return candidate;
                }
                let mut ordinal = 1;
                loop {
                    let label = format!("{} ({ordinal})", row.name);
                    if used.insert(label.clone()) {
                        return label;
                    }
                    ordinal += 1;
                }
            })
            .collect()
    }

    fn status(&self) -> (&str, bool) {
        match &self.discovery {
            Discovery::Failed(error) => (error, true),
            Discovery::Scanning => ("Looking for MIDI inputs…", false),
            Discovery::Available(devices) if devices.is_empty() => {
                ("No MIDI input devices found.", false)
            }
            _ if !midi_discovery_supported() => {
                ("MIDI discovery is unavailable on this platform.", false)
            }
            _ if cfg!(target_os = "linux") => (
                "Apply to remember ALSA ports by address and name. An identical device can reuse a port.",
                false,
            ),
            _ => (
                "Choose up to eight inputs. Apply to connect and remember them.",
                false,
            ),
        }
    }

    fn row_status(
        &self,
        row: &Row,
        state: Option<MidiState>,
        committed: &MidiPreferences,
    ) -> String {
        if row.available
            && row.enabled
            && self
                .preferences
                .0
                .get(&row.key)
                .is_some_and(|choice| choice.name != row.name)
        {
            return "Name changed. Disable and reselect.".into();
        }
        if row.available
            && committed
                .enabled()
                .any(|(key, name)| key == &row.key && name != row.name)
        {
            return if row.enabled {
                "Apply to connect".into()
            } else {
                "Apply to disconnect".into()
            };
        }
        match state {
            Some(MidiState::Listening) => "Connected".into(),
            Some(MidiState::Connecting) => "Connecting…".into(),
            Some(MidiState::Rejected(error)) => format!("Connected. {error}"),
            Some(MidiState::Ended(error)) => error,
            None => self.availability(row).into(),
        }
    }

    fn availability(&self, row: &Row) -> &'static str {
        if row.available {
            if !row.selectable {
                return "Check device name";
            }
            "Available"
        } else if matches!(self.discovery, Discovery::Available(_)) {
            "Disconnected"
        } else {
            "Awaiting scan"
        }
    }
}

fn device_name(name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(256)
        .collect();
    if name.is_empty() {
        "MIDI Input".into()
    } else {
        name
    }
}

impl Settings {
    pub(super) fn discover_midi(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.midi.discovery, Discovery::Unscanned) {
            self.scan_midi(window, cx);
        }
    }

    fn scan_midi(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.section != Section::Midi || self.midi.scanning() || !midi_discovery_supported() {
            return;
        }
        self.midi.begin_scan();
        let task = discover_midi_preferences(cx.background_executor());
        cx.spawn_in(window, async move |settings, cx| {
            let result = task.await;
            _ = settings.update_in(cx, |settings, window, cx| {
                if crate::window_content_id(window, cx) == Some(cx.entity_id())
                    && settings.midi.scanning()
                {
                    settings.midi.finish_scan(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn midi_panel(&self, wide: bool, cx: &Context<Self>) -> impl IntoElement {
        let (status, error) = self.midi.status();
        let can_scan = !self.midi.scanning() && midi_discovery_supported();
        let status = div()
            .id("settings-midi-status")
            .debug_selector(|| "settings-midi-status".into())
            .role(if error {
                accesskit::Role::Alert
            } else {
                accesskit::Role::Status
            })
            .text_color(rgb(if error {
                palette::DANGER
            } else {
                palette::MUTED
            }))
            .child(status.to_owned());
        let rescan = action("settings-midi-rescan", "Rescan", false, can_scan)
            .when(can_scan, |button| {
                button.on_click(cx.listener(|this, _, window, cx| {
                    // Retry only failures present at the explicit press. A
                    // later discovery result has no authority to reopen ports.
                    for (key, name) in super::midi_preferences(cx).enabled() {
                        if this
                            .midi
                            .preferences
                            .enabled()
                            .any(|grant| grant == (key, name))
                            && matches!(midi_state(key, cx), Some(MidiState::Ended(_)))
                        {
                            retry_midi(key.clone(), cx);
                        }
                    }
                    this.scan_midi(window, cx);
                }))
            })
            .a11y_disabled(!can_scan);
        let table_row = || {
            div()
                .flex()
                .items_center()
                .gap(unit(12.))
                .px(unit(12.))
                .py(unit(8.))
        };
        let status_column = || {
            div()
                .w(unit(142.))
                .flex_none()
                .text_color(rgb(palette::MUTED))
        };
        let heading = table_row()
            .bg(rgb(palette::SURFACE))
            .text_color(rgb(palette::MUTED))
            .font_weight(FontWeight::MEDIUM)
            .child(div().flex_1().child("Enabled device"))
            .child(
                status_column()
                    .flex()
                    .items_center()
                    .gap(unit(6.))
                    .child("Status")
                    .child(div().size(unit(7.)).rounded_full().bg(rgb(
                        if crate::workbench::midi_activity(cx) {
                            palette::SYNTAX_VALID
                        } else {
                            palette::BORDER
                        },
                    ))),
            );
        let full = self.midi.preferences.enabled().count() >= MidiPreferences::MAX_ENABLED;
        let labels = self.midi.labels(&self.saved.midi);
        let rows = self
            .midi
            .rows
            .iter()
            .zip(labels)
            .enumerate()
            .map(|(index, (row, label))| {
                let key = row.key.clone();
                let name = row.name.clone();
                let enabled = Checkbox::new(("settings-midi-enabled", index))
                    .debug_selector(move || format!("settings-midi-enabled-{index}"))
                    .accessibility_label(format!("Enable {label}"))
                    .checked(row.enabled)
                    .disabled(!row.enabled && (full || !row.selectable))
                    .focus_visible(|style| style.bg(rgba(palette::SELECTION)))
                    .child(div().min_w_0().truncate().child(label))
                    .on_click(cx.listener(move |settings, enabled, _, cx| {
                        if !settings
                            .midi
                            .rows
                            .iter()
                            .any(|r| r.key == key && r.name == name)
                        {
                            return;
                        }
                        settings.midi.set_enabled(key.clone(), *enabled);
                        settings.changed(cx);
                    }));
                let status = self
                    .midi
                    .row_status(row, midi_state(&row.key, cx), &self.saved.midi);
                let line = table_row().border_t_1().border_color(rgb(palette::BORDER));
                if wide {
                    line.child(div().flex_1().min_w_0().overflow_hidden().child(enabled))
                        .child(status_column().child(status))
                } else {
                    line.flex_col()
                        .items_start()
                        .gap(unit(6.))
                        .child(enabled)
                        .child(div().text_color(rgb(palette::MUTED)).child(status))
                }
            });
        div()
            .flex()
            .flex_col()
            .gap(unit(12.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(unit(8.))
                    .child(status)
                    .child(rescan),
            )
            .when(!self.midi.rows.is_empty(), |panel| {
                panel.child(
                    div()
                        .flex()
                        .flex_col()
                        .rounded(unit(6.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .bg(rgb(palette::LIST_BACKGROUND))
                        .when(wide, |table| table.child(heading))
                        .children(rows),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::{self as gpui, TestAppContext, VisualTestContext};

    fn device(id: u32) -> MidiDeviceSummary {
        MidiDeviceSummary {
            key: MidiPreferenceKey::core_midi(id).unwrap(),
            name: "Piano".into(),
        }
    }

    #[test]
    fn transport_labels_survive_a_missing_first_device_and_a_disabled_namesake() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        fields.finish_scan(Ok(vec![device(1), device(2)]));
        fields.set_enabled(device(1).key, true);
        fields.set_enabled(device(2).key, true);
        let saved = fields.value();
        fields.finish_scan(Ok(vec![device(3), device(2)]));
        assert_eq!(
            fields.labels(&saved),
            ["Piano (3)", "Piano (2)", "Piano (1)"]
        );
        fields.set_enabled(device(2).key, false);
        assert_eq!(
            fields.labels(&saved),
            ["Piano (3)", "Piano (2)", "Piano (1)"]
        );
    }

    #[test]
    fn scans_preserve_the_choice_and_keep_duplicate_labels_distinct() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        let [first, second] = [device(12), device(13)];
        fields.begin_scan();
        fields.finish_scan(Ok(vec![first.clone(), second.clone()]));
        let labels = fields.labels(&MidiPreferences::default());
        assert_ne!(labels[0], labels[1]);
        assert_eq!(fields.value(), MidiPreferences::default());
        assert!(fields.rows.iter().all(|row| !row.enabled));
        fields.set_enabled(first.key.clone(), true);
        let preferences = fields.value();
        assert_eq!(
            preferences.enabled().collect::<Vec<_>>(),
            [(&first.key, "Piano")]
        );
        assert_eq!(fields.availability(&fields.rows[0]), "Available");

        fields.begin_scan();
        assert_eq!(fields.availability(&fields.rows[0]), "Available");
        fields.finish_scan(Ok(vec![second.clone()]));
        assert_eq!(fields.availability(&fields.rows[1]), "Disconnected");
        assert!(fields.rows[1].enabled);
        assert_eq!(fields.value(), preferences);
        fields.begin_scan();
        fields.finish_scan(Err("Access denied".into()));
        assert_eq!(fields.status(), ("Access denied", true));
        assert_eq!(fields.availability(&fields.rows[0]), "Awaiting scan");
        assert_eq!(fields.value(), preferences);

        fields.begin_scan();
        fields.finish_scan(Ok(vec![second, first]));
        assert!(fields.rows[1].enabled);
        fields.reset(&MidiPreferences::default());
        assert!(fields.rows.iter().all(|row| !row.enabled));
        assert!(fields.rows.iter().all(|row| row.available));
    }

    #[gpui::test]
    fn cancel_and_failed_apply_preserve_saved_midi_choices(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        cx.update(|cx| {
            super::super::store::install_at(path.clone(), cx);
            super::super::show(cx);
        });
        cx.run_until_parked();
        let handle = cx.read(|cx| cx.global::<super::super::SettingsWindow>().0.unwrap());
        let mut view = VisualTestContext::from_window(handle, cx);
        let controller = device(12);
        let key = controller.key.clone();
        let settings = view.update(|window, cx| {
            let root = window
                .root::<gpui_kit::component::Root>()
                .flatten()
                .unwrap();
            root.read(cx).view().clone().downcast::<Settings>().unwrap()
        });
        view.update(|window, cx| {
            settings.update(cx, |settings, cx| {
                settings.section = Section::Midi;
                settings.midi.begin_scan();
                settings.midi.finish_scan(Ok(vec![controller.clone()]));
                settings.midi.set_enabled(key.clone(), true);
                assert!(settings.draft(cx).midi.enabled().next().is_some());
                assert!(super::super::current(cx).midi.enabled().next().is_none());
                settings.cancel(window, cx);
                assert!(settings.draft(cx).midi.enabled().next().is_none());
                assert!(settings.midi.rows[0].available);

                settings.midi.set_enabled(key.clone(), true);
                assert!(settings.apply(window, cx));
                assert!(super::super::current(cx).midi.enabled().next().is_some());
            });
        });

        let mut competing = std::fs::read(&path).unwrap();
        cx.update(|cx| super::super::store::install_at(path.clone(), cx));
        cx.read(|cx| assert!(super::super::current(cx).midi.enabled().next().is_some()));
        competing.push(b'\n');
        std::fs::write(&path, competing).unwrap();
        view.update(|window, cx| {
            settings.update(cx, |settings, cx| {
                settings.midi.set_enabled(key.clone(), false);
                assert!(!settings.apply(window, cx));
                assert!(settings.draft(cx).midi.enabled().next().is_none());
                assert!(super::super::current(cx).midi.enabled().next().is_some());
                settings.cancel(window, cx);
                assert!(settings.draft(cx).midi.enabled().next().is_some());
            });
        });
    }

    #[gpui::test]
    fn apply_starts_one_service_input_without_a_project_and_disable_retires_it(
        cx: &mut TestAppContext,
    ) {
        crate::test_support::init(cx);
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            super::super::store::install_at(dir.path().join("settings.json"), cx);
            crate::workbench::install_midi(cx);
        });
        let (mut view, settings) = super::super::tests::open(cx);
        let source = device(12);
        let key = source.key.clone();
        view.update(|window, cx| {
            settings.update(cx, |s, cx| {
                s.section = Section::Midi;
                s.midi.finish_scan(Ok(vec![source]));
                s.midi.set_enabled(key.clone(), true);
                assert!(midi_state(&key, cx).is_none());
                assert!(s.apply(window, cx));
            });
        });
        view.run_until_parked();
        // Test builds never access hardware. The application has nevertheless
        // created the input from the published settings without a MIDI panel.
        assert!(cx.read(|cx| midi_state(&key, cx).is_some()));
        assert!(view.debug_bounds("settings-midi-enabled-0").is_some());
        assert!(view.debug_bounds("settings-midi-startup-0").is_none());
        view.update(|window, cx| {
            settings.update(cx, |s, cx| {
                s.midi.set_enabled(key.clone(), false);
                assert!(midi_state(&key, cx).is_some());
                assert!(s.apply(window, cx));
            });
        });
        view.run_until_parked();
        assert!(cx.read(|cx| midi_state(&key, cx).is_none()));
    }

    #[test]
    fn portable_preferences_ignore_endpoint_handles_and_require_a_valid_key() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        let device = device(u32::MAX);
        fields.begin_scan();
        fields.finish_scan(Ok(vec![device.clone()]));
        fields.set_enabled(device.key.clone(), true);
        let stored = serde_json::to_string(&fields.value()).unwrap();
        let reopened: MidiPreferences = serde_json::from_str(&stored).unwrap();
        assert_eq!(reopened, fields.value());
        assert!(reopened.validate().is_ok());
        assert_eq!(reopened.enabled().count(), 1);

        let invalid = stored.replace("coremidi:4294967295", "coremidi:0");
        let invalid: MidiPreferences = serde_json::from_str(&invalid).unwrap();
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn consent_requires_a_unique_scan_and_can_be_revoked_offline() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        let source = device(12);
        let key = source.key.clone();
        fields.finish_scan(Ok(vec![source.clone(), source.clone()]));
        assert!(fields.status().1);
        fields.set_enabled(key.clone(), true);
        assert_eq!(fields.value(), MidiPreferences::default());
        fields.finish_scan(Ok(vec![source]));
        fields.set_enabled(key.clone(), true);
        assert_eq!(fields.value().enabled().count(), 1);
        fields.finish_scan(Err("Denied".into()));
        fields.set_enabled(key.clone(), false);
        fields.set_enabled(key, true);
        assert_eq!(fields.value().enabled().count(), 0);
    }

    #[test]
    fn duplicate_preferences_cannot_grant_consent_in_either_order() {
        let manual = r#""coremidi:12":{"name":"Piano","enabled":true}"#;
        let saved = r#""coremidi:12":{"name":"Piano","enabled":true,"startup":true}"#;
        for (first, second) in [(manual, saved), (saved, manual)] {
            let json = format!("{{{first},{second}}}");
            assert!(
                serde_json::from_str::<MidiPreferences>(&json)
                    .unwrap_err()
                    .to_string()
                    .contains("Duplicate MIDI")
            );
        }
        for label in ["", "  ", "MIDI input", "MIDI Input"] {
            assert!(!MidiPreferences::eligible_label(label));
        }
    }

    #[test]
    fn startup_workers_are_bounded_by_callback_capacity() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        fields.finish_scan(Ok((1..=9).map(device).collect()));
        for id in 1..=8 {
            fields.set_enabled(device(id).key, true);
        }
        assert!(fields.value().validate().is_ok());
        fields.set_enabled(device(9).key, true);
        assert!(fields.value().validate().is_err());
    }

    #[test]
    fn a_renamed_input_cannot_inherit_connected_status_or_consent() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        let mut input = device(1);
        fields.finish_scan(Ok(vec![input.clone()]));
        fields.set_enabled(input.key.clone(), true);
        let committed = fields.value();
        assert_eq!(
            fields.row_status(&fields.rows[0], Some(MidiState::Listening), &committed),
            "Connected"
        );
        input.name = "Other".into();
        fields.finish_scan(Ok(vec![input.clone()]));
        assert!(
            fields
                .row_status(&fields.rows[0], Some(MidiState::Listening), &committed)
                .contains("Name changed")
        );
        assert_eq!(fields.value().enabled().next().unwrap().1, "Piano");
        fields.set_enabled(input.key.clone(), false);
        fields.set_enabled(input.key, true);
        assert_eq!(fields.value().enabled().next().unwrap().1, "Other");
        assert_eq!(
            fields.row_status(&fields.rows[0], Some(MidiState::Listening), &committed),
            "Apply to connect"
        );
    }

    #[test]
    fn only_explicit_legacy_startup_choices_authorize_input() {
        let preferences: MidiPreferences = serde_json::from_str(
            r#"{
            "coremidi:12":{"name":"Piano","enabled":true},
            "coremidi:13":{"name":"Piano","enabled":true,"startup":true},
            "coremidi:14":{"name":"Piano","enabled":false}
        }"#,
        )
        .unwrap();
        let fields = MidiFields::new(&preferences);
        assert_eq!(
            fields.preferences.enabled().collect::<Vec<_>>(),
            [(&device(13).key, "Piano")]
        );
        assert_eq!(
            fields.rows.iter().map(|r| r.enabled).collect::<Vec<_>>(),
            [false, true, false]
        );
    }
}
