use super::Snapshot;
use blue_data::project::{ClojureDependency, ProjectPropertiesEdit};

macro_rules! texts {
    ($( $key:ident, $name:ident, $label:literal, $id:literal );+ $(;)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum Text {
            $($key,)+
            Coordinates(usize),
            Version(usize),
        }

        impl Text {
            pub(super) fn label(self) -> &'static str {
                match self {
                    $(Self::$key => $label,)+
                    Self::Coordinates(_) => "Library Coordinates",
                    Self::Version(_) => "Version",
                }
            }

            pub(super) fn id(self) -> String {
                match self {
                    $(Self::$key => concat!("project-properties-", $id).into(),)+
                    Self::Coordinates(index) => format!("project-properties-coordinates-{index}"),
                    Self::Version(index) => format!("project-properties-version-{index}"),
                }
            }

            pub(super) fn value(self, values: &Snapshot) -> Option<&str> {
                Some(match self {
                    $(Self::$key => &values.$name,)+
                    Self::Coordinates(index) => &values.clojure_dependencies.as_ref()?.get(index)?.coordinates,
                    Self::Version(index) => &values.clojure_dependencies.as_ref()?.get(index)?.version,
                })
            }

            pub(super) fn edit(self, values: &Snapshot, text: String) -> Option<ProjectPropertiesEdit> {
                let mut edit = ProjectPropertiesEdit::default();
                match self {
                    $(Self::$key => edit.$name = Some(text),)+
                    Self::Coordinates(index) | Self::Version(index) => {
                        let mut dependencies = values.clojure_dependencies.clone()?;
                        let entry = dependencies.get_mut(index)?;
                        match self {
                            Self::Coordinates(_) => entry.coordinates = text,
                            _ => entry.version = text,
                        }
                        edit.clojure_dependencies = Some(dependencies);
                    }
                }
                Some(edit)
            }
        }
    };
}

texts! {
    Author, author, "Author", "author";
    Notes, notes, "Notes", "notes";
    SampleRate, sample_rate, "Sample Rate", "sample-rate";
    Ksmps, ksmps, "Ksmps", "ksmps";
    Channels, channels, "Channels", "channels";
    ZeroDb, zero_db, "Zero dBFS Value", "zero-db";
    Advanced, advanced, "Advanced Settings", "advanced";
    DiskSampleRate, disk_sample_rate, "Sample Rate", "disk-sample-rate";
    DiskKsmps, disk_ksmps, "Ksmps", "disk-ksmps";
    DiskChannels, disk_channels, "Channels", "disk-channels";
    DiskZeroDb, disk_zero_db, "Zero dBFS Value", "disk-zero-db";
    Filename, filename, "File Name", "filename";
    DiskAdvanced, disk_advanced, "Disk Advanced Settings", "disk-advanced";
    MediaFolder, media_folder, "Media Folder", "media-folder";
}

impl Text {
    pub(super) fn placeholder(self) -> &'static str {
        match self {
            Self::Notes => "Project notes",
            Self::Advanced => "Csound command line flags",
            Self::DiskAdvanced => "Disk render command line flags",
            Self::MediaFolder => "media",
            Self::Coordinates(_) => "org.clojure/data.json",
            Self::Version(_) => "1.0.0",
            _ => "",
        }
    }

    pub(super) const fn rows(self) -> usize {
        match self {
            Self::Notes => 6,
            Self::Advanced | Self::DiskAdvanced => 3,
            _ => 1,
        }
    }
}

macro_rules! switches {
    ($( $key:ident, $name:ident, $label:literal, $id:literal );+ $(;)?) => {
        #[derive(Clone, Copy)]
        pub(super) enum Switch { $($key,)+ }

        impl Switch {
            pub(super) fn label(self) -> &'static str {
                match self {
                    $(Self::$key => $label,)+
                }
            }

            pub(super) fn id(self) -> &'static str {
                match self {
                    $(Self::$key => concat!("project-properties-", $id),)+
                }
            }

            pub(super) fn checked(self, values: &Snapshot) -> bool {
                match self {
                    $(Self::$key => values.$name,)+
                }
            }

            pub(super) fn edit(self, checked: bool) -> ProjectPropertiesEdit {
                let mut edit = ProjectPropertiesEdit::default();
                match self {
                    $(Self::$key => edit.$name = Some(checked),)+
                }
                edit
            }
        }
    };
}

