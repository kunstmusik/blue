//! Prepare immutable managed notes from explicitly selected or enabled cells.
//! Native audio owns admission, voices, performance timing and cancellation.
use super::LiveObject;
use crate::project::{CompileError, CompileHost, HostReply, ProjectDocument, operation::named};
use crate::project::{HostRequest, host::Session};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeSet;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const PATH: &str = "/blueData/liveData/liveObjectBins";
// One managed input batch, and all voices outstanding in the engine client.
const MAX_BATCH_NOTES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlueLiveTrigger {
    Selected(String),
    Enabled,
}

/// Script runtimes the caller has already granted to this project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlueLiveRuntimes {
    pub javascript: bool,
    /// Python and Clojure run in the Java helper.
    pub java: bool,
    /// External shell score commands.
    pub external: bool,
}

impl BlueLiveRuntimes {
    fn allows(self, language: &str) -> bool {
        match language {
            "javascript" => self.javascript,
            "external" => self.external,
            _ => self.java,
        }
    }
}

/// One On Load script, as (language, code, duration).
pub type BlueLiveOnLoad = (String, String, f64);

/// What the caller of one Live batch supplies.
#[derive(Clone, Debug, Default)]
pub struct BlueLiveRun {
    pub runtimes: BlueLiveRuntimes,
    /// Seeds unseeded random processors and JMask. None refuses them.
    pub seed: Option<u64>,
    /// Whether a scripted batch runs On Load first. A script session that
    /// already ran it says false.
    pub on_load: bool,
    /// `blue_live_on_load` of this document when the caller already has it.
    pub on_load_scripts: Option<Arc<[BlueLiveOnLoad]>>,
    /// Checked between cells and between the objects of a cell.
    pub cancelled: Arc<AtomicBool>,
}

fn runtime_needed(language: &str) -> &'static str {
    match language {
        "javascript" => {
            "JavaScript, which this project has not been allowed to run. Allow scripts in Blue first"
        }
        "python" => {
            "Python, which this project has not been allowed to run. Allow scripts in Blue first"
        }
        "external" => {
            "External commands, which this project has not been allowed to run. Allow scripts in Blue first"
        }
        _ => "Clojure, which this project has not been allowed to run. Allow scripts in Blue first",
    }
}

/// An instrument or p-field value, a number or a string.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum BlueLiveField {
    Number(f64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueLiveNote {
    pub instrument: BlueLiveField,
    pub onset_seconds: f64,
    pub duration_seconds: f64,
    pub pfields: Vec<BlueLiveField>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueLiveBatch {
    pub document: String,
    pub revision: u32,
    pub notes: Vec<BlueLiveNote>,
}

impl crate::project::BlueData {
    // A literal Machine is a host-free performance. Decide this from the
    // requested cells only, before a grant prompt or On Load session starts.
    pub(in crate::project) fn literal_live_batch(&self, request: &BlueLiveTrigger) -> bool {
        self.chosen_live_sounds(request)
            .any(|sound| sound.literal_machine_clip())
    }

    // The shared scheduler uses canonical IDs and skips empty instrument
    // bodies. RuntimeScoreHost::resolveOwnedTarget bounds the integer part
    // by INT16_MAX, leaving a fractional instance suffix intact.
    fn live_machine_target(&self, instrument: &BlueLiveField) -> bool {
        let BlueLiveField::Number(p1) = *instrument else {
            return false;
        };
        if !(1.0..f64::from(i16::MAX) + 1.0).contains(&p1) {
            return false;
        }
        let id = (p1 as u32).to_string();
        self.assignment.iter().any(|a| {
            a.id == id
                && a.enabled
                && !a.private
                && a.track.is_none()
                && (a.instrument.blue_x7.is_some() || !a.instrument.text.is_empty())
        })
    }

    pub(in crate::project) fn chosen_live_sounds<'a>(
        &'a self,
        request: &'a BlueLiveTrigger,
    ) -> impl Iterator<Item = &'a crate::project::score::Object> {
        self.live
            .objects()
            .map(|(_, object)| object)
            .filter(move |object| match request {
                BlueLiveTrigger::Selected(id) => object.id == *id,
                BlueLiveTrigger::Enabled => object.enabled,
            })
            .filter_map(|object| object.sound.as_deref())
    }
}

