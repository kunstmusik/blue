//! Native counterpart to the WASM resource driver.
use blue_data::project::{ResourceSource, read_resource_xml};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    xml: String,
    source: ResourceSource,
}

fn main() -> Result<(), serde_json::Error> {
    let cases: Vec<Case> = serde_json::from_reader(std::io::stdin().lock())?;
    let results: Vec<_> = cases
        .into_iter()
        .map(|case| {
            let loaded = read_resource_xml(&case.xml, &case.source);
            if let Some(value) = &loaded.value {
                let copy = value.clone();
                let canonical = copy.save_xml();
                assert_eq!(canonical, value.save_xml());
                let reload = read_resource_xml(&canonical, &case.source);
                assert!(reload.report.diagnostics.is_empty(), "{:?}", reload.report);
                let saved = reload.value.unwrap();
                assert_eq!(canonical, saved.save_xml());
                assert_eq!(copy.opcode_csd(), saved.opcode_csd());
            }
            loaded.snapshot()
        })
        .collect();
    serde_json::to_writer(std::io::stdout().lock(), &results)
}
