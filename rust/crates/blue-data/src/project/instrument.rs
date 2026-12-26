pub(super) mod editing;
pub(in crate::project) mod envelope;
mod library;
pub(super) mod machine_controls;
use super::blue_x7::{BLUE_X7, BlueX7};
use super::bsb::{Interface, Preset};
use super::mixer::Parameter;
use std::sync::Arc;
pub(super) const BSB: &str = "blue.orchestra.BlueSynthBuilder";
use super::opcode::OpcodeList;
use super::xml::{Element, Issue, Result, Writer};
pub(in crate::project) use editing::{
    locate_instrument, new_track_instrument, track_instrument_copy,
};
pub(super) use library::resolve_library;

pub(super) const ALL_NOTES_OFF_ID: &str = "blueAllNotesOff";
pub(super) const GENERIC: &str = "blue.orchestra.GenericInstrument";

const PYTHON: &str = "blue.orchestra.PythonInstrument";
const JS: &str = "blue.orchestra.JavaScriptInstrument";
const RHINO: &str = "blue.orchestra.RhinoInstrument";
const DEFAULT_GENERIC_NAME: &str = "untitled";

#[derive(Retained, Clone, Debug, Default)]
pub(super) struct Arrangement(Vec<Assignment>);
impl Arrangement {
    pub fn read(
        node: &Element,
        warnings: &mut Vec<Issue>,
        parameter_ids: &super::migration::ParameterIds,
    ) -> Result<Self> {
        node.shape(&[], &["instrumentAssignment"], &["instrumentAssignment"])?;
        Ok(Self(
            node.many("instrumentAssignment")
                .enumerate()
                .map(|(i, item)| {
                    Assignment::read(item, warnings, &parameter_ids.instrument_prefix(i))
                })
                .collect::<Result<_>>()?,
        ))
    }
    pub(super) fn append_private(
        &mut self,
        id: String,
        instrument: GenericInstrument,
        track: Option<String>,
        voice: Option<VoiceSite>,
    ) {
        self.0.push(Assignment {
            id,
            enabled: true,
            private: true,
            voice,
            track,
            instrument,
        });
    }
    pub(super) fn append_track(&mut self, id: u32, track: &str, instrument: &GenericInstrument) {
        self.0.push(Assignment {
            id: id.to_string(),
            enabled: true,
            private: false,
            voice: None,
            track: Some(track.into()),
            instrument: instrument.clone(),
        });
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Assignment> {
        self.0.iter()
    }
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, Assignment> {
        self.0.iter_mut()
    }
    pub fn write(&self, w: &mut Writer) {
        if self.0.is_empty() {
            w.empty("arrangement", &[]);
            return;
        }
        w.open("arrangement", &[]);
        for item in self.iter() {
            item.write(w);
        }
        w.close("arrangement");
    }
}

/// The authored origin of a private voice. The addresses name score objects
/// and are only compared against the score that was just rendered.
#[derive(Retained, Clone, Copy, Debug, PartialEq)]
pub(in crate::project) struct VoiceSite {
    pub machine: usize,
    pub placement: usize,
    pub envelope: Option<envelope::Envelope>,
}

#[derive(Retained, Clone, Debug)]
pub(super) struct Assignment {
    pub id: String,
    pub(super) enabled: bool,
    pub instrument: GenericInstrument,
    // Render-only assignments are appended to a disposable arrangement.
    pub private: bool,
    pub voice: Option<VoiceSite>,
    pub track: Option<String>,
}

impl Assignment {
    /// An assignment that only carries a Track's own instrument.
    pub(super) fn detached_track(track: &str, instrument: GenericInstrument) -> Self {
        Self {
            id: format!("track-{track}"),
            enabled: true,
            private: false,
            voice: None,
            track: Some(track.into()),
            instrument,
        }
    }

    pub(super) fn number(&self) -> Option<u32> {
        arrangement_number(&self.id)
    }

    pub(super) fn expand_target(&self, text: &str) -> String {
        let literal = self
            .number()
            .map_or_else(|| format!("\"{}\"", self.id), |n| n.to_string());
        text.replace("<INSTR_ID>", &literal)
            .replace("<INSTR_NAME>", &self.id)
    }

