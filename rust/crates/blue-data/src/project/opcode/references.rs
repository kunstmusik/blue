//! Guard destructive declarations without executing project code. A token use
//! cannot assign an overload safely, so protect every same-name definition.
use super::{
    Opcode, OpcodeList, OpcodeOwner,
    names::{
        AssignmentCandidate, AuthoredBindings, BindingOwner, EffectCandidate, RemovedOwners,
        active_code, affected_machine_exports, authored_bindings,
    },
    signatures::{modern_inputs, same_callable},
};
use crate::project::{
    BlueData, EditError,
    editing::identity::MixerEntryLocation,
    instrument::{Assignment, GenericInstrument},
    mixer::{Effect, Entry, EntryOrder, MixerTap},
};
use std::collections::{HashMap, HashSet};

pub(super) fn guard(
    project: &BlueData,
    selected: usize,
    replacement: Option<&Opcode>,
    renamed_to: Option<&str>,
) -> Result<(), EditError> {
    let old = project.opcodes.0[selected].name.trim();
    let mut scan = References::new(old, renamed_to);
    scan.other_definitions(&project.opcodes, selected, replacement);
    scan_project_consumers(project, &mut scan);
    scan.check()
}

fn scan_project_consumers(project: &BlueData, scan: &mut References<'_>) {
    scan.code(&project.global_orc);
    for assignment in project.assignment.iter() {
        scan.instrument(&assignment.instrument, Some(assignment));
    }
    for (_, instrument) in project.score.track_instruments() {
        scan.instrument(instrument, None);
    }
    for instrument in project.machine_instruments() {
        scan.instrument(instrument, None);
    }
    for code in project.audio_post_code() {
        scan.code(code);
    }
    for (_, channel) in project.mixer.channels() {
        for entry in channel.chains.iter().flatten() {
            if let Entry::Effect(effect) = entry {
                scan.effect(effect);
            }
        }
    }
}

pub(super) fn guard_group_removal(
    owner: &OpcodeOwner<'_>,
    candidate: &OpcodeList,
    names: HashSet<&str>,
) -> Result<(), EditError> {
    for name in names {
        let mut scan = References::new(name, None);
        scan.list(candidate);
        match owner {
            OpcodeOwner::Project(project) => scan_project_consumers(project, &mut scan),
            OpcodeOwner::Instrument { project, slot } => {
                let assignment = &project.assignment.iter().as_slice()[*slot];
                scan.instrument_code(&assignment.instrument, Some(assignment));
                if assignment.enabled && !has_name(&project.opcodes, name) {
                    guard_export(project, Some(*slot), name)?;
                }
            }
            OpcodeOwner::Machine {
                project,
                instrument,
            } => {
                scan.instrument_code(instrument, None);
                if !has_name(&project.opcodes, name) {
                    guard_projected_export(
                        project,
                        None,
                        name,
                        Some(Projection::List(&instrument.opcodes, candidate)),
                    )?;
                }
            }
            OpcodeOwner::Track {
                project,
                instrument,
                ..
            } => {
                scan.instrument_code(instrument, None);
                if instrument.enabled() && !has_name(&project.opcodes, name) {
                    guard_projected_export(
                        project,
                        None,
                        name,
                        Some(Projection::List(&instrument.opcodes, candidate)),
                    )?;
                }
            }
            OpcodeOwner::Effect { effect, .. } => visit_effect_code(effect, |code| scan.code(code)),
        }
        scan.check()?;
    }
    Ok(())
}

pub(super) fn guard_instrument(
    project: &BlueData,
    owner_slot: usize,
    selected: usize,
    replacement: Option<&Opcode>,
    renamed_to: Option<&str>,
) -> Result<(), EditError> {
    let owner = &project.assignment.iter().as_slice()[owner_slot];
    let old = owner.instrument.opcodes.0[selected].name.trim();
    let mut scan = References::new(old, renamed_to);
    scan.instrument_code(&owner.instrument, Some(owner));
    scan.other_definitions(&owner.instrument.opcodes, selected, replacement);
    scan.check()?;

    // A name may also be visible without a local declaration after
    // compilation. Preserve discoverable consumers of that exported name;
    // known local or project definitions have their own authored bindings.
    for name in [Some(old), renamed_to].into_iter().flatten() {
        if owner.enabled && !has_name(&project.opcodes, name) {
            guard_export(project, Some(owner_slot), name)?;
        }
    }
    Ok(())
}

