#[cfg(unix)]
use blue_data::project::{BlueLiveTrigger, ProjectDocument};
use blue_host::{EXTERNAL_DISABLED, Options, run_external_score_command};
#[cfg(unix)]
use blue_host::{compile, prepare_blue_live_trigger, prepare_clips, test_external_score_object};
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
#[cfg(unix)]
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "blue-ext-test-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn leftover_ext_files(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("blue-ext-"))
        .collect()
}

fn enabled(dir: &Path) -> Options {
    Options {
        external: true,
        project_dir: Some(dir.to_path_buf()),
        ..Default::default()
    }
}

#[cfg(unix)]
fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "ext.blue", "ext");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

#[test]
fn disabled_by_default_creates_no_temp_files() {
    let dir = temp_dir("disabled");
    let opts = Options {
        project_dir: Some(dir.clone()),
        ..Default::default()
    };
    let err = run_external_score_command("cat", "i1 0 1", &opts).unwrap_err();
    assert_eq!(err, EXTERNAL_DISABLED);
    assert!(leftover_ext_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rejects_empty_command_and_text() {
    let dir = temp_dir("empty");
    let err = run_external_score_command("   ", "  \n ", &enabled(&dir)).unwrap_err();
    assert!(err.contains("No command line"), "{err}");
    assert!(leftover_ext_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn implicit_and_explicit_infile_and_temp_cleanup() {
    let dir = temp_dir("infile");
    let opts = enabled(&dir);
    let implicit = run_external_score_command("cat", "i1 0 1 440", &opts).unwrap();
    assert_eq!(implicit, "i1 0 1 440");

    let explicit =
        run_external_score_command("awk '{print $0 \" 0.5\"}' $infile", "i1 0 1 440", &opts)
            .unwrap();
    assert_eq!(explicit.trim(), "i1 0 1 440 0.5");
    assert!(leftover_ext_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn outfile_written_untouched_and_empty_truncated() {
    let dir = temp_dir("outfile");
    let opts = enabled(&dir);

    let written =
        run_external_score_command("cp $infile $outfile && echo ignored", "i1 0 2 880", &opts)
            .unwrap();
    assert_eq!(written, "i1 0 2 880");

    let untouched =
        run_external_score_command("echo $outfile >/dev/null", "i1 0 1", &opts).unwrap_err();
    assert!(untouched.contains("did not write $outfile"), "{untouched}");

    // Truncating $outfile updates its mtime away from the 2000-01-01 marker.
    let truncated =
        run_external_score_command("touch $outfile && : > $outfile", "i1 0 1", &opts).unwrap();
    assert_eq!(truncated, "");
    assert!(leftover_ext_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn rejects_fifo_and_symlink_outfiles_without_waiting_for_a_writer() {
    for command in [
        "rm $outfile && mkfifo $outfile # $infile",
        "rm $outfile && ln -s $infile $outfile",
    ] {
        let dir = temp_dir("outfile-substitution");
        let opts = enabled(&dir);
        let (send, recv) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = send.send(run_external_score_command(command, "i1 0 1", &opts));
        });
        let result = recv.recv_timeout(Duration::from_secs(5));
        let leftovers = leftover_ext_files(&dir);
        fs::remove_dir_all(&dir).unwrap();
        let err = result.expect("blocked opening $outfile").unwrap_err();
        assert!(err.contains("Failed to read $outfile"), "{err}");
        assert!(leftovers.is_empty());
    }
}

#[cfg(unix)]
#[test]
fn nonzero_exit_reports_stderr_and_stdout() {
    let dir = temp_dir("stderr");
    let err = run_external_score_command(
        "cat $infile >/dev/null; echo out-msg; echo err-msg >&2; exit 7",
        "ignored",
        &enabled(&dir),
    )
    .unwrap_err();
    assert!(err.contains("status 7"), "{err}");
    assert!(err.contains("err-msg"), "{err}");
    assert!(err.contains("out-msg"), "{err}");
    assert!(leftover_ext_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn enforces_one_mib_limits_for_stdout_stderr_and_outfile() {
    let dir = temp_dir("limits");
    let opts = enabled(&dir);

    let big_out =
        run_external_score_command("head -c 1048577 /dev/zero # $infile", "x", &opts).unwrap_err();
    assert!(big_out.contains("output limit"), "{big_out}");

    let big_err = run_external_score_command("head -c 1048577 /dev/zero >&2 # $infile", "x", &opts)
        .unwrap_err();
    assert!(big_err.contains("output limit"), "{big_err}");

    let big_file =
        run_external_score_command("head -c 1048577 /dev/zero > $outfile # $infile", "x", &opts)
            .unwrap_err();
    assert!(big_file.contains("output limit"), "{big_file}");
    assert!(leftover_ext_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn timeout_and_cancel_kill_process_group_and_cleanup() {
    let dir = temp_dir("kill");
    let marker = dir.join("grandchild-survived");

    let short = Options {
        external_timeout: Some(Duration::from_millis(150)),
        ..enabled(&dir)
    };
    let cmd = format!(
        "(sleep 1; echo bad > '{}') & wait # $infile",
        marker.display()
    );
    let start = Instant::now();
    let err = run_external_score_command(&cmd, "x", &short).unwrap_err();
    assert!(err.contains("timed out"), "{err}");
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(leftover_ext_files(&dir).is_empty());
    thread::sleep(Duration::from_millis(1200));
    assert!(!marker.exists(), "grandchild should have been killed");

    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel_opts = Options {
        cancelled: cancelled.clone(),
        external_timeout: Some(Duration::from_secs(10)),
        ..enabled(&dir)
    };
    let dir_for_thread = dir.clone();
    let handle = thread::spawn(move || {
        let marker = dir_for_thread.join("cancel-survived");
        let cmd = format!(
            "(sleep 1; echo bad > '{}') & wait # $infile",
            marker.display()
        );
        run_external_score_command(&cmd, "x", &cancel_opts)
    });
    thread::sleep(Duration::from_millis(120));
    cancelled.store(true, Ordering::Release);
    let err = handle.join().unwrap().unwrap_err();
    assert!(err.contains("cancelled"), "{err}");
    assert!(leftover_ext_files(&dir).is_empty());
    thread::sleep(Duration::from_millis(1200));
    assert!(!dir.join("cancel-survived").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn early_shell_exit_keeps_pipe_writers_supervised() {
    let dir = temp_dir("inherited");
    let opts = enabled(&dir);
    let score =
        run_external_score_command("(sleep 0.1; cat $infile) & exit 0", "i1 0 1", &opts).unwrap();
    assert_eq!(score, "i1 0 1");

    let short = Options {
        external_timeout: Some(Duration::from_millis(250)),
        ..enabled(&dir)
    };
    let timeout = run_external_score_command(
        "(sleep 1; touch timeout-survived) >&2 & exit 0 # $infile",
        "x",
        &short,
    )
    .unwrap_err();
    assert!(timeout.contains("timed out"), "{timeout}");

    let cancel = enabled(&dir);
    let flag = cancel.cancelled.clone();
    let run = thread::spawn(move || {
        run_external_score_command(
            "(sleep 1; touch cancel-survived) & exit 0 # $infile",
            "x",
            &cancel,
        )
    });
    thread::sleep(Duration::from_millis(200));
    flag.store(true, Ordering::Release);
    let error = run.join().unwrap().unwrap_err();
    assert!(error.contains("cancelled"), "{error}");

    let overflow = run_external_score_command(
        "(sleep 0.1; head -c 1048577 /dev/zero; sleep 1; touch overflow-survived) & exit 0 # $infile",
        "x", &opts,
    ).unwrap_err();
    assert!(overflow.contains("output limit"), "{overflow}");
    thread::sleep(Duration::from_millis(1200));
    assert!(leftover_ext_files(&dir).is_empty());
    for marker in ["timeout-survived", "cancel-survived", "overflow-survived"] {
        assert!(!dir.join(marker).exists(), "{marker}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn powershell_job_owns_descendants_after_shell_exit() {
    let dir = temp_dir("job");
    let opts = enabled(&dir);
    let score = run_external_score_command("Get-Content $infile", "i1 0 1", &opts).unwrap();
    assert_eq!(score.trim(), "i1 0 1");
    let short = Options {
        external_timeout: Some(Duration::from_secs(3)),
        ..opts
    };
    let error = run_external_score_command(
        r#"Start-Process cmd.exe -ArgumentList '/d /c "echo ready>started & ping -n 6 127.0.0.1 >nul & echo bad>survived"' -NoNewWindow; exit 0 # $infile"#,
        "x", &short,
    ).unwrap_err();
    assert!(error.contains("timed out"), "{error}");
    assert!(dir.join("started").exists());
    thread::sleep(Duration::from_secs(6));
    assert!(!dir.join("survived").exists());
    assert!(leftover_ext_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn working_directory_uses_project_dir_or_falls_back_to_temp() {
    let dir = temp_dir("cwd");
    let pwd = run_external_score_command("pwd", "x", &enabled(&dir)).unwrap();
    assert_eq!(Path::new(pwd.trim()).canonicalize().unwrap(), dir);

    let fallback = Options {
        external: true,
        project_dir: None,
        ..Default::default()
    };
    let pwd_tmp = run_external_score_command("pwd", "x", &fallback).unwrap();
    assert_eq!(
        Path::new(pwd_tmp.trim()).canonicalize().unwrap(),
        std::env::temp_dir().canonicalize().unwrap()
    );
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn integrates_with_compile_score_test_clips_and_blue_live() {
    let dir = temp_dir("integration");
    let xml = r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps></projectProperties>
  <arrangement><instrumentAssignment arrangementId="1" isEnabled="true">
    <instrument type="blue.orchestra.GenericInstrument" enabled="true"><name>S</name><instrumentText>out oscili 0.1, p4</instrumentText></instrument>
  </instrumentAssignment></arrangement>
  <score>
    <trackLayerGroup name="G" uniqueId="g"><tracks><track name="T" uniqueId="t">
      <soundObject type="blue.soundObject.External"><name>ExtObj</name><subjectiveDuration>2</subjectiveDuration><commandLine>cat $infile</commandLine><text>i1 0 1 440</text></soundObject>
      <soundObject type="Machine"><outputMode>SCORE</outputMode><name>MachExt</name><subjectiveDuration>2</subjectiveDuration>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>T</name><instrumentText/><graphicInterface/></instrument>
        <scoreGeneration mode="SCRIPT" languageType="EXTERNAL"><code>i1 0 1 660</code><noteText/><commandLine>cat $infile</commandLine></scoreGeneration>
        <comment/></soundObject>
    </track></tracks></trackLayerGroup>
  </score>
  <liveData><tempo>60</tempo><liveObjectBins columns="1" rows="1"><bin>
    <liveObject uniqueId="live-ext"><enabled>true</enabled>
      <soundObject type="blue.soundObject.External"><name>LiveExt</name><subjectiveDuration>2</subjectiveDuration><commandLine>cat $infile</commandLine><text>i1 0 1 550</text></soundObject>
    </liveObject>
  </bin></liveObjectBins></liveData>
  <clips version="1" launchQuantization="1 bar" launchMode="triggerFromStart"><scene id="s" name="S" color="#abcdef">
    <clip id="c" groupId="g" trackId="t" mode="loop">
      <soundObject type="blue.soundObject.External"><name>ClipExt</name><subjectiveDuration>2</subjectiveDuration><commandLine>cat $infile</commandLine><text>i1 0 1 330</text></soundObject>
    </clip>
  </scene></clips>
</blueData>"##;
    let doc = load(xml);
    let opts = enabled(&dir);

    // compile
    assert!(
        compile(&doc, false, &Options::default())
            .unwrap_err()
            .contains(EXTERNAL_DISABLED)
    );
    let csd = compile(&doc, false, &opts).unwrap();
    assert!(csd.contains("440"), "{csd}");
    assert!(csd.contains("660"), "{csd}");

    // test_external_score_object (External + Machine(EXTERNAL))
    let objects = &doc.keyed_score_timeline()[0].layers[0].objects;
    let ext_id = objects
        .iter()
        .find(|o| o.name == "ExtObj")
        .unwrap()
        .key
        .to_opaque_id();
    let mach_id = objects
        .iter()
        .find(|o| o.name == "MachExt")
        .unwrap()
        .key
        .to_opaque_id();
    assert!(
        test_external_score_object(&doc, &ext_id, &Options::default())
            .unwrap_err()
            .contains(EXTERNAL_DISABLED)
    );
    assert!(
        test_external_score_object(&doc, &ext_id, &opts)
            .unwrap()
            .contains("440")
    );
    assert!(
        test_external_score_object(&doc, &mach_id, &opts)
            .unwrap()
            .contains("660")
    );

    // prepare_clips (Score track has no Machine so shared playback is eligible)
    let clips_doc = load(&xml.replace(
        r#"      <soundObject type="Machine"><outputMode>SCORE</outputMode><name>MachExt</name><subjectiveDuration>2</subjectiveDuration>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>T</name><instrumentText/><graphicInterface/></instrument>
        <scoreGeneration mode="SCRIPT" languageType="EXTERNAL"><code>i1 0 1 660</code><noteText/><commandLine>cat $infile</commandLine></scoreGeneration>
        <comment/></soundObject>"#,
        "",
    ));
    assert!(prepare_clips(&clips_doc, false, &Options::default()).is_err());
    let (prepared, _) = prepare_clips(&clips_doc, false, &opts).unwrap();
    assert_eq!(prepared.clips.len(), 1);
    assert_eq!(prepared.clips[0].events[0].pfields[3], 330.0);

    // prepare_blue_live_trigger
    assert!(
        prepare_blue_live_trigger(&doc, BlueLiveTrigger::Enabled, &Options::default()).is_err()
    );
    let batch = prepare_blue_live_trigger(&doc, BlueLiveTrigger::Enabled, &opts).unwrap();
    assert_eq!(batch.notes.len(), 1);
    assert_eq!(
        batch.notes[0].pfields[0],
        blue_data::project::BlueLiveField::Number(550.0)
    );

    assert!(leftover_ext_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}
