//! Project settings retain editable numeric strings in exactly the same way
//! as ProjectProperties. Keep field name, type, default and write order together.
mod editing;

pub(super) use editing::ProjectPropertiesChange;
pub use editing::{ProjectPropertiesPatch, ProjectPropertyField};

use super::{
    metadata::ClojureDependency,
    operation::named,
    xml::{Element, Issue, Result, Writer, valid_text},
};
use serde::{Deserialize, Deserializer, Serialize};

pub(super) fn channel_count(value: &str) -> Option<u32> {
    value.trim().parse().ok().filter(|n| (1..=256).contains(n))
}

// Electron's XML reader takes the decimal prefix (e.g. "48000.0").
pub(super) fn rate_digits(property: &str) -> &str {
    let text = property.trim_start();
    let text = text.strip_prefix('+').unwrap_or(text);
    let len = text.bytes().take_while(u8::is_ascii_digit).count();
    &text[..len]
}

pub(super) fn score_sample_rate(value: &str) -> u32 {
    rate_digits(value)
        .parse::<u32>()
        .ok()
        .filter(|rate| *rate > 0)
        .unwrap_or(44100)
}

pub(super) fn valid_positive_number(value: &str) -> bool {
    !value.contains(['\n', '\r'])
        && value
            .trim()
            .parse::<f64>()
            .is_ok_and(|v| v.is_finite() && v > 0.0)
}

pub(super) fn valid_block_size(value: &str, channels: u32) -> bool {
    !value.contains(['\n', '\r'])
        && value
            .trim()
            .parse::<u32>()
            .is_ok_and(|v| v > 0 && v <= i32::MAX as u32 / channels)
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

macro_rules! properties {
    ($($name:literal => $field:ident : $ty:ty = $default:expr),+;
     $($legacy:literal => $retained:ident : $legacy_ty:ty = $legacy_default:expr),+ $(,)?) => {
        #[derive(Retained, Clone, Debug)]
        pub(super) struct Properties {
            $(pub $field: $ty,)+
            $($retained: $legacy_ty,)+
        }

        /// Authored project settings. Numeric text is retained as written.
        #[derive(Clone, Debug, PartialEq, Eq, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct ProjectProperties {
            $(pub $field: $ty,)+
            pub clojure_dependencies: Option<Vec<ClojureDependency>>,
        }

        /// Optional members edit only their own property. A dependency list
        /// replaces the current list, including an explicitly empty list.
        #[derive(Retained, Clone, Debug, Default, PartialEq, Eq, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct ProjectPropertiesEdit {
            $(#[serde(skip_serializing_if = "Option::is_none")] pub $field: Option<$ty>,)+
            #[serde(skip_serializing_if = "Option::is_none")]
            pub clojure_dependencies: Option<Vec<ClojureDependency>>,
        }

        impl<'de> Deserialize<'de> for ProjectPropertiesEdit {
            fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase", deny_unknown_fields)]
                struct Fields {
                    $(#[serde(default, deserialize_with = "present")] $field: Option<$ty>,)+
                    #[serde(default, deserialize_with = "present")]
                    clojure_dependencies: Option<Vec<ClojureDependency>>,
                }
                let Fields { $($field,)+ clojure_dependencies } = named(d)?;
                Ok(Self { $($field,)+ clojure_dependencies })
            }
        }

        impl ProjectPropertiesEdit {
            fn valid_xml(&self) -> bool {
                true $(&& self.$field.as_ref().is_none_or(Setting::valid_edit))+
            }

            fn swap(&mut self, properties: &mut Properties) -> bool {
                let mut changed = false;
                $(changed |= swap_changed(&mut properties.$field, &mut self.$field);)+
                changed
            }
        }

        impl Properties {
            pub fn read(node: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
                node.shape(&[], &[$($name,)+ $($legacy,)+ "copyToMediaFolderOnImport", "csladspaSettings"], &[])?;
                let mut props = Self {
                    $($field: node.one($name)
                        .map(<$ty as Setting>::read)
                        .transpose()?
                        .unwrap_or_else(|| $default),)+
                    $($retained: node.one($legacy)
                        .map(<$legacy_ty as Setting>::read)
                        .transpose()?
                        .unwrap_or_else(|| $legacy_default),)+
                };
                // Java's historical reader used Folder where the writer used File.
                if let Some(old) = node.one("copyToMediaFolderOnImport") {
                    let value = old.boolean()?;
                    if node.one("copyToMediaFileOnImport").is_some() && props.copy_to_media != value {
                        return Err(old.issue(
                            "conflict", Some(&old.name), Some(old.text()?),
                            "Conflicting media-copy aliases.",
                            "Keep one consistent media-copy setting.",
                        ));
                    }
                    props.copy_to_media = value;
                }
                if let Some(old) = node.one("csladspaSettings") {
                    warnings.push(retired_ladspa(old)?);
                }
                Ok(props)
            }

            pub fn write(&self, w: &mut Writer) {
                w.open("projectProperties", &[]);
                $(self.$field.write(w, $name);)+
                $(self.$retained.write(w, $legacy);)+
                w.close("projectProperties");
            }

            fn snapshot(&self, clojure_dependencies: Option<Vec<ClojureDependency>>) -> ProjectProperties {
                ProjectProperties {
                    $($field: self.$field.to_owned(),)+
                    clojure_dependencies,
                }
            }
        }
    };
}