pub(super) fn guard_machine(
    project: &BlueData,
    instrument: &GenericInstrument,
    selected: usize,
    replacement: Option<&Opcode>,
    renamed_to: Option<&str>,
) -> Result<(), EditError> {
    let old = instrument.opcodes.0[selected].name.trim();
    let mut scan = References::new(old, renamed_to);
    scan.instrument_code(instrument, None);
    scan.other_definitions(&instrument.opcodes, selected, replacement);
    scan.check()?;
    for name in [Some(old), renamed_to].into_iter().flatten() {
        if !has_name(&project.opcodes, name) {
            guard_export(project, None, name)?;
        }
    }
    Ok(())
}

pub(super) fn guard_machine_aliases(
    project: &BlueData,
    current: &OpcodeList,
    candidate: &OpcodeList,
) -> Result<(), EditError> {
    for name in affected_machine_exports(project, current, candidate) {
        guard_projected_export(
            project,
            None,
            name.trim(),
            Some(Projection::List(current, candidate)),
        )?;
    }
    Ok(())
}

pub(super) fn guard_track_aliases(
    project: &BlueData,
    instrument: &GenericInstrument,
    slot: usize,
    candidate: &OpcodeList,
) -> Result<(), EditError> {
    compare_bindings(
        project,
        authored_bindings(project, &project.opcodes, None, None),
        authored_bindings(
            project,
            &project.opcodes,
            Some(AssignmentCandidate::Track(slot, candidate)),
            None,
        ),
        Some(Projection::List(&instrument.opcodes, candidate)),
    )
}

pub(super) fn reserved_machine_names(
    project: &BlueData,
    instrument: &GenericInstrument,
    base: &str,
) -> HashSet<String> {
    reserved_names(project, &instrument.opcodes, None, base, |scan| {
        visit_instrument_code(instrument, None, scan);
    })
}

pub(super) fn guard_machine_insert(
    project: &BlueData,
    instrument: &GenericInstrument,
    name: &str,
) -> Result<(), EditError> {
    let mut scan = References::new(name, None);
    scan.instrument(instrument, None);
    known_reference(scan.check())?;
    if !has_name(&project.opcodes, name) {
        known_reference(guard_export(project, None, name))?;
    }
    Ok(())
}

/// Inserting an authored alias may rewrite an existing call even if the
/// inserted definition itself is deduplicated instead of being emitted.
pub(super) fn reserved_instrument_names(
    project: &BlueData,
    owner_slot: usize,
    base: &str,
) -> HashSet<String> {
    let owner = &project.assignment.iter().as_slice()[owner_slot];
    reserved_names(project, &owner.instrument.opcodes, None, base, |scan| {
        visit_instrument_code(&owner.instrument, Some(owner), scan);
    })
}

pub(super) fn reserved_effect_names(
    project: &BlueData,
    effect: &Effect,
    location: MixerEntryLocation,
    base: &str,
) -> HashSet<String> {
    reserved_names(project, &effect.opcodes, Some(location), base, |scan| {
        visit_effect_code(effect, scan)
    })
}

fn reserved_names(
    project: &BlueData,
    local: &OpcodeList,
    skip_effect: Option<MixerEntryLocation>,
    base: &str,
    owner_code: impl FnOnce(&mut dyn FnMut(&str)),
) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut reserve = |name: &str| {
        if name
            .strip_prefix(base)
            .is_some_and(|suffix| suffix.bytes().all(|ch| ch.is_ascii_digit()))
        {
            names.insert(name.to_owned());
        }
    };
    for list in std::iter::once(&project.opcodes)
        .chain(
            project
                .assignment
                .iter()
                .map(|owner| &owner.instrument.opcodes),
        )
        .chain(
            project
                .score
                .track_instruments()
                .map(|(_, instrument)| &instrument.opcodes),
        )
        .chain(
            project
                .machine_instruments()
                .into_iter()
                .map(|instrument| &instrument.opcodes),
        )
    {
        for opcode in &list.0 {
            reserve(opcode.name.trim());
        }
    }
    for (slot, channel) in project.mixer.channels() {
        for tap in MixerTap::ALL {
            for (index, entry) in channel.chains[tap.slot()].iter().enumerate() {
                if let Entry::Effect(effect) = entry
                    && Some(MixerEntryLocation {
                        channel: slot,
                        tap,
                        index,
                    }) != skip_effect
                {
                    for opcode in &effect.opcodes.0 {
                        reserve(opcode.name.trim());
                    }
                }
            }
        }
    }
    for opcode in &local.0 {
        reserve(opcode.name.trim());
    }
    let mut scan = |source: &str| {
        for token in active_code(source).split(token_separator) {
            reserve(token);
        }
    };
    owner_code(&mut scan);
    for opcode in &local.0 {
        scan(&opcode.code);
        if opcode.modern {
            scan(&opcode.inputs);
        }
    }
    names
}

