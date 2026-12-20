//! Project settings retain editable numeric strings in exactly the same way
//! as ProjectProperties. Keep field name, type, default and write order together.
use super::xml::{Element, Issue, Result, Writer};

pub(super) fn channel_count(value: &str) -> Option<u32> {
    value.trim().parse().ok().filter(|n| (1..=256).contains(n))
}

macro_rules! properties {
    ($($name:literal => $field:ident : $ty:ty = $default:expr),+ $(,)?) => {
        #[derive(Clone, Debug)]
        pub(super) struct Properties { $(pub $field: $ty),+ }

        impl Properties {
            pub fn read(node: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
                node.shape(&[], &[$($name,)+ "copyToMediaFolderOnImport", "csladspaSettings"], &[])?;
                let mut props = Self {
                    $($field: node.one($name)
                        .map(<$ty as Setting>::read)
                        .transpose()?
                        .unwrap_or_else(|| $default)),+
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
                w.close("projectProperties");
            }
        }
    };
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
}

impl Setting for bool {
    fn read(node: &Element) -> Result<Self> {
        node.boolean()
    }
    fn write(&self, w: &mut Writer, name: &str) {
        w.leaf(name, self)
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
    "copyToMediaFileOnImport" => copy_to_media: bool = true,
    "commandLine" => command: String = String::new(),
    "diskCommandLine" => disk_command: String = String::new(),
    "oFormat" => output_format: String = String::new(),
    "audioOutput" => audio_output: String = String::new(),
}
