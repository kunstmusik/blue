//! Atomic roll settings and their exact private inverse.
use super::{Action, ChangeKind, EditError, Piano, PianoRollAction, PianoRollEdit};
use crate::project::xml::valid_text;
use std::mem;

#[derive(Retained, Clone, Debug)]
pub(super) struct Properties {
    instrument_id: String,
    template: String,
    base_frequency: f64,
    pch_generation_method: i64,
    transposition: i64,
}

impl Properties {
    fn swap(&mut self, piano: &mut Piano) {
        mem::swap(&mut self.instrument_id, &mut piano.instrument);
        mem::swap(&mut self.template, &mut piano.template);
        mem::swap(&mut self.base_frequency, &mut piano.scale.base);
        mem::swap(&mut self.pch_generation_method, &mut piano.method);
        mem::swap(&mut self.transposition, &mut piano.transpose);
    }
}

pub(super) fn swap(
    piano: &mut Piano,
    action: &mut PianoRollAction,
) -> Result<Option<ChangeKind>, EditError> {
    match &mut action.0 {
        Action::Edit(PianoRollEdit::SetProperties {
            instrument_id,
            template,
            base_frequency,
            pch_generation_method,
            transposition,
        }) => {
            if !valid_text(instrument_id) || !valid_text(template) {
                return Err(EditError::InvalidProjectText);
            }
            if !base_frequency.is_finite() || *base_frequency <= 0. {
                return Err(EditError::InvalidPianoRollBaseFrequency);
            }
            if !(0..=2).contains(pch_generation_method) {
                return Err(EditError::InvalidPianoRollPitchMethod);
            }
            if i32::try_from(*transposition).is_err() {
                return Err(EditError::InvalidPianoRollTransposition);
            }
            if *instrument_id == piano.instrument
                && *template == piano.template
                && *base_frequency == piano.scale.base
                && *pch_generation_method == piano.method
                && *transposition == piano.transpose
            {
                return Ok(None);
            }

            // Save/reload interprets equality as the legacy spelling of an
            // inherited template. Keep explicit overrides distinct.
            if *template != piano.template
                && piano
                    .events
                    .iter()
                    .any(|note| note.template.as_ref() == Some(template))
            {
                return Err(EditError::PianoNoteTemplateCollision);
            }

            let mut inverse = Properties {
                instrument_id: mem::take(instrument_id),
                template: mem::take(template),
                base_frequency: *base_frequency,
                pch_generation_method: *pch_generation_method,
                transposition: *transposition,
            };
            inverse.swap(piano);
            action.0 = Action::RestoreProperties(inverse);
        }
        Action::RestoreProperties(inverse) => inverse.swap(piano),
        _ => unreachable!("piano roll property operation"),
    }
    Ok(Some(ChangeKind::PianoRoll))
}
