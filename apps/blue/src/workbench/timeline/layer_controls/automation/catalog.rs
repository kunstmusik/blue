//! Present the portable catalog without using captions to identify edits.
use super::*;
use blue_data::project::{AutomationParameter, AutomationSnapshot};

#[derive(Default)]
pub(in crate::workbench::timeline) struct Catalog {
    pub(super) rows: HashMap<String, AutomationLayer>,
    parameters: Vec<Rc<AutomationParameter>>,
    lookup: HashMap<String, Option<usize>>,
    owners: HashMap<String, String>,
    names: HashMap<String, String>,
}

pub(super) enum Entry {
    Group(Group),
    Target(Target),
    Detail(String),
    Divider,
}

#[derive(Default)]
pub(super) struct Group {
    key: String,
    pub(super) label: String,
    pub(super) entries: Vec<Entry>,
    slot: Option<usize>,
}

pub(super) struct Target {
    pub(super) label: String,
    pub(super) kind: Membership,
    pub(super) location: Option<String>,
    pub(super) next_note: bool,
    pub(super) edit: AutomationEdit,
}

pub(super) enum Membership {
    Available,
    Here,
    Elsewhere(String),
}

pub(super) enum Line<'a> {
    Resolved(&'a AutomationParameter),
    Missing(&'a str),
    Unavailable(&'a str),
    Unselected,
}

impl Group {
    fn branch(&mut self, key: &str, label: &str, slot: Option<usize>) -> &mut Group {
        let index = self
            .entries
            .iter()
            .position(|entry| matches!(entry, Entry::Group(group) if group.key == key))
            .unwrap_or_else(|| {
                self.entries.push(Entry::Group(Group {
                    key: key.into(),
                    label: label.into(),
                    slot,
                    entries: vec![],
                }));
                self.entries.len() - 1
            });
        let Entry::Group(group) = &mut self.entries[index] else {
            unreachable!()
        };
        group
    }

    fn qualify_duplicate_captions(&mut self) {
        let mut counts = HashMap::new();
        for entry in &self.entries {
            if let Entry::Group(group) = entry {
                *counts.entry(group.label.clone()).or_insert(0usize) += 1;
            }
        }
        let mut occurrences = HashMap::new();
        for entry in &mut self.entries {
            if let Entry::Group(group) = entry {
                if counts[&group.label] > 1 {
                    let occurrence = occurrences.entry(group.label.clone()).or_insert(0usize);
                    *occurrence += 1;
                    group.label = format!(
                        "{} ({})",
                        group.label,
                        group.slot.map_or(*occurrence, |slot| slot + 1)
                    );
                }
                group.qualify_duplicate_captions();
            }
        }
    }
}

impl Catalog {
    pub(in crate::workbench::timeline) fn new(
        snapshot: AutomationSnapshot,
        groups: &[TimelineGroup],
    ) -> Self {
        fn visit(layers: &[TimelineLayer], prefix: &str, names: &mut HashMap<String, String>) {
            let mut counts = HashMap::new();
            for layer in layers {
                *counts.entry(layer.name.as_str()).or_insert(0usize) += 1;
            }
            for (index, layer) in layers.iter().enumerate() {
                let name = if layer.name.is_empty() {
                    format!("Layer {}", index + 1)
                } else if counts[layer.name.as_str()] > 1 {
                    format!("{} ({})", layer.name, index + 1)
                } else {
                    layer.name.clone()
                };
                let path = format!("{prefix}{name}");
                names.insert(layer.key.to_opaque_id(), path.clone());
                for (index, child) in layer.objects.iter().enumerate() {
                    if !child.layers.is_empty() {
                        let path = format!("{path} / {} ({}) / ", child.name, index + 1);
                        visit(&child.layers, &path, names);
                    }
                }
            }
        }

        let mut names = HashMap::new();
        for (index, group) in groups.iter().enumerate() {
            let prefix = if groups.len() == 1 && group.name.is_empty() {
                String::new()
            } else if group.name.is_empty() {
                format!("Group {} / ", index + 1)
            } else if groups
                .iter()
                .filter(|candidate| candidate.name == group.name)
                .count()
                > 1
            {
                format!("{} ({}) / ", group.name, index + 1)
            } else {
                format!("{} / ", group.name)
            };
            visit(&group.layers, &prefix, &mut names);
        }
        let mut owners = HashMap::new();
        let rows = snapshot
            .layers
            .into_iter()
            .map(|row| {
                for id in &row.ids {
                    owners.entry(id.clone()).or_insert_with(|| row.id.clone());
                }
                (row.id.clone(), row)
            })
            .collect();
        let mut lookup = HashMap::new();
        let mut parameters = snapshot.parameters;
        qualify_parameter_labels(&mut parameters);
        for (index, parameter) in parameters.iter_mut().enumerate() {
            lookup
                .entry(parameter.id.clone())
                .and_modify(|old| *old = None)
                .or_insert(Some(index));
        }
        Self {
            rows,
            parameters: parameters.into_iter().map(Rc::new).collect(),
            lookup,
            owners,
            names,
        }
    }

    pub(in crate::workbench::timeline) fn curve_rows(
        &self,
    ) -> impl Iterator<Item = (&str, Vec<crate::workbench::timeline::curves::CurveLine>)> {
        self.rows.values().map(|row| {
            let lines = row
                .ids
                .iter()
                .enumerate()
                .filter_map(|(index, id)| {
                    let parameter = self
                        .parameters
                        .get(self.lookup.get(id).copied().flatten()?)?;
                    row.accepts(parameter)
                        .then(|| crate::workbench::timeline::curves::CurveLine {
                            parameter: parameter.clone(),
                            selected: row.selected == index as i64,
                        })
                })
                .collect();
            (row.id.as_str(), lines)
        })
    }

    pub(super) fn line<'a>(&'a self, row: &'a AutomationLayer, index: usize) -> Line<'a> {
        let Some(id) = row.ids.get(index) else {
            return Line::Unselected;
        };
        match self.lookup.get(id) {
            Some(Some(index)) => {
                let p = &self.parameters[*index];
                if row.accepts(p) {
                    Line::Resolved(p)
                } else {
                    Line::Unavailable(&p.label)
                }
            }
            Some(None) => Line::Unavailable(id),
            None => Line::Missing(id),
        }
    }

    pub(super) fn cycle(&self, row: &AutomationLayer, next: bool) -> Option<AutomationEdit> {
        let count = row.ids.len();
        let current = usize::try_from(row.selected)
            .ok()
            .filter(|&index| index < count);
        let start = current.unwrap_or(if next { count.saturating_sub(1) } else { 0 });
        (1..=count).find_map(|distance| {
            let index = if next {
                (start + distance) % count
            } else {
                (start + count - distance) % count
            };
            let Line::Resolved(parameter) = self.line(row, index) else {
                return None;
            };
            (Some(index) != current).then(|| AutomationEdit::Select {
                owner: parameter.owner.clone(),
                id: parameter.id.clone(),
            })
        })
    }

    fn menu_parameters<'a>(
        &'a self,
        row: &'a AutomationLayer,
    ) -> impl Iterator<Item = &'a AutomationParameter> {
        self.parameters
            .chunk_by(|a, b| a.owner == b.owner)
            .flat_map(move |owner| {
                let mut choices = owner
                    .iter()
                    .filter(|p| p.menu && row.accepts(p))
                    .map(Rc::as_ref)
                    .collect::<Vec<_>>();
                let first = &owner[0];
                if first.mixer_entry_index.is_some()
                    || (first.kind == "arrangement" && first.semantic_group.is_none())
                {
                    choices.sort_by_cached_key(|p| p.name.to_lowercase());
                }
                choices
            })
    }

    pub(super) fn menu(&self, row: &AutomationLayer) -> Group {
        let mut root = Group::default();
        for p in self.menu_parameters(row) {
            let group = match (p.kind.as_str(), p.mixer_channel.as_deref()) {
                ("arrangement", _) => root.branch("instruments", "Instrument", None).branch(
                    &p.owner,
                    &p.owner_label,
                    None,
                ),
                ("track", _) => root.branch(&p.owner, &p.owner_label, None),
                ("mixer", Some(_)) if row.track => {
                    let channel = root.branch("track-channel", "Track Channel", None);
                    effect_group(channel, p)
                }
                ("mixer", Some(key)) => {
                    let mixer = root.branch("mixer", "Mixer", None);
                    let channel = match p.path.as_slice() {
                        [_, kind, name, ..]
                            if p.path.len()
                                == if p.mixer_entry_index.is_some() { 5 } else { 3 } =>
                        {
                            mixer
                                .branch(kind, mixer_category_label(kind), None)
                                .branch(key, name, None)
                        }
                        _ => mixer.branch(key, "Master", None),
                    };
                    effect_group(channel, p)
                }
                _ => continue,
            };
            let group = if let Some(section) = &p.semantic_group {
                group.branch(section, section, None)
            } else {
                group
            };
            let kind = if row.ids.contains(&p.id) {
                Membership::Here
            } else if let Some(owner) = self.owners.get(&p.id) {
                Membership::Elsewhere(
                    self.names
                        .get(owner)
                        .cloned()
                        .unwrap_or_else(|| "Another row".into()),
                )
            } else {
                Membership::Available
            };
            let (owner, id) = (p.owner.clone(), p.id.clone());
            let edit = match kind {
                Membership::Here => AutomationEdit::Remove { owner, id },
                Membership::Available => AutomationEdit::Assign {
                    owner,
                    id,
                    enable: !p.enabled,
                },
                Membership::Elsewhere(_) => AutomationEdit::Assign {
                    owner,
                    id,
                    enable: false,
                },
            };
            group.entries.push(Entry::Target(Target {
                label: p.label.clone(),
                kind,
                location: (p.kind != "mixer").then(|| p.owner_label.clone()),
                next_note: p.policy == "next-note",
                edit,
            }));
        }
        if let Some(Entry::Group(channel)) = root
            .entries
            .iter_mut()
            .find(|entry| matches!(entry, Entry::Group(group) if group.key == "track-channel"))
        {
            // The Track Channel shows Pre-Effects, dB, then Post-Effects.
            channel.entries.sort_by_key(|entry| match entry {
                Entry::Group(group) if group.key == "Pre-Effects" => 0,
                Entry::Target(_) => 1,
                _ => 2,
            });
        }

        let mut missing = 0;
        for index in 0..row.ids.len() {
            let detail = match self.line(row, index) {
                Line::Missing(id) => {
                    missing += 1;
                    format!("{id} (missing)")
                }
                Line::Unavailable(label) => format!("{label} (unavailable)"),
                _ => continue,
            };
            root.entries.push(Entry::Detail(detail));
        }
        if !row.ids.is_empty() {
            root.entries.push(Entry::Divider);
            root.entries.push(Entry::Target(action(
                "Clear All".into(),
                AutomationEdit::Clear,
            )));
        }
        if missing > 0 {
            root.entries.push(Entry::Target(action(
                format!("Cleanup Missing ({missing})"),
                AutomationEdit::Cleanup,
            )));
        }
        if root.entries.is_empty() {
            root.entries
                .push(Entry::Detail("No automation targets".into()));
        }
        root.qualify_duplicate_captions();
        root
    }
}

