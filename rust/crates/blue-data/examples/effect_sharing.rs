//! Opt-in measurement of the active mixer effect and its private history.
use blue_data::project::{MixerEdit, ProjectDocument, ProjectOperation, UndoRecord};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    fmt::Write as _,
    fs,
    hint::black_box,
    path::Path,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

const PREFIX: &str = "effect-sharing";
const EDITS: usize = 1_000;
const PROJECTS: [&str; 3] = ["study", "nested", "patterns"];
static COUNTING: AtomicBool = AtomicBool::new(false);
static LIVE: AtomicUsize = AtomicUsize::new(0);

struct CountingAllocator;

// SAFETY: Allocation and deallocation forward the caller's original pointer
// and layout to System. The independent counter does not affect ownership.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: The caller supplies a valid layout.
        let ptr = unsafe { System.alloc(layout) };
        if COUNTING.load(Relaxed) && !ptr.is_null() {
            LIVE.fetch_add(layout.size(), Relaxed);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: The caller supplies a valid layout for the system allocator.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if COUNTING.load(Relaxed) && !ptr.is_null() {
            LIVE.fetch_add(layout.size(), Relaxed);
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: This pointer came from System. The caller guarantees the
        // original layout, nonzero new size and unchanged alignment.
        let next = unsafe { System.realloc(ptr, layout, size) };
        if COUNTING.load(Relaxed) && !next.is_null() {
            LIVE.fetch_add(size.wrapping_sub(layout.size()), Relaxed);
        }
        next
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if COUNTING.load(Relaxed) {
            LIVE.fetch_sub(layout.size(), Relaxed);
        }
        // SAFETY: The caller supplies a live System allocation and its layout.
        unsafe { System.dealloc(ptr, layout) };
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[derive(Serialize, Deserialize)]
struct Workload {
    cases: Vec<Case>,
    history: [Value; 2],
}

#[derive(Serialize, Deserialize)]
struct Case {
    name: String,
    op: Value,
    expected: Option<bool>,
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode, study, real, out] if mode == "prepare" => {
            prepare(Path::new(study), Path::new(real), Path::new(out))
        }
        [mode, inputs, warmups, samples] if mode == "run" => {
            let warmups = warmups.parse().unwrap();
            let samples = samples.parse().unwrap();
            assert!(samples > 0);
            run(Path::new(inputs), warmups, samples);
        }
        _ => panic!(
            "usage: effect_sharing prepare STUDY.blue PATTERNS.blue OUTPUT_DIR | run INPUT_DIR WARMUPS SAMPLES"
        ),
    }
}

fn prepare(study: &Path, real: &Path, out: &Path) {
    let study = fs::read_to_string(study).unwrap();
    fs::create_dir_all(out).unwrap();
    for (name, xml) in [
        ("study", study.clone()),
        ("nested", nested(&study)),
        ("patterns", fs::read_to_string(real).unwrap()),
    ] {
        let loaded = load(&xml);
        let source = loaded.effect_snapshot(&target(&loaded)).unwrap();
        let definition = json!({
            "type": "definition", "name": source.name, "inputs": 2, "outputs": 2,
            "modern": false,
            "code": if name=="patterns" {format!("; Measured definition\n{}",source.code)} else {"; Measured definition\naout1 = ain1 * <gain>\naout2 = ain2 * <gain>".into()},
            "comments": "Measured definition replacement.",
        });
        let mut bad = definition.clone();
        bad["outputs"] = json!(257);

        let effect = |edits: Vec<Value>| json!({"type": "editEffect", "edits": edits});
        let knob = |value| {
            json!({"type": "widget", "edit": {
                "type": "setValue", "widget": if name=="patterns" {"bsb-1"} else {"pre-knob"}, "value": value,
            }})
        };
        let bypass = |enabled| json!({"type": "setEntryEnabled", "enabled": enabled});
        let sequence = || vec![knob(0.5), knob(0.625), knob(0.875), knob(0.75)];
        let mut batch = sequence();
        batch.push(definition.clone());
        let mut rejected = sequence();
        rejected.push(bad);
        let history = [effect(vec![knob(0.75)]), effect(vec![knob(0.25)])];
        let cases = [
            ("control", effect(vec![knob(0.75)]), Some(true)),
            ("definition", effect(vec![definition]), Some(true)),
            ("batch", effect(batch), Some(true)),
            ("late_rejection", effect(rejected), None),
            ("bypass", bypass(false), Some(true)),
            ("bypass_noop", bypass(true), Some(false)),
        ]
        .into_iter()
        .map(|(name, op, expected)| Case {
            name: name.into(),
            op,
            expected,
        })
        .collect();
        fs::write(out.join(format!("{name}.blue")), xml).unwrap();
        fs::write(
            out.join(format!("{name}.json")),
            serde_json::to_vec_pretty(&Workload { cases, history }).unwrap(),
        )
        .unwrap();
    }
}

