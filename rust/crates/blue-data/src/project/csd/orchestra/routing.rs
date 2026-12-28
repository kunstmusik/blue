pub(in crate::project) mod calls;
mod pan;
// Fixed channel routes, using the same bus and gate ordering as @blue/data.
use super::super::live_mixer::{RoutingPositions, StripPositions};
use super::super::meters::{MeterBindingMap, WINDOW, emit_taps};
use super::processing::Processing;
use super::{CompileError, Mixer, Orchestra, OutputLayout, append_body};
use crate::project::mixer::gates::{resolve_routes, target_name};
use std::fmt::Write;

pub(super) fn error(message: &str) -> CompileError {
    CompileError::new("/blueData/mixer", message)
}

pub(super) fn rewrite(
    input: &str,
    id: &str,
    track: Option<&str>,
    m: &Mixer,
    count: u32,
) -> Result<String, CompileError> {
    rewrite_bus(input, id, track, m, count, false)
}
pub(super) fn rewrite_helper(
    input: &str,
    id: &str,
    track: Option<&str>,
    m: &Mixer,
    count: u32,
) -> Result<String, CompileError> {
    rewrite_bus(input, id, track, m, count, true)
}
fn rewrite_bus(
    input: &str,
    id: &str,
    track: Option<&str>,
    m: &Mixer,
    count: u32,
    helper: bool,
) -> Result<String, CompileError> {
    if !input.contains("blueMixer") {
        return Ok(input.into());
    }
    let source = m
        .source_slot(track.unwrap_or(id))
        .or_else(|| m.source_name_slot(id))
        .map_or_else(
            || "ga_bluesub_Master".to_string(),
            |i| format!("ga_bluemix_{i}"),
        );
    let mut out = Vec::new();
    let mut read = helper
        && m.enabled
        && m.sources
            .iter()
            .any(|c| c.name == id || c.association == track.unwrap_or(id));
    let mut mask = calls::State::default();
    for line in input.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let active = mask.active(line);
        let start = active.len() - active.trim_start().len();
        let prefix = &line[..start];
        let word_end = |s: &str| !s.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if let Some(text) = calls::output_text(line, &active) {
            if !prefix.trim().is_empty() {
                out.push(prefix.into());
            }
            let (mut args, comment) = calls::output_arguments(text)?;
            let mut bus = source.clone();
            let mut explicit = false;
            if let Some(name) = args[0]
                .trim()
                .strip_prefix('"')
                .and_then(|t| t.strip_suffix('"'))
            {
                if m.enabled && !m.subs.iter().any(|c| c.name == name) {
                    return Err(error("Unknown mixer subchannel."));
                }
                explicit = true;
                bus = format!("ga_bluesub_{}", alias(name));
                args.remove(0);
            }
            if !m.enabled {
                out.push(format!("outc {}{comment}", args.join(",")));
                continue;
            }
            let operator = if read && !(helper && explicit) {
                "="
            } else {
                "+="
            };
            for (i, arg) in args.iter().take(count as usize).enumerate() {
                out.push(format!("{bus}_{i} {operator} {arg}"));
            }
            if !comment.is_empty() {
                out.push(comment.into());
            }
        } else if let Some((vars, _)) = active.split_once("blueMixerIn").filter(|(v, suffix)| {
            word_end(suffix)
                && v.ends_with(char::is_whitespace)
                && v.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ",_[] \t".contains(c))
        }) {
            if !m.enabled {
                return Err(error("blueMixerIn requires an enabled mixer."));
            }
            if !prefix.trim().is_empty() {
                out.push(prefix.into());
            }
            let suffix = &line[vars.len() + "blueMixerIn".len()..];
            read = true;
            for (i, v) in vars.split(',').take(count as usize).enumerate() {
                out.push(format!("{} = {source}_{i}", v.trim()));
            }
            if !suffix.trim().is_empty() {
                out.push(suffix.into());
            }
        } else {
            out.push(line.into());
        }
    }
    Ok(out.join("\n"))
}

pub(super) fn control(dst: &mut String, name: &str, value: &str, export: bool) {
    writeln!(dst, "{name} init {value}").unwrap();
    if export {
        writeln!(dst, "{name} chnexport \"{name}\", 3").unwrap();
    }
}

pub(super) use crate::project::mixer::bus_alias as alias;

