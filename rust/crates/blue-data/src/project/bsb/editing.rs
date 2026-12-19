//! Document-level design checks shared by instrument and effect editing.
use super::{Interface, Preset};
use crate::project::{
    BlueData, BsbEdit, EditError,
    mixer::Parameter,
    xml::{Element, Writer},
};
use std::collections::{HashMap, HashSet};

pub(in crate::project) fn subchannels(project: &BlueData) -> Vec<String> {
    // Routing stores only a name. Neither the picker nor a direct write
    // can distinguish two destinations with the same name.
    let channels = std::iter::once(&project.mixer.master).chain(&project.mixer.subs);
    let mut counts = HashMap::new();
    for channel in channels.clone() {
        *counts.entry(channel.name.as_str()).or_insert(0usize) += 1;
    }
    channels
        .filter(|c| !c.name.is_empty() && counts[c.name.as_str()] == 1)
        .map(|c| c.name.clone())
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
    let mut used: HashSet<_> = existing.iter().map(|p| p.id.clone()).collect();
    for owner in project.assignment.iter() {
        let instrument = &owner.instrument;
        used.extend(instrument.parameters().iter().map(|p| p.id.clone()));
        if let Some(voice) = &instrument.blue_x7 {
            used.extend(voice.parameters(0.).into_iter().map(|(id, _, _)| id));
        }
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
        BsbEdit::RemoveWidgets { .. } | BsbEdit::RenameWidget { .. } => {
            verify_removed_replacements(before, next, [&[]; 2], buffers)?;
        }
        _ => {}
    }
    Ok(())
}

/// Some owners also substitute named parameters with no matching widget.
pub(in crate::project) fn verify_removed_replacements<const N: usize>(
    before: &Interface,
    next: &Interface,
    [before_parameters, next_parameters]: [&[Parameter]; 2],
    buffers: [&str; N],
) -> Result<(), EditError> {
    let replacement_keys = |interface: &Interface, parameters: &[Parameter]| {
        let mut keys = interface.root.design_replacement_keys();
        keys.extend(
            parameters
                .iter()
                .filter(|p| !p.name.is_empty())
                .map(|p| p.name.clone()),
        );
        keys
    };
    let before = replacement_keys(before, before_parameters);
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