    fn read(node: &Element, warnings: &mut Vec<Issue>, prefix: &str) -> Result<Self> {
        if let Some(value) = node.attr("instrumentId") {
            return Err(node.issue(
                "reference",
                Some("@instrumentId"),
                Some(value),
                "Historical instrument reference has no project library.",
                "Restore the referenced instrument library or embed the instrument.",
            ));
        }
        node.shape(
            &["arrangementId", "isEnabled", "id", "enabled"],
            &["instrument"],
            &[],
        )?;
        for (current, legacy) in [("arrangementId", "id"), ("isEnabled", "enabled")] {
            if node.attr(current).is_some() && node.attr(legacy).is_some() {
                return Err(node.issue(
                    "conflict",
                    Some(&format!("@{legacy}")),
                    None,
                    "Assignment attribute aliases coexist.",
                    "Keep only the canonical assignment attribute.",
                ));
            }
        }
        let id = node
            .attr("arrangementId")
            .or_else(|| node.attr("id"))
            .unwrap_or("0")
            .to_owned();
        let enabled = if node.attr("enabled").is_some() {
            node.attr_bool("enabled")?
        } else if node.attr("isEnabled").is_some() {
            node.attr_bool("isEnabled")?
        } else {
            true
        };
        let embedded = node.one("instrument").ok_or_else(|| {
            node.issue(
                "cardinality",
                Some("instrument"),
                None,
                "Assignment requires one resolved instrument.",
                "Embed the assigned instrument or load its historical project library.",
            )
        })?;
        Ok(Self {
            id,
            enabled,
            private: false,
            voice: None,
            track: None,
            instrument: GenericInstrument::read(embedded, warnings, prefix)?,
        })
    }
    pub fn write(&self, w: &mut Writer) {
        w.open(
            "instrumentAssignment",
            &[
                ("arrangementId", &self.id),
                ("isEnabled", &self.enabled.to_string()),
            ],
        );
        self.instrument.write(w);
        w.close("instrumentAssignment");
    }
}

fn arrangement_number(id: &str) -> Option<u32> {
    id.parse::<u32>()
        .ok()
        .filter(|&n| n > 0 && n < u32::MAX && !id.starts_with('+'))
}

pub(super) fn named_always_on_id(source: &str) -> Option<String> {
    (!source.bytes().all(|c| c.is_ascii_digit())).then(|| format!("{source}_alwaysOn"))
}

#[derive(Retained, Clone, Debug)]
struct Builder {
    editable: bool,
    interface: Interface,
    presets: Option<Preset>,
    parameters: Vec<Parameter>,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            editable: true,
            interface: Interface::default(),
            presets: None,
            parameters: Vec::new(),
        }
    }
}

#[derive(Retained, Clone, Debug)]
pub(super) struct GenericInstrument {
    pub(super) kind: &'static str,
    enabled: bool,
    pub(super) name: String,
    pub(super) comment: String,
    pub(super) global_orc: String,
    pub(super) global_sco: String,
    pub text: String,
    pub(super) always_on: String,
    builder: Option<Arc<Builder>>,
    pub(super) blue_x7: Option<Box<super::blue_x7::BlueX7>>,
    pub(super) opcodes: OpcodeList,
}

impl GenericInstrument {
    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn requires_string_channels(&self) -> bool {
        self.builder
            .as_ref()
            .is_some_and(|b| b.interface.requires_string_channels())
    }
    pub(super) fn string_channels(&self) -> Vec<(String, String)> {
        self.builder
            .as_ref()
            .map_or_else(Vec::new, |b| b.interface.string_channels())
    }
    pub(super) fn string_channel_count(&self) -> usize {
        self.builder
            .as_ref()
            .map_or(0, |b| b.interface.string_channel_count())
    }
    pub(super) fn parameters(&self) -> &[Parameter] {
        self.builder
            .as_ref()
            .map_or(&[], |b| b.parameters.as_slice())
    }
    pub(super) fn scripted(&self) -> bool {
        matches!(self.kind, PYTHON | JS)
    }

