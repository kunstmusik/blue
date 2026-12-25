//! Pure disk render and Render and Open argument planning.
use blue_data::project::ProjectProperties;
use serde::{Deserialize, Serialize};
use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum Container {
    Wav,
    Aiff,
    Au,
    Raw,
    Ircam,
    W64,
    Wavex,
    Sd2,
    Flac,
    Ogg,
}

impl Container {
    pub(crate) const ALL: [Self; 10] = [
        Self::Wav,
        Self::Aiff,
        Self::Au,
        Self::Raw,
        Self::Ircam,
        Self::W64,
        Self::Wavex,
        Self::Sd2,
        Self::Flac,
        Self::Ogg,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Wav => "WAV",
            Self::Aiff => "AIFF",
            Self::Au => "AU",
            Self::Raw => "RAW",
            Self::Ircam => "IRCAM",
            Self::W64 => "W64",
            Self::Wavex => "WAVEX",
            Self::Sd2 => "SD2",
            Self::Flac => "FLAC",
            Self::Ogg => "OGG",
        }
    }

    pub(crate) fn flag(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Aiff => "aiff",
            Self::Au => "au",
            Self::Raw => "raw",
            Self::Ircam => "ircam",
            Self::W64 => "w64",
            Self::Wavex => "wavex",
            Self::Sd2 => "sd2",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
        }
    }

    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Wavex => "wav",
            other => other.flag(),
        }
    }

    pub(crate) fn from_extension(extension: &OsStr) -> Option<Self> {
        let extension = extension.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "aif" | "aifc" => Some(Self::Aiff),
            other => Self::ALL.into_iter().find(|c| c.flag() == other),
        }
    }

    /// Verified with Csound 7.1.0. OGG ignores the sample format.
    pub(crate) fn supports(self, sample: SampleFormat) -> bool {
        use SampleFormat::*;
        match self {
            Self::Wav | Self::Wavex | Self::W64 => sample != Schar,
            Self::Aiff | Self::Raw | Self::Ogg => true,
            Self::Au => sample != Uchar,
            Self::Ircam => matches!(sample, Alaw | Ulaw | Float | Short | Long),
            Self::Sd2 => matches!(sample, Schar | Short | Long | Bits24),
            Self::Flac => matches!(sample, Schar | Short | Bits24),
        }
    }

    fn check_platform(self) -> Result<(), String> {
        if self == Self::Sd2 && !cfg!(target_os = "macos") {
            return Err("Disk Render — SD2 output is only available on macOS.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum SampleFormat {
    Alaw,
    Ulaw,
    Schar,
    Uchar,
    Float,
    // Supported in advanced options, outside the preferences list.
    Double,
    Short,
    Long,
    #[serde(rename = "24BIT")]
    Bits24,
}

impl SampleFormat {
    pub(crate) const ALL: [Self; 8] = [
        Self::Alaw,
        Self::Ulaw,
        Self::Schar,
        Self::Uchar,
        Self::Float,
        Self::Short,
        Self::Long,
        Self::Bits24,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Alaw => "ALAW",
            Self::Ulaw => "ULAW",
            Self::Schar => "SCHAR",
            Self::Uchar => "UCHAR",
            Self::Float => "FLOAT",
            Self::Double => "DOUBLE",
            Self::Short => "SHORT",
            Self::Long => "LONG",
            Self::Bits24 => "24BIT",
        }
    }

    pub(crate) fn flag(self) -> &'static str {
        match self {
            Self::Alaw => "alaw",
            Self::Ulaw => "ulaw",
            Self::Schar => "schar",
            Self::Uchar => "uchar",
            Self::Float => "float",
            Self::Double => "double",
            Self::Short => "short",
            Self::Long => "long",
            Self::Bits24 => "24bit",
        }
    }
}

/// A resolved container and sample format; `sample` is `None` for Vorbis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Format {
    pub container: Container,
    pub sample: Option<SampleFormat>,
}

impl Format {
    fn argument(self) -> String {
        format!(
            "--format={}:{}",
            self.container.flag(),
            self.sample.map_or("vorbis", SampleFormat::flag)
        )
    }
}

/// Csound arguments without the managed `-o` and CSD, which the stager appends.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RenderPlan {
    pub args: Vec<String>,
    /// The effective format after applying project and override options.
    pub resolved: Option<Format>,
}

