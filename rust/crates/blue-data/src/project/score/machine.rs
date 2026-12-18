//! Machine is a TypeScript extension (MIT sound-objects/machine-xml.ts).
//! Retain inactive script and template data. The timeline allocates private
//! instruments for Audio placements and Both notes that target the Machine.
use super::{Element, Result, Writer};

use crate::project::instrument::GenericInstrument;

#[derive(Clone, Debug)]
pub(super) struct Machine {
    pub(super) template: GenericInstrument,
    pub(super) output: String,
    scripted: bool,
    language: String,
    code: String,
    notes: String,
    command: String,
    comment: String,
}

impl Machine {
    pub fn read(node: &Element) -> Result<Self> {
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
        let mut warnings = vec![];
        let template = GenericInstrument::read(t, &mut warnings, "machine")?;
        // This entry point cannot surface nested instrument warnings yet.
        if let Some(warning) = warnings.into_iter().next() {
            return Err(t.unsupported(&warning.message));
        }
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
    pub fn score(
        &self,
        host: &mut crate::project::host::Session<'_>,
        duration: f64,
    ) -> std::result::Result<String, crate::project::CompileError> {
        if self.scripted {
            if host.0.is_none() {
                return Err(crate::project::CompileError::new(
                    "/blueData/score/soundObject/scoreGeneration",
                    format!("Machine requires the {} runtime.", self.language),
                ));
            }
            return host.script(
                "/blueData/score/soundObject/scoreGeneration",
                &self.language.to_ascii_lowercase(),
                "score",
                &self.template.expand_score(&self.code),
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
