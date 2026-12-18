//! Project settings retain editable numeric strings in exactly the same way
//! as ProjectProperties. Keep field name, type, default and write order together.
use super::xml::{Element, Result, Writer};

macro_rules! properties {
    ($($name:literal => $field:ident : $ty:ty = $default:expr),+ $(,)?) => {
        #[derive(Clone, Debug)]
        pub(super) struct Properties { $(pub $field: $ty),+ }

        impl Properties {
            pub fn read(node: &Element) -> Result<Self> {
                node.shape(&[], &[$($name,)+ "copyToMediaFolderOnImport"], &[])?;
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