switches! {
    AudioOut, audio_out, "Use Audio Out", "audio-out";
    AudioIn, audio_in, "Use Audio In", "audio-in";
    MidiIn, midi_in, "Use MIDI In", "midi-in";
    MidiOut, midi_out, "Use MIDI Out", "midi-out";
    Amps, amps, "Note Amps", "amps";
    Range, range, "Out Of Range", "range";
    Warnings, warnings, "Warnings", "warnings";
    Benchmark, benchmark, "Benchmark", "benchmark";
    UseZeroDb, use_zero_db, "Zero dBFS", "use-zero-db";
    Override, complete_override, "Complete Override", "override";
    DiskUseZeroDb, disk_use_zero_db, "Use Zero dBFS", "disk-use-zero-db";
    AskOnRender, ask_on_render, "Ask on Render", "ask-on-render";
    DiskAmps, disk_amps, "Disk Note Amps", "disk-amps";
    DiskRange, disk_range, "Disk Out Of Range", "disk-range";
    DiskWarnings, disk_warnings, "Disk Warnings", "disk-warnings";
    DiskBenchmark, disk_benchmark, "Disk Benchmark", "disk-benchmark";
    DiskOverride, disk_complete_override, "Disk Complete Override", "disk-override";
    DiskEntire, disk_entire, "Render Entire Project", "disk-entire";
    CopyToMedia, copy_to_media, "Copy Imported Media", "copy-to-media";
}

#[derive(Clone, Copy)]
pub(super) enum Row {
    Text(Text),
    Check(Switch),
    Divider,
}

pub(super) const REALTIME: &[Row] = &[
    Row::Text(Text::SampleRate),
    Row::Text(Text::Ksmps),
    Row::Text(Text::Channels),
    Row::Check(Switch::AudioOut),
    Row::Check(Switch::AudioIn),
    Row::Check(Switch::MidiIn),
    Row::Check(Switch::MidiOut),
    Row::Divider,
    Row::Check(Switch::Amps),
    Row::Check(Switch::Range),
    Row::Check(Switch::Warnings),
    Row::Check(Switch::Benchmark),
    Row::Divider,
    Row::Check(Switch::UseZeroDb),
    Row::Text(Text::ZeroDb),
    Row::Text(Text::Advanced),
    Row::Check(Switch::Override),
];

pub(super) const DISK: &[Row] = &[
    Row::Text(Text::DiskSampleRate),
    Row::Text(Text::DiskKsmps),
    Row::Text(Text::DiskChannels),
    Row::Check(Switch::DiskUseZeroDb),
    Row::Text(Text::DiskZeroDb),
    Row::Text(Text::Filename),
    Row::Check(Switch::AskOnRender),
    Row::Divider,
    Row::Check(Switch::DiskAmps),
    Row::Check(Switch::DiskRange),
    Row::Check(Switch::DiskWarnings),
    Row::Check(Switch::DiskBenchmark),
    Row::Divider,
    Row::Text(Text::DiskAdvanced),
    Row::Check(Switch::DiskOverride),
    Row::Check(Switch::DiskEntire),
];

pub(super) const MEDIA: &[Row] = &[
    Row::Text(Text::MediaFolder),
    Row::Check(Switch::CopyToMedia),
];

#[derive(Clone, Copy)]
pub(super) enum DependencyAction {
    Add,
    Move { from: usize, to: usize },
    Remove(usize),
}

impl DependencyAction {
    pub(super) fn edit(self, values: &Snapshot) -> Option<ProjectPropertiesEdit> {
        let mut entries = values.clojure_dependencies.clone().unwrap_or_default();
        match self {
            Self::Add => entries.push(ClojureDependency {
                coordinates: "org/library-name".into(),
                version: "1.0.0".into(),
            }),
            Self::Move { from, to } if from < entries.len() && to < entries.len() => {
                let entry = entries.remove(from);
                entries.insert(to, entry);
            }
            Self::Remove(index) if index < entries.len() => {
                entries.remove(index);
            }
            _ => return None,
        }
        Some(ProjectPropertiesEdit {
            clojure_dependencies: Some(entries),
            ..Default::default()
        })
    }
}