/// Simple Track clips have one destination. The mixer owns the subsequent
/// strip, sends and gate. Port the signal rules from playback-instrument-orc.ts.
pub(in crate::project) fn track_clip_output(
    mixer: Option<&Mixer>,
    track: &str,
    inputs: u32,
    outputs: u32,
) -> String {
    let panning = mixer.is_some_and(|mixer| mixer.panning);
    let active_mixer = mixer.filter(|mixer| mixer.enabled);
    let mut code = String::new();
    let signals: &[&str] = match (inputs, outputs) {
        (2, 1) => &["(aChannel1 + aChannel2) * 0.5"],
        (1, 1) => &["aChannel1"],
        (2, 2) => &["aChannel1", "aChannel2"],
        (1, 2) if panning => {
            code.push_str("aUpmix = aChannel1 / sqrt(2)\n");
            &["aUpmix", "aUpmix"]
        }
        (1, 2) if active_mixer.is_some() => &["aChannel1"],
        (1, 2) => {
            // Electron's legacy direct reader writes mono to the left
            // output only when panning is off.
            code.push_str("aDirectR = 0\n");
            &["aChannel1", "aDirectR"]
        }
        _ => unreachable!("simple Track playback validates mono and stereo layouts"),
    };
    if let Some(mixer) = active_mixer {
        let bus = mixer.source_slot(track).map_or_else(
            || "ga_bluesub_Master".to_string(),
            |i| format!("ga_bluemix_{i}"),
        );
        for (i, signal) in signals.iter().enumerate() {
            writeln!(code, "{bus}_{i} += {signal}").unwrap();
        }
    } else {
        let opcode = if outputs == 1 { "out" } else { "outs" };
        write!(code, "{opcode} {}", signals.join(", ")).unwrap();
    }
    code
}