/// A local declaration can disappear after an ordinary body edit if the
/// compiler starts reusing an equivalent definition from another list. A
/// later instrument can then publish its own definition under that same name.
pub(super) fn guard_project_insert_aliases(
    project: &BlueData,
    candidate: &OpcodeList,
) -> Result<(), EditError> {
    compare_bindings(
        project,
        authored_bindings(project, &project.opcodes, None, None),
        authored_bindings(project, candidate, None, None),
        Some(Projection::List(&project.opcodes, candidate)),
    )
}

pub(super) fn guard_instrument_aliases(
    project: &BlueData,
    owner_slot: usize,
    candidate: &OpcodeList,
) -> Result<(), EditError> {
    compare_bindings(
        project,
        authored_bindings(project, &project.opcodes, None, None),
        authored_bindings(
            project,
            &project.opcodes,
            Some(AssignmentCandidate::Replace(owner_slot, candidate)),
            None,
        ),
        Some(Projection::List(
            &project.assignment.iter().as_slice()[owner_slot]
                .instrument
                .opcodes,
            candidate,
        )),
    )
}

/// Tracks leave with their own instruments. `incoming` holds the definitions
/// of an instrument that takes the place of one of them.
pub(in crate::project) fn guard_removed_track_opcodes(
    project: &BlueData,
    tracks: &HashSet<&str>,
    incoming: &OpcodeList,
    sources: &HashSet<usize>,
) -> Result<(), EditError> {
    let mut instruments = project.score.track_instruments();
    let defines = instruments.any(|(track, instrument)| {
        tracks.contains(track) && instrument.enabled() && instrument.opcodes.len() != 0
    });
    if !defines && incoming.len() == 0 && sources.is_empty() {
        return Ok(());
    }
    // The compiler drops a definition that repeats an earlier one, so the
    // replacement has to be merged in its place rather than listed by name.
    let replaced = project
        .score
        .track_instruments()
        .position(|(track, _)| tracks.contains(track));
    let leaving = RemovedOwners {
        assignment: None,
        tracks,
        sources,
    };
    let candidate = match replaced {
        Some(slot) if incoming.len() != 0 => AssignmentCandidate::Track(slot, incoming),
        _ => AssignmentCandidate::Remove(leaving),
    };
    guard_missing_calls(project, candidate, leaving)
}

pub(in crate::project) fn guard_inserted_instrument_opcodes(
    project: &BlueData,
    slot: usize,
    candidate: &Assignment,
) -> Result<(), EditError> {
    let opcodes = &candidate.instrument.opcodes;
    if !candidate.enabled || opcodes.len() == 0 {
        return Ok(());
    }
    // Simulate insertion in compile order without shifting the identities
    // used to compare existing owners before and after transfer.
    let before = authored_bindings(project, &project.opcodes, None, None);
    let after = authored_bindings(
        project,
        &project.opcodes,
        Some(AssignmentCandidate::Insert(slot, opcodes)),
        None,
    );
    guard_new_exports(project, &before, &after)?;
    compare_bindings(project, before, after, None)
}

fn guard_new_exports(
    project: &BlueData,
    before: &AuthoredBindings,
    after: &AuthoredBindings,
) -> Result<(), EditError> {
    let mut names: HashSet<_> = before.exports.iter().map(|(name, _)| name.trim()).collect();
    for (name, _) in &after.exports {
        let name = name.trim();
        if !name.is_empty() && names.insert(name) {
            // An existing call can also resolve to a builtin or an include.
            guard_project_insert(project, name)?;
        }
    }
    Ok(())
}

pub(in crate::project) fn guard_removed_instrument_opcodes(
    project: &BlueData,
    slot: usize,
    sources: &HashSet<usize>,
) -> Result<(), EditError> {
    let removed = &project.assignment.iter().as_slice()[slot];
    if sources.is_empty() && (!removed.enabled || removed.instrument.opcodes.len() == 0) {
        return Ok(());
    }
    let leaving = RemovedOwners {
        assignment: Some(slot),
        tracks: &HashSet::new(),
        sources,
    };
    guard_missing_calls(project, AssignmentCandidate::Remove(leaving), leaving)
}

/// Renumbering can reverse which equivalent definition the compiler emits.
/// Preserve original slots for comparisons and scan only the authored callers.
pub(in crate::project) fn guard_renumbered_opcodes(
    project: &BlueData,
    assignments: &[usize],
    sources: &[Option<usize>],
) -> Result<(), EditError> {
    let before = authored_bindings(project, &project.opcodes, None, None);
    let after = authored_bindings(
        project,
        &project.opcodes,
        Some(AssignmentCandidate::Reorder(assignments, sources)),
        None,
    );
    guard_reordered_opcodes(project, before, after)
}