fn qualify_parameter_labels(parameters: &mut [AutomationParameter]) {
    fn group_and_label(p: &AutomationParameter) -> (&str, Option<&str>, &str) {
        (&p.owner, p.semantic_group.as_deref(), &p.label)
    }

    let qualified = {
        let mut by_label = HashMap::new();
        for p in parameters.iter() {
            let names = by_label.entry(group_and_label(p)).or_insert_with(Vec::new);
            names.push(p.name.as_str());
        }
        parameters
            .iter()
            .map(|p| {
                let names = &by_label[&group_and_label(p)];
                if names.len() < 2 {
                    return None;
                }
                let suffix = if !p.name.is_empty()
                    && names.iter().filter(|&&name| name == p.name).count() == 1
                {
                    &p.name
                } else {
                    &p.id
                };
                Some(format!("{} ({suffix})", p.label))
            })
            .collect::<Vec<_>>()
    };
    for (parameter, label) in parameters.iter_mut().zip(qualified) {
        if let Some(label) = label {
            parameter.label = label;
        }
    }
}

fn effect_group<'a>(channel: &'a mut Group, p: &AutomationParameter) -> &'a mut Group {
    match (p.mixer_entry_index, p.path.iter().rev().nth(1)) {
        (Some(index), Some(tap)) => {
            channel
                .branch(tap, tap, None)
                .branch(&p.owner, &p.owner_label, Some(index))
        }
        _ => channel,
    }
}

fn action(label: String, edit: AutomationEdit) -> Target {
    Target {
        label,
        edit,
        kind: Membership::Available,
        location: None,
        next_note: false,
    }
}
