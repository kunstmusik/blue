//! Machine is a TypeScript extension (MIT sound-objects/machine-xml.ts).
//! Retain inactive script and template data. The timeline allocates private
//! instruments for Audio placements and Both notes that target the Machine.
mod conversion;
pub(in crate::project) mod editing;
pub(in crate::project) mod ownership;
use super::{Element, Issue, Result, Writer};

use crate::project::instrument::GenericInstrument;

#[derive(Retained, Clone, Debug)]
pub(super) struct Machine {
    pub(super) template: GenericInstrument,
    pub(super) output: String,
    scripted: bool,
    language: String,
    code: String,
    pub(super) notes: String,
    command: String,
    comment: String,
}

impl Machine {
    pub(super) fn literal_score(&self) -> bool {
        self.output == "SCORE" && !self.scripted
    }

    pub(super) fn authored() -> Self {
        Self::from_bsb(GenericInstrument::authored_machine_template())
    }

    pub fn read(node: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        let mode = node.required("outputMode")?;
        if !matches!(mode.text()?, "SCORE" | "AUDIO" | "BOTH") {
            return Err(mode.unsupported("Machine output mode"));
        }
        let score = node.required("scoreGeneration")?;
        score.shape(
            &["mode", "languageType"],
            &["code", "noteText", "commandLine"],
            &[],
        )?;
        if !matches!(score.require_attr("mode")?, "CSOUND_SCORE" | "SCRIPT") {
            return Err(score.unsupported("Machine score mode"));
        }
        let language = score.require_attr("languageType")?;
        if !matches!(language, "PYTHON" | "CLOJURE" | "JAVASCRIPT" | "EXTERNAL") {
            return Err(score.unsupported("Unknown Machine language"));
        }
        let t = node.required("instrument")?;
        if t.require_attr("type")? != "blue.orchestra.BlueSynthBuilder" {
            return Err(t.unsupported("Machine template type"));
        }
        if mode.text()? == "BOTH" && t.one("graphicInterface").is_some_and(reserves_machine_id) {
            return Err(t.issue(
                "conflict",
                Some("objectName"),
                Some("MACHINE_ID"),
                "Machine BOTH output reserves the MACHINE_ID control name.",
                "Rename the control or choose Audio or Score output.",
            ));
        }
        let template = GenericInstrument::read(t, warnings, "machine")?;
        let notes = score.required("noteText")?.text()?;
        Ok(Self {
            template,
            output: mode.text()?.into(),
            scripted: score.require_attr("mode")? == "SCRIPT",
            language: language.into(),
            code: score.required("code")?.text()?.into(),
            notes: notes.into(),
            command: score.required("commandLine")?.text()?.into(),
            comment: node.required("comment")?.text()?.into(),
        })
    }
    // Both historical classes normalize into a Machine after validating their
    // concrete payload. Keep original paths on the copied template fields.
    pub fn legacy(node: &Element, kind: &str, warnings: &mut Vec<Issue>) -> Result<Self> {
        const BUILDER: &str = "blue.orchestra.BlueSynthBuilder";
        let mut historical = Element::container("instrument", node.path.clone());
        historical.attributes.push(("type".into(), BUILDER.into()));
        // A newly constructed builder has a name. The generic BSB XML reader
        // uses a different default for a missing name in an existing instrument.
        let mut name = Element::container("name", node.path.clone());
        name.content = "untitled".into();
        historical.children.push(name);
        // Machine starts with an empty preset group. Legacy Sound's plain-text
        // adapter replaces that template with a fresh BSB (no preset group).
        if node.one("presetGroup").is_none() && node.one("instrumentText").is_none() {
            historical
                .children
                .push(Element::container("presetGroup", node.path.clone()));
        }
        if let Some(edit) = node.attr("editEnabled") {
            historical
                .attributes
                .push(("editEnabled".into(), edit.into()));
        }
        for name in ["graphicInterface", "presetGroup", "instrumentText"] {
            if let Some(field) = node.one(name) {
                historical.children.push(field.clone());
            }
        }
        let template = if let Some(current) = node.one("instrument") {
            if current.attr("type") != Some(BUILDER) {
                return Err(current.issue(
                    "type",
                    Some("@type"),
                    None,
                    "Expected BlueSynthBuilder instrument.",
                    "Use the matching instrument type.",
                ));
            }
            let template = GenericInstrument::read(current, warnings, "machine")?;
            if let Some(old) = node.one("instrumentText") {
                let previous = GenericInstrument::read(&historical, warnings, "machine")?;
                let canonical = |t: &GenericInstrument| {
                    let mut w = Writer::default();
                    t.write(&mut w);
                    w.finish()
                };
                if canonical(&previous) != canonical(&template) {
                    return Err(old.issue(
                        "conflict",
                        None,
                        None,
                        "Competing Sound instrument representations.",
                        "Keep one equivalent instrument representation.",
                    ));
                }
            }
            template
        } else {
            GenericInstrument::read(&historical, warnings, "machine")?
        };
        let old = node
            .one("isExternal")
            .map(Element::boolean)
            .transpose()?
            .map(|b| if b { "EXTERNAL" } else { "PYTHON" });
        let language = if let Some(current) = node.one("languageType") {
            let value = current.text()?.trim();
            if !matches!(value, "PYTHON" | "EXTERNAL" | "JAVASCRIPT" | "CLOJURE") {
                return Err(current.issue(
                    "value",
                    Some("#text"),
                    Some(value),
                    "Expected one of PYTHON, JAVASCRIPT, CLOJURE, EXTERNAL.",
                    "Choose a supported enum value.",
                ));
            }
            if old.is_some_and(|o| o != value) {
                return Err(current.issue(
                    "conflict",
                    None,
                    None,
                    "Conflicting ObjectBuilder language representations.",
                    "Keep one equivalent language setting.",
                ));
            }
            value
        } else {
            old.unwrap_or("PYTHON")
        };
        if let Some(syntax) = node.one("syntaxType")
            && syntax.text()? != "Python"
        {
            return Err(syntax.issue(
                "value",
                None,
                Some(syntax.text()?),
                "Unsupported historical editor syntax choice.",
                "Convert this editor choice with a compatible historical editor.",
            ));
        }
        Ok(Self {
            template,
            output: if kind == "Sound" { "AUDIO" } else { "SCORE" }.into(),
            scripted: true,
            language: language.into(),
            code: node.string_or("code", "")?,
            notes: String::new(),
            command: node.string_or("commandLine", "")?,
            comment: node.string_or("comment", "")?,
        })
    }
    /// The stored script of a runtime language and its command line, as a host
    /// would receive them.
    pub(super) fn stored_script(&self) -> Option<(&'static str, String, &str)> {
        let language = match self.language.as_str() {
            "PYTHON" => "python",
            "CLOJURE" => "clojure",
            "JAVASCRIPT" => "javascript",
            "EXTERNAL" => "external",
            _ => return None,
        };
        // Widget values are written into the script before it runs.
        let expanded = self.template.expand_score(&self.code);
        if language == "external" && self.command.trim().is_empty() && expanded.trim().is_empty() {
            return None;
        }
        Some((language, expanded, &self.command))
    }