/// Send placement can also change Subchannel order and UDO precedence.
pub(in crate::project) fn guard_entry_order_opcodes(
    project: &BlueData,
    order: EntryOrder<'_>,
) -> Result<(), EditError> {
    if !project.mixer.enabled {
        return Ok(());
    }
    let mut has_closed = false;
    let mut count = 0;
    for (slot, _) in project.mixer.channels() {
        for tap in MixerTap::ALL {
            for (_, entry) in project.mixer.projected_chain(slot, tap, order) {
                if let Entry::Effect(effect) = entry
                    && !effect.code.is_empty()
                {
                    has_closed |= !effect.enabled;
                    count += 1;
                }
            }
        }
    }
    if count == 0 || (count == 1 && matches!(order, EntryOrder::Move(..))) {
        return Ok(());
    }
    for playback in [false, true] {
        if playback && !has_closed {
            break;
        }
        let bindings = |movement| {
            authored_bindings(
                project,
                &project.opcodes,
                None,
                Some(EffectCandidate::Order { movement, playback }),
            )
        };
        let before = bindings(EntryOrder::Current);
        let after = bindings(order);
        if before.wrappers == after.wrappers {
            continue;
        }
        for (slot, new) in after.wrappers.iter().enumerate() {
            match before.wrappers.get(slot) {
                Some(old) if old == new => {}
                Some(_) => {
                    guard_projected_export(project, None, &format!("blueEffect{slot}"), None)?
                }
                None => guard_project_insert(project, &format!("blueEffect{slot}"))?,
            }
        }
        if matches!(order, EntryOrder::Paste(..)) {
            guard_new_exports(project, &before, &after)?;
        }
        guard_reordered_opcodes(project, before, after)?;
    }
    Ok(())
}

fn guard_reordered_opcodes(
    project: &BlueData,
    before: AuthoredBindings,
    after: AuthoredBindings,
) -> Result<(), EditError> {
    let nobody = RemovedOwners {
        assignment: None,
        tracks: &HashSet::new(),
        sources: &HashSet::new(),
    };
    check_calls(project, &before, &after, nobody)?;
    compare_bindings(project, before, after, None)
}

/// An instrument leaves only if nothing else calls a UDO name that would be
/// missing afterwards, or would then take other argument types. Code that
/// cannot be read, such as a script, is no evidence of a call.
fn guard_missing_calls(
    project: &BlueData,
    candidate: AssignmentCandidate<'_>,
    leaving: RemovedOwners<'_>,
) -> Result<(), EditError> {
    let before = authored_bindings(project, &project.opcodes, None, None);
    let after = authored_bindings(project, &project.opcodes, Some(candidate), None);
    check_calls(project, &before, &after, leaving)
}

fn check_calls(
    project: &BlueData,
    before: &AuthoredBindings,
    after: &AuthoredBindings,
    leaving: RemovedOwners<'_>,
) -> Result<(), EditError> {
    for old in &before.definitions {
        let name = old.name.trim();
        // Overloads share a name, so any one of the same types will do.
        let mut named = (after.definitions.iter())
            .filter(|new| new.name.trim() == name)
            .peekable();
        let retyped = named.peek().is_some();
        if name.is_empty() || named.any(|new| same_callable(old, new)) {
            continue;
        }
        if let Some(caller) = caller_of(project, name, leaving) {
            return Err(EditError::RemovedOpcodeStillCalled {
                opcode: name.into(),
                caller: caller.as_str().into(),
                retyped,
            });
        }
    }
    Ok(())
}

