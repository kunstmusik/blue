//! Admit fixed scalar startup bindings on the single scheduled target and a
//! dry source strip feeding the Master directly. Ordinary playback owns
//! effects, routing, automation and writes that change the startup snapshot.

use crate::project::{
    BlueData, CompileError,
    instrument::Assignment,
    mixer::{Control, Mixer},
};
use std::collections::HashSet;

const ORCHESTRA: &str = "/blueData/arrangement";
const MIXER: &str = "/blueData/mixer";

pub(super) fn qualify(
    data: &BlueData,
    assignment: &Assignment,
    outputs: u32,
    exact_seeds: bool,
) -> Result<HashSet<String>, CompileError> {
    let voice = &assignment.instrument;
    if voice.requires_string_channels() {
        return Err(CompileError::new(
            ORCHESTRA,
            "Scheduled Score does not admit instrument string channels.",
        ));
    }
    let mut ids = HashSet::new();
    let mut symbols = HashSet::new();
    for (index, parameter) in voice.parameters().iter().enumerate() {
        qualify_control(parameter.control(), &mut ids, ORCHESTRA)?;
        // The scheduled engine does not overwrite Csound's initializer.
        // Ordinary BSB instruments emit this value to ten decimal places.
        let seed = parameter.control().automation.fixed;
        if exact_seeds && crate::project::format::blue_number(seed).parse::<f64>() != Ok(seed) {
            return Err(CompileError::new(
                ORCHESTRA,
                "Scheduled Score cannot reproduce this parameter's exact initial value.",
            ));
        }
        symbols.insert(format!("gk_blue_auto{index}"));
    }
    let mixer = &data.mixer;
    if !mixer.enabled {
        return Ok(symbols);
    }
    let writer_slot = mixer
        .source_slot(&assignment.id)
        .or_else(|| mixer.source_name_slot(&assignment.id));
    qualify_dry_mixer(mixer, writer_slot, outputs, &mut ids)?;
    Ok(symbols)
}

pub(in super::super) fn qualify_dry_mixer<'a>(
    mixer: &'a Mixer,
    writer_slot: Option<usize>,
    outputs: u32,
    ids: &mut HashSet<&'a str>,
) -> Result<(), CompileError> {
    let unsupported = || {
        CompileError::new(
            MIXER,
            "Scheduled Score requires one dry source strip routed directly to Master with no render tail.",
        )
    };
    let [source] = mixer.sources.as_slice() else {
        return Err(unsupported());
    };
    if writer_slot != Some(0)
        || !matches!(source.output.as_str(), "" | "Master")
        || mixer.master.name != "Master"
        || !mixer.subs.is_empty()
        || [source, &mixer.master]
            .iter()
            .any(|channel| channel.chains.iter().any(|chain| !chain.is_empty()))
        || mixer.extra != 0.
        || !(1..=2).contains(&outputs)
    {
        return Err(unsupported());
    }
    for channel in [source, &mixer.master] {
        for (_, control) in channel.controls(mixer.panning) {
            qualify_control(control, ids, MIXER)?;
        }
    }
    Ok(())
}

pub(in super::super) fn qualify_dry_mixer_tracks<'a>(
    mixer: &'a Mixer,
    track_ids: &[&str],
    outputs: u32,
    ids: &mut HashSet<&'a str>,
) -> Result<(), CompileError> {
    let unsupported = || {
        CompileError::new(
            MIXER,
            "Scheduled Score requires dry source strips routed directly to Master with no render tail.",
        )
    };
    if track_ids.is_empty()
        || mixer.master.name != "Master"
        || !mixer.subs.is_empty()
        || mixer.master.chains.iter().any(|chain| !chain.is_empty())
        || mixer.extra != 0.
        || !(1..=2).contains(&outputs)
    {
        return Err(unsupported());
    }
    let mut association_counts = std::collections::HashMap::<&str, usize>::new();
    for source in &mixer.sources {
        if !source.association.is_empty() {
            *association_counts
                .entry(source.association.as_str())
                .or_default() += 1;
        }
    }
    let mut linked = HashSet::new();
    for track_id in track_ids {
        if association_counts.get(track_id).copied().unwrap_or(0) != 1 {
            return Err(unsupported());
        }
        let Some(slot) = mixer.source_slot(track_id) else {
            return Err(unsupported());
        };
        if !linked.insert(slot) {
            return Err(unsupported());
        }
    }
    for source in &mixer.sources {
        if !matches!(source.output.as_str(), "" | "Master")
            || source.chains.iter().any(|chain| !chain.is_empty())
        {
            return Err(unsupported());
        }
    }
    for channel in mixer.sources.iter().chain([&mixer.master]) {
        for (_, control) in channel.controls(mixer.panning) {
            qualify_control(control, ids, MIXER)?;
        }
    }
    Ok(())
}

pub(in super::super) fn qualify_control<'a>(
    control: Control<'a>,
    ids: &mut HashSet<&'a str>,
    path: &'static str,
) -> Result<(), CompileError> {
    if control.automation.enabled {
        return Err(CompileError::new(
            path,
            "Scheduled Score does not admit enabled automation.",
        ));
    }
    let (min, max) = control.bounds;
    let value = control.manual.unwrap_or(control.automation.fixed);
    if control.id.trim().is_empty()
        || !ids.insert(control.id)
        || !min.is_finite()
        || !max.is_finite()
        || !value.is_finite()
        || !(min..=max).contains(&value)
    {
        return Err(CompileError::new(
            path,
            "Scheduled Score requires a unique owner and valid finite initial value for every control.",
        ));
    }
    Ok(())
}