pub(super) fn generate(
    o: &mut Orchestra,
    m: &Mixer,
    OutputLayout {
        count,
        mono_tracks,
        emit_metering,
        switches: _,
        stub: _,
        definitions,
    }: OutputLayout<'_>,
    disk: bool,
) -> Result<(), CompileError> {
    // Each strip × output adds two declarations and a ten-line DSP block.
    // Bound this optional expansion before building any per-output strings.
    const MAX_METER_LANES: usize = 32_768;
    let strips = m.sources.len() + m.subs.len() + 1;
    if emit_metering && strips.saturating_mul(count as usize) > MAX_METER_LANES {
        return Err(error("Metering exceeds 32768 strip output lanes."));
    }
    let sub_slots = m.render_sub_slots();
    let channels: Vec<_> = m
        .sources
        .iter()
        .chain(sub_slots.iter().map(|&index| &m.subs[index]))
        .chain([&m.master])
        .collect();
    let last = channels.len() - 1;
    let live_site_count = if disk {
        None
    } else if !o.shared {
        super::super::live_mixer::startup_site_count(m, count)
            .or_else(|| super::super::live_mixer::ordered_site_count(m, count))
            .or_else(|| super::super::live_mixer::four_channel_sites(m, count))
    } else if count == 2 && super::super::live_mixer::shared_delay_layout(m) {
        Some(strips * 2)
    } else {
        super::super::live_mixer::startup_site_count(m, count).filter(|_| {
            (m.sources.len() == 1 && m.subs.is_empty() && !m.panning)
                || super::super::live_mixer::shared_manual_layout(m)
        })
    };
    let mut master_post = [0; 2];
    let mut routes = Vec::new();
    let mut buses = Vec::new();
    let mut names = std::collections::BTreeMap::new();
    for (i, c) in channels.iter().enumerate().skip(m.sources.len()) {
        if names.insert(alias(&c.name), i).is_some() {
            return Err(error("Ambiguous mixer bus name."));
        }
    }
    for (i, c) in channels.iter().enumerate() {
        let bus = if i < m.sources.len() {
            format!("ga_bluemix_{i}")
        } else {
            format!("ga_bluesub_{}", alias(&c.name))
        };
        buses.push((0..count).map(|j| format!("{bus}_{j}")).collect::<Vec<_>>());
        if i != last {
            let Some(&target) = names.get(&alias(target_name(&c.output))) else {
                return Err(error("Unknown mixer output."));
            };
            if target <= i {
                return Err(error("Subchannels must precede their outputs."));
            }
            routes.push(target);
        }
    }
    // Gate selection and reachability follow the authored names even when
    // the Csound bus writer resolves an alias-only output destination.
    let logical_routes = resolve_routes(&channels);
    let mut processing = Processing::plan(
        &logical_routes,
        m,
        m.sources.len(),
        count as usize,
        definitions,
        o,
        disk,
    )?;
    o.extra = m.extra;
    let all = buses.iter().flatten().cloned().collect::<Vec<_>>();
    let mut init = String::new();
    // Global declarations and parameter numbers follow stored channel order.
    // Only DSP, gates and clear statements follow the dependency graph.
    for (i, c) in m
        .sources
        .iter()
        .chain(&m.subs)
        .chain([&m.master])
        .enumerate()
    {
        processing.register(o, c, m.panning);
        let ordinal = if i < m.sources.len() {
            i
        } else {
            names[&alias(&c.name)]
        };
        for bus in &buses[ordinal] {
            writeln!(init, "{bus}\tinit\t0").unwrap();
        }
    }
    let meters = emit_metering.then(|| MeterBindingMap::for_mixer(m, count));
    if let Some(meters) = &meters {
        meters.declare(&mut init);
    }
    init.push('\n');
    let mut gates = String::new();
    let mut body = String::new();
    let mut next_meter_id = 0;
    if meters.is_some() {
        body.push_str(WINDOW);
    }

    let mut routing_layout = live_site_count.map(|_| RoutingPositions {
        gate_start: body.len(),
        strips: Vec::with_capacity(strips),
    });
    if !disk {
        body.push_str("kMixGateStep init ksmps / (0.005 * sr)\nkMixGateCommit = gk_blue_mixgate_commit\nkMixGateBank = (kMixGateCommit % 2)\n");
        for (i, g) in o.gates.iter().enumerate() {
            for bank in 0..2 {
                control(
                    &mut gates,
                    &format!("gk_blue_mixgate_{i}_{bank}"),
                    &g.to_string(),
                    true,
                );
            }
            let state = format!("kMixGateState_{i}");
            writeln!(body,"{state} init {g}\n{state} += limit((kMixGateBank == 0 ? gk_blue_mixgate_{i}_0 : gk_blue_mixgate_{i}_1) - {state}, -kMixGateStep, kMixGateStep)").unwrap();
        }
        for key in ["commit", "applied"] {
            control(&mut gates, &format!("gk_blue_mixgate_{key}"), "0", true);
        }
        gates.push('\n');
    }
    for (i, c) in channels.iter().enumerate() {
        let start = body.len();
        let stored_slot = if i < m.sources.len() || i == last {
            i
        } else {
            m.sources.len() + sub_slots[i - m.sources.len()]
        };
        let kind = if i < m.sources.len() {
            "source"
        } else if i == last {
            "master"
        } else {
            "sub"
        };
        let owner = crate::project::csd::playback::gates::channel_identity(kind, c);
        let [pre_end, post_start] = processing.apply_channel(o, c, &owner, &buses[i], &mut body)?;
        let post_end = body.len();
        if i == last {
            master_post = [post_start, post_end];
        }
        let mut mono_pan = None;
        if m.panning && count == 2 {
            let params = || std::array::from_fn(|j| processing.names[&c.ids[j + 1]].clone());
            if i < m.sources.len() && mono_tracks.contains(&c.association) {
                pan::mono(&mut body, m, &buses[i], &processing.names[&c.ids[1]], disk);
                if routing_layout.is_some() {
                    let mut stereo = String::new();
                    pan::channel(&mut stereo, m, i, c, &buses[i], params(), false);
                    mono_pan = Some((body.len() - post_end, stereo));
                }
            } else {
                pan::channel(&mut body, m, i, c, &buses[i], params(), disk);
            }
        }
        let gate = processing.output_gate();
        if !disk || o.gates[gate] == 0 {
            let factor = if disk {
                "0".into()
            } else {
                format!("kMixGateState_{gate}")
            };
            for v in &buses[i] {
                writeln!(body, "{v} = {v} * {factor}").unwrap();
            }
        }
        let meter_start = body.len();
        if let Some(meters) = &meters {
            emit_taps(
                &mut body,
                &meters.entries[stored_slot].csd_key,
                &buses[i],
                &mut next_meter_id,
            );
        }
        if let Some(positions) = &mut routing_layout {
            positions.strips.push(StripPositions {
                slot: stored_slot,
                gate,
                mono_pan,
                dsp: [
                    start,
                    pre_end,
                    post_start,
                    post_end,
                    meter_start,
                    body.len(),
                ],
            });
        }
        if i != last {
            for (dst, src) in buses[routes[i]].iter().zip(&buses[i]) {
                writeln!(body, "{dst}\t+=\t{src}").unwrap();
            }
        }
    }
    let output_start = body.len();
    writeln!(body, "outc {}", buses[last].join(", ")).unwrap();
    if !disk {
        body.push_str("gk_blue_mixgate_applied = kMixGateCommit\n");
    }
    writeln!(body, "clear {}", all.join(", ")).unwrap();
    let mut panner = String::new();
    let mut prefix = 0;
    let stereo = m.panning && count == 2;
    if stereo {
        if !disk {
            panner = pan::controls(m, &channels);
        }
        if body.contains("$BLUE_MIXER_CALC_PAN_GAINS(") {
            let boost = pan::boost(m, disk);
            prefix = boost.len();
            body.insert_str(0, &boost);
        }
    }
    let params = format!("{}{}{}", o.string_init, o.parameter_init, processing.params);
    init.push_str(&processing.flags);
    o.prelude = format!("{init}{gates}{panner}{params}");
    let params = format!(
        "{}{}{}",
        o.live_string_init, o.live_parameter_init, processing.live_params
    );
    if !panner.is_empty() {
        panner.push('\n');
    }
    o.live_prelude = format!("\n{init}\n{gates}\n{panner}{params}");
    // Measure relative to the body. Only after end-marker and helper
    // allocation do we know the address and therefore the header length.
    append_body(&mut o.mixer_body, &body);
    if let Some(site_count) = live_site_count
        && (count != 4 || super::super::live_mixer::four_channel_definitions(m, &o.effect_opcodes))
    {
        o.live_mixer = Some(super::super::live_mixer::Layout::new(
            count,
            site_count,
            master_post.map(|position| prefix + position),
            prefix + output_start,
            body.len(),
            routing_layout.map(|positions| positions.offset(prefix)),
        ));
    }
    if stereo {
        o.mixer_prefix = pan::MACRO;
    }
    o.meter_binding_map = meters;
    o.mixer_body.pop(); // Final generated mixer section has a single trailing newline.
    o.mixer_body.push_str(&processing.probes);
    Ok(())
}