/// The first known code outside the leaving owners that calls `name`.
fn caller_of(project: &BlueData, name: &str, leaving: RemovedOwners<'_>) -> Option<String> {
    let calls = |visit: &dyn Fn(&mut References<'_>)| {
        let mut scan = References::new(name, None);
        visit(&mut scan);
        scan.found
    };
    // An owner with its own definition calls that one.
    let voice = |voice: &GenericInstrument, assignment: Option<&Assignment>| {
        calls(&|scan| {
            if has_name(&voice.opcodes, name) {
                scan.list_defaults(&voice.opcodes);
                return;
            }
            // A script body is not the orchestra code it generates.
            if voice.scripted() {
                scan.code(&voice.global_orc);
                scan.code(&voice.always_on);
            } else {
                scan.instrument_code(voice, assignment);
            }
            scan.list(&voice.opcodes);
        })
    };
    if calls(&|scan| scan.code(&project.global_orc)) {
        return Some("the global orchestra".into());
    }
    for opcode in &project.opcodes.0 {
        if calls(&|scan| scan.definition(opcode)) {
            return Some(format!("project UDO {}", opcode.name));
        }
    }
    for (slot, assignment) in project.assignment.iter().enumerate() {
        if Some(slot) != leaving.assignment && voice(&assignment.instrument, Some(assignment)) {
            let instrument = &assignment.instrument.name;
            return Some(format!("instrument {} ({instrument})", assignment.id));
        }
    }
    for (_, _, _, track, layer) in project.score.instrument_track_layers() {
        if !leaving.tracks.contains(track)
            && let Some(instrument) = &layer.instrument
            && voice(instrument, None)
        {
            return Some(format!("Track {}", layer.name));
        }
    }
    for instrument in project.machine_instruments() {
        if voice(instrument, None) {
            return Some(format!("Machine instrument {}", instrument.name));
        }
    }
    for code in project.audio_post_code() {
        if calls(&|scan| scan.code(code)) {
            return Some("audio clip post code".into());
        }
    }
    for (slot, channel) in project.mixer.channels() {
        if leaving.removes_channel(slot) {
            continue;
        }
        for entry in channel.chains.iter().flatten() {
            if let Entry::Effect(effect) = entry
                && calls(&|scan| {
                    if has_name(&effect.opcodes, name) {
                        scan.list_defaults(&effect.opcodes);
                    } else {
                        scan.effect(effect);
                    }
                })
            {
                return Some(format!("effect {}", effect.name));
            }
        }
    }
    None
}

pub(in crate::project) fn guard_effect_aliases(
    project: &BlueData,
    location: MixerEntryLocation,
    candidate: &Effect,
) -> Result<(), EditError> {
    let original = effect_at(project, location);
    compare_bindings(
        project,
        authored_bindings(project, &project.opcodes, None, None),
        authored_bindings(
            project,
            &project.opcodes,
            None,
            Some(EffectCandidate::Replace(location, candidate)),
        ),
        original.map(|effect| Projection::Effect(effect, candidate)),
    )
}

fn effect_at(project: &BlueData, location: MixerEntryLocation) -> Option<&Effect> {
    let (_, channel) = project
        .mixer
        .channels()
        .find(|(slot, _)| *slot == location.channel)?;
    let Entry::Effect(effect) = channel.chains[location.tap.slot()].get(location.index)? else {
        return None;
    };
    Some(effect)
}

// Substitute the edited owner when scanning surviving authored references.
#[derive(Clone, Copy)]
enum Projection<'a> {
    List(&'a OpcodeList, &'a OpcodeList),
    Effect(&'a Effect, &'a Effect),
}

fn projected<'a>(list: &'a OpcodeList, projection: Option<Projection<'a>>) -> &'a OpcodeList {
    match projection {
        Some(Projection::List(original, candidate)) if std::ptr::eq(original, list) => candidate,
        _ => list,
    }
}

fn projected_effect<'a>(effect: &'a Effect, projection: Option<Projection<'a>>) -> &'a Effect {
    match projection {
        Some(Projection::Effect(original, candidate)) if std::ptr::eq(original, effect) => {
            candidate
        }
        _ => effect,
    }
}

fn compare_bindings(
    project: &BlueData,
    before: AuthoredBindings,
    after: AuthoredBindings,
    projection: Option<Projection<'_>>,
) -> Result<(), EditError> {
    // Equivalent bodies can induce A → B and an unrelated name collision
    // B → C. Sequential compiler replacement would call C instead of A.
    if !after.chains.is_subset(&before.chains) {
        return Err(EditError::ProjectOpcodeReferenced);
    }
    // An earlier overload deduplicating to a different name can leave a
    // later overload exporting the original name from the same assignment.
    for ((owner, name), destinations) in &before.overload_aliases {
        if after.overload_aliases.get(&(*owner, name.clone())) != Some(destinations) {
            let mut callers = References::new(name, None);
            match *owner {
                BindingOwner::InsertedAssignment => continue,
                BindingOwner::Assignment(slot) => {
                    let assignment = &project.assignment.iter().as_slice()[slot];
                    callers.instrument_code(&assignment.instrument, Some(assignment));
                    callers.list(projected(&assignment.instrument.opcodes, projection));
                }
                BindingOwner::Track(slot) => {
                    if let Some((_, instrument)) = project.score.track_instruments().nth(slot) {
                        callers.instrument(instrument, None);
                    }
                }
                BindingOwner::Effect(location) => {
                    if let Some(effect) = effect_at(project, location) {
                        callers.effect(projected_effect(effect, projection));
                    }
                }
            }
            callers.check()?;
            guard_projected_export(project, None, name, projection)?;
        }
    }
    // Literal callers of a compiler-generated name cannot be rewritten
    // using the moved owner's local declarations.
    for (name, old) in &before.generated {
        if let Some(new) = after.generated.get(name)
            && !super::names::equivalent(old, new)
        {
            guard_projected_export(project, None, name, projection)?;
        }
    }
    let mut surviving = HashMap::new();
    for (name, owner) in &after.exports {
        surviving.entry(name.trim()).or_insert(*owner);
    }
    let mut checked = HashSet::new();
    for (name, owner) in &before.exports {
        let name = name.trim();
        if !name.is_empty() && checked.insert(name) && surviving.get(name) != Some(owner) {
            guard_projected_export(project, None, name, projection)?;
        }
    }
    Ok(())
}