impl ProjectDocument {
    /// Prepare cells that need no script runtime.
    pub fn prepare_blue_live_trigger(
        &self,
        request: BlueLiveTrigger,
    ) -> Result<BlueLiveBatch, CompileError> {
        self.prepare_blue_live(request, &BlueLiveRun::default(), None)
    }

    /// Prepare cells, running scripts in the caller's host. A batch needing a
    /// runtime that is not granted is refused before the host is called.
    pub fn prepare_blue_live_trigger_with_host<'a>(
        &self,
        request: BlueLiveTrigger,
        run: &BlueLiveRun,
        host: &'a mut CompileHost<'a>,
    ) -> Result<BlueLiveBatch, CompileError> {
        self.prepare_blue_live(request, run, Some(host))
    }

    /// Whether a batch needs a script runtime. A batch that cannot be prepared
    /// answers no and reports why when it is.
    pub fn blue_live_is_scripted(&self, request: &BlueLiveTrigger) -> bool {
        let Ok(data) = self.compilable() else {
            return false;
        };
        if data.literal_live_batch(request) {
            return false;
        }
        let mut needed = BTreeSet::new();
        data.chosen_live_sounds(request)
            .all(|sound| data.score.live_runtimes(sound, &mut needed).is_ok())
            && !needed.is_empty()
    }

    /// What On Load would run for Blue Live. A script session is current only
    /// while this is unchanged.
    pub fn blue_live_on_load(&self) -> Result<Vec<BlueLiveOnLoad>, CompileError> {
        let data = self.compilable()?;
        let mut loaded = Vec::new();
        let mut probe = |request| {
            if let HostRequest::Script {
                language,
                code,
                duration,
                ..
            } = request
            {
                loaded.push((language, code, duration));
            }
            Ok(HostReply::Text {
                text: String::new(),
            })
        };
        data.score.on_load(
            data.live
                .objects()
                .filter_map(|(_, object)| object.sound.as_deref()),
            &mut Session {
                callback: Some(&mut probe),
                ..Session::default()
            },
            false,
        )?;
        Ok(loaded)
    }

    fn prepare_blue_live<'a>(
        &self,
        request: BlueLiveTrigger,
        run: &BlueLiveRun,
        host: Option<&'a mut CompileHost<'a>>,
    ) -> Result<BlueLiveBatch, CompileError> {
        let data = self.compilable()?;
        let runtimes = run.runtimes;
        let host_free = data.literal_live_batch(&request);
        let chosen: Vec<_> = match request {
            BlueLiveTrigger::Selected(id) => vec![
                data.live
                    .objects()
                    .map(|(_, object)| object)
                    .find(|object| object.id == id)
                    .ok_or_else(|| {
                        CompileError::new(PATH, format!("Live cell {id} is no longer present."))
                    })?,
            ],
            BlueLiveTrigger::Enabled => data
                .live
                .objects()
                .map(|(_, object)| object)
                .filter(|object| object.enabled && object.sound.is_some())
                .collect(),
        };
        let mut first_script = None;
        let mut denied = None;
        for cell in &chosen {
            let mut needed = BTreeSet::new();
            let sound = cell
                .sound
                .as_deref()
                .ok_or_else(|| in_cell(cell, "No SoundObject is available."))?;
            data.score
                .live_runtimes(sound, &mut needed)
                .map_err(|error| in_cell(cell, &error.message))?;
            // Check every cell for structural refusals before reporting a
            // batch conflict or asking for a grant that cannot enable it.
            if !needed.is_empty() {
                first_script.get_or_insert(*cell);
            }
            if denied.is_none()
                && let Some(language) = needed.iter().find(|name| !runtimes.allows(name))
            {
                denied = Some(in_cell(
                    cell,
                    &format!("needs {}.", runtime_needed(language)),
                ));
            }
        }
        if host_free && let Some(cell) = first_script {
            return Err(in_cell(
                cell,
                "A literal Machine cannot share a Blue Live trigger with scripts.",
            ));
        }
        if let Some(error) = denied {
            return Err(error);
        }

        let mut session = Session::default();
        if first_script.is_some() {
            // Scripts may depend on On Load definitions, as in a Score render.
            // Check all of it first, so a missing grant runs nothing.
            let loaded = match &run.on_load_scripts {
                Some(loaded) => loaded.clone(),
                None => self.blue_live_on_load()?.into(),
            };
            if let Some((language, ..)) = loaded
                .iter()
                .find(|(language, ..)| !runtimes.allows(language))
            {
                return Err(CompileError::new(
                    PATH,
                    format!("An On Load script needs {}.", runtime_needed(language)),
                ));
            }
            session = Session {
                callback: host,
                python_processor: runtimes.java,
                ..Session::default()
            };
            if run.on_load {
                let live = data
                    .live
                    .objects()
                    .filter_map(|(_, object)| object.sound.as_deref());
                data.score
                    .on_load(live, &mut session, false)
                    .map_err(|error| {
                        CompileError::new(
                            PATH,
                            format!("An On Load script failed: {}", error.message),
                        )
                    })?;
            }
        }
        session.live_seed = run.seed;
        session.cancelled = Some(run.cancelled.clone());

        let mut notes = Vec::new();
        for cell in chosen {
            if run.cancelled.load(Ordering::Acquire) {
                return Err(CompileError::new(PATH, "Preparation was cancelled."));
            }
            let sound = cell.sound.as_deref().expect("checked above");
            let generated = data
                .score
                .live_notes(sound, 60. / data.live.tempo as f64, &mut session)
                .map_err(|error| in_cell(cell, &error.message))?;
            if generated.len() > MAX_BATCH_NOTES - notes.len() {
                return Err(in_cell(
                    cell,
                    &format!("The Blue Live batch exceeds {MAX_BATCH_NOTES} notes."),
                ));
            }
            // A Live Machine owns no Track or private voice. Validate the
            // final p1 after processors, including fractional instance tags.
            // The powered input run still checks its own installed targets.
            if sound.literal_machine_clip()
                && generated
                    .iter()
                    .any(|note| !data.live_machine_target(&note.instrument))
            {
                return Err(in_cell(
                    cell,
                    "Machine notes need a nonempty, enabled Orchestra instrument numbered 1 to 32767.",
                ));
            }
            notes.extend(generated);
        }
        Ok(BlueLiveBatch {
            document: self.document.clone(),
            revision: self.revision,
            notes,
        })
    }
}

fn in_cell(cell: &LiveObject, message: &str) -> CompileError {
    let name = cell
        .sound
        .as_deref()
        .map_or("", |sound| sound.clip_metadata().0);
    CompileError::new(
        PATH,
        format!("Live cell \"{name}\" ({}): {message}", cell.id),
    )
}

/// Strictly named wire request. Authored cells always use their stable IDs.
pub enum BlueLiveTriggerRequest {
    Selected { id: String },
    Enabled {},
}

impl<'de> Deserialize<'de> for BlueLiveTriggerRequest {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
        enum Fields {
            Selected { id: String },
            Enabled {},
        }
        Ok(match named(d)? {
            Fields::Selected { id } => Self::Selected { id },
            Fields::Enabled {} => Self::Enabled {},
        })
    }
}

impl From<BlueLiveTriggerRequest> for BlueLiveTrigger {
    fn from(request: BlueLiveTriggerRequest) -> Self {
        match request {
            BlueLiveTriggerRequest::Selected { id } => Self::Selected(id),
            BlueLiveTriggerRequest::Enabled {} => Self::Enabled,
        }
    }
}
