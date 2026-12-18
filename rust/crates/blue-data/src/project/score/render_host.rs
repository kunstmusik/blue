//! On-load follows the score, then Blue Live (MIT blue-data/runtime-policy.ts).
use super::*;
use crate::project::host::Session;
use crate::time::{TimeInput, TimePosition, TimeValue};

pub(super) fn language(field: &str) -> &'static str {
    match field {
        "javaScriptCode" => "javascript",
        "pythonCode" => "python",
        _ => "clojure",
    }
}

impl Score {
    pub(in crate::project) fn on_load<'a>(
        &'a self,
        live: impl Iterator<Item = &'a Object>,
        session: &mut Session<'_>,
    ) -> Result<(), CompileError> {
        let mut budget = MAX_REPEAT_EVENTS;
        for object in self
            .groups
            .iter()
            .filter(|g| !matches!(g, Group::Patterns(_)))
            .flat_map(Group::objects)
            .chain(live)
        {
            self.load_object(object, session, &mut budget)?;
        }
        Ok(())
    }
    fn load_object(
        &self,
        object: &Object,
        session: &mut Session<'_>,
        budget: &mut usize,
    ) -> Result<(), CompileError> {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| CompileError::new(PATH, "Too many on-load placements."))?;
        match &object.content {
            Content::Instance(id) => {
                if let Some((_, target)) = self.library.iter().find(|(key, _)| key == id) {
                    self.load_object(target, session, budget)?;
                }
            }
            Content::Poly(poly) => {
                for child in poly.layers.iter().flat_map(|layer| &layer.objects) {
                    self.load_object(child, session, budget)?;
                }
            }
            Content::Script {
                field,
                code,
                on_load: true,
                ..
            } => {
                session.script(
                    PATH,
                    language(field),
                    "onLoad",
                    code,
                    object.basic.duration.beats,
                    None,
                )?;
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn seek(&self, at: f64, offset: f64) -> Result<f64, CompileError> {
        let seconds = |beat| {
            self.time_context()
                .resolve(
                    TimeInput::Position(TimePosition(TimeValue::Beats(beat))),
                    None,
                )
                .map(|p| p.seconds)
                .map_err(|e| CompileError::new(PATH, e))
        };
        finite(seconds(at + offset)? - seconds(at)?)
    }
}

impl Generation<'_, '_> {
    pub(super) fn voice(
        &mut self,
        name: &str,
        path: &str,
        channels: u32,
        post: &str,
    ) -> Result<String, CompileError> {
        let required = post
            .split("aChannel")
            .skip(1)
            .map(|suffix| {
                suffix
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .unwrap_or("")
            })
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u32>().unwrap_or(u32::MAX))
            .max()
            .unwrap_or(1)
            .max(1);
        if required > channels {
            return Err(CompileError::new(PATH, "Audio channel unavailable."));
        }
        let vars = (1..=required)
            .map(|n| format!("aChannel{n}"))
            .collect::<Vec<_>>()
            .join(", ");
        self.reserve(&GenericInstrument::audio(
            name,
            format!("{vars}\tdiskin2\t\"{path}\", 1, p4\n{post}\n"),
        ))
    }
}
