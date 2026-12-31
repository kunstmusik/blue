//! The opcode listing of the installed Csound, a larger report of the probe.
use super::{RuntimeQuery, RuntimeReport, diagnostic};
use crate::engine::EngineError;
use serde::Deserialize;
use std::{path::Path, process::Command};

pub const MAX_OPCODE_REPORT_BYTES: usize = 2 * 1024 * 1024;
const CAPABILITY: &str = "csound-opcodes-v1";

/// One form of an opcode. A name appears once per form.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Opcode {
    pub name: String,
    pub outputs: String,
    pub inputs: String,
    pub deprecated: bool,
}

/// Lists the opcodes of the selected Csound library.
///
/// The ordinary probe runs first, because an engine without the capability
/// rejects the listing option. `run` starts one command and returns its
/// standard output. It owns the time limit and cancellation, and must end the
/// process when the output passes the given byte limit. Standard error holds
/// Csound messages and does not mean failure.
pub fn list(
    engine: &Path,
    library: Option<&Path>,
    mut run: impl FnMut(Command, usize) -> Result<Vec<u8>, String>,
) -> Result<Vec<Opcode>, String> {
    let text = |error: EngineError| error.to_string();
    let command = || {
        RuntimeQuery::Check
            .command(engine, library, None)
            .map_err(text)
    };
    let probe = run(command()?, super::MAX_REPORT_BYTES)?;
    let report = RuntimeQuery::Check.decode(&probe).map_err(text)?;
    if !report.ready {
        return Err(report.message());
    }
    report.require(CAPABILITY).map_err(text)?;
    let mut command = command()?;
    command.arg("--opcodes");
    decode(&run(command, MAX_OPCODE_REPORT_BYTES)?)
}

fn decode(bytes: &[u8]) -> Result<Vec<Opcode>, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Listing {
        #[serde(flatten)]
        report: RuntimeReport,
        opcodes: Option<Vec<Opcode>>,
        opcodes_error: Option<String>,
    }
    let invalid = |reason| EngineError::Protocol(reason).to_string();
    if bytes.len() > MAX_OPCODE_REPORT_BYTES {
        return Err(invalid("Csound opcode list exceeds the size limit"));
    }
    let listing: Listing =
        serde_json::from_slice(bytes).map_err(|_| invalid("invalid Csound opcode list"))?;
    listing
        .report
        .check_versions()
        .map_err(|error| error.to_string())?;
    if let Some(error) = listing.opcodes_error {
        return Err(diagnostic(&error));
    }
    let plain = |text: &str| !text.chars().any(char::is_control);
    listing
        .opcodes
        .filter(|opcodes| {
            !opcodes.is_empty()
                && opcodes.iter().all(|o| {
                    !o.name.is_empty() && [&o.name, &o.outputs, &o.inputs].iter().all(|t| plain(t))
                })
        })
        .ok_or_else(|| invalid("invalid Csound opcode list"))
}

#[cfg(test)]
mod tests;
