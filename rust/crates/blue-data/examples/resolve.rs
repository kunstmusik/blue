//! Test host for the shared vectors. No JavaScript binding code is linked.
use blue_data::time::{TimeContext, TimeInput, TimeSettings};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    settings: TimeSettings,
    input: Option<TimeInput>,
    #[serde(rename = "atBeat")]
    at_beat: Option<f64>,
    rate: Option<String>,
}

fn resolve(case: serde_json::Value) -> Result<serde_json::Value, String> {
    let case: Case = serde_json::from_value(case).map_err(|e| e.to_string())?;
    let context = TimeContext::new(case.settings)?;
    match (case.input, case.at_beat) {
        (Some(input), None) => serde_json::to_value(context.resolve(input, case.rate.as_deref())?),
        (None, Some(beats)) => serde_json::to_value(context.musical_position(beats)?),
        _ => return Err("expected exactly one operation".into()),
    }
    .map_err(|error| error.to_string())
}

fn main() -> Result<(), serde_json::Error> {
    let cases: Vec<serde_json::Value> = serde_json::from_reader(std::io::stdin().lock())?;
    let results: Vec<_> = cases.into_iter().map(resolve).collect();
    serde_json::to_writer(std::io::stdout().lock(), &results)
}