    /// The runtime a scripted instrument's source needs.
    pub(super) fn script_runtime(&self) -> &'static str {
        if self.kind == JS {
            "javascript"
        } else {
            "python"
        }
    }

    pub(super) fn supports_code_editing(&self) -> bool {
        self.kind == GENERIC || self.has_widgets() || self.scripted()
    }
    pub(super) fn expand_score(&self, text: &str) -> String {
        self.builder
            .as_ref()
            .map_or_else(|| text.to_owned(), |b| b.interface.expand(text))
    }
    pub(super) fn automation_parameters(&self) -> &[Parameter] {
        self.blue_x7
            .as_ref()
            .map_or_else(|| self.parameters(), |voice| voice.parameters())
    }

    pub(super) fn automation_parameters_mut(&mut self) -> &mut [Parameter] {
        if let Some(voice) = &mut self.blue_x7 {
            voice.parameters_mut()
        } else {
            self.builder.as_mut().map_or(&mut [], |builder| {
                Arc::make_mut(builder).parameters.as_mut_slice()
            })
        }
    }

    pub(super) fn automation_interface(&self) -> Option<&Interface> {
        self.builder.as_ref().map(|builder| &builder.interface)
    }

    pub(super) fn control_count(&self) -> usize {
        self.automation_parameters().len()
    }

    pub(super) fn expand_controls(&self, text: &str, base: usize) -> String {
        self.builder.as_ref().map_or_else(
            || text.to_string(),
            |b| b.interface.expand_controls(text, &b.parameters, base),
        )
    }

    /// Reuse the exact ordered substitutions that generate the body.
    pub(in crate::project) fn builder_replacements(
        &self,
        base: usize,
    ) -> Option<Vec<(String, String)>> {
        let builder = self.builder.as_ref()?;
        Some(
            builder
                .interface
                .root
                .control_replacements(&builder.parameters, base, 0),
        )
    }

    pub(super) fn expand_widgets(&mut self, base: usize, string_base: usize) {
        if let Some(b) = &self.builder {
            self.text =
                b.interface
                    .expand_controls_with(&self.text, &b.parameters, base, string_base);
            self.always_on =
                b.interface
                    .expand_controls_with(&self.always_on, &b.parameters, base, string_base);
            self.global_orc = b.interface.expand_controls_with(
                &self.global_orc,
                &b.parameters,
                base,
                string_base,
            );
            self.global_sco = b.interface.expand_controls_with(
                &self.global_sco,
                &b.parameters,
                base,
                string_base,
            );
        }
    }
    pub(super) fn bsb_subchannel_targets(&self) -> impl Iterator<Item = &str> {
        self.builder
            .iter()
            .flat_map(|builder| builder.interface.root.subchannel_targets())
    }
    pub(super) fn has_widgets(&self) -> bool {
        self.builder.is_some()
    }
    pub(super) fn read(node: &Element, warnings: &mut Vec<Issue>, prefix: &str) -> Result<Self> {
        if node.attr("type") == Some(BLUE_X7) {
            let voice = BlueX7::read(node, warnings, prefix)?;
            return Ok(Self::with_blue_x7(voice));
        }
        let kind = match node.attr("type") {
            Some(GENERIC) => GENERIC,
            Some(PYTHON) => PYTHON,
            // Java ObjectUtilities maps the pre-rename class before deserialization.
            Some(JS | RHINO) => JS,
            Some(BSB) => BSB,
            _ => {
                return Err(node.issue(
                "type",
                Some("@type"),
                Some(node.attr("type").unwrap_or("")),
                "Unsupported or missing instrument type.",
                "Use a supported instrument type or preserve the original in the separate library archive.",
            ));
            }
        };
        let mut fields = vec![
            "name",
            "comment",
            "globalOrc",
            "globalSco",
            "instrumentText",
            "opcodeList",
        ];
        let builder = if kind == BSB {
            fields.extend([
                "alwaysOnInstrumentText",
                "graphicInterface",
                "parameterList",
                "bsbParameterList",
                "presetGroup",
            ]);
            node.shape(&["type", "enabled", "editEnabled"], &fields, &[])?;
            if let (Some(_), Some(old)) = (node.one("parameterList"), node.one("bsbParameterList"))
            {
                return Err(old.issue(
                    "conflict",
                    Some("parameterList"),
                    Some("bsbParameterList"),
                    "Competing parameterList and bsbParameterList aliases.",
                    "Keep one parameter list.",
                ));
            }
            let mut parameters = vec![];
            if let Some(list) = node
                .one("parameterList")
                .or_else(|| node.one("bsbParameterList"))
            {
                list.shape(&[], &["parameter"], &["parameter"])?;
                let mut ids = std::collections::HashSet::new();
                for (i, item) in list.children.iter().enumerate() {
                    let parameter = Parameter::read(item, &format!("{prefix}-parameter-{i}"))?;
                    if !ids.insert(parameter.id.clone()) {
                        return Err(item.unsupported("duplicate instrument parameter identity"));
                    }
                    parameters.push(parameter);
                }
            }
            let mut interface = Interface::read(node.one("graphicInterface"), warnings)?;
            interface.sync(&mut parameters, prefix);
            let mut seen = std::collections::HashSet::new();
            if parameters
                .iter()
                .any(|p| !seen.insert(&p.id) || !super::xml::valid_text(&p.id))
            {
                return Err(node.unsupported("generated parameter identity conflict"));
            }
            Some(Arc::new(Builder {
                parameters,
                editable: node.attr("editEnabled").is_none() || node.attr_bool("editEnabled")?,
                interface,
                presets: node.one("presetGroup").map(Preset::read).transpose()?,
            }))
        } else {
            node.shape(&["type", "enabled"], &fields, &[])?;
            None
        };
        Ok(Self {
            builder,
            blue_x7: None,
            always_on: node.string_or("alwaysOnInstrumentText", "")?,
            opcodes: OpcodeList::read(node.one("opcodeList"), warnings)?,
            kind,
            enabled: node.attr("enabled").is_none() || node.attr_bool("enabled")?,
            name: node.string_or(
                "name",
                if kind == GENERIC {
                    DEFAULT_GENERIC_NAME
                } else {
                    ""
                },
            )?,
            comment: node.string_or("comment", "")?,
            global_orc: node.string_or("globalOrc", "")?,
            global_sco: node.string_or("globalSco", "")?,
            text: node.string_or("instrumentText", "")?,
        })
    }

    pub(super) fn write(&self, w: &mut Writer) {
        if let Some(voice) = &self.blue_x7 {
            return voice.write(w);
        }
        let enabled = self.enabled.to_string();
        let mut attrs = vec![("type", self.kind), ("enabled", &enabled)];
        if let Some(b) = &self.builder {
            attrs.push(("editEnabled", if b.editable { "true" } else { "false" }));
        }
        w.open("instrument", &attrs);
        w.leaf("name", &self.name);
        w.leaf("comment", &self.comment);
        w.leaf("globalOrc", &self.global_orc);
        w.leaf("globalSco", &self.global_sco);
        w.leaf("instrumentText", &self.text);
        if let Some(b) = &self.builder {
            w.leaf("alwaysOnInstrumentText", &self.always_on);
            b.interface.write(w);
            if b.parameters.is_empty() {
                w.empty("parameterList", &[]);
            } else {
                w.open("parameterList", &[]);
                for p in &b.parameters {
                    p.write(w);
                }
                w.close("parameterList");
            }
            if let Some(p) = &b.presets {
                p.write(w);
            }
        }
        self.opcodes.write(w);
        w.close("instrument");
    }
}

