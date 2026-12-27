//! Blue Live preparation of one detached cell through the Score generator.
//! Follows live/blue-live-trigger.ts and live/prepare-live-note.ts (MIT).
use super::*;
use crate::project::{BlueLiveField, BlueLiveNote};
use std::collections::BTreeSet;

// The managed input client limits the p-fields after p3 and each string.
const MAX_LIVE_FIELDS: usize = 64;
const MAX_LIVE_STRING: usize = 1024;

impl Score {
    /// Collect the script runtimes a cell would call, without calling any.
    /// Objects Blue Live cannot generate are refused here, before any host use.
    pub(in crate::project) fn live_runtimes(
        &self,
        object: &Object,
        runtimes: &mut BTreeSet<&'static str>,
    ) -> Result<(), CompileError> {
        // Only the root can take this path. Recursing through an Instance or
        // PolyObject below still refuses every Machine, as do shared Clips scans.
        if object.literal_machine_clip() {
            return object.basic.chain.check_dependencies(&Session {
                live_seed: Some(0),
                ..Default::default()
            });
        }
        self.live_requirements(
            object,
            runtimes,
            "Blue Live",
            &mut MAX_REPEAT_EVENTS.clone(),
            0,
        )
    }

    /// `host` names the feature in refusals, since Clips share these rules.
    pub(super) fn live_requirements(
        &self,
        object: &Object,
        runtimes: &mut BTreeSet<&'static str>,
        host: &str,
        budget: &mut usize,
        depth: usize,
    ) -> Result<(), CompileError> {
        let refuse = |reason: &str| Err(CompileError::new(PATH, format!("{host} {reason}")));
        *budget = budget
            .checked_sub(1)
            .filter(|_| depth < super::super::MAX_REFERENCE_DEPTH)
            .ok_or_else(|| CompileError::new(PATH, "Too many nested objects."))?;
        let python = |chain: &Chain| chain.0.iter().any(|p| matches!(p, Processor::Python(_)));
        // Play has no resolver for these either.
        let external = |chain: &Chain| {
            chain
                .0
                .iter()
                .any(|p| matches!(p, Processor::Tune(_, Tuning::External { .. })))
        };
        const SCALA: &str =
            "cannot read external Scala tuning files. Use a scale saved in the project.";
        if external(&object.basic.chain) {
            return refuse(SCALA);
        }
        if python(&object.basic.chain) {
            runtimes.insert("python");
        }
        match &object.content {
            Content::EmbeddedCsd(_) => return refuse("cannot trigger CSDSoundObject."),
            Content::Machine(_) => {
                return refuse(
                    "cannot trigger this Machine. Use a direct cell or bin with Score output and literal Csound notes.",
                );
            }
            Content::External { text, command, .. }
                if !text.trim().is_empty() || !command.trim().is_empty() =>
            {
                runtimes.insert("external");
            }
            Content::Audio { file, .. } if !file.is_empty() => {
                return refuse(
                    "cannot trigger audio files as SoundObjects. For supported WAV files, use a separate audio bin in Clips.",
                );
            }
            Content::Frozen { .. } => return refuse("cannot trigger audio files."),
            Content::Lines(_) | Content::Zak { .. } => {
                return refuse("cannot trigger line objects.");
            }
            Content::Script { field, .. } => {
                runtimes.insert(render_host::language(field));
            }
            Content::Instance(id) if id != "null" => {
                if let Some((_, target)) = self.library.iter().find(|(key, _)| key == id) {
                    self.live_requirements(target, runtimes, host, budget, depth + 1)?;
                }
            }
            Content::Poly(poly) => {
                let solo = poly.has_solo();
                for layer in &poly.layers {
                    if layer.muted || (solo && !layer.solo) {
                        continue;
                    }
                    if external(&layer.chain) {
                        return refuse(SCALA);
                    }
                    if python(&layer.chain) {
                        runtimes.insert("python");
                    }
                    for child in &layer.objects {
                        self.live_requirements(child, runtimes, host, budget, depth + 1)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Generate one cell as Electron does: the target's own time behavior is
    /// ignored, generation starts at zero and p2 and p3 follow Live tempo.
    pub(in crate::project) fn live_notes(
        &self,
        object: &Object,
        tempo_scale: f64,
        session: &mut Session<'_>,
    ) -> Result<Vec<BlueLiveNote>, CompileError> {
        let mut object = object.clone();
        // Live cells are read without the project's timing maps.
        self.resolve_live_timing(&mut object)?;
        object.basic.behavior = TimeBehavior::None;
        let mut generation = Generation {
            live: true,
            ..Generation::standalone(session)
        };
        self.generate(&object, 0., -1., None, &mut generation)?
            .into_iter()
            .map(|note| live_note(note, tempo_scale))
            .collect()
    }
}

fn live_note(note: Note, tempo_scale: f64) -> Result<BlueLiveNote, CompileError> {
    let invalid = |reason: String| CompileError::new(PATH, reason);
    let instrument = live_field(&note.instrument)
        .filter(|field| match field {
            BlueLiveField::Number(n) => (1. ..f64::from(u32::MAX) + 1.).contains(n),
            BlueLiveField::Text(name) => !name.trim().is_empty(),
        })
        .ok_or_else(|| invalid("p1 must name an instrument or be a positive number.".into()))?;
    if note.fields.len() > MAX_LIVE_FIELDS {
        return Err(invalid(format!(
            "A note has more than {} p-fields.",
            MAX_LIVE_FIELDS + 3
        )));
    }
    let pfields = note
        .fields
        .iter()
        .enumerate()
        .map(|(index, text)| {
            live_field(text).ok_or_else(|| {
                invalid(format!(
                    "p{} must be a number or a quoted string of at most {MAX_LIVE_STRING} bytes.",
                    index + 4
                ))
            })
        })
        .collect::<Result<_, _>>()?;
    let onset_seconds = finite(note.start * tempo_scale)?;
    let duration_seconds = blue_number(finite(note.duration * tempo_scale)?)
        .parse::<f64>()
        .map_err(|_| invalid("The note duration is outside the managed clock.".into()))?;
    if onset_seconds < 0. {
        return Err(invalid("A note starts before the trigger.".into()));
    }
    Ok(BlueLiveNote {
        instrument,
        onset_seconds,
        duration_seconds: if note.tied {
            -duration_seconds
        } else {
            duration_seconds
        },
        pfields,
    })
}

fn live_field(text: &str) -> Option<BlueLiveField> {
    if let Some(inner) = text.strip_prefix('"') {
        let mut chars = inner.chars();
        loop {
            match chars.next()? {
                '\\' => {
                    chars.next()?;
                }
                '"' => break,
                _ => {}
            }
        }
        if !chars.as_str().is_empty() {
            return None;
        }
        let value = inner[..inner.len() - 1].replace("\\\"", "\"");
        return (value.len() <= MAX_LIVE_STRING && !value.contains(['\0', '\r', '\n']))
            .then_some(BlueLiveField::Text(value));
    }
    numeric(text).map(BlueLiveField::Number)
}
