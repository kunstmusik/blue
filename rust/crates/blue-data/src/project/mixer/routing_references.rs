//! Csound can address subchannels outside the typed routing graph. Inspect
//! active code and widget substitutions without running external scripts.
use super::{Effect, Entry, EntryOrder, Mixer, MixerChannelSlot, bus_alias};
use crate::project::{
    BlueData, EditError,
    csd::mixer_calls,
    editing::identity::MixerEntryLocation,
    instrument::{Assignment, GenericInstrument},
    opcode::WriterDefinitions,
};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Writers {
    names: BTreeSet<String>,
    buses: BTreeSet<String>,
    unresolved: bool,
}

pub(super) fn project_writers(project: &BlueData, removing: Option<usize>) -> Writers {
    let mut writers = Writers::default();
    writers.code(&project.global_orc);
    writers.code(&project.opcodes.render());
    let mut base = 0;
    for assignment in project.assignment.iter() {
        writers.instrument(&assignment.instrument, Some(assignment), base);
        if assignment.enabled {
            base += assignment.instrument.control_count();
        }
    }
    for (_, instrument) in project.score.track_instruments() {
        writers.instrument(instrument, None, base);
        if instrument.enabled() {
            base += instrument.control_count();
        }
    }
    // The compiler allocates private instruments after mixer parameters.
    // Actual Machine activation depends on generated notes. Treat references
    // to generated control symbols as unresolved even for dormant templates.
    for template in project.machine_instruments() {
        writers.instrument(template, None, base + project.mixer.control_count());
    }
    for (slot, channel) in project.mixer.channels() {
        if matches!(slot, MixerChannelSlot::Submix(i) if Some(i) == removing) {
            continue;
        }
        for entry in channel.chains.iter().flatten() {
            if let Entry::Effect(effect) = entry {
                writers.effect(effect);
            }
        }
    }
    writers
}

pub(super) fn effect_writer_targets(
    effect: &Effect,
    mixer: &Mixer,
) -> Result<Vec<String>, EditError> {
    let mut writers = Writers::default();
    writers.effect(effect);
    writers.targets(mixer)
}