fn nested(study: &str) -> String {
    let marker =
        r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" uniqueId="pre-label""#;
    assert_eq!(study.matches(marker).count(), 1);
    let mut widgets = String::new();
    for group in 0..8 {
        write!(widgets, r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="perf-group-{group}"><groupName>Group {group}</groupName>"#).unwrap();
    }
    for label in 0..128 {
        write!(widgets, r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" uniqueId="perf-label-{label}" version="2"><x>18</x><y>{}</y><label>Nested measurement label {label:04}</label></bsbObject>"#, 10 + label * 12).unwrap();
    }
    for _ in 0..8 {
        widgets.push_str("</bsbObject>");
    }
    widgets.push_str(marker);
    study.replacen(marker, &widgets, 1)
}

fn run(inputs: &Path, warmups: usize, samples: usize) {
    for name in PROJECTS {
        let xml = fs::read_to_string(inputs.join(format!("{name}.blue"))).unwrap();
        let workload: Workload =
            serde_json::from_slice(&fs::read(inputs.join(format!("{name}.json"))).unwrap())
                .unwrap();
        let doc = load(&xml);
        let effect = target(&doc);
        let original_xml = save(&doc);
        let original_csd = doc.to_csd().unwrap();
        println!(
            "{}",
            json!({
                "input": name, "xml_bytes": xml.len(), "canonical_xml_bytes": original_xml.len(),
                "csd_bytes": original_csd.len(), "warmups": warmups, "samples": samples,
            })
        );

        sample(name, "document_clone", warmups, samples, || {
            let (copy, ns) = timed(|| doc.clone());
            assert_eq!(copy.revision(), doc.revision());
            ns
        });
        sample(name, "effect_projection", warmups, samples, || {
            let (effect, ns) = timed(|| doc.effect_snapshot(&effect).unwrap());
            assert_eq!(
                effect.name,
                if name == "patterns" {
                    "ReverbSC"
                } else {
                    "Gain"
                }
            );
            ns
        });
        sample(name, "draft_clone_and_projection", warmups, samples, || {
            let ((copy, effect), ns) = timed(|| {
                let copy = doc.clone();
                let effect = copy.effect_snapshot(&effect).unwrap();
                (copy, effect)
            });
            assert_eq!(copy.revision(), doc.revision());
            assert_eq!(
                effect.name,
                if name == "patterns" {
                    "ReverbSC"
                } else {
                    "Gain"
                }
            );
            ns
        });
        sample(name, "generate_csd", warmups, samples, || {
            let (csd, ns) = timed(|| doc.to_csd().unwrap());
            assert_eq!(csd, original_csd);
            ns
        });
        for case in workload.cases {
            for retains_reader in [false, true] {
                let timing_name = if retains_reader {
                    format!("{}_retained_reader", case.name)
                } else {
                    case.name.clone()
                };
                sample(name, &timing_name, warmups, samples, || {
                    let mut current = load(&xml);
                    let reader = retains_reader.then(|| current.clone());
                    let operation = ProjectOperation::Mixer(
                        current.mixer_patch(decode(&case.op, &target(&current))),
                    );
                    let (result, ns) = timed(|| current.submit(operation));
                    match case.expected {
                        Some(changed) => {
                            assert_eq!(result.unwrap().is_some(), changed);
                            assert_eq!(current.revision(), u32::from(changed));
                        }
                        None => {
                            assert_eq!(
                                result.unwrap_err(),
                                blue_data::project::EditError::InvalidEffectPortCount
                            );
                            assert_eq!(current.revision(), 0);
                        }
                    }
                    if case.expected != Some(true) {
                        assert_eq!(save(&current), original_xml);
                    }
                    if let Some(reader) = reader {
                        assert_eq!(save(&reader), original_xml);
                        assert_eq!(reader.revision(), 0);
                    }
                    ns
                });
            }
        }
        drop((original_xml, original_csd, effect));
        history_timings(name, &xml, &workload.history, warmups, samples);
        drop(xml);
        history_memory(name, doc, &workload.history);
    }
}

fn history_timings(name: &str, xml: &str, ops: &[Value; 2], warmups: usize, samples: usize) {
    let mut undo_ns = Vec::new();
    let mut redo_ns = Vec::new();
    for index in 0..warmups + samples {
        let mut doc = load(xml);
        let target = target(&doc);
        let ops = ops.each_ref().map(|op| decode(op, &target));
        let saved_state = doc.history_state();
        let mut undo = build_history(&mut doc, &ops);
        let mut redo = Vec::with_capacity(EDITS);
        let ((), undo_total) = timed(|| {
            while let Some(record) = undo.pop() {
                redo.push(doc.replay(&record).unwrap().inverse);
            }
        });
        assert_eq!(doc.history_state(), saved_state);
        assert_eq!(doc.revision(), 2 * EDITS as u32);
        let ((), redo_total) = timed(|| {
            while let Some(record) = redo.pop() {
                undo.push(doc.replay(&record).unwrap().inverse);
            }
        });
        assert_eq!(undo.len(), EDITS);
        assert_eq!(doc.revision(), 3 * EDITS as u32);
        if index >= warmups {
            undo_ns.push(undo_total);
            redo_ns.push(redo_total);
        }
    }
    for (operation, values) in [("undo", undo_ns), ("redo", redo_ns)] {
        println!(
            "{}",
            json!({"input": name, "operation": operation, "edits_per_sample": EDITS, "ns": values})
        );
    }
}

fn history_memory(name: &str, mut doc: ProjectDocument, ops: &[Value; 2]) {
    let target = target(&doc);
    let ops = ops.each_ref().map(|op| decode(op, &target));
    LIVE.store(0, Relaxed);
    COUNTING.store(true, Relaxed);
    let undo = build_history(&mut doc, &ops);
    let retained = LIVE.load(Relaxed) as isize;
    let depth = undo.len();
    drop(undo);
    let after_drop = LIVE.load(Relaxed) as isize;
    COUNTING.store(false, Relaxed);
    assert_eq!(depth, EDITS);
    println!(
        "{}",
        json!({
            "input": name, "operation": "retained_history_live_allocations",
            "depth": depth, "retained_bytes_above_baseline": retained,
            "bytes_above_baseline_after_drop": after_drop,
        })
    );
}

fn build_history(doc: &mut ProjectDocument, ops: &[MixerEdit; 2]) -> Vec<UndoRecord> {
    let mut history = Vec::with_capacity(EDITS);
    for index in 0..EDITS {
        let operation = ProjectOperation::Mixer(doc.mixer_patch(ops[index % 2].clone()));
        history.push(doc.submit(operation).unwrap().unwrap().inverse);
    }
    history
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, PREFIX, PREFIX);
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn target(doc: &ProjectDocument) -> String {
    let mixer = doc.mixer_snapshot();
    // The real project contains one ReverbSC. Both Gain studies use Master Pre.
    mixer
        .channels
        .iter()
        .flat_map(|channel| channel.pre.iter().chain(&channel.post))
        .find(|entry| entry.name == "ReverbSC")
        .unwrap_or_else(|| &mixer.channels.last().unwrap().pre[0])
        .id
        .clone()
}

fn decode(op: &Value, target: &str) -> MixerEdit {
    let mut op = op.clone();
    op["target"] = json!(target);
    serde_json::from_value(op).unwrap()
}

fn timed<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let start = Instant::now();
    let result = black_box(f());
    (result, start.elapsed().as_nanos().try_into().unwrap())
}

fn sample(
    input: &str,
    operation: &str,
    warmups: usize,
    samples: usize,
    mut run: impl FnMut() -> u64,
) {
    let times: Vec<_> = (0..warmups + samples)
        .map(|_| run())
        .skip(warmups)
        .collect();
    println!(
        "{}",
        json!({"input": input, "operation": operation, "ns": times})
    );
}
