//! Which script runtimes an operation needs, and the stored scripts that a
//! remembered permission is tied to. Nothing here calls a host.
use super::score::scripts::{Visit, instrument_script, object_scripts};
use super::{BlueLiveTrigger, HostReply, HostRequest, ProjectDocument};
use std::collections::{BTreeSet, HashMap};

/// A permission. Python and Clojure run in the same Java process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScriptKind {
    JavaScript,
    Java,
    External,
}

impl ScriptKind {
    pub const ALL: [Self; 3] = [Self::JavaScript, Self::Java, Self::External];

    fn of(language: &str) -> Option<Self> {
        match language {
            "javascript" => Some(Self::JavaScript),
            "python" | "clojure" => Some(Self::Java),
            "external" => Some(Self::External),
            _ => None,
        }
    }
}

/// The kinds an operation needs, each with a script that needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptNeeds {
    pub javascript: Option<String>,
    pub java: Option<String>,
    pub external: Option<String>,
    pub clojure: Option<String>,
}

impl ScriptNeeds {
    pub fn get(&self, kind: ScriptKind) -> Option<&str> {
        match kind {
            ScriptKind::JavaScript => self.javascript.as_deref(),
            ScriptKind::Java => self.java.as_deref(),
            ScriptKind::External => self.external.as_deref(),
        }
    }