/// The dependency graph cannot order raw Csound writes. Check the moved
/// writer and any existing writers whose returns a Send move reorders.
pub(super) fn guard_writer_order(
    project: &BlueData,
    from: MixerEntryLocation,
    to: MixerEntryLocation,
) -> Result<(), EditError> {
    let mixer = &project.mixer;
    let moved = &mixer.channel(from.channel).chains[from.tap.slot()][from.index];
    match moved {
        Entry::Effect(effect) if from.channel != to.channel => {
            guard_writer_destination(
                mixer,
                &WriterDefinitions::collect(project)?,
                &mixer.render_sub_slots(),
                to.channel,
                effect,
            )?;
        }
        Entry::Send(_)
            if matches!(from.channel, MixerChannelSlot::Submix(_))
                || matches!(to.channel, MixerChannelSlot::Submix(_)) =>
        {
            let order = mixer.projected_sub_slots(EntryOrder::Move(from, to));
            if order != mixer.render_sub_slots() {
                let definitions = WriterDefinitions::collect(project)?;
                for &slot in &order {
                    for entry in mixer.subs[slot].chains.iter().flatten() {
                        if let Entry::Effect(effect) = entry {
                            guard_writer_destination(
                                mixer,
                                &definitions,
                                &order,
                                MixerChannelSlot::Submix(slot),
                                effect,
                            )?;
                        }
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// A pasted Send can reorder existing writers, and a newly exported
/// opcode can make a previously unresolved call write to a Subchannel.
pub(super) fn guard_pasted_writers(
    project: &BlueData,
    at: MixerEntryLocation,
    entries: &[Entry],
) -> Result<(), EditError> {
    let mixer = &project.mixer;
    let projection = EntryOrder::Paste(at, entries);
    let order = mixer.projected_sub_slots(projection);
    // Only new definitions or a changed Subchannel order can affect writers.
    // A Send alone must not require inspection of unrelated include files.
    if entries.iter().all(|entry| matches!(entry, Entry::Send(_)))
        && order == mixer.render_sub_slots()
    {
        return Ok(());
    }
    let mut definitions = WriterDefinitions::collect(project)?;
    definitions.add_effects(entries);
    for (slot, _) in mixer.channels() {
        for tap in super::MixerTap::ALL {
            for (_, entry) in mixer.projected_chain(slot, tap, projection) {
                if let Entry::Effect(effect) = entry {
                    guard_writer_destination(mixer, &definitions, &order, slot, effect)?;
                }
            }
        }
    }
    Ok(())
}

fn guard_writer_destination(
    mixer: &Mixer,
    definitions: &WriterDefinitions,
    order: &[usize],
    destination: MixerChannelSlot,
    effect: &Effect,
) -> Result<(), EditError> {
    let mut writers = Writers::default();
    writers.effect(effect);
    definitions.visit_calls(effect, |body| writers.code(body))?;
    // The general target lookup drops the terminal Master. A Master effect
    // itself cannot safely write to that bus or to any earlier return.
    if destination == MixerChannelSlot::Master && writers.contains(super::MASTER) {
        return Err(EditError::MixerWriterReference);
    }
    let targets = writers.targets(mixer)?;
    let processed = match destination {
        MixerChannelSlot::Source(_) => 0,
        MixerChannelSlot::Submix(index) => {
            order
                .iter()
                .position(|&slot| slot == index)
                .ok_or(EditError::MixerUnresolvedWriter)?
                + 1
        }
        MixerChannelSlot::Master => order.len(),
    };
    if targets.iter().any(|name| {
        !order[processed..]
            .iter()
            .any(|&slot| mixer.subs[slot].name == *name)
    }) {
        return Err(EditError::MixerWriterReference);
    }
    Ok(())
}

/// Resolve all authored writers once while the compiled ingress is still
/// available. A running graph must retain those exact named destinations.
pub(in crate::project) fn compiled_writer_targets(
    project: &BlueData,
) -> Result<Vec<String>, EditError> {
    project_writers(project, None).targets(&project.mixer)
}

pub(in crate::project) fn instrument_writer_targets(
    assignment: &Assignment,
    mixer: &Mixer,
) -> Result<(), EditError> {
    let mut writers = Writers::default();
    // Qualify only authored Csound when importing a detached script. Its
    // generated body remains unresolved to later project-wide route changes.
    writers.instrument_fields(&assignment.instrument, Some(assignment), 0);
    writers.targets(mixer).map(|_| ())
}

impl Writers {
    fn targets(mut self, mixer: &Mixer) -> Result<Vec<String>, EditError> {
        if self.unresolved {
            return Err(EditError::MixerUnresolvedWriter);
        }
        // Raw Csound buses use compiled aliases. The terminal Master survives
        // every edit, but a same-named return does not.
        self.buses
            .extend(self.names.iter().map(|name| bus_alias(name)));
        self.buses.remove(super::MASTER);
        for bus in self.buses {
            let mut matches = mixer.subs.iter().filter(|c| bus_alias(&c.name) == bus);
            let channel = matches.next().ok_or(EditError::InvalidBsbChannel)?;
            if matches.next().is_some() {
                return Err(EditError::InvalidBsbChannel);
            }
            self.names.insert(channel.name.clone());
        }
        Ok(self.names.into_iter().collect())
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.names.contains(name) || self.buses.contains(&bus_alias(name))
    }

    pub(super) fn guard_change(&self, old: &str, new: Option<&str>) -> Result<(), EditError> {
        if self.contains(old) || new.is_some_and(|name| self.contains(name)) {
            return Err(EditError::MixerWriterReference);
        }
        if self.unresolved {
            return Err(EditError::MixerUnresolvedWriter);
        }
        Ok(())
    }

    fn instrument(
        &mut self,
        source: &GenericInstrument,
        assignment: Option<&Assignment>,
        base: usize,
    ) {
        self.unresolved |= source.scripted();
        self.instrument_fields(source, assignment, base);
    }

    fn instrument_fields(
        &mut self,
        source: &GenericInstrument,
        assignment: Option<&Assignment>,
        base: usize,
    ) {
        let expand = |text: &str| {
            let body = source.expand_controls(text, base);
            match assignment {
                Some(owner) => owner.expand_target(&body),
                None => body,
            }
        };
        if let Some(voice) = &source.blue_x7 {
            self.code(&expand(&voice.instrument(0)));
        } else if !source.scripted() {
            self.code(&expand(&source.text));
        }
        self.code(&expand(&source.global_orc));
        self.code(&source.expand_controls(&source.always_on, base));
        self.code(&source.opcodes.render());
    }

    fn effect(&mut self, effect: &Effect) {
        // Keep parameter substitutions distinguishable from literal widget
        // text. Parameter numbers can change when moving a copied effect.
        let expanded = effect.interface.expand_bound(&effect.code, |key| {
            effect
                .parameters
                .iter()
                .any(|p| p.name == key)
                .then(|| format!("<{key}>"))
        });
        self.code(&expanded);
        self.code(&effect.opcodes.render());
    }

    fn code(&mut self, input: &str) {
        if !input.contains("blueMixerOut")
            && !input.contains("ga_bluesub_")
            && !input.contains("#include")
        {
            return;
        }
        let mut state = mixer_calls::State::default();
        for raw in input.lines() {
            let active = state.active(raw);
            self.unresolved |= active.trim_start().starts_with("#include");
            for (offset, prefix) in active.match_indices("ga_bluesub_") {
                let identifier = |c: char| c.is_ascii_alphanumeric() || c == '_';
                if active[..offset].ends_with(identifier) {
                    continue;
                }
                let suffix = &active[offset + prefix.len()..];
                let tail = suffix.trim_start_matches(identifier);
                // Helpers and private instruments still have ID substitutions pending.
                self.unresolved |= tail.starts_with('$')
                    || tail.strip_prefix('<').is_some_and(|s| {
                        s.split_once('>').is_some_and(|(token, _)| {
                            !token.is_empty() && !token.contains(char::is_whitespace)
                        })
                    });
                let variable = &suffix[..suffix.len() - tail.len()];
                if let Some((bus, index)) = variable.rsplit_once('_')
                    && !index.is_empty()
                    && index.bytes().all(|ch| ch.is_ascii_digit())
                {
                    self.unresolved |= bus.contains("gk_blue_auto");
                    self.buses.insert(bus.to_owned());
                }
            }
            let Some(arguments) = mixer_calls::output_text(raw, &active) else {
                continue;
            };
            let Ok((args, _)) = mixer_calls::output_arguments(arguments) else {
                self.unresolved = true;
                continue;
            };
            let first = args[0].trim();
            if let Some(name) = first.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                self.names.insert(name.to_owned());
                self.unresolved |= name.contains(['$', '"'])
                    || name.contains("gk_blue_auto")
                    || (name.contains('<') && name.contains('>'));
            } else {
                self.unresolved |= first.is_empty()
                    || first.starts_with(['"', '$', '<', 'S'])
                    || first.starts_with("gS")
                    || first.starts_with("{{")
                    || first.starts_with("sprintf");
            }
        }
    }
}