impl GenericInstrument {
    pub(super) fn audio(name: &str, text: String) -> Self {
        Self {
            kind: GENERIC,
            enabled: true,
            name: name.into(),
            comment: String::new(),
            global_orc: String::new(),
            global_sco: String::new(),
            text,
            always_on: String::new(),
            builder: None,
            blue_x7: None,
            opcodes: Default::default(),
        }
    }
    fn blank_generic() -> Self {
        Self::audio(DEFAULT_GENERIC_NAME, String::new())
    }

    fn is_blank_generic(&self) -> bool {
        self.kind == GENERIC
            && self.enabled
            && self.name == DEFAULT_GENERIC_NAME
            && self.text.is_empty()
            && self.comment.is_empty()
            && self.global_orc.is_empty()
            && self.global_sco.is_empty()
            && self.opcodes.len() == 0
    }

    fn with_blue_x7(voice: BlueX7) -> Self {
        let name = voice.name.clone();
        Self {
            kind: BLUE_X7,
            enabled: voice.enabled,
            blue_x7: Some(Box::new(voice)),
            ..Self::audio(&name, String::new())
        }
    }

    fn blue_x7() -> Self {
        Self::with_blue_x7(BlueX7::default_voice())
    }

    // Default source and names follow the MIT TypeScript instrument models
    // at 09d6598da (python-instrument.ts and javascript-instrument.ts).
    fn python() -> Self {
        Self {
            kind: PYTHON,
            ..Self::audio(
                "PythonInstrument",
                "#use variable instrument at end of script to bring instrument back into blue\n\ninstrument = \"aout oscili 32000, 440, 1\"".into(),
            )
        }
    }

    fn javascript() -> Self {
        Self {
            kind: JS,
            ..Self::audio(
                "JavaScriptInstrument",
                "//use variable instrument at end of script to bring instrument back into blue\n\ninstrument = \"aout oscili 32000, 440, 1\";".into(),
            )
        }
    }

    fn blue_synth_builder() -> Self {
        Self {
            kind: BSB,
            builder: Some(Arc::new(Builder::default())),
            ..Self::blank_generic()
        }
    }

    pub(super) fn evaluate(
        &mut self,
        session: &mut super::host::Session<'_>,
    ) -> std::result::Result<(), super::CompileError> {
        if self.scripted() {
            self.text = session.script(
                "/blueData/arrangement/instrumentAssignment/instrument",
                if self.kind == JS {
                    "javascript"
                } else {
                    "python"
                },
                "instrument",
                &self.text,
                0.,
                None,
            )?;
            self.kind = GENERIC;
        }
        Ok(())
    }
}