fn swap_changed<T: PartialEq>(current: &mut T, edit: &mut Option<T>) -> bool {
    let Some(next) = edit.take().filter(|next| next != current) else {
        return false;
    };
    *edit = Some(std::mem::replace(current, next));
    true
}

// Java removed this writer in 8d2b7c5. Only its complete inactive default
// can be omitted without losing user settings (ProjectProperties contract).
fn retired_ladspa(node: &Element) -> Result<Issue> {
    let fields = [
        "name",
        "maker",
        "uniqueId",
        "copyright",
        "portDefinitionList",
        "enabled",
    ];
    node.shape(&[], &fields, &[])?;
    for name in ["name", "maker", "copyright"] {
        let field = node.required(name)?;
        let value = field.text()?;
        if !value.is_empty() {
            return Err(field.issue(
                "value", None, Some(value),
                "Retired csladspaSettings contains populated metadata.",
                "Migrate this content in a compatible editor; it cannot be saved by the current model.",
            ));
        }
    }
    node.required("uniqueId")?.integer(0, 0)?;
    node.required("portDefinitionList")?.shape(&[], &[], &[])?;
    let enabled = node.required("enabled")?;
    if enabled.boolean()? {
        return Err(enabled.issue(
            "value",
            None,
            Some(enabled.text()?),
            "Retired csladspaSettings is enabled.",
            "Migrate the active LADSPA settings in a compatible editor.",
        ));
    }
    Ok(node.issue(
        "PP-LADSPA-RETIRED-DEFAULT",
        Some("csladspaSettings"),
        None,
        "The retired inactive default LADSPA settings have no current model representation.",
        "This exact empty default is omitted on save; migrate any active or populated settings in a compatible editor.",
    ).warning())
}

trait Setting: Sized {
    fn read(node: &Element) -> Result<Self>;
    fn write(&self, w: &mut Writer, name: &str);
    fn valid_edit(&self) -> bool;
}

impl Setting for bool {
    fn read(node: &Element) -> Result<Self> {
        node.boolean()
    }
    fn write(&self, w: &mut Writer, name: &str) {
        w.leaf(name, self)
    }
    fn valid_edit(&self) -> bool {
        true
    }
}

impl Setting for String {
    fn read(node: &Element) -> Result<Self> {
        let value = node.text()?;
        if value.is_empty()
            && matches!(
                node.name.as_str(),
                "sampleRate"
                    | "ksmps"
                    | "channels"
                    | "zeroDbFS"
                    | "diskSampleRate"
                    | "diskKsmps"
                    | "diskChannels"
                    | "diskZeroDbFS"
            )
        {
            // Dropping an explicit empty setting would turn it into a default on reload.
            return Err(node.unsupported("empty render setting"));
        }
        Ok(value.to_owned())
    }
    fn write(&self, w: &mut Writer, name: &str) {
        if !self.is_empty()
            || !matches!(
                name,
                "commandLine" | "diskCommandLine" | "oFormat" | "audioOutput"
            )
        {
            w.leaf(name, self);
        }
    }
    fn valid_edit(&self) -> bool {
        valid_text(self)
    }
}

properties! {
    "title" => title: String = String::new(),
    "author" => author: String = String::new(),
    "notes" => notes: String = String::new(),
    "sampleRate" => sample_rate: String = "44100".into(),
    "ksmps" => ksmps: String = "64".into(),
    "channels" => channels: String = "2".into(),
    "useZeroDbFS" => use_zero_db: bool = false,
    "zeroDbFS" => zero_db: String = "1".into(),
    "diskSampleRate" => disk_sample_rate: String = "44100".into(),
    "diskKsmps" => disk_ksmps: String = "1".into(),
    "diskChannels" => disk_channels: String = "2".into(),
    "diskUseZeroDbFS" => disk_use_zero_db: bool = false,
    "diskZeroDbFS" => disk_zero_db: String = "1".into(),
    "useAudioOut" => audio_out: bool = true,
    "useAudioIn" => audio_in: bool = false,
    "useMidiIn" => midi_in: bool = false,
    "useMidiOut" => midi_out: bool = false,
    "noteAmpsEnabled" => amps: bool = true,
    "outOfRangeEnabled" => range: bool = true,
    "warningsEnabled" => warnings: bool = true,
    "benchmarkEnabled" => benchmark: bool = true,
    "advancedSettings" => advanced: String = String::new(),
    "completeOverride" => complete_override: bool = false,
    "fileName" => filename: String = String::new(),
    "askOnRender" => ask_on_render: bool = false,
    "diskNoteAmpsEnabled" => disk_amps: bool = true,
    "diskOutOfRangeEnabled" => disk_range: bool = true,
    "diskWarningsEnabled" => disk_warnings: bool = true,
    "diskBenchmarkEnabled" => disk_benchmark: bool = true,
    "diskAdvancedSettings" => disk_advanced: String = String::new(),
    "diskCompleteOverride" => disk_complete_override: bool = false,
    "diskAlwaysRenderEntireProject" => disk_entire: bool = false,
    "mediaFolder" => media_folder: String = String::new(),
    "copyToMediaFileOnImport" => copy_to_media: bool = true;
    "commandLine" => command: String = String::new(),
    "diskCommandLine" => disk_command: String = String::new(),
    "oFormat" => output_format: String = String::new(),
    "audioOutput" => audio_output: String = String::new(),
}