const DEFAULT_OPEN_COMMAND: &str = "command $outfile";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DiskOutput {
    pub format_enabled: bool,
    pub format: Container,
    pub sample_enabled: bool,
    pub sample: SampleFormat,
    pub peak: bool,
    pub dither: bool,
    pub rewrite_header: bool,
    pub note_amps: bool,
    pub out_of_range: bool,
    pub warnings: bool,
    pub benchmark: bool,
    pub displays_disabled: bool,
    pub advanced: String,
    pub open_command: String,
}

impl Default for DiskOutput {
    fn default() -> Self {
        Self {
            format_enabled: true,
            format: Container::Wav,
            sample_enabled: true,
            sample: SampleFormat::Short,
            peak: true,
            dither: false,
            rewrite_header: true,
            note_amps: true,
            out_of_range: true,
            warnings: true,
            benchmark: true,
            displays_disabled: true,
            advanced: String::new(),
            open_command: DEFAULT_OPEN_COMMAND.into(),
        }
    }
}

impl DiskOutput {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.format_enabled {
            self.format.check_platform()?;
            if self.sample_enabled {
                self.format_for(self.format)?;
            }
        }
        checked_tokens("Advanced Settings", &self.advanced)?;
        OpenCommand::parse(&self.open_command)?;
        Ok(())
    }

    fn format_for(&self, container: Container) -> Result<Format, String> {
        container.check_platform()?;
        let sample = if self.sample_enabled {
            self.sample
        } else {
            SampleFormat::Short
        };
        if !container.supports(sample) {
            return Err(format!(
                "Disk Render — File Format {} cannot store Sample Format {}.",
                container.label(),
                sample.label()
            ));
        }
        Ok(Format {
            container,
            sample: (container != Container::Ogg).then_some(sample),
        })
    }

    /// The output path (with any missing extension added) and its format.
    pub(crate) fn output(&self, path: &Path, play: bool) -> Result<(PathBuf, Format), String> {
        let mut path = path.to_owned();
        let configured = self.format_enabled.then_some(self.format);
        let named = path.extension().and_then(Container::from_extension);
        let container = if play {
            require_playable_name(&path)?;
            Container::Wav
        } else {
            match named {
                Some(Container::Wav) if configured == Some(Container::Wavex) => Container::Wavex,
                Some(named) => named,
                None => configured.unwrap_or(Container::Wav),
            }
        };
        let format = self.format_for(container)?;
        if play && matches!(format.sample, Some(SampleFormat::Alaw | SampleFormat::Ulaw)) {
            return Err(
                "Disk Render — Render and Play cannot play ALAW or ULAW. Choose another Sample Format."
                    .into(),
            );
        }
        if path.extension().is_none() {
            path.set_extension(container.extension());
        }
        Ok((path, format))
    }

    /// Normal mode. `format` comes from [`DiskOutput::output`].
    pub(crate) fn plan(
        &self,
        properties: &ProjectProperties,
        format: Format,
        play: bool,
    ) -> Result<RenderPlan, String> {
        let mut args = vec![format.argument()];
        for (wanted, flag) in [
            (!self.peak, "-K"),
            (self.dither, "-Z"),
            (self.rewrite_header, "-R"),
            (self.displays_disabled, "-d"),
        ] {
            if wanted {
                args.push(flag.into());
            }
        }
        args.push(format!("-m{}", message_level(properties)));
        let advanced = tokenize(&properties.disk_advanced)
            .map_err(|error| format!("Project disk advanced settings: {error}"))?;
        if play {
            require_playable_options(&advanced, format.sample)?;
        }
        let resolved = Some(resolve_format(&advanced, format)?);
        args.extend(advanced);
        Ok(RenderPlan { args, resolved })
    }
}

pub(crate) fn message_level(properties: &ProjectProperties) -> u8 {
    u8::from(properties.disk_amps)
        | (u8::from(properties.disk_range) << 1)
        | (u8::from(properties.disk_warnings) << 2)
        | (u8::from(properties.disk_benchmark) << 7)
}

fn require_playable_name(path: &Path) -> Result<(), String> {
    if path
        .extension()
        .is_some_and(|ext| !ext.eq_ignore_ascii_case("wav"))
    {
        return Err("Render and Play can only play .wav files.".into());
    }
    Ok(())
}

