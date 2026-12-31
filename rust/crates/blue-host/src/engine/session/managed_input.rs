//! The private engine worker serializes native admissions and releases. Only
//! native performed receipts retire voice records. Ambiguous delivery retires
//! the owned child, including any voice whose release could not be confirmed.
use super::{EngineError, Peer, Request, scheduled::wire_revision};
use crate::engine::{
    DeliveryError, EvaluationLanguage, ManagedInputDisposition, ManagedInputNote,
    ManagedInputReceipt,
    managed_input::{
        Action, ResultValue,
        wire::{self, Disposition, Identity, Receipt},
    },
    shared::wire::Owner,
};
use std::{collections::HashMap, time::Instant};

pub(super) struct Session {
    owner: Owner,
    rate: f64,
    startup_revision: u32,
    qualified: bool,
    mutation: u64,
    read: u64,
    evaluation: u64,
    next_token: u64,
    epoch: u64,
    voices: HashMap<u64, Voice>,
}

// Scheduled edits carry document revisions. Clip refreshes advance a
// separate wire counter which is already encoded for the engine.
fn input_revision(startup: u32, scheduled: Option<u32>, clips: Option<u64>) -> u64 {
    scheduled
        .map(wire_revision)
        .or(clips)
        .unwrap_or_else(|| wire_revision(startup))
}

struct Voice {
    source: u64,
    request: u64,
    performed: Option<(ManagedInputDisposition, u64)>,
}

impl Session {
    fn identity(&self, request: u64) -> Identity {
        Identity {
            owner: self.owner,
            request,
        }
    }

    fn mutation(&mut self) -> Result<Identity, DeliveryError> {
        self.mutation = next(self.mutation)?;
        Ok(self.identity(self.mutation))
    }

    fn read(&mut self) -> Result<Identity, DeliveryError> {
        self.read = next(self.read)?;
        Ok(self.identity(self.read))
    }

    fn observe(&mut self, receipt: Receipt) -> Result<ManagedInputReceipt, DeliveryError> {
        use ManagedInputDisposition as Observed;
        let proof =
            || DeliveryError::Unresolved(EngineError::Protocol("unproven managed input receipt"));
        let token = receipt.token.ok_or_else(proof)?;
        let frame = receipt.frame.ok_or_else(proof)?;
        let voice = self.voices.get_mut(&token).ok_or_else(proof)?;
        if voice.request != receipt.identity.request
            || voice.performed.is_some_and(|(_, old)| frame < old)
        {
            return Err(proof());
        }
        let (disposition, terminal) = match receipt.disposition {
            Disposition::Started if voice.performed.is_none() => (Observed::Started, false),
            Disposition::Released
                if voice
                    .performed
                    .is_some_and(|(state, _)| state == Observed::Started) =>
            {
                (Observed::Released, false)
            }
            Disposition::Cancelled => (Observed::Cancelled, true),
            Disposition::Finished => (Observed::Finished, true),
            Disposition::RuntimeFailure => (Observed::RuntimeFailure, true),
            _ => return Err(proof()),
        };
        let owner = voice.source;
        if terminal {
            self.voices.remove(&token);
        } else {
            voice.performed = Some((disposition, frame));
        }
        Ok(ManagedInputReceipt {
            owner,
            token,
            disposition,
            frame: Some(frame),
            diagnostic: receipt.diagnostic,
        })
    }
}

fn next(value: u64) -> Result<u64, DeliveryError> {
    value
        .checked_add(1)
        .ok_or(DeliveryError::Unresolved(EngineError::Protocol(
            "managed input identity exhausted",
        )))
}

