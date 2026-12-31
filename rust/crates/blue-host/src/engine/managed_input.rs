//! Desktop-facing managed input. The caller owns source lifetimes and maps
//! physical presses to the opaque voice tokens returned by a single session.
//! Explicit code evaluation uses the same owned Project Audio connection.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
pub(super) mod wire;

use super::{Command, DeliveryError, EngineError, EngineSession, MAX_REQUEST};
use std::sync::mpsc::sync_channel;

#[derive(Clone, Debug, PartialEq)]
pub enum ManagedInputField {
    Number(f64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ManagedInputNote {
    pub instrument: ManagedInputField,
    pub onset_seconds: f64,
    pub duration_seconds: f64,
    pub pfields: Vec<ManagedInputField>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManagedInputDisposition {
    Cancelled,
    Started,
    Released,
    Finished,
    RuntimeFailure,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedInputReceipt {
    pub owner: u64,
    pub token: u64,
    pub disposition: ManagedInputDisposition,
    pub frame: Option<u64>,
    pub diagnostic: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationLanguage {
    Orchestra,
    Score,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationDisposition {
    /// Csound accepted the orchestra code into the current instance.
    Evaluated,
    /// Score text was queued. Csound can report a later performance error.
    Submitted,
}

const EVALUATION_HEADER_BYTES: usize = 1 + 3 * 8 + 1 + 4;
const MAX_EVALUATION_BYTES: usize = MAX_REQUEST - EVALUATION_HEADER_BYTES;

pub(super) enum Action {
    Supported,
    Evaluate(EvaluationLanguage, String, Box<dyn Fn() -> bool + Send>),
    Submit(u64, Vec<ManagedInputNote>),
    Release(u64, Option<u64>),
    Panic,
    Read,
}

pub(super) enum ResultValue {
    Supported(bool),
    Evaluation(EvaluationDisposition),
    Submitted(Vec<u64>),
    Cancelled,
    Receipts(Vec<ManagedInputReceipt>),
}

impl EngineSession {
    /// Evaluate explicitly supplied source on this session’s installed
    /// Project Audio owner. The engine request is sent at most once.
    pub fn evaluate_project_code(
        &mut self,
        language: EvaluationLanguage,
        text: &str,
    ) -> Result<EvaluationDisposition, DeliveryError> {
        self.evaluate_project_code_if(language, text, || true)
    }

    /// The guard runs on the engine worker, including immediately before
    /// each transport send attempt. Withdrawal before admission is fenced.
    pub fn evaluate_project_code_if(
        &mut self,
        language: EvaluationLanguage,
        text: &str,
        guard: impl Fn() -> bool + Send + 'static,
    ) -> Result<EvaluationDisposition, DeliveryError> {
        validate_evaluation(text)?;
        match self.managed_input(Action::Evaluate(language, text.to_owned(), Box::new(guard)))? {
            ResultValue::Evaluation(disposition) => Ok(disposition),
            _ => Err(unexpected()),
        }
    }

    /// Check the negotiated capability on this particular installed owner.
    pub fn supports_managed_input(&mut self) -> Result<bool, DeliveryError> {
        match self.managed_input(Action::Supported)? {
            ResultValue::Supported(supported) => Ok(supported),
            _ => Err(unexpected()),
        }
    }

    /// Atomically admit one batch. Tokens identify exact voices in input order.
    /// Admission alone does not prove performance. Read receipts to check it.
    pub fn submit_managed_input(
        &mut self,
        owner: u64,
        notes: Vec<ManagedInputNote>,
    ) -> Result<Vec<u64>, DeliveryError> {
        match self.managed_input(Action::Submit(owner, notes))? {
            ResultValue::Submitted(tokens) => Ok(tokens),
            _ => Err(unexpected()),
        }
    }

    /// Release an exact voice, or all voices belonging to a source owner.
    /// Calling release again for an already retired voice is harmless.
    pub fn release_managed_input(
        &mut self,
        owner: u64,
        token: Option<u64>,
    ) -> Result<(), DeliveryError> {
        self.cancel_managed_input(Action::Release(owner, token))
    }

    /// Release all managed input and cancel its pending onsets on this owner.
    pub fn panic_managed_input(&mut self) -> Result<(), DeliveryError> {
        self.cancel_managed_input(Action::Panic)
    }

    /// Drain performed receipts, including the terminal receipt of each voice.
    /// Poll while input is active so terminal records release native capacity.
    pub fn managed_input_receipts(&mut self) -> Result<Vec<ManagedInputReceipt>, DeliveryError> {
        match self.managed_input(Action::Read)? {
            ResultValue::Receipts(receipts) => Ok(receipts),
            _ => Err(unexpected()),
        }
    }

    fn cancel_managed_input(&mut self, action: Action) -> Result<(), DeliveryError> {
        match self.managed_input(action)? {
            ResultValue::Cancelled => Ok(()),
            _ => Err(unexpected()),
        }
    }

    fn managed_input(&mut self, action: Action) -> Result<ResultValue, DeliveryError> {
        let (send, receive) = sync_channel(1);
        if self
            .commands
            .send(Command::ManagedInput(action, send))
            .is_err()
        {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        let result = self.receive(receive).map_err(DeliveryError::Unresolved)?;
        if matches!(result, Err(DeliveryError::Unresolved(_))) {
            let _ = self.join();
        }
        result
    }
}

fn validate_evaluation(text: &str) -> Result<(), DeliveryError> {
    if text.len() > MAX_EVALUATION_BYTES {
        return Err(DeliveryError::InvalidInput(
            "Evaluation exceeds the engine's 4 MiB request budget.".into(),
        ));
    }
    if text.contains('\0') || text.trim().is_empty() {
        return Err(DeliveryError::InvalidInput(
            "Evaluation requires nonblank source without NUL characters.".into(),
        ));
    }
    Ok(())
}

fn unexpected() -> DeliveryError {
    DeliveryError::Unresolved(EngineError::Worker)
}
