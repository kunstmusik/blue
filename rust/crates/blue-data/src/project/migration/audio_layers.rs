//! Convert historical Score Audio Layers before typed Track validation.
//! Moving the original nodes retains source paths for later diagnostics.
use super::super::format::is_ecmascript_whitespace;
use super::super::mixer::UNLINKED_ASSOCIATION;
use super::{Element, Result};
use std::collections::HashSet;

#[derive(Default)]
struct Ids {
    used: HashSet<String>,
    authored: HashSet<String>,
    links: HashSet<String>,
    group: usize,
    track: usize,
}

impl Ids {
    // A generated ID must never take a later authored identity or silently
    // attach an unrelated dangling mixer channel to a newly created Track.
    fn reserve(&mut self, node: &Element, legacy: bool) {
        let legacy = legacy || node.name == "audioLayerGroup";
        if let Some(id) = node.attr("uniqueId") {
            if legacy {
                self.authored
                    .insert(id.trim_matches(is_ecmascript_whitespace).to_owned());
            } else {
                self.used
                    .insert(id.trim_matches(is_ecmascript_whitespace).to_owned());
            }
        }
        for child in &node.children {
            self.reserve(child, legacy);
        }
    }

    fn reserve_links(&mut self, node: &Element) {
        // The Mixer reserves "null" for an unlinked channel or list.
        // Clips stores group and track IDs literally, including that spelling.
        let association = node
            .attr("association")
            .or_else(|| (node.name == "association").then_some(node.content.as_str()));
        for link in [
            association.filter(|id| *id != UNLINKED_ASSOCIATION),
            node.attr("groupId"),
            node.attr("trackId"),
        ]
        .into_iter()
        .flatten()
        {
            self.links.insert(link.to_owned());
        }
        for child in &node.children {
            self.reserve_links(child);
        }
    }

    fn assign(&mut self, node: &mut Element) -> Result<()> {
        let raw = node.attr("uniqueId").unwrap_or("");
        let current = raw.trim_matches(is_ecmascript_whitespace);
        // Java keeps IDs literal. Trimming can create a link as well as break one.
        if (!current.is_empty()
            && (raw != current || self.used.contains(current))
            && self.links.contains(current))
            || (raw != current && self.links.contains(raw))
        {
            return Err(node.issue(
                "reference",
                Some("@uniqueId"),
                Some(raw),
                "A historical Audio Layer identity has an ambiguous mixer or Clips association.",
                "Give each linked group and layer a distinct, matching ID before conversion.",
            ));
        }
        let id = if !current.is_empty() && self.used.insert(current.to_owned()) {
            current.to_owned()
        } else {
            let (kind, counter) = if node.name == "track" {
                ("track", &mut self.track)
            } else {
                ("group", &mut self.group)
            };
            loop {
                *counter += 1;
                let id = format!("migrated-{kind}-{counter}");
                if !self.authored.contains(&id)
                    && !self.links.contains(&id)
                    && self.used.insert(id.clone())
                {
                    break id;
                }
            }
        };
        if let Some((_, value)) = node.attributes.iter_mut().find(|(k, _)| k == "uniqueId") {
            *value = id;
        } else {
            node.attributes.push(("uniqueId".into(), id));
        }
        Ok(())
    }
}

pub(super) fn migrate(score: &mut Element, root: &Element) -> Result<()> {
    if score.one("audioLayerGroup").is_none() {
        return Ok(());
    }
    let mut ids = Ids::default();
    ids.reserve(score, false);
    for section in root.one("mixer").into_iter().chain(root.one("clips")) {
        ids.reserve_links(section);
    }
    for group in &mut score.children {
        if group.name == "audioLayerGroup" {
            migrate_group(group, &mut ids)?;
        }
    }
    Ok(())
}

fn migrate_group(group: &mut Element, ids: &mut Ids) -> Result<()> {
    group.shape(
        &["name", "uniqueId"],
        &[
            "defaultHeightIndex",
            "tracks",
            "audioLayers",
            "audioLayer",
            "layer",
        ],
        &["audioLayer", "layer"],
    )?;
    group.name = "trackLayerGroup".into();
    ids.assign(group)?;

    // Transitional writers could emit both wrappers as well as direct layers.
    // The reference gives canonical tracks precedence regardless of XML order.
    let mut tracks = Element::container("tracks", group.path.clone());
    for name in ["tracks", "audioLayers"] {
        if let Some(container) = group.take(name) {
            let types = &["track", "audioLayer", "layer"];
            container.shape(&[], types, types)?;
            tracks.children.extend(container.children);
        }
    }
    let height = group.take("defaultHeightIndex");
    tracks.children.append(&mut group.children);
    for layer in &mut tracks.children {
        if layer.name != "track" {
            layer.shape(
                &[
                    "name",
                    "uniqueId",
                    "muted",
                    "solo",
                    "heightIndex",
                    "customHeight",
                    "automationSelectedIndex",
                ],
                &[
                    "backgroundColor",
                    "audioClip",
                    "parameterId",
                    "noteProcessorChain",
                ],
                &["audioClip", "parameterId"],
            )?;
            if let Some(chain) = layer.one("noteProcessorChain") {
                chain.shape(&[], &[], &[])?;
            }
            layer.name = "track".into();
        }
        ids.assign(layer)?;
        if layer.one("noteProcessorChain").is_none() {
            layer
                .children
                .push(Element::container("noteProcessorChain", layer.path.clone()));
        }
    }
    group.children.extend(height);
    group.children.push(tracks);
    Ok(())
}
