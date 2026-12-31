//! Preset order and selections are durable. Values use JavaScript UTF-16 key order.
pub(in crate::project) mod author;
use super::{Element, Result, Writer};
use std::collections::{HashMap, HashSet};

#[derive(Retained, Clone, Debug)]
pub(in crate::project) enum Preset {
    Value {
        name: String,
        id: String,
        settings: Vec<(String, String)>,
    },
    Group {
        name: String,
        selected: String,
        modified: bool,
        children: Vec<Self>,
    },
}

impl Preset {
    pub(in crate::project) fn reserve_dropdown_settings(&self, ids: &mut HashSet<String>) {
        match self {
            Self::Value { settings, .. } => {
                ids.extend(
                    settings
                        .iter()
                        .filter_map(|(_, value)| value.strip_prefix("id:").map(str::to_owned)),
                );
            }
            Self::Group { children, .. } => {
                for child in children {
                    child.reserve_dropdown_settings(ids);
                }
            }
        }
    }

    pub(in crate::project) fn rekey_dropdown_settings(
        &mut self,
        replacements: &HashMap<String, HashMap<String, String>>,
    ) {
        match self {
            Self::Value { settings, .. } => {
                for (key, value) in settings {
                    if let Some(id) = value.strip_prefix("id:")
                        && let Some(next) = replacements.get(key).and_then(|ids| ids.get(id))
                    {
                        *value = format!("id:{next}");
                    }
                }
            }
            Self::Group { children, .. } => {
                for child in children {
                    child.rekey_dropdown_settings(replacements);
                }
            }
        }
    }

    pub(in crate::project) fn read(node: &Element) -> Result<Self> {
        let mut ids = HashSet::new();
        let mut selections = Vec::new();
        let mut result = Self::parse(node, node, &mut ids, &mut selections)?;
        for id in selections {
            if !ids.contains(&id) {
                return Err(node.issue(
                    "reference",
                    Some("@currentPresetUniqueId"),
                    Some(&id),
                    "Selected preset reference does not exist.",
                    "Select a preset in this tree or clear the reference.",
                ));
            }
        }
        // Resolve selections only against authored IDs. An absent ID must
        // never turn a dangling selection into a valid one.
        result.assign_missing_ids(
            &mut (1..)
                .map(|i: usize| format!("preset-{i}"))
                .filter(|id| !ids.contains(id)),
        );
        Ok(result)
    }

    fn assign_missing_ids(&mut self, available: &mut impl Iterator<Item = String>) {
        match self {
            Self::Value { id, .. } => {
                if id.is_empty() {
                    *id = available.next().expect("finite preset tree");
                }
            }
            Self::Group { children, .. } => {
                for child in children {
                    child.assign_missing_ids(available);
                }
            }
        }
    }
    fn parse(
        node: &Element,
        root: &Element,
        ids: &mut HashSet<String>,
        selections: &mut Vec<String>,
    ) -> Result<Self> {
        if node.name == "preset" {
            node.shape(&["name", "uniqueId"], &["setting"], &["setting"])?;
            let id = node.attr("uniqueId").unwrap_or_default().to_owned();
            if node.attr("uniqueId").is_some() && id.trim().is_empty() {
                return Err(node.issue(
                    "value",
                    Some("@uniqueId"),
                    Some(&id),
                    "Preset ID must be nonempty.",
                    "Supply a nonempty ID or omit a historical ID.",
                ));
            }
            if !id.is_empty() && !ids.insert(id.clone()) {
                return Err(root.issue(
                    "conflict",
                    Some("@uniqueId"),
                    Some(&id),
                    "Duplicate preset identity.",
                    "Use unique preset identities.",
                ));
            }
            let mut keys = HashSet::new();
            let mut settings = Vec::new();
            for setting in &node.children {
                setting.validate(&["name"], &[], &[], true)?;
                let name = setting.attr("name").unwrap_or_default();
                if name.is_empty() || !keys.insert(name) {
                    return Err(setting.issue(
                        "value",
                        Some("@name"),
                        Some(name),
                        "Setting requires a unique nonempty key.",
                        "Keep one scalar setting for each key.",
                    ));
                }
                settings.push((name.to_owned(), setting.content.clone()));
            }
            settings.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            return Ok(Self::Value {
                name: node.attr("name").unwrap_or_default().into(),
                id,
                settings,
            });
        }
        node.shape(
            &["name", "currentPresetUniqueId", "currentPresetModified"],
            &["preset", "presetGroup"],
            &["preset", "presetGroup"],
        )?;
        let selected = node
            .attr("currentPresetUniqueId")
            .unwrap_or_default()
            .to_owned();
        if !selected.is_empty() {
            selections.push(selected.clone())
        }
        Ok(Self::Group {
            name: node.attr("name").unwrap_or("Presets").into(),
            selected,
            modified: node.attr("currentPresetModified").is_some()
                && node.attr_bool("currentPresetModified")?,
            children: node
                .children
                .iter()
                .map(|n| Self::parse(n, root, ids, selections))
                .collect::<Result<_>>()?,
        })
    }
    pub(in crate::project) fn write(&self, w: &mut Writer) {
        match self {
            Self::Value { name, id, settings } => {
                let attrs = [("name", name.as_str()), ("uniqueId", id.as_str())];
                if settings.is_empty() {
                    w.empty("preset", &attrs);
                    return;
                }
                w.open("preset", &attrs);
                for (k, v) in settings {
                    w.leaf_with_attrs("setting", &[("name", k)], v);
                }
                w.close("preset");
            }
            Self::Group {
                name,
                selected,
                modified,
                children,
            } => {
                let mut attrs = vec![("name", name.as_str())];
                if !selected.is_empty() {
                    attrs.push(("currentPresetUniqueId", selected));
                }
                attrs.push((
                    "currentPresetModified",
                    if *modified { "true" } else { "false" },
                ));
                if children.is_empty() {
                    w.empty("presetGroup", &attrs);
                    return;
                }
                w.open("presetGroup", &attrs);
                for child in children {
                    child.write(w);
                }
                w.close("presetGroup");
            }
        }
    }
}