pub(super) fn guard_effect(
    effect: &Effect,
    initial: &Effect,
    slot: usize,
    replacement: Option<&Opcode>,
    renamed_to: Option<&str>,
) -> Result<(), EditError> {
    let old = effect.opcodes.0[slot].name.trim();
    let mut scan = References::new(old, None);
    visit_effect_code(effect, |code| scan.code(code));
    scan.other_definitions(&effect.opcodes, slot, replacement);
    scan.check()?;
    if let Some(name) = renamed_to {
        // The batch may have just rewritten the old call to a new name.
        // Protect existing uses of that destination in the initial effect.
        let mut original = References::new(name, None);
        original.effect(initial);
        original.check()?;
    }
    Ok(())
}

/// A later body/widget step can reintroduce a use of an earlier removal.
/// A later caller may address the final signature of an existing name.
pub(in crate::project) fn guard_retired_effect_opcodes(
    effect: &Effect,
    retired: &[String],
) -> Result<(), EditError> {
    for name in retired {
        if !has_name(&effect.opcodes, name) {
            let mut scan = References::new(name, None);
            scan.effect(effect);
            scan.check()?;
        }
    }
    Ok(())
}

/// A move can change which return has already run when an effect calls a
/// project or exported UDO. Follow all authored overloads, including calls
/// from other UDOs. Keep ambiguous owners rather than guessing a signature.
#[derive(Default)]
pub(in crate::project) struct WriterDefinitions(HashMap<String, Vec<String>>);

impl WriterDefinitions {
    pub(in crate::project) fn collect(project: &BlueData) -> Result<Self, EditError> {
        let mut definitions = Self::default();
        definitions.add(project.opcodes.definitions());
        definitions.globals(&project.global_orc)?;
        for assignment in project.assignment.iter().filter(|a| a.enabled) {
            let instrument = &assignment.instrument;
            definitions.add(instrument.opcodes.definitions());
            definitions.globals(
                &assignment.expand_target(&instrument.expand_controls(&instrument.global_orc, 0)),
            )?;
        }
        for instrument in project
            .score
            .track_instruments()
            .map(|(_, instrument)| instrument)
            .filter(|instrument| instrument.enabled())
            .chain(project.machine_instruments())
        {
            definitions.add(instrument.opcodes.definitions());
            definitions.globals(&instrument.expand_controls(&instrument.global_orc, 0))?;
        }
        for (_, channel) in project.mixer.channels() {
            for chain in &channel.chains {
                definitions.add_effects(chain);
            }
        }
        Ok(definitions)
    }

    pub(in crate::project) fn add_effects(&mut self, entries: &[Entry]) {
        for entry in entries {
            if let Entry::Effect(effect) = entry {
                self.add(effect.opcodes.definitions());
            }
        }
    }

    fn globals(&mut self, source: &str) -> Result<(), EditError> {
        let active = active_code(source);
        if active
            .lines()
            .any(|line| line.trim_start().starts_with("#include"))
        {
            return Err(EditError::MixerUnresolvedWriter);
        }
        if active.split(token_separator).any(|token| token == "opcode") {
            let definitions = super::OpcodeDefinition::parse_csound(source)
                .map_err(|_| EditError::MixerUnresolvedWriter)?;
            self.add(definitions);
        }
        Ok(())
    }

    fn add(&mut self, definitions: impl IntoIterator<Item = super::OpcodeDefinition>) {
        for definition in definitions {
            let bodies = self.0.entry(definition.name.trim().to_owned()).or_default();
            bodies.push(definition.code);
            bodies.push(definition.inputs);
        }
    }

