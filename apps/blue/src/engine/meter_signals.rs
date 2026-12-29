//! End-to-end checks using the normal snapshot, one-shot engine and pipe.
//! These deliberately render to disposable WAVs instead of a hardware device.
use super::*;
use blue_data::project::{CsdOptions, ProjectDocument};
use std::fs;

const STUDY: &str = include_str!("../../../../rust/fixtures/mixer-insert-study.blue");

fn project(scale: Option<f64>, source: &str, returns: &str) -> ProjectDocument {
    let (front, tail) = STUDY.split_once("<mixer>").unwrap();
    let (_, end) = tail.split_once("</mixer>").unwrap();
    let mut xml = format!(
        r#"{front}<mixer>
      <enabled>true</enabled><enableMeters>true</enableMeters>
      <channelList list="channels"><channel><name>1</name><outChannel>Master</outChannel></channel></channelList>
      <channelList list="subChannels">{returns}</channelList>
      </mixer>{end}"#
    );
    if let Some(scale) = scale {
        xml = xml.replace("<zeroDbFS>1", &format!("<zeroDbFS>{scale}"));
    } else {
        xml = xml.replace("<useZeroDbFS>true", "<useZeroDbFS>false");
    }
    xml = xml.replace("aTone poscil 0.16, 440\nblueMixerOut aTone, aTone", source);
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "meters.blue", "measured");
    assert!(report.ok, "{report:?}");
    doc
}

fn calibrated(scale: Option<f64>, level: f64, burst: bool) -> ProjectDocument {
    // 23 completed 64-sample blocks are one window at 44.1 kHz. The first
    // window has already ended by the first positive 40 ms clock report.
    let gate = if burst {
        "(timeinstk() &lt;= 23 ? 1 : 0)"
    } else {
        "1"
    };
    let orc = format!(
        "kGate = {gate}\naTone = 0dbfs * {level} * kGate\nblueMixerOut aTone, aTone * 0.5\nblueMixerOut \"Closed\", aTone, aTone"
    );
    project(
        scale,
        &orc,
        "<channel><name>Closed</name><muted>true</muted></channel>",
    )
}

fn launch(doc: &ProjectDocument, dir: &Path, looping: bool) -> Player {
    let result = doc
        .to_csd_with_options(CsdOptions {
            emit_metering: true,
        })
        .unwrap();
    let map = result.meter_binding_map.unwrap();
    let strips = doc.mixer_snapshot().channels;
    assert_eq!(map.entries.len(), strips.len());
    let bindings = map
        .entries
        .iter()
        .zip(strips)
        .map(|(entry, strip)| {
            assert_eq!(entry.display_name, strip.name);
            MeterStrip {
                csd_key: entry.csd_key.clone(),
                strip_id: strip.id,
            }
        })
        .collect();
    let layout = MeterLayout::new("measured".into(), doc.revision(), map.nchnls, bindings).unwrap();
    let mut player = Player::default();
    let run = Performance::launch(
        &executable().unwrap(),
        &result.csd_text,
        Some(dir),
        looping,
        "-Wsosignal.wav",
        player.log.clone(),
        Some((layout, 9)),
    )
    .unwrap();
    player.run = Some(run);
    player
}

fn wait_for(mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !check() {
        assert!(Instant::now() < deadline, "offline engine did not finish");
        thread::sleep(Duration::from_millis(3));
    }
}

impl Player {
    // Leave the completed readers attached until the test sends the next
    // notification, so only the real Mixer consumes the accumulated maxima.
    pub(crate) fn render_meter_test(
        &mut self,
        csd: &str,
        dir: &Path,
        meters: Option<(MeterLayout, u64)>,
    ) {
        self.stop();
        self.run = Some(
            Performance::launch(
                &executable().unwrap(),
                csd,
                Some(dir),
                false,
                "-Wsosignal.wav",
                self.log.clone(),
                meters,
            )
            .unwrap(),
        );
        wait_for_output(self);
    }
}