impl Peer<'_> {
    pub(super) fn install_managed_input(&mut self, owner: Owner, rate: f64, revision: u32) {
        if self.input_capable {
            self.managed_input = Some(Session {
                owner,
                rate,
                startup_revision: revision,
                qualified: false,
                mutation: 0,
                read: 0,
                evaluation: 0,
                next_token: 0,
                epoch: 1,
                voices: HashMap::new(),
            });
        }
    }

    pub(super) fn command_managed_input(
        &mut self,
        action: Action,
        deadline: Instant,
    ) -> Result<ResultValue, DeliveryError> {
        if let Action::Evaluate(_, _, guard) = &action {
            if !guard() {
                return Err(DeliveryError::Fenced);
            }
            if !self.evaluation_capable {
                return Err(DeliveryError::Unsupported);
            }
        }
        let Some(mut input) = self.managed_input.take() else {
            return if matches!(action, Action::Supported) {
                Ok(ResultValue::Supported(false))
            } else {
                Err(DeliveryError::Unsupported)
            };
        };
        let result = match self.qualify_input(&mut input, deadline) {
            Ok(true) => self.qualified_input(&mut input, action, deadline),
            Ok(false) if matches!(action, Action::Supported) => Ok(ResultValue::Supported(false)),
            Ok(false) => Err(DeliveryError::Unsupported),
            Err(error) => Err(error),
        };
        self.managed_input = Some(input);
        result
    }

    fn qualify_input(
        &mut self,
        input: &mut Session,
        deadline: Instant,
    ) -> Result<bool, DeliveryError> {
        if input.qualified {
            return Ok(true);
        }
        let identity = input.read()?;
        let reply = self
            .send(Request::InputRead, &wire::fence(identity), deadline)
            .map_err(DeliveryError::Unresolved)?;
        let proof = wire::receipts(reply, identity).map_err(DeliveryError::Unresolved)?;
        match proof.as_slice() {
            [] => {
                input.qualified = true;
                Ok(true)
            }
            [receipt]
                if receipt.identity == identity
                    && receipt.disposition == Disposition::Rejected
                    && receipt.token.is_none()
                    && receipt.frame.is_none() =>
            {
                Ok(false)
            }
            _ => Err(DeliveryError::Unresolved(EngineError::Protocol(
                "unproven managed input readiness",
            ))),
        }
    }

    fn qualified_input(
        &mut self,
        input: &mut Session,
        action: Action,
        deadline: Instant,
    ) -> Result<ResultValue, DeliveryError> {
        match action {
            Action::Supported => Ok(ResultValue::Supported(true)),
            Action::Evaluate(language, text, guard) => {
                self.evaluate_input(input, language, &text, guard.as_ref(), deadline)
            }
            Action::Submit(owner, notes) => self.submit_input(input, owner, &notes, deadline),
            Action::Release(owner, token) => {
                if owner == 0 || token == Some(0) {
                    return Err(DeliveryError::InvalidInput(
                        "Invalid managed input source or token.".into(),
                    ));
                }
                let owns = match token {
                    Some(token) => match input.voices.get(&token) {
                        Some(voice) if voice.source != owner => {
                            return Err(DeliveryError::InvalidInput(
                                "Managed input voice belongs to another source.".into(),
                            ));
                        }
                        voice => voice.is_some(),
                    },
                    None => input.voices.values().any(|voice| voice.source == owner),
                };
                if owns {
                    let identity = input.mutation()?;
                    self.cancel_input(
                        Request::InputRelease,
                        &wire::release(identity, owner, token),
                        identity,
                        token,
                        deadline,
                    )?;
                }
                Ok(ResultValue::Cancelled)
            }
            Action::Panic => {
                let identity = input.mutation()?;
                self.cancel_input(
                    Request::InputPanic,
                    &wire::fence(identity),
                    identity,
                    None,
                    deadline,
                )?;
                input.epoch = next(input.epoch)?;
                Ok(ResultValue::Cancelled)
            }
            Action::Read => {
                if input.voices.is_empty() {
                    return Ok(ResultValue::Receipts(vec![]));
                }
                let identity = input.read()?;
                let reply = self
                    .send(Request::InputRead, &wire::fence(identity), deadline)
                    .map_err(DeliveryError::Unresolved)?;
                let receipts =
                    wire::receipts(reply, identity).map_err(DeliveryError::Unresolved)?;
                let events = receipts
                    .into_iter()
                    .map(|receipt| input.observe(receipt))
                    .collect::<Result<_, _>>()?;
                Ok(ResultValue::Receipts(events))
            }
        }
    }

    fn evaluate_input(
        &mut self,
        input: &mut Session,
        language: EvaluationLanguage,
        text: &str,
        guard: &dyn Fn() -> bool,
        deadline: Instant,
    ) -> Result<ResultValue, DeliveryError> {
        // Evaluation and managed notes use independent request sequences on
        // the same installed owner. A timed-out command must never be retried.
        let request = input
            .evaluation
            .checked_add(1)
            .ok_or(DeliveryError::Unresolved(EngineError::Protocol(
                "evaluation identity exhausted",
            )))?;
        let identity = input.identity(request);
        let bytes = wire::evaluate(identity, language, text);
        let deadline = deadline.min(Instant::now() + self.deadline);
        let reply = match self.request_while(
            Request::ProjectEvaluate,
            &bytes,
            deadline,
            false,
            guard,
            super::TICK,
        ) {
            Ok(Some(reply)) => reply,
            Ok(None) => return Err(DeliveryError::Fenced),
            Err(EngineError::Rejected { message, .. }) => {
                input.evaluation = request;
                return Err(DeliveryError::Rejected(message));
            }
            Err(error) => return Err(DeliveryError::Unresolved(error)),
        };
        input.evaluation = request;
        wire::evaluation_reply(reply, identity, language).map(ResultValue::Evaluation)
    }

    fn submit_input(
        &mut self,
        input: &mut Session,
        owner: u64,
        notes: &[ManagedInputNote],
        deadline: Instant,
    ) -> Result<ResultValue, DeliveryError> {
        if owner == 0 || notes.is_empty() || notes.len() > wire::MAX_VOICES {
            return Err(DeliveryError::InvalidInput(
                "Invalid managed input source or batch size.".into(),
            ));
        }
        if input.voices.len() + notes.len() > wire::MAX_VOICES {
            return Err(DeliveryError::Rejected(
                "Managed input voice capacity is exhausted.".into(),
            ));
        }
        let start = next(input.next_token)?;
        let end = start
            .checked_add(notes.len() as u64 - 1)
            .ok_or(DeliveryError::Unresolved(EngineError::Protocol(
                "managed input token exhausted",
            )))?;
        let tokens: Vec<_> = (start..=end).collect();
        let identity = input.mutation()?;
        let revision = input_revision(
            input.startup_revision,
            self.scheduled
                .as_ref()
                .map(|session| session.score.revision),
            self.clips.as_ref().map(|session| session.wire_revision),
        );
        let bytes = wire::batch(
            identity,
            owner,
            input.epoch,
            revision,
            input.rate,
            &tokens,
            notes,
        )
        .map_err(DeliveryError::InvalidInput)?;
        let reply = match self.send(Request::InputBatch, &bytes, deadline) {
            Ok(reply) => reply,
            Err(EngineError::Rejected { message, .. }) => {
                return Err(DeliveryError::Rejected(message));
            }
            Err(error) => return Err(DeliveryError::Unresolved(error)),
        };
        let receipt = wire::reply(reply, identity).map_err(DeliveryError::Unresolved)?;
        if receipt.frame.is_some() || receipt.token.is_some() {
            return Err(DeliveryError::Unresolved(EngineError::Protocol(
                "invalid managed input admission",
            )));
        }
        match receipt.disposition {
            Disposition::Admitted if receipt.diagnostic.is_empty() => {
                input.next_token = end;
                input.voices.extend(tokens.iter().map(|&token| {
                    (
                        token,
                        Voice {
                            source: owner,
                            request: identity.request,
                            performed: None,
                        },
                    )
                }));
                Ok(ResultValue::Submitted(tokens))
            }
            Disposition::Rejected => Err(DeliveryError::Rejected(receipt.diagnostic)),
            _ => Err(DeliveryError::Unresolved(EngineError::Protocol(
                "unproven managed input admission",
            ))),
        }
    }

    fn cancel_input(
        &mut self,
        request: Request,
        payload: &[u8],
        identity: Identity,
        token: Option<u64>,
        deadline: Instant,
    ) -> Result<(), DeliveryError> {
        let reply = self
            .send(request, payload, deadline)
            .map_err(DeliveryError::Unresolved)?;
        let receipt = wire::reply(reply, identity).map_err(DeliveryError::Unresolved)?;
        if receipt.disposition == Disposition::Rejected {
            return Err(DeliveryError::Unresolved(EngineError::Rejected {
                command: request.name(),
                message: receipt.diagnostic,
            }));
        }
        if receipt.disposition != Disposition::Admitted
            || receipt.frame.is_some()
            || receipt.token != token
            || !receipt.diagnostic.is_empty()
        {
            return Err(DeliveryError::Unresolved(EngineError::Protocol(
                "unproven managed input cancellation",
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_notes_follow_the_applied_clip_wire_revision_without_encoding_it_twice() {
        assert_eq!(input_revision(3, None, None), 4);
        assert_eq!(input_revision(3, Some(6), None), 7);
        assert_eq!(input_revision(3, None, Some(11)), 11);
        assert_eq!(input_revision(3, Some(6), Some(11)), 7);
    }
}
