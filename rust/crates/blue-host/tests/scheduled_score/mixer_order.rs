use super::*;

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY, and shared-host Csound"]
fn scheduled_mixer_runs_after_sparse_sources_in_the_first_block_pcm() {
    let root = CaptureDirectory::new();
    let capture = |target, path: &Path| {
        let doc = dry_score(target, 1);
        let writer = doc.to_realtime_engine_plan().unwrap();
        let score = doc.prepare_scheduled_score().unwrap();
        record_attack(
            EngineSession::start_scheduled_with_plan(
                root.config(path),
                &score,
                &writer,
                target.into(),
            )
            .unwrap(),
        )
    };
    let first = root.0.join("assignment-1.pcm");
    let sparse = root.0.join("assignment-2.pcm");
    let first_origin = capture(1, &first);
    let sparse_origin = capture(2, &sparse);
    assert_same_attack(&first, first_origin, &sparse, sparse_origin);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and double-precision Csound 7; raw file output only"]
fn realtime_and_disk_mixer_run_after_sparse_sources_through_release_pcm() {
    let root = CaptureDirectory::new();
    let engine = env::var_os("BLUE_ENGINE_PATH").expect("Supply BLUE_ENGINE_PATH");
    let render = |name: &str, text: String| {
        assert!(!text.contains("<CsOptions>"));
        let csd = root.0.join(format!("{name}.csd"));
        let pcm = root.0.join(format!("{name}.raw"));
        fs::write(&csd, text).unwrap();
        let result = Command::new(&engine)
            .current_dir(&root.0)
            .args(["--run-csound", "--", "--format=raw:double", "-o"])
            .arg(&pcm)
            .arg(&csd)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let bytes = fs::read(pcm).unwrap();
        assert!(bytes.len().is_multiple_of(16));
        [0, 8].map(|offset| {
            bytes
                .chunks_exact(16)
                .take(frame(1.5))
                .map(|pair| f64::from_le_bytes(pair[offset..offset + 8].try_into().unwrap()))
                .collect::<Vec<_>>()
        })
    };
    let first = dry_score(1, 1);
    let sparse = dry_score(2, 1);
    let reference = render("dense-disk", first.to_disk_csd().unwrap());
    for (name, text) in [
        ("dense-realtime", first.to_csd().unwrap()),
        ("sparse-realtime", sparse.to_csd().unwrap()),
        ("sparse-disk", sparse.to_disk_csd().unwrap()),
    ] {
        let candidate = render(name, text);
        for side in 0..2 {
            assert_eq!(candidate[side].len(), frame(1.5), "{name}");
            assert_eq!(reference[side].len(), frame(1.5));
            assert_same_note(side, &reference[side], &candidate[side]);
        }
    }
}