fn wait_for_output(player: &mut Player) {
    let run = player.run.as_mut().unwrap();
    let process = &mut run.process;
    let mut previous = 0.;
    wait_for(|| {
        let current = process.progress.seconds().unwrap_or(0.);
        assert!(current >= previous);
        previous = current;
        process.child.try_wait().unwrap().is_some()
            && process.readers.iter().all(thread::JoinHandle::is_finished)
            && process
                .meter_reader
                .as_ref()
                .is_none_or(thread::JoinHandle::is_finished)
    });
    player.refresh_messages();
    assert!(previous > 0., "{}", player.messages());
}

fn last_frame(player: &mut Player) -> MeterFrame {
    wait_for_output(player);
    let MeterObservation::Data(frame) = player.consume_meters() else {
        panic!(
            "no measured frame. Check BLUE_ENGINE_PATH and Csound. {}",
            player.messages()
        )
    };
    assert!(frame.sequence > 1);
    assert_eq!(frame.layout.nchnls(), 2);
    frame
}

fn pcm(wave: &[u8]) -> &[u8] {
    assert_eq!(&wave[..4], b"RIFF");
    let mut start = 12;
    loop {
        let size = u32::from_le_bytes(wave[start + 4..start + 8].try_into().unwrap()) as usize;
        if &wave[start..start + 4] == b"data" {
            assert!(size > 0 && size.is_multiple_of(4));
            return &wave[start + 8..start + 8 + size];
        }
        start += 8 + size + size % 2;
    }
}

fn measure(doc: &ProjectDocument) -> MeterFrame {
    let dir = tempfile::tempdir().unwrap();
    let mut player = launch(doc, dir.path(), false);
    let frame = last_frame(&mut player);
    player.poll();
    assert_eq!(player.status(), "Finished", "{}", player.messages());
    assert!(!player.active());
    let measured = fs::read(dir.path().join("signal.wav")).unwrap();
    let plain = Player::render_test_wave(&doc.to_csd().unwrap());
    assert_eq!(pcm(&measured).len(), pcm(&plain).len());
    assert!(pcm(&plain).iter().any(|v| *v != 0));
    assert!(pcm(&plain) == pcm(&measured), "taps affected PCM");
    frame
}

fn check_strip(frame: &MeterFrame, index: usize, latest: f32, high: f32) {
    for (lane, gain) in [1., 0.5].into_iter().enumerate() {
        let value = &frame.lanes[index * 2 + lane];
        for (observed, expected) in [
            (value.rms, latest),
            (value.peak, latest),
            (value.max_peak, high),
        ] {
            assert!(
                (observed - expected * gain).abs() < 0.0001,
                "strip {index} lane {lane}, read {observed} expected {}",
                expected * gain
            );
        }
    }
}

#[test]
#[ignore = "requires the current Blue Engine with Csound 7, disposable WAVs only"]
fn offline_meter_full_scale_and_one_window_overload_are_measured_on_the_same_pass() {
    for scale in [Some(1.), Some(8.), None] {
        for level in [0.5, 1., 1.25] {
            let doc = calibrated(scale, level, false);
            assert_eq!(doc.to_csd().unwrap().contains("\n0dbfs="), scale.is_some());
            let frame = measure(&doc);
            eprintln!(
                "0dbfs {scale:?}, input {level}, normalized left {}",
                frame.lanes[0].peak
            );
            check_strip(&frame, 0, level as f32, level as f32);
            check_strip(&frame, 1, 0., 0.);
            check_strip(&frame, 2, level as f32, level as f32);
        }
    }
    let burst = measure(&calibrated(Some(8.), 1., true));
    check_strip(&burst, 0, 0., 1.);
    check_strip(&burst, 1, 0., 0.);
    check_strip(&burst, 2, 0., 1.);
}

#[test]
#[ignore = "requires the current Blue Engine with Csound 7, disposable WAVs only"]
fn offline_meter_collision_preserves_owner_when_the_second_return_runs_first() {
    let doc = collision_project();
    let frame = measure(&doc);
    check_collision(&doc, &frame);
}

fn collision_project() -> ProjectDocument {
    let stem = "é".repeat(14);
    let a = format!("{stem} A");
    let b = format!("{stem} B");
    project(
        Some(1.),
        &format!(
            "aTone = 0dbfs * 0.5\nblueMixerOut \"{a}\",aTone,aTone * 0.5\nblueMixerOut \"{b}\",aTone * 0.5,aTone * 0.25"
        ),
        &format!(
            "<channel><name>{a}</name></channel><channel><name>{b}</name><outChannel>{a}</outChannel></channel>"
        ),
    )
}

