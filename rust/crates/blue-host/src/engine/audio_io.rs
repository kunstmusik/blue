//! Typed Blue Engine startup options and the read-only Csound probe protocol.
pub mod opcodes;

use super::{EngineError, clear_engine_profiles};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    process::{Command, Stdio},
};

pub const MAX_REPORT_BYTES: usize = 256 * 1024;
const MAX_SELECTOR_BYTES: usize = 127;
const CORE_PROTOCOL: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RealtimeOutput {
    pub module: Option<String>,
    pub device: String,
    pub identity: Option<OutputIdentity>,
}

impl Default for RealtimeOutput {
    fn default() -> Self {
        Self {
            module: None,
            device: "dac".into(),
            identity: None,
        }
    }
}

fn module_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_SELECTOR_BYTES
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

pub fn output_device_supported(value: &str) -> bool {
    let Some(selector) = value.strip_prefix("dac") else {
        return false;
    };
    value.len() <= MAX_SELECTOR_BYTES
        && (selector.bytes().all(|c| c.is_ascii_digit())
            || selector.strip_prefix(':').is_some_and(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_-.=,:".contains(&c))
            }))
}

impl RealtimeOutput {
    /// Explicit driver/device options for a realtime engine. Proof and disk
    /// renders choose their own output independently of the saved preference.
    pub fn options(&self) -> Result<Vec<String>, EngineError> {
        if self
            .module
            .as_deref()
            .is_some_and(|module| !module_valid(module))
        {
            return Err(EngineError::InvalidInput(
                "Enter a valid Csound audio module.".into(),
            ));
        }
        if !output_device_supported(&self.device)
            || (self.device != "dac" && self.module.is_none())
            || (self.device == "dac") != self.identity.is_none()
        {
            return Err(EngineError::InvalidInput(
                "Choose a realtime DAC device for the selected audio module.".into(),
            ));
        }
        let mut options = Vec::with_capacity(2);
        if let Some(module) = &self.module {
            options.push(format!("-+rtaudio={module}"));
        }
        options.push(format!("-o{}", self.device));
        Ok(options)
    }

