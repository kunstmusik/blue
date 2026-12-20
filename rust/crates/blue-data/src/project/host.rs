//! One synchronous, caller-owned session per compilation. No host state survives a return.
use super::CompileError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Numeric note exchanged with a PythonProcessor host. P-fields include p1 through p3.
/// Duration and tie are authoritative, matching @blue/data python-processor.ts (MIT).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostNote {
    pub pfields: Vec<String>,
    pub subjective_duration: f64,
    pub tied: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HostRequest {
    PythonProcessor {
        code: String,
        notes: Vec<HostNote>,
    },
    Script {
        language: String,
        phase: String,
        code: String,
        duration: f64,
        command: Option<String>,
    },
    Audio {
        path: String,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HostReply {
    Notes {
        notes: Vec<HostNote>,
    },
    Text {
        text: String,
    },
    Audio {
        path: String,
        channels: u32,
        sample_rate: u32,
        frames: u64,
    },
}
pub type CompileHost<'a> = dyn FnMut(HostRequest) -> Result<HostReply, String> + 'a;
#[derive(Default)]
pub(super) struct Session<'a> {
    pub callback: Option<&'a mut CompileHost<'a>>,
    pub python_processor: bool,
    pub track_channels: HashMap<String, u32>,
    // Unlike layout hints these are verified resolutions for this compilation.
    pub resolved_audio: HashMap<String, (String, u32, u64)>,
}
pub(super) struct AudioSource {
    pub path: String,
    pub channels: u32,
    pub seconds: f64,
    pub sample_rate: u32,
    pub frames: u64,
}

impl Session<'_> {
    pub fn script(
        &mut self,
        path: &'static str,
        language: &str,
        phase: &str,
        code: &str,
        duration: f64,
        command: Option<&str>,
    ) -> Result<String, CompileError> {
        if language == "external"
            && code.trim().is_empty()
            && command.is_none_or(|c| c.trim().is_empty())
        {
            return Ok(String::new());
        }
        let error =
            |message: String| CompileError::new(path, format!("{language} {phase}: {message}"));
        let host = self
            .callback
            .as_mut()
            .ok_or_else(|| error("requires an external runtime.".into()))?;
        match host(HostRequest::Script {
            language: language.into(),
            phase: phase.into(),
            code: code.into(),
            duration,
            command: command.map(String::from),
        })
        .map_err(error)?
        {
            HostReply::Text { text } if !text.contains('\0') => Ok(text),
            _ => Err(error("Expected script text without NUL.".into())),
        }
    }
    pub fn audio(&mut self, path: &'static str, file: &str) -> Result<AudioSource, CompileError> {
        let error = |message: String| CompileError::new(path, format!("{message}: {file}"));
        let host = self
            .callback
            .as_mut()
            .ok_or_else(|| error("Audio asset unavailable".into()))?;
        match host(HostRequest::Audio { path: file.into() }).map_err(error)? {
            HostReply::Audio {
                path,
                channels,
                sample_rate,
                frames,
            } if !path.trim().is_empty()
                && !path.chars().any(char::is_control)
                && (1..=256).contains(&channels)
                && sample_rate > 0
                && (1..=9007199254740991).contains(&frames) =>
            {
                let metadata = (path.clone(), sample_rate, frames);
                if self
                    .resolved_audio
                    .entry(file.into())
                    .or_insert_with(|| metadata.clone())
                    != &metadata
                {
                    return Err(error("Audio source changed during generation".into()));
                }
                Ok(AudioSource {
                    path: path.replace('\\', "/").replace('"', "\\\""),
                    channels,
                    seconds: frames as f64 / f64::from(sample_rate),
                    sample_rate,
                    frames,
                })
            }
            _ => Err(error("Invalid resolved audio path or metadata".into())),
        }
    }
}