    pub(super) fn test_language(&self) -> Option<&'static str> {
        if !self.scripted || self.output == "AUDIO" {
            return None;
        }
        match self.language.as_str() {
            "PYTHON" => Some("python"),
            "CLOJURE" => Some("clojure"),
            "JAVASCRIPT" => Some("javascript"),
            "EXTERNAL" => Some("external"),
            _ => None,
        }
    }

    pub fn score(
        &self,
        host: &mut crate::project::host::Session<'_>,
        duration: f64,
    ) -> std::result::Result<String, crate::project::CompileError> {
        if self.scripted {
            let expanded = self.template.expand_score(&self.code);
            if self.language == "EXTERNAL"
                && self.command.trim().is_empty()
                && expanded.trim().is_empty()
            {
                return Ok(String::new());
            }
            if host.callback.is_none() {
                return Err(crate::project::CompileError::new(
                    "/blueData/score/soundObject/scoreGeneration",
                    format!("Machine requires the {} runtime.", self.language),
                ));
            }
            return host.script(
                "/blueData/score/soundObject/scoreGeneration",
                &self.language.to_ascii_lowercase(),
                "score",
                &expanded,
                duration,
                Some(&self.command),
            );
        }
        Ok(self.template.expand_score(&self.notes))
    }
    pub fn write(&self, w: &mut Writer) {
        w.leaf("outputMode", &self.output);
        self.template.write(w);
        w.open(
            "scoreGeneration",
            &[
                (
                    "mode",
                    if self.scripted {
                        "SCRIPT"
                    } else {
                        "CSOUND_SCORE"
                    },
                ),
                ("languageType", &self.language),
            ],
        );
        w.leaf("code", &self.code);
        w.leaf("noteText", &self.notes);
        w.leaf("commandLine", &self.command);
        w.close("scoreGeneration");
        w.leaf("comment", &self.comment);
    }
}

fn reserves_machine_id(node: &Element) -> bool {
    node.one("objectName")
        .is_some_and(|n| n.content == "MACHINE_ID")
        || node.many("bsbObject").any(reserves_machine_id)
}