    pub fn slot(&mut self, kind: ScriptKind) -> &mut Option<String> {
        match kind {
            ScriptKind::JavaScript => &mut self.javascript,
            ScriptKind::Java => &mut self.java,
            ScriptKind::External => &mut self.external,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.javascript.is_none()
            && self.java.is_none()
            && self.external.is_none()
            && self.clojure.is_none()
    }

    /// Both sets of needs. The first name of a kind is kept.
    pub fn or(mut self, other: Self) -> Self {
        self.javascript = self.javascript.or(other.javascript);
        self.java = self.java.or(other.java);
        self.external = self.external.or(other.external);
        self.clojure = self.clojure.or(other.clojure);
        self
    }

    fn add(&mut self, language: &str, name: impl FnOnce() -> String) {
        match language {
            "clojure" => {
                let label = name();
                self.java.get_or_insert_with(|| label.clone());
                self.clojure.get_or_insert(label);
            }
            "python" => {
                self.java.get_or_insert_with(name);
            }
            "javascript" => {
                self.javascript.get_or_insert_with(name);
            }
            "external" => {
                self.external.get_or_insert_with(name);
            }
            _ => {}
        }
    }
}

struct Found {
    language: &'static str,
    place: &'static str,
    name: String,
    code: String,
}

fn collect(walk: impl FnOnce(&mut Visit<'_>)) -> Vec<Found> {
    let mut found = Vec::new();
    walk(&mut |script| {
        found.push(Found {
            language: script.language,
            place: script.place,
            name: script.name,
            code: script.code.to_owned(),
        });
    });
    found
}

fn name_of(found: &[Found], language: &str, code: Option<&str>) -> String {
    found
        .iter()
        .find(|s| s.language == language && code.is_none_or(|code| s.code == code))
        .map_or_else(|| "a script".to_owned(), |s| s.name.clone())
}

impl ProjectDocument {
    fn found_scripts(&self) -> Vec<Found> {
        let Ok(data) = self.compilable() else {
            return Vec::new();
        };
        collect(|visit| {
            for assignment in data.assignment.iter() {
                let name = format!("instrument {}", assignment.id);
                instrument_script(&assignment.instrument, "instrument", name, visit);
            }
            data.score.visit_scripts(visit);
            for object in data.live.sounds() {
                object_scripts(object, visit);
            }
            for object in data.clips.iter().flat_map(|clips| clips.sounds()) {
                object_scripts(object, visit);
            }
        })
    }

    /// The kinds of script stored anywhere in the project, run or not.
    pub fn stored_scripts(&self) -> ScriptNeeds {
        let mut needs = ScriptNeeds::default();
        for script in self.found_scripts() {
            needs.add(script.language, || script.name);
        }
        needs
    }

    /// The canonical bytes of every stored script of one kind, for a
    /// fingerprint. Every part is length-prefixed, so no two sets collide.
    pub fn script_source(&self, kind: ScriptKind) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut put = |part: &str| {
            bytes.extend((part.len() as u64).to_le_bytes());
            bytes.extend(part.as_bytes());
        };
        put("blue-scripts-v1");
        put(match kind {
            ScriptKind::JavaScript => "javascript",
            ScriptKind::Java => "java",
            ScriptKind::External => "external",
        });
        for script in self.found_scripts() {
            if ScriptKind::of(script.language) == Some(kind) {
                put(script.language);
                put(script.place);
                put(&script.code);
            }
        }
        bytes
    }

    /// Unique non-empty trimmed command lines across all stored External and
    /// Machine(EXTERNAL) objects, in stable discovery order.
    pub fn external_commands(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut commands = Vec::new();
        for script in self.found_scripts() {
            if script.language == "external" && script.place == "commandLine" {
                let trimmed = script.code.trim();
                if !trimmed.is_empty() && seen.insert(trimmed.to_owned()) {
                    commands.push(trimmed.to_owned());
                }
            }
        }
        commands
    }

    /// What a Score render with these settings would call, from a pass whose
    /// host only records. A pass that cannot finish asks for every stored kind,
    /// so a project is never left unable to be allowed.
    pub fn render_script_needs(&self, disk: bool) -> ScriptNeeds {
        let found = self.found_scripts();
        if found.is_empty() {
            return ScriptNeeds::default();
        }
        let mut needs = ScriptNeeds::default();
        let mut record = |request| {
            Ok(match request {
                HostRequest::Script { language, code, .. } => {
                    needs.add(&language, || name_of(&found, &language, Some(&code)));
                    HostReply::Text {
                        text: String::new(),
                    }
                }
                HostRequest::PythonProcessor { code, notes } => {
                    needs.add("python", || name_of(&found, "python", Some(&code)));
                    HostReply::Notes { notes }
                }
                HostRequest::Audio { path } => HostReply::Audio {
                    path,
                    channels: 256,
                    sample_rate: 48_000,
                    frames: 48_000 * 3_600,
                },
            })
        };
        let complete = self
            .compile_with_host_audio_layout(disk, true, &HashMap::new(), &mut record)
            .is_ok();
        if complete {
            needs
        } else {
            needs.or(self.stored_scripts())
        }
    }

    /// What Clips playback would call. Empty when Clips cannot play at all.
    pub fn clip_script_needs(&self) -> ScriptNeeds {
        let mut needs = ScriptNeeds::default();
        // Without clips the launcher refuses before any script.
        if let Ok(data) = self.compilable()
            && data.clips.is_some()
            && let Ok(requirements) = super::csd::clip_requirements(data)
        {
            for (runtime, what) in requirements {
                needs.add(runtime, || what);
            }
        }
        needs
    }

    /// What the chosen Blue Live cells would call, On Load included.
    pub fn blue_live_script_needs(&self, request: &BlueLiveTrigger) -> ScriptNeeds {
        let mut needs = ScriptNeeds::default();
        let Ok(data) = self.compilable() else {
            return needs;
        };
        if data.literal_live_batch(request) {
            return needs;
        }
        for sound in data.chosen_live_sounds(request) {
            let mut runtimes = BTreeSet::new();
            if data.score.live_runtimes(sound, &mut runtimes).is_err() {
                // An unsupported sibling rejects the entire batch. Do not ask
                // for script access that preparation cannot use.
                return ScriptNeeds::default();
            }
            let found = collect(|visit| object_scripts(sound, visit));
            for language in runtimes {
                needs.add(language, || name_of(&found, language, None));
            }
        }
        // On Load runs only ahead of a cell that runs a script itself.
        if !needs.is_empty()
            && let Ok(loaded) = self.blue_live_on_load()
        {
            let found = self.found_scripts();
            for (language, code, _) in loaded {
                needs.add(&language, || name_of(&found, &language, Some(&code)));
            }
        }
        needs
    }
}