/// Refuse options that select audio which the Audio Player cannot read. As in
/// Csound, the last container and sample format win.
fn require_playable_options(
    options: &[String],
    sample: Option<SampleFormat>,
) -> Result<(), String> {
    use SampleFormat::*;
    let Format { container, sample } = resolve_format(
        options,
        Format {
            container: Container::Wav,
            sample,
        },
    )?;
    if match container {
        Container::Wav => !matches!(sample, Some(Alaw | Ulaw)),
        Container::Wavex => sample == Some(Short),
        _ => false,
    } {
        Ok(())
    } else {
        Err("Render and Play can only play PCM or float WAV, or 16-bit WAVEX. Change the format in the project's Disk Advanced Settings.".into())
    }
}

// Resolve only output selectors. Buffer sizes, logging and other flags must
// never weaken the checks on a staged render.
fn resolve_format(options: &[String], initial: Format) -> Result<Format, String> {
    use SampleFormat::*;
    let Format {
        mut container,
        mut sample,
    } = initial;
    for option in options {
        if let Some(formats) = option.strip_prefix("--format=") {
            for format in formats.split(':') {
                if format == "vorbis" {
                    sample = None;
                } else if format == "double" {
                    sample = Some(Double);
                } else if let Some(known) =
                    SampleFormat::ALL.into_iter().find(|s| s.flag() == format)
                {
                    sample = Some(known);
                } else {
                    container = Container::ALL
                        .into_iter()
                        .find(|c| c.flag() == format)
                        .ok_or_else(|| format!("Cannot verify disk format {format}."))?;
                }
            }
            continue;
        }
        match option.as_str() {
            "--wave" => container = Container::Wav,
            "--aiff" => container = Container::Aiff,
            "--au" => container = Container::Au,
            "--ircam" => container = Container::Ircam,
            "--ogg" => container = Container::Ogg,
            "--noheader" => container = Container::Raw,
            "--mpeg" => return Err("Cannot verify MPEG disk output.".into()),
            _ => {}
        }
        for (_, flag) in short_flags(option) {
            match flag {
                'W' => container = Container::Wav,
                'A' => container = Container::Aiff,
                'J' => container = Container::Ircam,
                'h' => container = Container::Raw,
                'a' => sample = Some(Alaw),
                'u' => sample = Some(Ulaw),
                'c' => sample = Some(Schar),
                '8' => sample = Some(Uchar),
                'f' => sample = Some(Float),
                's' => sample = Some(Short),
                'l' => sample = Some(Long),
                '3' => sample = Some(Bits24),
                _ => {}
            }
        }
    }
    if container == Container::Ogg {
        sample = None;
    } else if sample.is_none() {
        return Err("Vorbis output requires OGG.".into());
    }
    container.check_platform()?;
    Ok(Format { container, sample })
}

/// Complete override mode. Also returns the destination as the project wrote it.
/// `legacy_command` is [`blue_data::project::ProjectDocument::legacy_disk_command`].
pub(crate) fn plan_override(
    properties: &ProjectProperties,
    legacy_command: &str,
    play: bool,
) -> Result<(RenderPlan, String), String> {
    let text = if properties.disk_advanced.trim().is_empty() {
        legacy_command
    } else {
        &properties.disk_advanced
    };
    let mut tokens = tokenize(text)
        .map_err(|error| format!("Complete disk override: {error}"))?
        .into_iter()
        .peekable();
    tokens.next_if(|token| is_csound(token));
    let mut args = Vec::new();
    let mut destination = None;
    while let Some(token) = tokens.next() {
        let value = if let Some(value) = token.strip_prefix("--output=") {
            value.to_owned()
        } else if let Some((flags, value)) = split_output_flag(&token) {
            if !flags.is_empty() {
                args.push(format!("-{flags}"));
            }
            if value.is_empty() {
                tokens
                    .next_if(|next| next == "-" || !next.starts_with('-'))
                    .unwrap_or_default()
            } else {
                value.to_owned()
            }
        } else {
            args.push(token);
            continue;
        };
        destination = Some(value);
    }
    let mut destination = destination
        .filter(|value| !value.is_empty())
        .ok_or("The complete disk override must name an output file with -o.")?;
    if !is_file_target(&destination) {
        return Err(format!(
            "The complete disk override must write a file, not \"{destination}\"."
        ));
    }
    if play {
        let path = Path::new(&destination);
        require_playable_name(path)?;
        if path.extension().is_none() {
            destination.push_str(".wav");
        }
        require_playable_options(&args, Some(SampleFormat::Short))?;
    }
    Ok((
        RenderPlan {
            resolved: Some(resolve_format(
                &args,
                Format {
                    container: Container::Wav,
                    sample: Some(SampleFormat::Short),
                },
            )?),
            args,
        },
        destination,
    ))
}

