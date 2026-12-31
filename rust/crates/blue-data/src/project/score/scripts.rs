//! Every script a project stores, wherever a host path could find it. Muted,
//! disabled, unplaced and frozen material counts: an edit can bring it back.
use super::processors::{Chain, Processor};
use super::{Content, GenericInstrument, Group, Object, Score, SoundLayer, render};

/// One stored script.
pub(in crate::project) struct StoredScript<'s> {
    pub language: &'static str,
    /// Where the host would run it from.
    pub place: &'static str,
    pub name: String,
    pub code: &'s str,
}

pub(in crate::project) type Visit<'v> = dyn FnMut(StoredScript<'_>) + 'v;

impl Score {
    pub(in crate::project) fn visit_scripts(&self, visit: &mut Visit<'_>) {
        chain(&self.chain, "the Score", visit);
        for (name, preset) in &self.presets {
            chain(preset, &format!("preset {name:?}"), visit);
        }
        for group in &self.groups {
            match group {
                Group::Poly(root) => object_scripts(root, visit),
                Group::Patterns(patterns) => {
                    chain(&patterns.chain, "a pattern group", visit);
                    for row in &patterns.rows {
                        object_scripts(&row.object, visit);
                    }
                }
                Group::Tracks { layers, .. } => {
                    layers.iter().for_each(|layer| layer_scripts(layer, visit))
                }
            }
        }
        for (_, object) in &self.library {
            object_scripts(object, visit);
        }
    }
}

fn chain(chain: &Chain, owner: &str, visit: &mut Visit<'_>) {
    for processor in &chain.0 {
        if let Processor::Python(code) = processor {
            visit(StoredScript {
                language: "python",
                place: "processor",
                name: format!("a note processor on {owner}"),
                code,
            });
        }
    }
}

fn layer_scripts(layer: &SoundLayer, visit: &mut Visit<'_>) {
    chain(&layer.chain, &format!("layer {:?}", layer.name), visit);
    layer
        .objects
        .iter()
        .for_each(|object| object_scripts(object, visit));
    if let Some(instrument) = &layer.instrument {
        let owner = format!("the instrument of Track {:?}", layer.name);
        instrument_script(instrument, "trackInstrument", owner, visit);
    }
}

pub(in crate::project) fn instrument_script(
    instrument: &GenericInstrument,
    place: &'static str,
    name: String,
    visit: &mut Visit<'_>,
) {
    if instrument.scripted() {
        visit(StoredScript {
            language: instrument.script_runtime(),
            place,
            name,
            code: &instrument.text,
        });
    }
}

pub(in crate::project) fn object_scripts(object: &Object, visit: &mut Visit<'_>) {
    let owner = format!("object {:?}", object.basic.name);
    chain(&object.basic.chain, &owner, visit);
    match &object.content {
        Content::Script {
            field,
            code,
            on_load,
            ..
        } => visit(StoredScript {
            language: render::script_language(field),
            place: if *on_load { "onLoad" } else { "object" },
            name: if *on_load {
                format!("the On Load script of {owner}")
            } else {
                owner
            },
            code,
        }),
        Content::External { command, text, .. }
            if !command.trim().is_empty() || !text.trim().is_empty() =>
        {
            for (place, code) in [
                ("external", text.as_str()),
                ("commandLine", command.as_str()),
            ] {
                visit(StoredScript {
                    language: "external",
                    place,
                    name: owner.clone(),
                    code,
                });
            }
        }
        // Code is kept while the Machine plays its note text instead.
        Content::Machine(machine) => {
            if let Some((language, code, command)) = machine.stored_script() {
                for (place, code) in [("machine", code.as_str()), ("commandLine", command)] {
                    visit(StoredScript {
                        language,
                        place,
                        name: owner.clone(),
                        code,
                    });
                }
            }
        }
        Content::Poly(poly) => poly
            .layers
            .iter()
            .for_each(|layer| layer_scripts(layer, visit)),
        Content::Frozen {
            original: Some(original),
            ..
        } => object_scripts(original, visit),
        _ => {}
    }
}
