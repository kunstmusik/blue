use super::super::{ALL_NOTES_OFF_ID, Assignment, arrangement_number, named_always_on_id};
use crate::project::{BlueData, EditError, opcode::guard_removed_instrument_opcodes};
use std::collections::HashSet;

fn check_track(project: &BlueData, old: &str, next: Option<&str>) -> Result<(), EditError> {
    if project
        .score
        .track_routing_keys()
        .map(str::trim)
        .any(|track| !track.is_empty() && (track == old.trim() || next == Some(track)))
    {
        return Err(EditError::ArrangementTrackReference);
    }
    Ok(())
}

fn same_id(a: &str, b: &str) -> bool {
    a == b || arrangement_number(a).is_some_and(|a| arrangement_number(b) == Some(a))
}

fn emitted_helper(assignment: &Assignment, id: &str) -> Option<String> {
    let helper = named_always_on_id(id)?;
    let voice = &assignment.instrument;
    (voice.blue_x7.is_some() || !voice.expand_controls(&voice.always_on, 0).trim().is_empty())
        .then_some(helper)
}

/// The helper is emitted only after expanding the authored code. A text
/// field or a preset can therefore introduce it without touching the code.
pub(super) fn check_builder(
    project: &BlueData,
    slot: usize,
    builder: &super::Builder,
    text: &str,
    wire: bool,
) -> Result<(), EditError> {
    let current = &project.assignment.0[slot];
    let Some(helper) = named_always_on_id(&current.id) else {
        return Ok(());
    };
    if !current.enabled
        || !project
            .assignment
            .iter()
            .enumerate()
            .any(|(other_slot, other)| {
                slot != other_slot
                    && other.enabled
                    && (other.id == helper
                        || emitted_helper(other, &other.id).as_ref() == Some(&helper))
            })
    {
        return Ok(());
    }
    let before = emitted_helper(current, &current.id).is_some();
    let after = !builder
        .interface
        .expand_controls(text, &builder.parameters, 0)
        .trim()
        .is_empty();
    // Wire inverses are validated as new edits. A repair that could
    // never be undone there is allowed only via opaque project history.
    if before != after && (after || wire) {
        return Err(EditError::ArrangementGeneratedId);
    }
    Ok(())
}

pub(in crate::project) fn check_always_on(
    project: &BlueData,
    slot: usize,
    next: &str,
    wire: bool,
) -> Result<(), EditError> {
    let voice = &project
        .assignment
        .0
        .get(slot)
        .ok_or(EditError::MissingInstrumentTarget)?
        .instrument;
    let builder = voice
        .builder
        .as_ref()
        .ok_or(EditError::MissingInstrumentTarget)?;
    if next == voice.always_on {
        return Ok(());
    }
    check_builder(project, slot, builder, next, wire)
}

/// Check an instrument against every other ID. A new one has no `slot` yet.
fn validate_id(
    project: &BlueData,
    current: &Assignment,
    slot: Option<usize>,
    next: &str,
    include_disabled: bool,
) -> Result<(), EditError> {
    let named = next.starts_with(|c: char| c.is_ascii_alphabetic())
        && next.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if (arrangement_number(next).is_none() && !named)
        || next == ALL_NOTES_OFF_ID
        || (project.mixer.enabled && next == "BlueMixer")
    {
        return Err(EditError::InvalidArrangementId);
    }
    let assignments = &project.assignment.0;
    let next_helper = emitted_helper(current, next);
    for (other_slot, other) in assignments.iter().enumerate() {
        if Some(other_slot) == slot {
            continue;
        }
        if (include_disabled || other.enabled) && same_id(&other.id, next) {
            return Err(EditError::DuplicateArrangementId);
        }
        if other.enabled {
            let other_helper = emitted_helper(other, &other.id);
            if other_helper.as_deref() == Some(next)
                || next_helper.as_deref() == Some(other.id.as_str())
                || (next_helper.is_some() && next_helper == other_helper)
            {
                return Err(EditError::ArrangementGeneratedId);
            }
        }
    }
    Ok(())
}

pub(super) fn prepare_enable(project: &BlueData, slot: usize) -> Result<(), EditError> {
    let current = &project.assignment.0[slot];
    validate_id(project, current, Some(slot), &current.id, false)
}

pub(super) fn prepare_renumber(
    project: &BlueData,
    slot: usize,
    next: &str,
) -> Result<(), EditError> {
    let current = &project.assignment.0[slot];
    validate_id(project, current, Some(slot), next, true)?;
    check_track(project, &project.assignment.0[slot].id, Some(next))
}

pub(super) fn prepare_new_id(project: &BlueData, new: &Assignment) -> Result<(), EditError> {
    validate_id(project, new, None, &new.id, true)?;
    check_track(project, "", Some(&new.id))
}

/// The channel and automation lines leave with the instrument. Only a Track or
/// a caller of its opcodes can still need it.
pub(super) fn prepare_removal(project: &BlueData, slot: usize) -> Result<(), EditError> {
    // Check UDOs once the channel plan identifies every departing effect.
    check_track(project, &project.assignment.0[slot].id, None)
}

/// Check dependencies on the instrument contents. Replacement keeps the
/// assignment itself, so its mixer and Track associations do not move.
pub(super) fn prepare_discard_instrument(project: &BlueData, slot: usize) -> Result<(), EditError> {
    let parameters = project.assignment.0[slot]
        .instrument
        .automation_parameters();
    let ids: HashSet<_> = parameters
        .iter()
        .map(|parameter| parameter.id.as_str())
        .collect();
    if parameters
        .iter()
        .any(|parameter| parameter.automation.enabled)
        || (!ids.is_empty() && project.references_automation(&ids))
    {
        return Err(EditError::ArrangementAutomationReference);
    }
    guard_removed_instrument_opcodes(project, slot, &HashSet::new())
}

pub(super) fn next_assignment(project: &BlueData, slot: usize) -> Result<String, EditError> {
    let assignments = &project.assignment.0;
    let invalid = EditError::NoAvailableArrangementId;
    let used: HashSet<_> = assignments.iter().filter_map(Assignment::number).collect();
    let (previous, next) = if slot == assignments.len() {
        (used.iter().copied().max().unwrap_or(0), u32::MAX)
    } else {
        let previous = if slot == 0 {
            0
        } else {
            assignments[slot - 1].number().ok_or(invalid)?
        };
        (previous, assignments[slot].number().ok_or(invalid)?)
    };
    // A leftover flat channel gives up its link. Every other link keeps its
    // number.
    let reserved: HashSet<_> = project
        .mixer
        .grouped_sources()
        .iter()
        .map(|source| source.association.as_str())
        .chain(project.mixer.links_without_instrument())
        .chain(project.score.track_routing_keys())
        .filter_map(|id| arrangement_number(id.trim()))
        .collect();
    (previous + 1..next)
        .find(|candidate| !used.contains(candidate) && !reserved.contains(candidate))
        .map(|candidate| candidate.to_string())
        .ok_or(invalid)
}
