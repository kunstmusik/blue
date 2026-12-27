//! Merge local UDOs in order. An equivalent definition reuses the original's
//! name. A collision with a different body needs a fresh compilation-local name.
use super::{Opcode, OpcodeList};
use crate::project::{
    BlueData,
    editing::identity::MixerEntryLocation,
    instrument::GenericInstrument,
    mixer::{Effect, Entry, MixerChannelSlot, MixerTap},
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

const GENERATED_ALIAS: &str = "uniqueUDO";

pub(super) fn is_generated_alias(name: &str) -> bool {
    name.strip_prefix(GENERATED_ALIAS)
        .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|ch| ch.is_ascii_digit()))
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum BindingOwner {
    Assignment(usize),
    InsertedAssignment,
    Track(usize),
    Effect(MixerEntryLocation),
}

#[derive(Default)]
pub(super) struct AuthoredBindings {
    pub wrappers: Vec<MixerEntryLocation>,
    pub overload_aliases: HashMap<(BindingOwner, String), Vec<String>>,
    pub exports: Vec<(String, Option<BindingOwner>)>,
    /// Every definition the orchestra declares, under its compiled name.
    pub definitions: Vec<Opcode>,
    // A generated spelling can survive a reorder but refer to a different
    // definition in the same owner. Keep only those emitted declarations.
    pub generated: HashMap<String, Opcode>,
    // Source, intermediate and final spelling within one owner. The
    // compiler retains historical sequential aliases on load and render.
    pub chains: HashSet<(BindingOwner, String, String, String)>,
}

