//! Standalone resources use their owning class's reader without a project
//! or project version. Only the host knows how an item's XML was obtained.
use super::{
    Diagnostic, Element, Issue, LoadReport, Result, Writer, XmlSource, bsb::Preset,
    instrument::GenericInstrument, mixer::Effect, opcode::Opcode, score::Object,
};
use serde::{Deserialize, Serialize};

mod editing;
mod piano_roll;
mod preview;
mod sound_editing;
pub use editing::{
    ResourceField, ResourceFieldKey, ResourceKnobEdit, ResourceOpcode, ResourceOpcodeEdit,
};
pub use piano_roll::ResourcePianoRoll;
pub use preview::ResourcePreview;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResourceKind {
    Instrument,
    Effect,
    SoundObject,
    Udo,
    Preset,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResourceOrigin {
    Disk,
    Library,
    BlueShare,
}

impl ResourceKind {
    fn roots(self) -> &'static [&'static str] {
        match self {
            Self::Instrument => &["instrument"],
            Self::Effect => &["effect"],
            Self::Udo => &["udo"],
            Self::SoundObject => &["soundObject"],
            Self::Preset => &["preset", "presetGroup"],
        }
    }
}

#[derive(Clone, Debug)]
struct SoundContext {
    clock: std::sync::Arc<crate::time::TimeContext>,
    ruler: super::timing::TimeState,
}

#[derive(Clone, Debug)]
enum Payload {
    Instrument(std::sync::Arc<GenericInstrument>),
    Effect(std::sync::Arc<Effect>),
    Sound(Box<Object>, Option<Box<SoundContext>>),
    Udo(Opcode),
    Preset(Preset),
}

/// The accepted resource is independent of the parsed XML and any project.
#[derive(Clone, Debug)]
pub struct Resource(Payload);

/// A failed read carries diagnostics and no savable resource.
#[derive(Debug)]
pub struct ResourceLoad {
    pub report: LoadReport,
    pub value: Option<Resource>,
}

/// Caller metadata is descriptive. No path or remote service is opened.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceSource {
    pub kind: ResourceKind,
    pub origin: ResourceOrigin,
    pub label: String,
    pub id_prefix: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceSnapshot {
    #[serde(flatten)]
    pub report: LoadReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xml: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opcode_csd: Option<String>,
}

impl ResourceLoad {
    pub fn snapshot(self) -> ResourceSnapshot {
        ResourceSnapshot {
            report: self.report,
            xml: self.value.as_ref().map(Resource::save_xml),
            opcode_csd: self.value.as_ref().and_then(Resource::opcode_csd),
        }
    }
}

/// Isolated resource reads share type checks, local migrations and writers
/// with project loads. A caller can retain warnings alongside the value.
pub fn read_resource_xml(xml: &str, source: &ResourceSource) -> ResourceLoad {
    let mut issues = Vec::new();
    let candidate = Resource::read(xml, source, &mut issues);
    let value = match candidate {
        Ok(value) => Some(value),
        Err(issue) => {
            issues.push(*issue);
            None
        }
    };
    let kind = match source.origin {
        ResourceOrigin::Library => "library",
        ResourceOrigin::Disk | ResourceOrigin::BlueShare => source.kind.roots()[0],
    };
    let diagnostics = issues
        .into_iter()
        .map(|issue| Diagnostic {
            source: XmlSource {
                kind,
                label: source.label.clone(),
            },
            issue,
        })
        .collect();
    ResourceLoad {
        report: LoadReport {
            ok: value.is_some(),
            diagnostics,
        },
        value,
    }
}

impl Resource {
    pub(super) fn project_sound(
        object: &Object,
        context: std::sync::Arc<crate::time::TimeContext>,
        ruler: &super::timing::TimeState,
    ) -> Self {
        Self(Payload::Sound(
            Box::new(object.clone()),
            Some(Box::new(SoundContext {
                clock: context,
                ruler: ruler.clone(),
            })),
        ))
    }

    /// A pending coordinate draft cannot be rebound to a changed tempo map.
    pub fn same_edit_clock(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Payload::Sound(_, Some(a)), Payload::Sound(_, Some(b))) => {
                std::sync::Arc::ptr_eq(&a.clock, &b.clock)
            }
            (Payload::Sound(_, Some(_)), _) | (_, Payload::Sound(_, Some(_))) => false,
            _ => true,
        }
    }

    fn read(xml: &str, source: &ResourceSource, warnings: &mut Vec<Issue>) -> Result<Self> {
        let mut node = Element::parse(xml)?;
        let roots = source.kind.roots();
        if !roots.contains(&node.name.as_str()) {
            return Err(node.issue(
                "root",
                Some("#root"),
                Some(&node.name),
                &format!(
                    "Unexpected XML root {}; expected {}.",
                    node.name,
                    roots.join(" or ")
                ),
                &format!(
                    "Use one of the supported root elements: {}.",
                    roots.join(", ")
                ),
            ));
        }
        Ok(Self(match source.kind {
            ResourceKind::Instrument => Payload::Instrument(std::sync::Arc::new(
                GenericInstrument::read(&node, warnings, &source.id_prefix)?,
            )),
            ResourceKind::Effect => Payload::Effect(std::sync::Arc::new(Effect::read(
                &node,
                warnings,
                &source.id_prefix,
            )?)),
            ResourceKind::SoundObject => {
                super::timing::prepare_states(&mut node, warnings)?;
                Payload::Sound(Box::new(Object::read_live(&node, warnings)?), None)
            }
            ResourceKind::Preset => Payload::Preset(Preset::read(&node)?),
            ResourceKind::Udo => Payload::Udo(Opcode::read(&node, warnings)?),
        }))
    }
    pub fn save_xml(&self) -> String {
        let mut w = Writer::default();
        match &self.0 {
            Payload::Instrument(i) => i.write(&mut w),
            Payload::Effect(e) => e.write(&mut w),
            Payload::Sound(s, _) => s.write_live(&mut w),
            Payload::Udo(o) => o.write(&mut w),
            Payload::Preset(p) => p.write(&mut w),
        }
        w.finish()
    }
    /// Standalone UDOs can render without an arrangement or any host.
    pub fn opcode_csd(&self) -> Option<String> {
        if let Payload::Udo(udo) = &self.0 {
            Some(udo.render())
        } else {
            None
        }
    }
}
