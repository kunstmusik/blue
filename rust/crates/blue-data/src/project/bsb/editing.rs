//! Document-level design checks shared by instrument and effect editing.
use super::{Interface, Preset};
use crate::project::{
    BlueData, BsbEdit, BsbProperty, EditError,
    mixer::{MixerChannelSlot, Parameter},
    xml::{Element, Writer},
};
use std::collections::{HashMap, HashSet};

pub(in crate::project) fn subchannels(project: &BlueData) -> Vec<String> {
    unique_subchannels(project)
        .into_iter()
        .map(|(_, name)| name.to_owned())
        .collect()
}

pub(in crate::project) fn unique_subchannels(project: &BlueData) -> Vec<(MixerChannelSlot, &str)> {
    // Routing stores only a name. Neither the picker nor a direct write
    // can distinguish two destinations with the same name.
    let channels = std::iter::once((MixerChannelSlot::Master, &project.mixer.master)).chain(
        project
            .mixer
            .subs
            .iter()
            .enumerate()
            .map(|(i, channel)| (MixerChannelSlot::Submix(i), channel)),
    );
    let mut counts = HashMap::new();
    for (_, channel) in channels.clone() {
        *counts.entry(channel.name.as_str()).or_insert(0usize) += 1;
    }
    channels
        .filter(|(_, c)| !c.name.is_empty() && counts[c.name.as_str()] == 1)
        .map(|(slot, c)| (slot, c.name.as_str()))
        .collect()
}

pub(in crate::project) fn reserve_new_bindings(
    project: &BlueData,
    existing: &[Parameter],
    next: &mut [Parameter],
) {
    let old: HashSet<_> = existing.iter().map(|p| p.id.as_str()).collect();
    if next.iter().all(|p| old.contains(p.id.as_str())) {
        return;
    }
    let mut used = project_binding_ids(project);
    used.extend(existing.iter().map(|p| p.id.clone()));
    let mut suffix = 0;
    for p in next {
        if old.contains(p.id.as_str()) {
            continue;
        }
        loop {
            if !p.id.is_empty() && used.insert(p.id.clone()) {
                break;
            }
            suffix += 1;
            p.id = format!("bsb-design-{suffix}");
        }
    }
}

pub(in crate::project) fn project_binding_ids(project: &BlueData) -> HashSet<String> {
    let mut used = HashSet::new();
    let arrangement = project.assignment.iter().map(|owner| &owner.instrument);
    let tracks = project
        .score
        .track_instruments()
        .map(|(_, instrument)| instrument);
    for instrument in arrangement
        .chain(tracks)
        .chain(project.machine_instruments())
    {
        used.extend(
            instrument
                .automation_parameters()
                .iter()
                .map(|p| p.id.clone()),
        );
    }
    let mixer = &project.mixer;
    for channel in mixer
        .sources
        .iter()
        .chain(&mixer.subs)
        .chain([&mixer.master])
    {
        channel.visit_controls(true, |id, _, _, _| {
            used.insert(id.to_owned());
        });
    }
    // Legacy files can retain lanes whose original owner is missing. New
    // controls must not silently take ownership of those lanes.
    used.extend(project.automation_ids().into_iter().map(str::to_owned));
    used
}

pub(in crate::project) fn validate_design_depth(
    interface: &Interface,
    presets: Option<&Preset>,
    path: &[&str],
) -> Result<(), EditError> {
    // Match the real nesting depth when adding descendants. Keep the writer's
    // project-wide byte and node check at the existing file boundary.
    let mut w = Writer::default();
    for name in path {
        w.open(name, &[]);
    }
    interface.write(&mut w);
    if let Some(presets) = presets {
        presets.write(&mut w);
    }
    for name in path.iter().rev() {
        w.close(name);
    }
    Element::parse(&w.finish()).map_err(|_| EditError::InvalidBsbDesign)?;
    Ok(())
}

/// Keep code and widget replacement references valid through structural edits.
pub(in crate::project) fn verify_design_links<const N: usize>(
    before: &Interface,
    next: &Interface,
    edit: &BsbEdit,
    channels: &[String],
    buffers: [&str; N],
) -> Result<(), EditError> {
    match edit {
        BsbEdit::PasteWidgets { .. } => {
            before.root.validate_paste(&next.root, channels, buffers)?;
        }
        BsbEdit::MakeGroup { .. } | BsbEdit::BreakGroup { .. }
            if !before.root.preserves_substitution_order(&next.root) =>
        {
            return Err(EditError::BsbDesignConflict);
        }
        BsbEdit::RemoveWidgets { .. }
        | BsbEdit::RenameWidget { .. }
        | BsbEdit::LineDefinition { .. }
        | BsbEdit::SetProperty {
            property: BsbProperty::SliderCount { .. },
            ..
        } => {
            verify_removed_replacements(
                &before.root.design_replacement_keys(),
                next,
                &[],
                buffers,
            )?;
        }
        _ => {}
    }
    Ok(())
}

/// Some owners also substitute named parameters with no matching widget.
pub(in crate::project) fn replacement_keys(
    interface: &Interface,
    parameters: &[Parameter],
) -> HashSet<String> {
    let mut keys = interface.root.design_replacement_keys();
    keys.extend(
        parameters
            .iter()
            .filter(|p| !p.name.is_empty())
            .map(|p| p.name.clone()),
    );
    keys
}

pub(in crate::project) fn verify_removed_replacements<const N: usize>(
    before: &HashSet<String>,
    next: &Interface,
    next_parameters: &[Parameter],
    buffers: [&str; N],
) -> Result<(), EditError> {
    let after = replacement_keys(next, next_parameters);
    let mut removed = before.difference(&after).peekable();
    if removed.peek().is_none() {
        return Ok(());
    }
    let values = next.root.design_replacement_values();
    for key in removed {
        let token = format!("<{key}>");
        if buffers
            .into_iter()
            .chain(values.iter().map(String::as_str))
            .any(|text| text.contains(&token))
        {
            return Err(EditError::BsbDesignConflict);
        }
    }
    Ok(())
}

/// A score lane can retain a parameter reference even when automation is off.
pub(in crate::project) fn removes_assigned_binding(
    project: &BlueData,
    before: &[Parameter],
    next: &[Parameter],
) -> bool {
    let live: HashSet<_> = next.iter().map(|p| p.id.as_str()).collect();
    let removed: HashSet<_> = before
        .iter()
        .map(|p| p.id.as_str())
        .filter(|id| !live.contains(id))
        .collect();
    !removed.is_empty() && project.references_automation(&removed)
}
