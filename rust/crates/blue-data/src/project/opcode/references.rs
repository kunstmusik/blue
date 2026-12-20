//! Guard destructive declarations without executing project code. A token use
//! cannot assign an overload safely, so protect every same-name definition.
use super::{Opcode, OpcodeList, names::active_code, signatures::modern_inputs};
use crate::project::{
    BlueData, EditError,
    instrument::{Assignment, GenericInstrument},
    mixer::Entry,
};

pub(super) fn guard(
    project: &BlueData,
    selected: usize,
    replacement: Option<&Opcode>,
    renamed_to: Option<&str>,
) -> Result<(), EditError> {
    let old = project.opcodes.0[selected].name.trim();
    let mut scan = References::new(old, renamed_to);
    scan.code(&project.global_orc);
    for (slot, opcode) in project.opcodes.0.iter().enumerate() {
        if slot != selected {
            scan.definition(opcode);
        }
    }
    if let Some(opcode) = replacement {
        // A newly authored recursive call may address the new name. A retained
        // call to the old name still blocks a rename away from it.
        let destination = scan.renamed_to.take();
        scan.definition(opcode);
        scan.renamed_to = destination;
    }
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
                scan.code(&effect.code);
                let expanded =
                    effect
                        .interface
                        .expand_controls(&effect.code, &effect.parameters, 0);
                scan.code(&expanded);
                scan.list(&effect.opcodes);
            }
        }
    }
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
        let expand = |code: &str| {
            let compiled = instrument.expand_controls(code, 0);
            match assignment {
                Some(owner) => owner.expand_target(&compiled),
                None => compiled,
            }
        };
        self.unresolved |= instrument.scripted() && !instrument.text.trim().is_empty();
        self.code(&instrument.text);
        self.code(&expand(&instrument.text));
        self.code(&instrument.global_orc);
        self.code(&expand(&instrument.global_orc));
        self.code(&instrument.always_on);
        self.code(&expand(&instrument.always_on));
        self.list(&instrument.opcodes);
    }

    fn list(&mut self, list: &OpcodeList) {
        for definition in &list.0 {
            self.definition(definition);
        }
    }

    fn definition(&mut self, opcode: &Opcode) {
        self.code(&opcode.code);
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
            .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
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