#[derive(Clone, Copy)]
pub(super) enum AssignmentCandidate<'a> {
    Replace(usize, &'a OpcodeList),
    Insert(usize, &'a OpcodeList),
    /// The definitions of a Track instrument, by its position among them.
    Track(usize, &'a OpcodeList),
    Remove(RemovedOwners<'a>),
    // Original owner slots in the proposed compile order. New strips have no effects.
    Reorder(&'a [usize], &'a [Option<usize>]),
}

#[derive(Clone, Copy)]
pub(super) struct RemovedOwners<'a> {
    pub assignment: Option<usize>,
    pub tracks: &'a HashSet<&'a str>,
    pub sources: &'a HashSet<usize>,
}

impl RemovedOwners<'_> {
    pub fn removes_channel(self, channel: MixerChannelSlot) -> bool {
        matches!(channel, MixerChannelSlot::Source(slot) if self.sources.contains(&slot))
    }
}

#[derive(Clone, Copy)]
pub(super) enum EffectCandidate<'a> {
    Replace(MixerEntryLocation, &'a Effect),
    Order {
        movement: Option<(MixerEntryLocation, MixerEntryLocation)>,
        playback: bool,
    },
}

/// Replay the compiler's binding pass with one detached candidate. Mixer
/// returns use their render order and effects follow each stored pre/post tap.
pub(super) fn authored_bindings(
    project: &BlueData,
    project_opcodes: &OpcodeList,
    assignment_candidate: Option<AssignmentCandidate<'_>>,
    effect_candidate: Option<EffectCandidate<'_>>,
) -> AuthoredBindings {
    let mut master = project_opcodes.clone();
    let mut bindings = AuthoredBindings {
        exports: master
            .0
            .iter()
            .map(|opcode| (opcode.name.clone(), None))
            .collect(),
        ..AuthoredBindings::default()
    };
    let mut counter = 0;
    let removed = match assignment_candidate {
        Some(AssignmentCandidate::Remove(owners)) => Some(owners),
        _ => None,
    };
    let assignments = project.assignment.iter();
    for slot in 0..=assignments.len() {
        if let Some(AssignmentCandidate::Insert(position, local)) = assignment_candidate
            && position == slot
        {
            bindings.merge(
                BindingOwner::InsertedAssignment,
                &mut master,
                local,
                &mut counter,
            );
        }
        let slot = match assignment_candidate {
            Some(AssignmentCandidate::Reorder(order, _)) => match order.get(slot) {
                Some(&original) => original,
                None => break,
            },
            _ => slot,
        };
        if let Some(assignment) = assignments.as_slice().get(slot)
            && assignment.enabled
            && removed.is_none_or(|owners| owners.assignment != Some(slot))
        {
            let local = match assignment_candidate {
                Some(AssignmentCandidate::Replace(position, local)) if position == slot => local,
                _ => &assignment.instrument.opcodes,
            };
            bindings.merge(
                BindingOwner::Assignment(slot),
                &mut master,
                local,
                &mut counter,
            );
        }
    }
    // Enabled Track instruments are appended before the mixer even when
    // their tracks contain no notes. Timeline-dependent Machine voices are
    // deliberately absent from this authored projection.
    for (slot, (track, instrument)) in project.score.track_instruments().enumerate() {
        if instrument.enabled() && !removed.is_some_and(|owners| owners.tracks.contains(track)) {
            let local = match assignment_candidate {
                Some(AssignmentCandidate::Track(position, local)) if position == slot => local,
                _ => &instrument.opcodes,
            };
            bindings.merge(BindingOwner::Track(slot), &mut master, local, &mut counter);
        }
    }
    let mixer = &project.mixer;
    if mixer.enabled {
        let order = match assignment_candidate {
            Some(AssignmentCandidate::Reorder(_, sources)) => Some(sources),
            _ => None,
        };
        let (movement, playback) = match effect_candidate {
            Some(EffectCandidate::Order { movement, playback }) => (movement, playback),
            _ => (None, false),
        };
        let switches = playback.then(|| {
            let width = crate::project::properties::channel_count(&project.properties.channels)
                .unwrap_or_default();
            let mut definitions = vec![project.global_orc.clone()];
            for assignment in project.assignment.iter().filter(|a| a.enabled) {
                definitions.push(assignment.expand_target(&assignment.instrument.global_orc));
            }
            for (_, instrument) in project
                .score
                .track_instruments()
                .filter(|(_, i)| i.enabled())
            {
                definitions.push(instrument.global_orc.clone());
            }
            definitions.push(master.render());
            (width as usize, definitions.join("\n"))
        });
        let channels = (0..order.map_or(mixer.sources.len(), <[_]>::len))
            .filter_map(|slot| {
                let original = order.map_or(Some(slot), |slots| slots[slot])?;
                Some((MixerChannelSlot::Source(original), &mixer.sources[original]))
            })
            .chain(
                mixer
                    .projected_sub_slots(movement)
                    .into_iter()
                    .map(|slot| (MixerChannelSlot::Submix(slot), &mixer.subs[slot])),
            )
            .chain([(MixerChannelSlot::Master, &mixer.master)]);
        for (slot, channel) in channels {
            if removed.is_some_and(|owners| owners.removes_channel(slot)) {
                continue;
            }
            for tap in MixerTap::ALL {
                let end = MixerEntryLocation {
                    channel: slot,
                    tap,
                    index: channel.chains[tap.slot()].len(),
                };
                let entries = mixer
                    .projected_chain(slot, tap, movement)
                    .map(|(location, entry)| (location, Some(entry)))
                    .chain([(end, None)]);
                for (location, entry) in entries {
                    let effect = match effect_candidate {
                        Some(EffectCandidate::Replace(candidate, effect))
                            if candidate == location =>
                        {
                            effect
                        }
                        _ => match entry {
                            Some(Entry::Effect(effect)) => effect,
                            _ => continue,
                        },
                    };
                    if !effect.code.is_empty()
                        && (effect.enabled
                            || switches.as_ref().is_some_and(|(width, definitions)| {
                                effect.can_switch_on(*width, definitions)
                            }))
                    {
                        bindings.wrappers.push(location);
                        bindings.merge(
                            BindingOwner::Effect(location),
                            &mut master,
                            &effect.opcodes,
                            &mut counter,
                        );
                    }
                }
            }
        }
    }
    bindings.generated = master
        .0
        .iter()
        .filter(|opcode| is_generated_alias(&opcode.name))
        .map(|opcode| (opcode.name.clone(), opcode.clone()))
        .collect();
    bindings.definitions = master.0;
    bindings
}

impl AuthoredBindings {
    fn merge(
        &mut self,
        owner: BindingOwner,
        master: &mut OpcodeList,
        list: &OpcodeList,
        counter: &mut usize,
    ) {
        let mut names = HashSet::new();
        for row in &list.0 {
            if !names.insert(row.name.as_str()) {
                self.overload_aliases
                    .insert((owner, row.name.clone()), Vec::new());
            }
        }
        let before = master.0.len();
        let aliases = merge(master, &mut list.clone(), counter, Aliases::Authored);
        for (index, (from, via)) in aliases.iter().enumerate() {
            if let Some(destinations) = self.overload_aliases.get_mut(&(owner, from.clone())) {
                destinations.push(via.clone());
            }
            if let Some((_, to)) = aliases[index + 1..].iter().find(|(name, _)| name == via) {
                self.chains
                    .insert((owner, from.clone(), via.clone(), to.clone()));
            }
        }
        self.exports.extend(
            master.0[before..]
                .iter()
                .map(|opcode| (opcode.name.clone(), Some(owner))),
        );
    }
}

pub(super) fn equivalent(a: &Opcode, b: &Opcode) -> bool {
    if a.modern != b.modern || a.code != b.code || a.inputs != b.inputs {
        return false;
    }
    if !a.modern {
        return a.outputs == b.outputs;
    }
    let normalized = |s: &str| {
        s.strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(s)
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(",")
    };
    normalized(&a.outputs) == normalized(&b.outputs)
}

#[derive(Clone, Copy)]
enum Aliases {
    Authored,
    Private,
}

impl Aliases {
    fn apply(self, text: &mut String, renames: &[(String, String)], global: bool) {
        match self {
            // Java TextUtilities.replaceOpcodeNames and existing Blue projects
            // apply authored aliases sequentially, including overlapping names.
            Self::Authored => {
                for pair in renames {
                    apply_renames(text, std::slice::from_ref(pair), global);
                }
            }
            // Resolve a Machine template's own definitions against the shared
            // orchestra without capturing a different local name.
            Self::Private => apply_renames(text, renames, global),
        }
    }
}

fn merge(
    master: &mut OpcodeList,
    local: &mut OpcodeList,
    counter: &mut usize,
    aliases: Aliases,
) -> Vec<(String, String)> {
    let mut renames = Vec::<(String, String)>::new();
    for mut op in std::mem::take(&mut local.0) {
        aliases.apply(&mut op.code, &renames, false);
        let original = op.name.clone();
        let resolved = if let Some(existing) = master.0.iter().find(|old| equivalent(old, &op)) {
            existing.name.clone()
        } else {
            while master.0.iter().any(|old| old.name == op.name) {
                op.name = format!("{GENERATED_ALIAS}{counter}");
                *counter += 1;
            }
            let name = op.name.clone();
            master.0.push(op);
            name
        };
        if original != resolved && !original.is_empty() {
            renames.push((original, resolved));
        }
    }
    renames
}

/// Compare the shared names published by a Machine against the static
/// orchestra prefix. The compiler rewrites that Machine's local uses when a
/// declaration becomes equivalent to one already emitted under another name.
pub(super) fn affected_machine_exports(
    project: &BlueData,
    current: &OpcodeList,
    candidate: &OpcodeList,
) -> Vec<String> {
    let mut prefix = project.opcodes.clone();
    let mut counter = 0;
    for instrument in project
        .assignment
        .iter()
        .filter(|assignment| assignment.enabled)
        .map(|assignment| &assignment.instrument)
        .chain(
            project
                .score
                .track_instruments()
                .map(|(_, instrument)| instrument)
                .filter(|instrument| instrument.enabled()),
        )
    {
        merge(
            &mut prefix,
            &mut instrument.opcodes.clone(),
            &mut counter,
            Aliases::Authored,
        );
    }
    let start = prefix.0.len();
    let mut before = prefix.clone();
    let mut previous_counter = counter;
    merge(
        &mut before,
        &mut current.clone(),
        &mut previous_counter,
        Aliases::Private,
    );
    merge(
        &mut prefix,
        &mut candidate.clone(),
        &mut counter,
        Aliases::Private,
    );
    // A render may use either ordering or omit a voice. Guard both sides
    // of a new equivalence, since either declaration could disappear. A
    // previously coalesced declaration can also capture a later export.
    let voices = project.machine_instruments();
    let old = &before.0[start..];
    let new = &prefix.0[start..];
    let mut affected = HashSet::new();
    for (from, to) in [(old, new), (new, old)] {
        for op in from {
            if to
                .iter()
                .any(|row| row.name == op.name && equivalent(row, op))
            {
                continue;
            }
            if is_generated_alias(&op.name) || !to.iter().any(|row| row.name == op.name) {
                affected.insert(op.name.clone());
            }
            for voice in &voices {
                if std::ptr::eq(current, &voice.opcodes) {
                    continue;
                }
                for row in &voice.opcodes.0 {
                    if row.name != op.name && equivalent(row, op) {
                        affected.insert(op.name.clone());
                        affected.insert(row.name.clone());
                    }
                }
            }
        }
    }
    affected.retain(|name| !name.is_empty());
    affected.into_iter().collect()
}

/// Rename calls in a compiled body, resolving each original name once.
pub(in crate::project) fn apply_private_renames(text: &mut String, renames: &[(String, String)]) {
    Aliases::Private.apply(text, renames, false);
}

pub(super) fn append_effect(
    master: &mut OpcodeList,
    local: &OpcodeList,
    code: &mut String,
    counter: &mut usize,
) {
    let renames = merge(master, &mut local.clone(), counter, Aliases::Authored);
    Aliases::Authored.apply(code, &renames, false);
}

pub(super) fn append(
    master: &mut OpcodeList,
    instrument: &mut GenericInstrument,
    counter: &mut usize,
    private: bool,
    rewrite_body: bool,
) {
    let aliases = if private {
        Aliases::Private
    } else {
        Aliases::Authored
    };
    let renames = merge(master, &mut instrument.opcodes, counter, aliases);
    if rewrite_body {
        aliases.apply(&mut instrument.text, &renames, false);
    }
    aliases.apply(&mut instrument.always_on, &renames, false);
    aliases.apply(&mut instrument.global_orc, &renames, true);
}

// Keep byte offsets and line boundaries so the original spelling of non-code
// survives replacement. Csound block comments can separate declaration tokens.
pub(in crate::project) fn active_code(text: &str) -> String {
    mask_inactive(
        text,
        |tail, _| {
            let tail = tail.strip_prefix(b"{{")?;
            Some(
                tail.windows(2)
                    .position(|pair| pair == b"}}")
                    .map_or(tail.len() + 2, |n| n + 4),
            )
        },
        |_| {},
    )
}

pub(in crate::project) fn active_code_with_spans(
    text: &str,
    inspect: impl FnMut(Range<usize>, InactiveSpan),
) -> String {
    mask_with_spans(text, super::conversion::extended_string, inspect)
}

/// Preserve source offsets while allowing a caller to recognize extended
/// string syntax and inspect literals before masking their contents.
pub(super) fn mask_inactive(
    text: &str,
    extended_string: impl Fn(&[u8], Option<u8>) -> Option<usize>,
    mut inspect_string: impl FnMut(&[u8]),
) -> String {
    mask_with_spans(text, extended_string, |span, kind| {
        if matches!(kind, InactiveSpan::Literal) {
            inspect_string(&text.as_bytes()[span]);
        }
    })
}

pub(in crate::project) enum InactiveSpan {
    BlockComment,
    Literal,
}

/// Also report spans whose contents may cross a source extraction boundary.
pub(super) fn mask_with_spans(
    text: &str,
    extended_string: impl Fn(&[u8], Option<u8>) -> Option<usize>,
    mut inspect: impl FnMut(Range<usize>, InactiveSpan),
) -> String {
    let mut bytes = text.as_bytes().to_vec();
    let source = text.as_bytes();
    let mut i = 0;
    while i < source.len() {
        let start = i;
        let tail = &source[i..];
        if let Some(comment) = tail.strip_prefix(b"/*") {
            i = comment
                .windows(2)
                .position(|pair| pair == b"*/")
                .map_or(source.len(), |n| start + n + 4);
            inspect(start..i, InactiveSpan::BlockComment);
        } else if tail.starts_with(b"//") || source[i] == b';' {
            i += tail
                .iter()
                .position(|b| matches!(b, b'\r' | b'\n'))
                .unwrap_or(tail.len());
        } else if source[i] == b'"' {
            i += 1;
            while i < source.len() {
                let c = source[i];
                i += 1;
                if c == b'"' {
                    break;
                }
                if c == b'\\' && i < source.len() {
                    i += 1;
                }
            }
            inspect(start..i, InactiveSpan::Literal);
        } else if let Some(length) =
            extended_string(tail, i.checked_sub(1).map(|previous| source[previous]))
        {
            i += length;
            inspect(start..i, InactiveSpan::Literal);
        } else {
            i += 1;
            continue;
        }
        for byte in &mut bytes[start..i] {
            if !matches!(*byte, b'\r' | b'\n') {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(bytes).expect("ASCII delimiters enclose complete UTF-8 characters")
}

fn functional_suffix(mut tail: &str) -> bool {
    if let Some(typed) = tail.strip_prefix(':') {
        if !typed.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            return false;
        }
        tail = typed.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
        while let Some(rest) = tail.strip_prefix("[]") {
            tail = rest;
        }
    }
    tail.trim_start_matches([' ', '\t']).starts_with('(')
}

// Resolve each original token once. An alias may be the source of another
// rename, and rewriting the intermediate name would select a different UDO.
fn apply_renames(text: &mut String, renames: &[(String, String)], global: bool) {
    if renames.is_empty() || text.is_empty() {
        return;
    }
    let code = active_code(text);
    let mut changes = Vec::new();
    for (from, to) in renames {
        // Global functions can be unrelated to an embedded opcode. Follow Blue's
        // explicit declaration rule there. In local bodies also resolve functional
        // syntax, which Java's whitespace-only replacement misses.
        let functional = !global
            || code.split(['\r', '\n']).any(|line| {
                line.trim_start()
                    .strip_prefix("declare")
                    .filter(|s| s.starts_with(char::is_whitespace))
                    .and_then(|s| s.trim_start().strip_prefix(from))
                    .is_some_and(|tail| tail.trim_start().starts_with('('))
            });
        for (i, _) in code.match_indices(from) {
            let end = i + from.len();
            let left = code[..i].chars().next_back();
            let right = &code[end..];
            let positional = left.is_none_or(char::is_whitespace)
                && right.chars().next().is_none_or(char::is_whitespace);
            let call = functional
                && !left.is_some_and(|c| c.is_alphanumeric() || "_.$".contains(c))
                && functional_suffix(right);
            if positional || call {
                changes.push((i, end, to));
            }
        }
    }
    if changes.is_empty() {
        return;
    }
    changes.sort_by_key(|change| change.0);
    let mut out = String::new();
    let mut cursor = 0;
    for (i, end, to) in changes {
        if i < cursor {
            continue;
        }
        out.push_str(&text[cursor..i]);
        out.push_str(to);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    *text = out;
}

#[cfg(test)]
fn replace(text: &str, from: &str, to: &str, global: bool) -> String {
    let mut output = text.to_owned();
    apply_renames(&mut output, &[(from.into(), to.into())], global);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_aliases_use_original_names_once() {
        let mut code = "aOut = Quiet:a(aIn) + Gain:a(aIn)".to_string();
        let aliases = [
            ("Quiet".into(), "Gain".into()),
            ("Gain".into(), "uniqueUDO0".into()),
        ];
        super::Aliases::Private.apply(&mut code, &aliases, false);
        assert_eq!(code, "aOut = Gain:a(aIn) + uniqueUDO0:a(aIn)");
    }

    #[test]
    fn collision_redirects_dependency_and_local_calls() {
        let opcode = |name: &str, code: &str| Opcode {
            name: name.into(),
            code: code.into(),
            modern: false,
            inputs: "ak".into(),
            outputs: "a".into(),
            comments: String::new(),
        };
        let mut master = OpcodeList(vec![opcode("Gain", "xout 1")]);
        let mut local = OpcodeList(vec![
            opcode("Gain", "xout 2"),
            opcode("Wrapper", "xout Gain:a(aTone, kLevel)"),
        ]);
        let renames = merge(&mut master, &mut local, &mut 0, super::Aliases::Private);
        assert_eq!(master.0[2].code, "xout uniqueUDO0:a(aTone, kLevel)");
        let (from, to) = &renames[0];
        assert_eq!(
            replace(
                "aOut = Gain:a(aTone, kLevel) + Gain(Gain:k[] (1))\naSig Gain 1",
                from,
                to,
                false
            ),
            "aOut = uniqueUDO0:a(aTone, kLevel) + uniqueUDO0(uniqueUDO0:k[] (1))\naSig uniqueUDO0 1"
        );
        let untouched = "myGain(1) _Gain(2) obj.Gain(3) $Gain(4) GainX(5) Gain:label";
        assert_eq!(replace(untouched, from, to, false), untouched);
    }

    #[test]
    fn only_active_global_declarations_enable_functional_replacement() {
        let inert = concat!(
            "; declare Gain(i):i\n// Gain 1\n/* é\n declare Gain(i):i */\n",
            "Smsg = \"escaped \\\" Gain (4)\"\nSblock = {{\ndeclare Gain(i):i\n}}\n",
        );
        let call = "giResult = Gain:i (4)";
        let undeclared = format!("{inert}{call}");
        assert_eq!(replace(&undeclared, "Gain", "Alias", true), undeclared);
        let declared = format!(
            "{inert}declare /* before */ Gain /* after */ (value:i):i\n{call}\ngiPos Gain 5"
        );
        assert_eq!(
            replace(&declared, "Gain", "Alias", true),
            format!(
                "{inert}declare /* before */ Alias /* after */ (value:i):i\ngiResult = Alias:i (4)\ngiPos Alias 5"
            )
        );
    }
}
