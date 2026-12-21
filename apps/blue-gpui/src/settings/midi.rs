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
    base::A11yDisabledExt as _, component::checkbox::Checkbox, prelude::FluentBuilder as _, *,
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

    fn valid(&self) -> bool {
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
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct MidiPreferences(BTreeMap<MidiPreferenceKey, Choice>);

impl MidiPreferences {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.0.iter().all(|(key, choice)| {
            key.valid() && !choice.name.trim().is_empty() && !choice.name.contains(char::is_control)
        }) {
            Ok(())
        } else {
            Err("MIDI settings include an invalid device identity or label.".into())
        }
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
            rows.push(Row {
                key: device.key.clone(),
                name: device_name(&device.name),
                label: String::new(),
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

    pub(super) fn midi_panel(&self, cx: &Context<Self>) -> impl IntoElement {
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
        let rows = self.midi.rows.iter().enumerate().map(|(index, row)| {
            let key = row.key.clone();
            Checkbox::new(("settings-midi-enabled", index))
                .debug_selector(move || format!("settings-midi-enabled-{index}"))
                .accessibility_label(format!("Enable {}", row.label))
                .checked(row.enabled)
                .focus_visible(|style| style.bg(rgba(palette::SELECTION)))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(unit(8.))
                        .child(div().min_w_0().truncate().child(row.label.clone()))
                        .child(
                            div()
                                .flex_none()
                                .text_color(rgb(palette::MUTED))
                                .child(self.midi.availability(row)),
                        ),
                )
                .on_click(cx.listener(move |settings, enabled, _, cx| {
                    settings.midi.set_enabled(key.clone(), *enabled);
                    settings.changed(cx);
                }))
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
                        .gap(unit(6.))
                        .rounded(unit(6.))
                        .border_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .p(unit(10.))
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
}
