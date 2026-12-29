//! Saved eligibility and the latest explicit discovery are independent.
//! Port connections belong to the project MIDI Input pane.
use super::{Section, Settings, view::action};
use crate::{
    style::{palette, unit},
    workbench::{
        MidiDeviceSummary, device_labels, discover_midi_preferences, midi_discovery_supported,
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
    pub(crate) fn startup_label(name: &str) -> bool {
        !name.eq_ignore_ascii_case("MIDI Input") && device_name(name) == name
    }

    // Bound simultaneous workers to the existing CoreMIDI callback capacity.
    const MAX_STARTUP: usize = 8;

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.startup().count() > Self::MAX_STARTUP {
            return Err(format!(
                "Choose at most {} MIDI inputs for startup.",
                Self::MAX_STARTUP
            ));
        }
        if self.0.iter().all(|(key, choice)| {
            key.valid()
                && (!choice.startup || (choice.enabled && Self::startup_label(&choice.name)))
                && !choice.name.trim().is_empty()
                && !choice.name.contains(char::is_control)
        }) {
            Ok(())
        } else {
            Err("MIDI settings include an invalid device identity or label.".into())
        }
    }

    pub(crate) fn startup(&self) -> impl Iterator<Item = (&MidiPreferenceKey, &str)> {
        self.0
            .iter()
            .filter(|(_, choice)| choice.enabled && choice.startup)
            .map(|(key, choice)| (key, choice.name.as_str()))
    }

    pub(crate) fn allows(&self, key: Option<&MidiPreferenceKey>) -> bool {
        key.and_then(|key| self.0.get(key))
            .is_none_or(|choice| choice.enabled)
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
    label: String,
    enabled: bool,
    available: bool,
    startup: bool,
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
        self.refresh_rows();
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
        if row.enabled == enabled {
            return;
        }
        self.preferences.0.insert(
            key,
            Choice {
                name: row.name.clone(),
                enabled,
                startup: false,
            },
        );
        self.refresh_rows();
    }

    fn set_startup(&mut self, key: MidiPreferenceKey, startup: bool) {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else {
            return;
        };
        if row.startup == startup || (startup && (!row.enabled || !row.selectable)) {
            return;
        }
        if startup {
            self.preferences.0.insert(
                key,
                Choice {
                    name: row.name.clone(),
                    enabled: true,
                    startup: true,
                },
            );
        } else if let Some(choice) = self.preferences.0.get_mut(&key) {
            choice.startup = false;
        }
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
                selectable: MidiPreferences::startup_label(&device.name),
                name,
                label: String::new(),
                startup: saved.as_ref().is_some_and(|choice| choice.startup),
                enabled: saved.is_none_or(|choice| choice.enabled),
                available: true,
            });
        }
        for (key, choice) in missing {
            rows.push(Row {
                key,
                name: choice.name,
                label: String::new(),
                enabled: choice.enabled,
                available: false,
                startup: choice.startup,
                selectable: false,
            });
        }
        let labels = device_labels(rows.iter().map(|row| row.name.as_str()));
        for (row, label) in rows.iter_mut().zip(labels) {
            row.label = label;
        }
        self.rows = rows;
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
            _ => (
                "Connect to an enabled device from the project’s MIDI Input panel.",
                false,
            ),
        }
    }

    fn availability(&self, row: &Row) -> &'static str {
        if row.available {
            if !row.selectable {
                return "Manual connection only";
            }
            if row.startup
                && self
                    .preferences
                    .0
                    .get(&row.key)
                    .is_none_or(|choice| choice.name != row.name)
            {
                return "Name changed — reselect for startup";
            }
            "Available"
        } else if matches!(self.discovery, Discovery::Available(_)) {
            "Unavailable"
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
    fn rescan_midi(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.section != Section::Midi || self.midi.scanning() || !midi_discovery_supported() {
            return;
        }
        super::take_midi_startup(cx);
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
                button.on_click(cx.listener(|this, _, window, cx| this.rescan_midi(window, cx)))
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
        let startup_column = || div().w(unit(128.)).flex_none();
        let heading = table_row()
            .bg(rgb(palette::SURFACE))
            .text_color(rgb(palette::MUTED))
            .font_weight(FontWeight::MEDIUM)
            .child(div().flex_1().child("Enabled device"))
            .child(status_column().child("Status"))
            .child(startup_column().child("Connect at startup"));
        let full = self.midi.preferences.startup().count() >= MidiPreferences::MAX_STARTUP;
        let rows = self.midi.rows.iter().enumerate().map(|(index, row)| {
            let key = row.key.clone();
            let startup_key = key.clone();
            let startup = Checkbox::new(("settings-midi-startup", index))
                .debug_selector(move || format!("settings-midi-startup-{index}"))
                .accessibility_label(format!("Connect {} at startup", row.label))
                .checked(row.startup)
                .disabled(!row.startup && (full || !row.enabled || !row.selectable))
                .focus_visible(|style| style.bg(rgba(palette::SELECTION)))
                .when(!wide, |button| button.child("Connect at startup"))
                .on_click(cx.listener(move |settings, checked, _, cx| {
                    settings.midi.set_startup(startup_key.clone(), *checked);
                    settings.changed(cx);
                }));
            let enabled = Checkbox::new(("settings-midi-enabled", index))
                .debug_selector(move || format!("settings-midi-enabled-{index}"))
                .accessibility_label(format!("Enable {}", row.label))
                .checked(row.enabled)
                .focus_visible(|style| style.bg(rgba(palette::SELECTION)))
                .child(div().min_w_0().truncate().child(row.label.clone()))
                .on_click(cx.listener(move |settings, enabled, _, cx| {
                    settings.midi.set_enabled(key.clone(), *enabled);
                    settings.changed(cx);
                }));
            let status = self.midi.availability(row);
            let line = table_row().border_t_1().border_color(rgb(palette::BORDER));
            if wide {
                line.child(div().flex_1().min_w_0().overflow_hidden().child(enabled))
                    .child(status_column().child(status))
                    .child(startup_column().child(startup))
            } else {
                line.flex_col()
                    .items_start()
                    .gap(unit(6.))
                    .child(enabled)
                    .child(div().text_color(rgb(palette::MUTED)).child(status))
                    .child(startup)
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
                ).child(div().text_color(rgb(palette::MUTED)).child(
                    format!("Choose up to {} inputs. Only the first project with MIDI Input active and Project Audio ready connects, once per launch across all windows. A manual scan cancels automatic connection for this launch. Reconnect manually after a disconnect.", MidiPreferences::MAX_STARTUP)
                ))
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
    fn scans_preserve_the_choice_and_keep_duplicate_labels_distinct() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        let [first, second] = [device(12), device(13)];
        fields.begin_scan();
        fields.finish_scan(Ok(vec![first.clone(), second.clone()]));
        assert_ne!(fields.rows[0].label, fields.rows[1].label);
        assert_eq!(fields.value(), MidiPreferences::default());
        fields.set_enabled(first.key.clone(), false);
        let preferences = fields.value();
        assert!(!preferences.allows(Some(&first.key)));
        assert!(preferences.allows(Some(&second.key)));
        assert_eq!(fields.availability(&fields.rows[0]), "Available");

        fields.begin_scan();
        assert_eq!(fields.availability(&fields.rows[0]), "Awaiting scan");
        fields.finish_scan(Ok(vec![second.clone()]));
        assert_eq!(fields.availability(&fields.rows[1]), "Unavailable");
        assert!(!fields.rows[1].enabled);
        assert_eq!(fields.value(), preferences);
        fields.begin_scan();
        fields.finish_scan(Err("Access denied".into()));
        assert_eq!(fields.status(), ("Access denied", true));
        assert_eq!(fields.availability(&fields.rows[0]), "Awaiting scan");
        assert_eq!(fields.value(), preferences);

        fields.begin_scan();
        fields.finish_scan(Ok(vec![second, first]));
        assert!(!fields.rows[1].enabled);
        fields.reset(&MidiPreferences::default());
        assert!(fields.rows.iter().all(|row| row.enabled));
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
                settings.midi.set_enabled(key.clone(), false);
                assert!(!settings.draft(cx).midi.allows(Some(&key)));
                assert!(super::super::current(cx).midi.allows(Some(&key)));
                settings.cancel(window, cx);
                assert!(settings.draft(cx).midi.allows(Some(&key)));
                assert!(settings.midi.rows[0].available);

                settings.midi.set_enabled(key.clone(), false);
                assert!(settings.apply(window, cx));
                assert!(!super::super::current(cx).midi.allows(Some(&key)));
            });
        });

        let mut competing = std::fs::read(&path).unwrap();
        cx.update(|cx| super::super::store::install_at(path.clone(), cx));
        cx.read(|cx| assert!(!super::super::current(cx).midi.allows(Some(&key))));
        competing.push(b'\n');
        std::fs::write(&path, competing).unwrap();
        view.update(|window, cx| {
            settings.update(cx, |settings, cx| {
                settings.midi.set_enabled(key.clone(), true);
                assert!(!settings.apply(window, cx));
                assert!(settings.draft(cx).midi.allows(Some(&key)));
                assert!(!super::super::current(cx).midi.allows(Some(&key)));
                settings.cancel(window, cx);
                assert!(!settings.draft(cx).midi.allows(Some(&key)));
            });
        });
    }

    #[test]
    fn portable_preferences_ignore_endpoint_handles_and_require_a_valid_key() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        let device = device(u32::MAX);
        fields.begin_scan();
        fields.finish_scan(Ok(vec![device.clone()]));
        fields.set_enabled(device.key.clone(), false);
        let stored = serde_json::to_string(&fields.value()).unwrap();
        let reopened: MidiPreferences = serde_json::from_str(&stored).unwrap();
        assert_eq!(reopened, fields.value());
        assert!(reopened.validate().is_ok());
        assert!(!reopened.allows(Some(&device.key)));
        assert!(reopened.allows(None));

        let invalid = stored.replace("coremidi:4294967295", "coremidi:0");
        let invalid: MidiPreferences = serde_json::from_str(&invalid).unwrap();
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn startup_consent_requires_an_enabled_unambiguous_scan_and_can_be_revoked_offline() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        let source = device(12);
        let key = source.key.clone();
        fields.finish_scan(Ok(vec![source.clone(), source.clone()]));
        assert!(fields.status().1);
        fields.set_startup(key.clone(), true);
        assert_eq!(fields.value(), MidiPreferences::default());
        fields.finish_scan(Ok(vec![source.clone()]));
        fields.set_enabled(key.clone(), false);
        fields.set_startup(key.clone(), true);
        assert_eq!(fields.value().startup().count(), 0);
        fields.set_enabled(key.clone(), true);
        assert_eq!(fields.value().startup().count(), 0);
        fields.set_startup(key.clone(), true);
        assert_eq!(fields.value().startup().count(), 1);
        fields.finish_scan(Err("Denied".into()));
        fields.set_startup(key.clone(), false);
        fields.set_startup(key.clone(), true);
        assert_eq!(fields.value().startup().count(), 0);
        fields.finish_scan(Ok(vec![source]));
        fields.set_startup(key.clone(), true);
        fields.set_enabled(key.clone(), false);
        fields.set_enabled(key, true);
        assert_eq!(fields.value().startup().count(), 0);
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[gpui::test]
    fn failed_manual_settings_rescan_consumes_startup(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        cx.update(|cx| {
            super::super::store::install_at(path.clone(), cx);
            let mut defaults = super::super::current(cx);
            defaults.midi = serde_json::from_str(
                r#"{"coremidi:12":{"name":"Piano","enabled":true,"startup":true}}"#,
            )
            .unwrap();
            super::super::store::save(&defaults, cx).unwrap();
            super::super::store::install_at(path, cx);
            super::super::show(cx);
        });
        cx.run_until_parked();
        let handle = cx.read(|cx| cx.global::<super::super::SettingsWindow>().0.unwrap());
        let mut view = VisualTestContext::from_window(handle, cx);
        let settings = view.update(|window, cx| {
            let root = window
                .root::<gpui_kit::component::Root>()
                .flatten()
                .unwrap();
            let settings = root.read(cx).view().clone().downcast::<Settings>().unwrap();
            settings.update(cx, |settings, cx| {
                settings.section = Section::Midi;
                assert!(super::super::midi_startup_pending(cx));
                settings.rescan_midi(window, cx);
                assert!(!super::super::midi_startup_pending(cx));
            });
            settings
        });
        view.run_until_parked();
        view.read(|cx| {
            assert!(settings.read(cx).midi.status().1);
            assert!(!super::super::midi_startup_pending(cx));
            assert_eq!(super::super::current(cx).midi.startup().count(), 1);
        });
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
            assert!(!MidiPreferences::startup_label(label));
        }
    }

    #[test]
    fn startup_workers_are_bounded_by_callback_capacity() {
        let mut fields = MidiFields::new(&MidiPreferences::default());
        fields.finish_scan(Ok((1..=9).map(device).collect()));
        for id in 1..=8 {
            fields.set_startup(device(id).key, true);
        }
        assert!(fields.value().validate().is_ok());
        fields.set_startup(device(9).key, true);
        assert!(fields.value().validate().is_err());
    }

    #[gpui::test]
    fn only_a_restarted_profile_arms_one_request_for_all_windows(cx: &mut TestAppContext) {
        use super::super::store::*;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop-settings.json");
        cx.update(|cx| {
            install_at(path.clone(), cx);
            let mut defaults = current(cx);
            defaults.midi =
                serde_json::from_str(r#"{"coremidi:12":{"name":"Piano","enabled":true}}"#).unwrap();
            save(&defaults, cx).unwrap();
            install_at(path.clone(), cx);
            assert!(!midi_startup_pending(cx));
            let mut fields = MidiFields::new(&defaults.midi);
            fields.finish_scan(Ok(vec![device(12)]));
            fields.set_startup(device(12).key, true);
            defaults.midi = fields.value();
            save(&defaults, cx).unwrap();
            assert!(!midi_startup_pending(cx));
            install_at(path.clone(), cx);
            assert!(take_midi_startup(cx));
            assert!(!take_midi_startup(cx));
            install_at(path, cx);
            defaults.author = "Other".into();
            save(&defaults, cx).unwrap();
            assert!(midi_startup_pending(cx));
            defaults.midi = Default::default();
            save(&defaults, cx).unwrap();
            assert!(!take_midi_startup(cx));
        });
    }
}