/// Resolve an override destination against the saved project's directory.
pub(crate) fn resolve_destination(
    named: &str,
    directory: Option<&Path>,
) -> Result<PathBuf, String> {
    let path = Path::new(named);
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    directory
        .map(|directory| directory.join(path))
        .ok_or_else(|| "Save the project to use a relative override output file.".into())
}

/// The one-letter flags in a token such as `-Wm0do`, read as Csound reads them.
/// Ends after the first flag that takes the rest of the token.
fn short_flags(token: &str) -> Vec<(usize, char)> {
    let mut flags = Vec::new();
    let Some(cluster) = token.strip_prefix('-') else {
        return flags;
    };
    let mut chars = cluster.char_indices().peekable();
    while let Some((at, flag)) = chars.next() {
        flags.push((at + 1, flag));
        if "mbBHjtvZz".contains(flag) {
            let signed = "mbBjt".contains(flag);
            chars.next_if(|(_, c)| signed && matches!(c, '-' | '+'));
            let hex = flag == 'v' && cluster[at + 1..].starts_with("0x");
            if hex {
                chars.nth(1);
            }
            while chars
                .next_if(|(_, c)| {
                    c.is_ascii_digit()
                        || (hex && c.is_ascii_hexdigit())
                        || (flag == 't' && *c == '.')
                })
                .is_some()
            {}
        } else if !"3AaWJhcu8slfndDgGRKNTI".contains(flag) {
            break;
        }
    }
    flags
}

/// Splits `-o`, `-oFILE` and clusters such as `-Wdo` into other flags and value.
fn split_output_flag(token: &str) -> Option<(&str, &str)> {
    let (at, _) = short_flags(token)
        .into_iter()
        .find(|(_, flag)| *flag == 'o')?;
    Some((&token[1..at], &token[at + 1..]))
}

fn is_file_target(value: &str) -> bool {
    let device = |name| {
        value.strip_prefix(name).is_some_and(|rest: &str| {
            rest.starts_with(':') || rest.bytes().all(|b| b.is_ascii_digit())
        })
    };
    !(matches!(value, "-" | "stdout" | "null")
        || value.starts_with('|')
        || device("dac")
        || device("devaudio"))
}

fn is_csound(token: &str) -> bool {
    let name = token.rsplit(['/', '\\']).next().unwrap_or(token);
    name.eq_ignore_ascii_case("csound") || name.eq_ignore_ascii_case("csound.exe")
}

/// Whitespace splitting with quotes anywhere in a word and no backslash escapes.
fn tokenize(text: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => token.push(c),
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c.is_whitespace() => {
                if !token.is_empty() {
                    tokens.push(std::mem::take(&mut token));
                }
            }
            None => token.push(c),
        }
    }
    if quote.is_some() {
        return Err("Unterminated quote.".into());
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    Ok(tokens)
}

fn checked_tokens(name: &str, text: &str) -> Result<Vec<String>, String> {
    if text.chars().any(char::is_control) {
        return Err(format!(
            "Disk Render — {name} cannot contain control characters."
        ));
    }
    tokenize(text).map_err(|error| format!("Disk Render — {name}: {error}"))
}

/// The argv template of the configured Render and Open command.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OpenCommand {
    pub program: String,
    args: Vec<String>,
}

impl OpenCommand {
    /// `None` means reveal the file.
    pub(crate) fn parse(text: &str) -> Result<Option<Self>, String> {
        let mut tokens = checked_tokens("Render and Open Command", text)?.into_iter();
        if text.trim() == DEFAULT_OPEN_COMMAND {
            return Ok(None);
        }
        let Some(program) = tokens.next() else {
            return Ok(None);
        };
        if program.contains("$outfile") {
            return Err(
                "Disk Render — Render and Open Command must start with a program, not $outfile."
                    .into(),
            );
        }
        Ok(Some(Self {
            program,
            args: tokens.collect(),
        }))
    }

    pub(crate) fn arguments(&self, outfile: &Path) -> Vec<OsString> {
        self.args
            .iter()
            .map(|argument| {
                let mut parts = argument.split("$outfile");
                let mut expanded = OsString::from(parts.next().unwrap_or_default());
                for part in parts {
                    expanded.push(outfile);
                    expanded.push(part);
                }
                expanded
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