    pub(in crate::project) fn visit_calls<'a>(
        &'a self,
        effect: &Effect,
        mut visit: impl FnMut(&str),
    ) -> Result<(), EditError> {
        let mut pending = Vec::new();
        let mut seen = HashSet::new();
        let mut unresolved = false;
        let mut enqueue = |code: &str, pending: &mut Vec<&'a str>| {
            for token in active_code(code).split(token_separator) {
                if matches!(
                    token,
                    "opcoderef" | "OpcodeDef" | "compileorc" | "compilestr" | "evalstr"
                ) || super::names::is_generated_alias(token)
                    || token
                        .strip_prefix("blueEffect")
                        .is_some_and(|id| id.parse::<usize>().is_ok())
                {
                    unresolved = true;
                }
                if let Some((name, bodies)) = self.0.get_key_value(token)
                    && seen.insert(name)
                {
                    pending.extend(bodies.iter().map(String::as_str));
                }
            }
        };
        visit_effect_code(effect, |code| enqueue(code, &mut pending));
        while let Some(body) = pending.pop() {
            visit(body);
            enqueue(body, &mut pending);
        }
        if unresolved {
            Err(EditError::MixerUnresolvedWriter)
        } else {
            Ok(())
        }
    }
}

fn visit_effect_code(effect: &Effect, mut visit: impl FnMut(&str)) {
    visit(&effect.code);
    let expanded = effect
        .interface
        .expand_controls(&effect.code, &effect.parameters, 0);
    if expanded != effect.code {
        visit(&expanded);
    }
}

pub(super) fn guard_project_insert(project: &BlueData, name: &str) -> Result<(), EditError> {
    known_reference(guard_export(project, None, name))
}

pub(super) fn guard_instrument_insert(
    project: &BlueData,
    slot: usize,
    name: &str,
) -> Result<(), EditError> {
    let assignment = &project.assignment.iter().as_slice()[slot];
    let mut scan = References::new(name, None);
    scan.instrument(&assignment.instrument, Some(assignment));
    known_reference(scan.check())?;
    if assignment.enabled && !has_name(&project.opcodes, name) {
        known_reference(guard_export(project, Some(slot), name))?;
    }
    Ok(())
}

pub(super) fn guard_effect_insert(effect: &Effect, name: &str) -> Result<(), EditError> {
    let mut scan = References::new(name, None);
    scan.effect(effect);
    known_reference(scan.check())
}

/// Insertion protects concrete calls. A script or include whose contents
/// are unknown is no evidence that a previously unbound name was called.
fn known_reference(result: Result<(), EditError>) -> Result<(), EditError> {
    match result {
        Err(EditError::ProjectOpcodeUnresolvedReference) => Ok(()),
        result => result,
    }
}

fn token_separator(ch: char) -> bool {
    !(ch.is_ascii_alphanumeric() || ch == '_')
}

fn visit_instrument_code(
    instrument: &GenericInstrument,
    assignment: Option<&Assignment>,
    mut visit: impl FnMut(&str),
) {
    for raw in [
        &instrument.text,
        &instrument.global_orc,
        &instrument.always_on,
    ] {
        visit(raw);
        let expanded = instrument.expand_controls(raw, 0);
        let compiled = match assignment {
            Some(owner) => owner.expand_target(&expanded),
            None => expanded,
        };
        if &compiled != raw {
            visit(&compiled);
        }
    }
    if let Some(voice) = &instrument.blue_x7 {
        visit(&voice.post);
    }
}

fn has_name(list: &OpcodeList, name: &str) -> bool {
    list.0
        .iter()
        .any(|definition| definition.name.trim() == name)
}

fn guard_export(
    project: &BlueData,
    owner_slot: Option<usize>,
    name: &str,
) -> Result<(), EditError> {
    guard_projected_export(project, owner_slot, name, None)
}

fn guard_projected_export(
    project: &BlueData,
    owner_slot: Option<usize>,
    name: &str,
    projection: Option<Projection<'_>>,
) -> Result<(), EditError> {
    let mut scan = References::new(name, None);
    scan.code(&project.global_orc);
    scan.list(projected(&project.opcodes, projection));
    let mut instrument = |voice: &GenericInstrument, assignment: Option<&Assignment>| {
        let opcodes = projected(&voice.opcodes, projection);
        if has_name(opcodes, name) {
            scan.list_defaults(opcodes);
        } else {
            scan.instrument_code(voice, assignment);
            scan.list(opcodes);
        }
    };
    for (slot, assignment) in project.assignment.iter().enumerate() {
        if Some(slot) != owner_slot {
            instrument(&assignment.instrument, Some(assignment));
        }
    }
    for (_, voice) in project.score.track_instruments() {
        instrument(voice, None);
    }
    for voice in project.machine_instruments() {
        instrument(voice, None);
    }
    for code in project.audio_post_code() {
        scan.code(code);
    }
    for (_, channel) in project.mixer.channels() {
        for entry in channel.chains.iter().flatten() {
            if let Entry::Effect(effect) = entry {
                let effect = projected_effect(effect, projection);
                if has_name(&effect.opcodes, name) {
                    scan.list_defaults(&effect.opcodes);
                } else {
                    scan.effect(effect);
                }
            }
        }
    }
    scan.check()
}