fn check_collision(doc: &ProjectDocument, frame: &MeterFrame) {
    let strips = doc.mixer_snapshot().channels;
    let bindings = frame.layout.strips();
    assert_eq!(bindings[1].strip_id, strips[1].id);
    assert_eq!(bindings[2].strip_id, strips[2].id);
    assert_eq!(bindings[1].csd_key.len(), 42);
    assert!(bindings[2].csd_key.ends_with("_2"));
    check_strip(frame, 0, 0., 0.);
    check_strip(frame, 1, 0.75, 0.75);
    check_strip(frame, 2, 0.25, 0.25);
    check_strip(frame, 3, 0.75, 0.75);
}

#[test]
#[ignore = "requires the current Blue Engine with Csound 7, disposable WAVs only"]
fn offline_meter_loop_starts_a_fresh_pass_and_stop_releases_the_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let mut player = launch(&calibrated(Some(1.), 0.5, false), dir.path(), true);
    let snapshot = player.run.as_ref().unwrap()._snapshot.to_path_buf();
    let first = last_frame(&mut player);
    player.poll();
    let second = last_frame(&mut player);
    assert_ne!(first.pass, second.pass);
    check_strip(&first, 0, 0.5, 0.5);
    check_strip(&second, 0, 0.5, 0.5);
    player.stop();
    assert!(!player.active());
    assert!(!snapshot.exists());
}

// Hold off consumption for several windows. Even when successive
// notifications replace the current level, the first peak must survive.
fn server_measure(doc: &ProjectDocument) -> MeterFrame {
    let dir = tempfile::tempdir().unwrap();
    let plan = blue_host::compile_playback_observed(
        doc,
        &blue_host::Options::default(),
        CsdOptions {
            emit_metering: true,
        },
    )
    .0
    .unwrap();
    let map = plan.playback.meter_binding_map.as_ref().unwrap();
    let strips = doc.mixer_snapshot().channels;
    assert_eq!(map.entries.len(), strips.len());
    let bindings = map
        .entries
        .iter()
        .zip(strips)
        .map(|(entry, strip)| {
            assert_eq!(entry.display_name, strip.name);
            MeterStrip {
                csd_key: entry.csd_key.clone(),
                strip_id: strip.id,
            }
        })
        .collect();
    let layout = MeterLayout::new("measured".into(), doc.revision(), map.nchnls, bindings).unwrap();
    let pass = MeterPass::new(layout, next_run());
    let mut player = Player::default();
    let run = server::Run::measured(plan, pass, dir.path(), player.log.clone());
    player.server = Some(run);
    let mut displayed = None;
    let mut previous = 0.;
    wait_for(|| {
        player.poll();
        if let Some(elapsed) = player.position {
            assert!(elapsed >= previous);
            previous = elapsed;
            if elapsed >= 0.25
                && displayed.is_none()
                && let MeterObservation::Data(frame) = player.consume_meters()
            {
                displayed = Some(frame);
            }
        }
        !player.active()
    });
    assert_eq!(player.status(), "Finished", "{}", player.messages());
    assert!(previous > 0.);
    assert!(matches!(player.consume_meters(), MeterObservation::Idle));
    displayed.expect("no live server meter frame through Player")
}

#[test]
#[ignore = "requires Blue Engine with Csound 7 and ZeroMQ, paced null audio only"]
fn server_meter_normalization_one_window_overload_and_collision() {
    for scale in [Some(1.), Some(8.), None] {
        let frame = server_measure(&calibrated(scale, 1.25, false));
        check_strip(&frame, 0, 1.25, 1.25);
        check_strip(&frame, 1, 0., 0.);
        check_strip(&frame, 2, 1.25, 1.25);
    }
    let burst = server_measure(&calibrated(Some(8.), 1.25, true));
    check_strip(&burst, 0, 0., 1.25);
    check_strip(&burst, 1, 0., 0.);
    check_strip(&burst, 2, 0., 1.25);
    let doc = collision_project();
    let frame = server_measure(&doc);
    check_collision(&doc, &frame);
}
