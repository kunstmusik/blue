//! Project-owned timeline markers and the supported Clojure dependency list.
use super::{
    coordinate,
    xml::{Element, Result, Writer},
};
use crate::time::TimeValue;

#[derive(Retained, Clone, Debug, Default)]
pub(super) struct Markers(pub(super) Vec<(String, TimeValue)>);

impl Markers {
    pub(super) fn read(list: Option<&Element>) -> Result<Self> {
        let Some(list) = list else {
            return Ok(Self::default());
        };
        list.shape(&[], &["marker"], &["marker"])?;
        let mut markers = Vec::new();
        for n in &list.children {
            n.validate(&["name", "time"], &["time", "timePosition"], &[], true)?;
            let mut positions = Vec::new();
            for t in &n.children {
                positions.push(if t.attr("type").is_some() {
                    coordinate::read(t, false)?
                } else {
                    TimeValue::Beats(t.number()?)
                });
            }
            if n.attr("time").is_some() {
                positions.push(TimeValue::Beats(n.attr_number("time")?));
            }
            if !n.content.trim().is_empty() {
                positions.push(TimeValue::Beats(n.parse_number(&n.content, "#text")?));
            }
            let time = positions.first().copied().unwrap_or(TimeValue::Beats(0.0));
            if positions.iter().any(|p| *p != time) {
                return Err(n.issue(
                    "conflict",
                    None,
                    None,
                    "Marker time representations disagree.",
                    "Keep one authoritative marker time or equal aliases.",
                ));
            }
            markers.push((n.attr("name").unwrap_or_default().into(), time));
        }
        Ok(Self(markers))
    }
    pub(super) fn write(&self, w: &mut Writer) {
        if self.0.is_empty() {
            w.empty("markersList", &[]);
            return;
        }
        w.open("markersList", &[]);
        for (name, time) in &self.0 {
            w.open("marker", &[("name", name)]);
            coordinate::write(w, "time", *time, false);
            w.close("marker");
        }
        w.close("markersList");
    }
}

const CLOJURE: &str = "blue.clojure.project.ClojureProjectData";

/// One persisted Clojure library entry. Authoring stores this as data.
#[derive(Retained, Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ClojureDependency {
    pub coordinates: String,
    pub version: String,
}

impl<'de> serde::Deserialize<'de> for ClojureDependency {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            coordinates: String,
            version: String,
        }

        let Fields {
            coordinates,
            version,
        } = super::operation::named(d)?;
        Ok(Self {
            coordinates,
            version,
        })
    }
}

#[derive(Retained, Clone, Debug, Default)]
pub(super) struct PluginData {
    // An explicitly present empty plugin is distinct from no plugin.
    pub(super) clojure: Option<Vec<ClojureDependency>>,
}
impl PluginData {
    pub(super) fn read(node: Option<&Element>) -> Result<Self> {
        let Some(node) = node else {
            return Ok(Self::default());
        };
        node.shape(&[], &["blueDataObject"], &[])?;
        let Some(plugin) = node.one("blueDataObject") else {
            return Ok(Self::default());
        };
        plugin.shape(
            &["bdoType"],
            &["clojureLibraryEntry"],
            &["clojureLibraryEntry"],
        )?;
        if plugin.attr("bdoType") != Some(CLOJURE) {
            return Err(plugin.issue(
                "type",
                Some("@bdoType"),
                Some(plugin.attr("bdoType").unwrap_or_default()),
                "Unsupported project plugin type.",
                "Use a supported Clojure project payload.",
            ));
        }
        let mut entries = vec![];
        for e in &plugin.children {
            e.shape(&[], &["coordinates", "version"], &[])?;
            entries.push(ClojureDependency {
                coordinates: e.string_or("coordinates", "org/library-name")?,
                version: e.string_or("version", "1.0.0")?,
            });
        }
        Ok(Self {
            clojure: Some(entries),
        })
    }
    pub(super) fn write(&self, w: &mut Writer) {
        let Some(entries) = &self.clojure else {
            w.empty("pluginData", &[]);
            return;
        };
        w.open("pluginData", &[]);
        let attrs = [("bdoType", CLOJURE)];
        if entries.is_empty() {
            w.empty("blueDataObject", &attrs);
        } else {
            w.open("blueDataObject", &attrs);
            for dep in entries {
                w.open("clojureLibraryEntry", &[]);
                w.leaf("coordinates", &dep.coordinates);
                w.leaf("version", &dep.version);
                w.close("clojureLibraryEntry");
            }
            w.close("blueDataObject");
        }
        w.close("pluginData");
    }
}

impl ClojureDependency {
    /// Whether `value` matches the Java loader's `<group>/<artifact>` pattern.
    pub fn is_valid_coordinates(value: &str) -> bool {
        value.split_once('/').is_some_and(|(group, artifact)| {
            Self::is_valid_version(group) && Self::is_valid_version(artifact)
        })
    }

    /// Whether `value` matches the Java loader's `[A-Za-z0-9_.-]+` token pattern
    /// without dot-traversal or empty dot segments.
    pub fn is_valid_version(value: &str) -> bool {
        !value.is_empty()
            && !value.starts_with('.')
            && !value.ends_with('.')
            && !value.contains("..")
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    }
}

impl super::BlueData {
    /// Project-declared Clojure dependencies, in persisted order.
    pub fn clojure_dependencies(&self) -> &[ClojureDependency] {
        self.plugins.clojure.as_deref().unwrap_or(&[])
    }

    /// Whether the project declares any Clojure dependencies.
    pub fn has_clojure_dependencies(&self) -> bool {
        !self.clojure_dependencies().is_empty()
    }
}

impl super::ProjectDocument {
    /// Project-declared Clojure dependencies, in persisted order.
    pub fn clojure_dependencies(&self) -> &[ClojureDependency] {
        self.project()
            .map_or(&[], super::BlueData::clojure_dependencies)
    }

    /// The canonical length-prefixed bytes of the project's ordered Clojure
    /// dependency list, for fingerprinting without collisions.
    pub fn clojure_dependencies_source(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut put = |part: &str| {
            bytes.extend((part.len() as u64).to_le_bytes());
            bytes.extend(part.as_bytes());
        };
        put("blue-clojure-dependencies-v1");
        for dep in self.clojure_dependencies() {
            put(&dep.coordinates);
            put(&dep.version);
        }
        bytes
    }
}
