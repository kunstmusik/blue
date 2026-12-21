//! Opt-in portable model timing. No hosts or script execution.
use blue_data::project::ProjectDocument;
use serde::Deserialize;
use serde_json::json;
use std::{hint::black_box, io, time::Instant};

#[derive(Deserialize)]
struct Input {
    xml: String,
    warmups: usize,
    rounds: usize,
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input: Input = serde_json::from_reader(io::stdin().lock())?;
    assert!(input.rounds > 0);
    let mut samples = Vec::new();
    let mut output = None;
    for i in 0..input.warmups + input.rounds {
        let now = Instant::now();
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(black_box(&input.xml), "example", "probe").ok);
        let load = now.elapsed().as_secs_f64() * 1000.0;
        let project = doc.project().unwrap();
        let now = Instant::now();
        let saved = black_box(project.save_xml());
        let save = now.elapsed().as_secs_f64() * 1000.0;
        let now = Instant::now();
        let csd = black_box(project.to_csd()?);
        let generate = now.elapsed().as_secs_f64() * 1000.0;
        if i >= input.warmups {
            samples.push(json!({"loadMs":load,"saveMs":save,"csdMs":generate}));
        }
        if let Some((ref old_save, ref old_csd)) = output {
            assert_eq!(&saved, old_save);
            assert_eq!(&csd, old_csd);
        }
        output = Some((saved, csd));
    }
    let (saved, csd) = output.unwrap();
    serde_json::to_writer(
        io::stdout().lock(),
        &json!({"samples":samples,"saved":saved,"csd":csd}),
    )?;
    Ok(())
}