    pub fn check_availability(&self, report: &RuntimeReport) -> Result<(), String> {
        if !report.ready {
            return Err(report.message());
        }
        let Some(module) = &self.module else {
            return Ok(());
        };
        if report.selected_audio_module.as_deref() != Some(module)
            || !report
                .audio_modules
                .iter()
                .any(|entry| entry.name == *module)
        {
            return Err(format!("The saved audio module {module} is unavailable."));
        }
        if self.device != "dac"
            && !report.audio_outputs.iter().any(|device| {
                device.module == *module
                    && device.device_id == self.device
                    && Some(&OutputIdentity::from(device)) == self.identity.as_ref()
            })
        {
            return Err(format!(
                "The saved output device {} is unavailable for {module}.",
                self.device
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeQuery {
    Check,
    AudioDevices,
}

impl RuntimeQuery {
    pub fn command(
        self,
        engine: &Path,
        library: Option<&Path>,
        module: Option<&str>,
    ) -> Result<Command, EngineError> {
        if !engine.is_absolute() || library.is_some_and(|path| !path.is_absolute()) {
            return Err(EngineError::InvalidInput(
                "Blue Engine and Csound library paths must be absolute.".into(),
            ));
        }
        if module.is_some_and(|module| !module_valid(module)) {
            return Err(EngineError::InvalidInput(
                "Enter a valid Csound audio module.".into(),
            ));
        }
        let mut command = Command::new(engine);
        clear_engine_profiles(&mut command);
        command.env("CSOUND7RC", "").stdin(Stdio::null()).args([
            match self {
                Self::Check => "--probe-csound",
                Self::AudioDevices => "--list-io",
            },
            "--json",
        ]);
        if let Some(path) = library {
            command.arg("--csound-library").arg(path);
        }
        if self == Self::AudioDevices
            && let Some(module) = module
        {
            command.arg("--audio-module").arg(module);
        }
        Ok(command)
    }

    pub fn decode(self, bytes: &[u8]) -> Result<RuntimeReport, EngineError> {
        if bytes.len() > MAX_REPORT_BYTES {
            return Err(EngineError::Protocol(
                "Csound report exceeds the size limit",
            ));
        }
        let report: RuntimeReport = serde_json::from_slice(bytes)
            .map_err(|_| EngineError::Protocol("invalid Csound report"))?;
        report.check_versions()?;
        let capability = match self {
            Self::Check => "csound-probe-v1",
            Self::AudioDevices => "csound-io-v1",
        };
        report.require(capability)?;
        let mut module_ids = std::collections::HashSet::new();
        let mut device_ids = std::collections::HashSet::new();
        if report
            .audio_modules
            .iter()
            .any(|module| module.kind != "audio" || !module_ids.insert(&module.name))
            || report.audio_outputs.iter().any(|device| {
                device.kind != "audio"
                    || device.direction != "output"
                    || !device_ids.insert(&device.device_id)
                    || report.selected_audio_module.as_deref() != Some(device.module.as_str())
            })
        {
            return Err(EngineError::Protocol("inconsistent Csound audio inventory"));
        }
        Ok(report)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeReport {
    schema_version: u32,
    pub engine: EngineReport,
    pub csound: CsoundReport,
    pub ready: bool,
    #[serde(default)]
    pub selected_audio_module: Option<String>,
    #[serde(default)]
    pub audio_modules: Vec<AudioModule>,
    #[serde(default)]
    pub audio_outputs: Vec<AudioOutputDevice>,
    #[serde(default)]
    diagnostics: Vec<String>,
}

impl RuntimeReport {
    fn check_versions(&self) -> Result<(), EngineError> {
        if self.schema_version != 1 || self.engine.schema_version != 1 {
            return Err(EngineError::Protocol("unsupported Csound report schema"));
        }
        if self.engine.protocol_version != CORE_PROTOCOL {
            return Err(EngineError::Protocol("unsupported protocol version"));
        }
        Ok(())
    }

    fn require(&self, capability: &'static str) -> Result<(), EngineError> {
        if self.engine.features.iter().any(|f| f == capability) {
            Ok(())
        } else {
            Err(EngineError::UnsupportedCapability(capability))
        }
    }

    pub fn message(&self) -> String {
        let message = self
            .diagnostics
            .iter()
            .rev()
            .find(|text| !text.trim().is_empty())
            .unwrap_or(&self.csound.message);
        diagnostic(message)
    }
}

pub fn diagnostic(message: &str) -> String {
    message
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(1024)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineReport {
    schema_version: u32,
    pub engine_version: String,
    pub protocol_version: u32,
    features: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CsoundReport {
    pub requested_path: Option<String>,
    pub loaded_path: Option<String>,
    pub major: Option<u32>,
    pub minor: Option<u32>,
    pub patch: Option<u32>,
    message: String,
}

#[derive(Debug, Deserialize)]
pub struct AudioModule {
    pub name: String,
    kind: String,
}

/// Positional selectors can be reassigned after a hot-plug. The report has
/// no hardware UUID, so require the same observed name and interface as well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputIdentity {
    pub display_name: String,
    pub interface_name: Option<String>,
    pub max_channels: Option<u32>,
}

impl From<&AudioOutputDevice> for OutputIdentity {
    fn from(d: &AudioOutputDevice) -> Self {
        Self {
            display_name: d.display_name.clone(),
            interface_name: d.interface_name.clone(),
            max_channels: d.max_channels,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDevice {
    pub module: String,
    pub device_id: String,
    pub display_name: String,
    pub interface_name: Option<String>,
    pub max_channels: Option<u32>,
    kind: String,
    direction: String,
}

#[cfg(test)]
mod tests;