pub(super) fn guard_order_inversion(before: &Opcode, after: &Opcode) -> Result<(), EditError> {
    let mut scan = References::new(before.name.trim(), None);
    scan.definition(after);
    scan.check()
}

/// Moving a declaration past a project body that calls it can break lookup.
/// Code outside the list retains its position relative to the entire list.
pub(super) fn guard_move(rows: &[Opcode], from: usize, to: usize) -> Result<(), EditError> {
    let moved = &rows[from];
    if from < to {
        let mut scan = References::new(moved.name.trim(), None);
        for crossed in &rows[from + 1..=to] {
            scan.definition(crossed);
        }
        scan.check()
    } else {
        for crossed in &rows[to..from] {
            let mut scan = References::new(crossed.name.trim(), None);
            scan.definition(moved);
            scan.check()?;
        }
        Ok(())
    }
}

struct References<'a> {
    old: &'a str,
    renamed_to: Option<&'a str>,
    found: bool,
    unresolved: bool,
}

impl References<'_> {
    fn new<'a>(old: &'a str, renamed_to: Option<&'a str>) -> References<'a> {
        References {
            old,
            renamed_to,
            found: false,
            unresolved: false,
        }
    }

    fn check(self) -> Result<(), EditError> {
        if self.found {
            Err(EditError::ProjectOpcodeReferenced)
        } else if self.unresolved {
            Err(EditError::ProjectOpcodeUnresolvedReference)
        } else {
            Ok(())
        }
    }

    fn instrument(&mut self, instrument: &GenericInstrument, assignment: Option<&Assignment>) {
        self.instrument_code(instrument, assignment);
        self.list(&instrument.opcodes);
    }

    fn instrument_code(&mut self, instrument: &GenericInstrument, assignment: Option<&Assignment>) {
        self.unresolved |= instrument.scripted() && !instrument.text.trim().is_empty();
        visit_instrument_code(instrument, assignment, |code| self.code(code));
    }

    fn effect(&mut self, effect: &Effect) {
        visit_effect_code(effect, |code| self.code(code));
        self.list(&effect.opcodes);
    }

    fn other_definitions(
        &mut self,
        list: &OpcodeList,
        selected: usize,
        replacement: Option<&Opcode>,
    ) {
        for (slot, opcode) in list.0.iter().enumerate() {
            if slot != selected {
                self.definition(opcode);
            }
        }
        if let Some(opcode) = replacement {
            // Newly authored recursion can address the new name. Retained
            // calls to the old name still block a rename away from it.
            let destination = self.renamed_to.take();
            self.definition(opcode);
            self.renamed_to = destination;
        }
    }

    fn list(&mut self, list: &OpcodeList) {
        for definition in &list.0 {
            self.definition(definition);
        }
    }

    fn list_defaults(&mut self, list: &OpcodeList) {
        // Compilation remaps an owner's code bodies. Its authored argument
        // declarations still refer to the original opcode name.
        for definition in &list.0 {
            self.defaults(definition);
        }
    }

    fn definition(&mut self, opcode: &Opcode) {
        self.code(&opcode.code);
        self.defaults(opcode);
    }

    fn defaults(&mut self, opcode: &Opcode) {
        if opcode.modern {
            // Only defaults are expressions. A parameter with the same
            // spelling is not itself a call.
            let active = active_code(&opcode.inputs);
            if let Some(arguments) = modern_inputs(&active) {
                for (_, expression) in arguments.into_iter().filter_map(|arg| arg.split_once('=')) {
                    self.code(expression);
                }
            } else {
                self.code(&active);
            }
        }
    }

    fn code(&mut self, source: &str) {
        if self.found || source.is_empty() {
            return;
        }
        let active = active_code(source);
        for token in active
            .split(token_separator)
            .filter(|token| !token.is_empty())
        {
            self.found |= token == self.old || self.renamed_to == Some(token);
            // Ordinary quoted text is ignored. These constructs can resolve a
            // name or compile source from an expression at engine runtime.
            self.unresolved |= matches!(
                token,
                "opcoderef" | "OpcodeDef" | "compileorc" | "compilestr" | "evalstr"
            );
        }
        self.unresolved |= active
            .lines()
            .any(|line| line.trim_start().starts_with("#include"));
    }
}
