use super::*;
use blue_data::project::{
    ClipHost, ClipUpdateRefusal, ClipsEdit, ClipsSlot, ProjectDocument, ProjectOperation,
};
use blue_host::engine::{ClipPending, ClipTrackState, ScheduledTransport};
use std::time::{Duration, Instant};

fn doc_with_clips(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let outcome = doc.load_xml(xml, "clips.blue", "refresh-test");
    assert!(outcome.ok, "{:?}", outcome.diagnostics);
    doc
}

fn sample_xml() -> &'static str {
    r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps></projectProperties>
  <arrangement>
    <instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>One</name><instrumentText>out oscil 0.2, p4</instrumentText>
      </instrument>
    </instrumentAssignment>
    <instrumentAssignment arrangementId="2" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>Two</name><instrumentText>out oscil 0.2, p4</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Tracks" uniqueId="group">
      <tracks>
        <track name="One" uniqueId="t1"/>
        <track name="Two" uniqueId="t2"/>
        <track name="Three" uniqueId="t3"/>
      </tracks>
    </trackLayerGroup>
  </score>
  <clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="loop1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>LoopOne</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
      <clip id="one1" groupId="group" trackId="t2" mode="oneShot">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>OneShot</name><scoreText>i2 0 1 330</scoreText>
        </soundObject>
      </clip>
    </scene>
  </clips>
</blueData>"##
}

fn engine_state(
    tracks: Vec<ClipTrackState>,
    retained_clips: Vec<u64>,
    limits: ClipLimits,
) -> ClipSessionState {
    ClipSessionState {
        frame: 0,
        run_token: 1,
        beat: 0.,
        pass: 0,
        applied_revision: 1,
        applied_wire_revision: 2,
        limits,
        retained_clips,
        commands_in_flight: false,
        sample_rate: 48_000.,
        ksmps: 64,
        transport: ScheduledTransport::Playing,
        score_participating: false,
        audition_active: false,
        loop_range: None,
        tracks,
        results: vec![],
        effects: vec![],
        output: vec![],
        meters: None,
        meters_unavailable: false,
    }
}

fn update_of(
    clip_id: &str,
    track_key: u32,
    length_beats: f64,
    looping: bool,
    freq: Option<f64>,
) -> PreparedClipUpdate {
    let events = freq
        .map(|f| {
            vec![PreparedClipEvent {
                key: 1,
                source_order: 0,
                start_beat: 0.,
                end_beat: 1.,
                pfields: vec![1., 0., 1., f],
            }]
        })
        .unwrap_or_default();
    PreparedClipUpdate {
        clip_id: clip_id.into(),
        scene_id: "s1".into(),
        clip_name: clip_id.into(),
        track_key,
        length_beats,
        looping,
        events,
    }
}

#[test]
fn sounding_loop_updates_in_place_keeps_launch_mode_and_supports_empty_undo_redo() {
    let doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let mut graph = ClipGraphState::from_initial(&initial);
    let loop_id = initial
        .clips
        .iter()
        .find(|c| c.clip_id == "loop1")
        .unwrap()
        .instance_id;
    let one_id = initial
        .clips
        .iter()
        .find(|c| c.clip_id == "one1")
        .unwrap()
        .instance_id;

    let playing = engine_state(
        vec![ClipTrackState {
            track_key: 1,
            source: ClipSource::Clip(loop_id),
            pending: None,
            phase_frames: None,
        }],
        vec![loop_id],
        ClipLimits::default(),
    );

    // Edit sounding loop notes AND length: keeps same instance_id & looping=true.
    let batch = ClipUpdateBatch {
        updates: vec![update_of("loop1", 1, 4.0, true, Some(880.))],
        refusals: vec![],
        present_clip_ids: ["loop1", "one1"].into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(&batch, &playing);
    let candidate = plan.candidate.expect("candidate");
    let updated = candidate
        .score
        .clips
        .iter()
        .find(|c| c.instance_id == loop_id)
        .unwrap();
    assert!(updated.looping);
    assert_eq!(updated.length_beats, 4.0);
    assert_eq!(updated.events[0].pfields[3], 880.);
    // Score beside clips stays untouched.
    assert_eq!(candidate.score.events, initial.events);
    assert_eq!(candidate.score.start_beat, initial.start_beat);
    assert_eq!(candidate.score.end_beat, initial.end_beat);
    graph.commit(candidate, plan.refusals, 2);

    // Remove all notes -> repeats in silence with same instance_id.
    let empty_batch = ClipUpdateBatch {
        updates: vec![update_of("loop1", 1, 4.0, true, None)],
        refusals: vec![],
        present_clip_ids: ["loop1", "one1"].into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(&empty_batch, &playing);
    let candidate = plan.candidate.expect("empty candidate");
    let updated = candidate
        .score
        .clips
        .iter()
        .find(|c| c.instance_id == loop_id)
        .unwrap();
    assert!(updated.events.is_empty());
    assert!(updated.looping);
    graph.commit(candidate, plan.refusals, 3);

    // Switch mode loop -> oneShot while sounding: sounding instance keeps looping=true
    // and next launch binding gets a NEW instance_id with looping=false!
    let mode_batch = ClipUpdateBatch {
        updates: vec![update_of("loop1", 1, 4.0, false, Some(660.))],
        refusals: vec![],
        present_clip_ids: ["loop1", "one1"].into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(&mode_batch, &playing);
    let candidate = plan.candidate.expect("mode candidate");
    let still_looping = candidate
        .score
        .clips
        .iter()
        .find(|c| c.instance_id == loop_id)
        .unwrap();
    assert!(still_looping.looping);
    assert_eq!(still_looping.events[0].pfields[3], 660.);
    let next_launch = candidate
        .bindings
        .iter()
        .find(|b| b.clip_id == "loop1")
        .unwrap();
    assert_ne!(next_launch.instance_id, loop_id);
    let next_clip = candidate
        .score
        .clips
        .iter()
        .find(|c| c.instance_id == next_launch.instance_id)
        .unwrap();
    assert!(!next_clip.looping);
    assert_eq!(
        graph.sounding_instance_for("loop1", &playing),
        Some((1, loop_id))
    );
    graph.commit(candidate, plan.refusals, 4);

    // Edit sounding one-shot: keeps old instance immutable, new id for next launch.
    let one_playing = engine_state(
        vec![ClipTrackState {
            track_key: 2,
            source: ClipSource::Clip(one_id),
            pending: None,
            phase_frames: None,
        }],
        vec![one_id],
        ClipLimits::default(),
    );
    let one_batch = ClipUpdateBatch {
        updates: vec![update_of("one1", 2, 2.0, false, Some(554.))],
        refusals: vec![],
        present_clip_ids: ["loop1", "one1"].into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(&one_batch, &one_playing);
    let candidate = plan.candidate.expect("one-shot candidate");
    let old_one = candidate
        .score
        .clips
        .iter()
        .find(|c| c.instance_id == one_id)
        .unwrap();
    assert_eq!(old_one.events[0].pfields[3], 330.);
    let new_one_id = candidate
        .bindings
        .iter()
        .find(|b| b.clip_id == "one1")
        .unwrap()
        .instance_id;
    assert_ne!(new_one_id, one_id);
    let new_one = candidate
        .score
        .clips
        .iter()
        .find(|c| c.instance_id == new_one_id)
        .unwrap();
    assert_eq!(new_one.events[0].pfields[3], 554.);
}

#[test]
fn removed_sounding_clip_is_retained_then_dropped_and_queued_launches_behave_correctly() {
    let doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let mut graph = ClipGraphState::from_initial(&initial);
    let loop_id = initial
        .clips
        .iter()
        .find(|c| c.clip_id == "loop1")
        .unwrap()
        .instance_id;
    let one_id = initial
        .clips
        .iter()
        .find(|c| c.clip_id == "one1")
        .unwrap()
        .instance_id;

    // Remove loop1 while it is sounding: removed from bindings, kept in score.clips!
    let playing = engine_state(
        vec![ClipTrackState {
            track_key: 1,
            source: ClipSource::Clip(loop_id),
            pending: None,
            phase_frames: None,
        }],
        vec![loop_id],
        ClipLimits::default(),
    );
    let remove_batch = ClipUpdateBatch {
        updates: vec![],
        refusals: vec![],
        present_clip_ids: ["one1"].into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(&remove_batch, &playing);
    let candidate = plan.candidate.expect("removal candidate");
    assert!(candidate.bindings.iter().all(|b| b.clip_id != "loop1"));
    assert!(
        candidate
            .score
            .clips
            .iter()
            .any(|c| c.instance_id == loop_id)
    );
    graph.commit(candidate, plan.refusals, 2);

    // Once engine stops retaining loop1, it is dropped from active_instances.
    let stopped = engine_state(vec![], vec![], ClipLimits::default());
    let plan = graph.plan_batch(&remove_batch, &stopped);
    let candidate = plan.candidate.expect("retire candidate");
    assert!(
        candidate
            .score
            .clips
            .iter()
            .all(|c| c.instance_id != loop_id)
    );
    graph.commit(candidate, plan.refusals, 3);

    // Queued one-shot stays immutable when edited before start.
    let queued_one = engine_state(
        vec![ClipTrackState {
            track_key: 2,
            source: ClipSource::Stopped,
            pending: Some(ClipPending {
                command_id: 99,
                source: ClipSource::Clip(one_id),
                crossing: None,
            }),
            phase_frames: None,
        }],
        vec![one_id],
        ClipLimits::default(),
    );
    let edit_queued = ClipUpdateBatch {
        updates: vec![update_of("one1", 2, 2.0, false, Some(777.))],
        refusals: vec![],
        present_clip_ids: ["one1"].into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(&edit_queued, &queued_one);
    let candidate = plan.candidate.expect("queued one-shot edit");
    assert_eq!(
        candidate
            .score
            .clips
            .iter()
            .find(|c| c.instance_id == one_id)
            .unwrap()
            .events[0]
            .pfields[3],
        330.
    );
    // And newly added clip appears in bindings.
    let add_batch = ClipUpdateBatch {
        updates: vec![update_of("added", 3, 2.0, true, Some(523.25))],
        refusals: vec![],
        present_clip_ids: ["one1", "added"].into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(&add_batch, &stopped);
    let candidate = plan.candidate.expect("added clip");
    assert!(candidate.bindings.iter().any(|b| b.clip_id == "added"));
}

#[test]
fn over_limit_refuses_without_replacing_and_refusals_isolate_and_clear() {
    let doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let mut graph = ClipGraphState::from_initial(&initial);

    let tight = engine_state(
        vec![],
        vec![],
        ClipLimits {
            bytes: 4 * 1024 * 1024,
            events: 1,
            clips: 16,
            tracks: 16,
        },
    );
    let batch = ClipUpdateBatch {
        updates: vec![
            update_of("new1", 3, 2.0, true, Some(440.)),
            update_of("loop1", 1, 2.0, true, Some(880.)),
        ],
        refusals: vec![],
        present_clip_ids: ["loop1", "one1", "new1"]
            .into_iter()
            .map(Into::into)
            .collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(&batch, &tight);
    assert!(plan.candidate.is_none());
    let msg = plan.over_limit.expect("over limit message");
    assert!(msg.contains("event limit"), "{msg}");
    assert!(msg.contains("new1") || msg.contains("loop1"), "{msg}");

    // Per-clip refusal leaves waiting notice, clearing refusals clears it.
    let with_refusal = ClipUpdateBatch {
        updates: vec![],
        refusals: vec![ClipUpdateRefusal {
            clip_id: "one1".into(),
            clip_name: "OneShot".into(),
            reason: "Clip \"OneShot\": needs a python script runtime.".into(),
        }],
        present_clip_ids: ["loop1", "one1"].into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let plan = graph.plan_batch(
        &with_refusal,
        &engine_state(vec![], vec![], ClipLimits::default()),
    );
    graph.set_refusals(plan.refusals, 2);
    assert!(graph.waiting());
    assert!(graph.clip_notice().unwrap().contains("OneShot"));

    // Simulate rejected publish: keeps waiting notice.
    graph.set_refusals(BTreeMap::new(), 3);
    assert!(!graph.waiting());
    assert!(graph.clip_notice().is_none());
    graph.record_publish_failure(
        "Blue Engine rejected the update.".into(),
        ClipUpdateBatch {
            unchanged_clip_ids: ["one1".into()].into_iter().collect(),
            ..Default::default()
        },
        4,
    );
    assert!(graph.launch_refusal("loop1").is_some());
    assert!(graph.launch_refusal("one1").is_none());
    assert!(graph.waiting());
    assert!(graph.clip_notice().unwrap().contains("rejected"));
}

#[test]
fn refresher_coalesces_rapid_edits_and_cancels_cleanly_on_stop() {
    let mut doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let base = Arc::new(ClipGraphBase::from_prepared(&initial).unwrap());
    let cancelled = Arc::new(AtomicBool::new(false));
    let channel = ClipRefreshChannel::new(cancelled);
    channel.install_base(base);
    let slot = ClipsSlot {
        scene_id: "s1".into(),
        group_id: "group".into(),
        track_id: "t1".into(),
    };

    // Rapid edits before the worker pops waiting: only the latest snapshot is kept!
    for freq in [500., 600., 700.] {
        let op = ProjectOperation::Clips(doc.clips_patch(ClipsEdit::SetClipText {
            slot: slot.clone(),
            clip_id: "loop1".into(),
            text: format!("i1 0 1 {freq}"),
        }));
        doc.submit(op).unwrap().unwrap();
        channel.enqueue(&doc);
    }
    assert!(channel.has_waiting());
    let latest_rev = doc.revision();

    let refresher = ClipRefresher::spawn(channel.clone()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let prepared = loop {
        if let Some(item) = channel.take_prepared() {
            break item;
        }
        assert!(Instant::now() < deadline, "clip refresher timed out");
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(prepared.document_revision, latest_rev);
    let loop1 = prepared
        .batch
        .updates
        .iter()
        .find(|u| u.clip_id == "loop1")
        .unwrap();
    assert_eq!(loop1.events[0].pfields[3], 700.);

    // Stop / cancel discards queued snapshots and prevents further preparation.
    refresher.cancel();
    channel.enqueue(&doc);
    assert!(!channel.has_waiting());
    assert!(channel.take_prepared().is_none());

    // A different document ID is ignored.
    let other_cancelled = Arc::new(AtomicBool::new(false));
    let other_channel = ClipRefreshChannel::new(other_cancelled);
    other_channel.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
    let other_doc = doc_with_clips(sample_xml());
    other_channel.enqueue(&other_doc);
    assert!(!other_channel.has_waiting());
}

#[test]
fn moving_sounding_loop_across_tracks_keeps_old_and_binds_new_with_retained_instances() {
    let doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let graph = ClipGraphState::from_initial(&initial);
    let loop_id = initial
        .clips
        .iter()
        .find(|c| c.clip_id == "loop1")
        .unwrap()
        .instance_id;

    let playing = engine_state(
        vec![ClipTrackState {
            track_key: 1,
            source: ClipSource::Clip(loop_id),
            pending: None,
            phase_frames: None,
        }],
        vec![loop_id],
        ClipLimits::default(),
    );
    // Move loop1 from track 1 to track 3 while sounding.
    let moved = ClipUpdateBatch {
        updates: vec![update_of("loop1", 3, 2.0, true, Some(440.))],
        refusals: vec![],
        present_clip_ids: ["loop1", "one1"].into_iter().map(Into::into).collect(),
        unchanged_clip_ids: Default::default(),
        fingerprints: Default::default(),
        used_targets: Default::default(),
    };
    let plan = graph.plan_batch(&moved, &playing);
    let candidate = plan.candidate.expect("move candidate");
    let binding = candidate
        .bindings
        .iter()
        .find(|b| b.clip_id == "loop1")
        .unwrap();
    assert_eq!(binding.track_key, 3);
    assert_ne!(binding.instance_id, loop_id);
    assert!(binding.retained_instances.contains(&loop_id));
    assert!(binding.matches_instance(loop_id));
    assert!(binding.matches_instance(binding.instance_id));
    // Old sounding instance stays on track 1 until stopped.
    let old = candidate
        .score
        .clips
        .iter()
        .find(|c| c.instance_id == loop_id)
        .unwrap();
    assert_eq!(old.track_key, 1);
    assert!(old.looping);
}

#[test]
fn clip_and_byte_limits_refuse_without_replacing_and_name_clips() {
    let doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let graph = ClipGraphState::from_initial(&initial);

    let batch = ClipUpdateBatch {
        updates: vec![update_of("new1", 3, 2.0, true, Some(440.))],
        refusals: vec![],
        present_clip_ids: ["loop1", "one1", "new1"]
            .into_iter()
            .map(Into::into)
            .collect(),
        unchanged_clip_ids: Default::default(),
        fingerprints: Default::default(),
        used_targets: Default::default(),
    };

    let tight_clips = engine_state(
        vec![],
        vec![],
        ClipLimits {
            bytes: 4 * 1024 * 1024,
            events: 8192,
            clips: 2,
            tracks: 16,
        },
    );
    let plan = graph.plan_batch(&batch, &tight_clips);
    assert!(plan.candidate.is_none());
    let msg = plan.over_limit.expect("clip limit");
    assert!(msg.contains("clip limit"), "{msg}");
    assert!(msg.contains("new1"), "{msg}");

    let tight_bytes = engine_state(
        vec![],
        vec![],
        ClipLimits {
            bytes: 64,
            events: 8192,
            clips: 16,
            tracks: 16,
        },
    );
    let plan = graph.plan_batch(&batch, &tight_bytes);
    assert!(plan.candidate.is_none());
    let msg = plan.over_limit.expect("byte limit");
    assert!(msg.contains("byte limit"), "{msg}");
    assert!(msg.contains("new1"), "{msg}");
}

#[test]
fn uncommitted_or_over_limit_batches_never_advance_known_state_or_drop_edits() {
    let mut doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let base = Arc::new(ClipGraphBase::from_prepared(&initial).unwrap());
    let cancelled = Arc::new(AtomicBool::new(false));
    let channel = ClipRefreshChannel::new(cancelled);
    channel.install_base(base);
    let _refresher = ClipRefresher::spawn(channel.clone()).unwrap();

    let slot1 = ClipsSlot {
        scene_id: "s1".into(),
        group_id: "group".into(),
        track_id: "t1".into(),
    };
    let slot2 = ClipsSlot {
        scene_id: "s1".into(),
        group_id: "group".into(),
        track_id: "t2".into(),
    };

    // Edit c1 (loop1) and wait for batch_1, simulating the engine NOT having
    // consumed or committed batch_1 yet (e.g., busy or overwritten / rejected).
    doc.submit(ProjectOperation::Clips(doc.clips_patch(
        ClipsEdit::SetClipText {
            slot: slot1,
            clip_id: "loop1".into(),
            text: "i1 0 1 880".into(),
        },
    )))
    .unwrap()
    .unwrap();
    channel.enqueue(&doc);
    let rev1 = doc.revision();
    let deadline = Instant::now() + Duration::from_secs(5);
    let batch1 = loop {
        if let Some(item) = channel.take_prepared()
            && item.document_revision >= rev1
        {
            break item;
        }
        assert!(Instant::now() < deadline, "batch1 timed out");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(batch1.batch.updates.iter().any(|u| u.clip_id == "loop1"));
    // Intentionally do NOT call channel.record_applied(&batch1.batch) —
    // simulates coalesced overwrite, rejection, or over-limit refusal!

    // Now edit c2 (one1): because batch_1 was never committed, batch_2 MUST
    // still contain BOTH loop1 AND one1 (loop1 must NOT be skipped!).
    doc.submit(ProjectOperation::Clips(doc.clips_patch(
        ClipsEdit::SetClipText {
            slot: slot2,
            clip_id: "one1".into(),
            text: "i2 0 1 660".into(),
        },
    )))
    .unwrap()
    .unwrap();
    channel.enqueue(&doc);
    let rev2 = doc.revision();
    let deadline = Instant::now() + Duration::from_secs(5);
    let batch2 = loop {
        if let Some(item) = channel.take_prepared()
            && item.document_revision >= rev2
        {
            break item;
        }
        assert!(Instant::now() < deadline, "batch2 timed out");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(
        batch2.batch.updates.iter().any(|u| u.clip_id == "loop1"),
        "uncommitted loop1 edit was dropped: {:?}",
        batch2.batch.updates
    );
    assert!(batch2.batch.updates.iter().any(|u| u.clip_id == "one1"));

    // Over-limit plan on batch2 leaves known_state untouched, so loop1's
    // notice stays and loop1 stays prepared on the next edit.
    let graph = ClipGraphState::from_initial(&initial);
    let tight = engine_state(
        vec![],
        vec![],
        ClipLimits {
            bytes: 4 * 1024 * 1024,
            events: 1,
            clips: 16,
            tracks: 16,
        },
    );
    let plan = graph.plan_batch(&batch2.batch, &tight);
    assert!(plan.candidate.is_none());
    assert!(plan.over_limit.is_some());

    // Once the engine actually commits batch2, record_applied advances both
    // fingerprints so a subsequent no-op refresh skips both clips.
    assert!(channel.record_applied(&batch2.batch));
    channel.enqueue(&doc);
    let deadline = Instant::now() + Duration::from_secs(5);
    let batch3 = loop {
        if let Some(item) = channel.take_prepared() {
            break item;
        }
        assert!(Instant::now() < deadline, "batch3 timed out");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(batch3.batch.updates.is_empty());
    assert!(batch3.batch.unchanged_clip_ids.contains("loop1"));
    assert!(batch3.batch.unchanged_clip_ids.contains("one1"));
}

fn prepare_next(channel: &ClipRefreshChannel) {
    assert!(channel.has_waiting());
    let (base, document) = channel.take_next_job().unwrap();
    channel.publish_prepared(channel.prepare(&base, document).unwrap());
}

fn edit_one_shot(doc: &mut ProjectDocument) -> blue_data::project::ProjectChange {
    doc.submit(ProjectOperation::Clips(doc.clips_patch(
        ClipsEdit::SetClipText {
            slot: ClipsSlot {
                scene_id: "s1".into(),
                group_id: "group".into(),
                track_id: "t2".into(),
            },
            clip_id: "one1".into(),
            text: "i2 0 1 660".into(),
        },
    )))
    .unwrap()
    .unwrap()
}

#[test]
fn undo_prepared_during_publish_rechecks_the_acknowledged_graph() {
    let mut doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let channel = ClipRefreshChannel::new(Arc::default());
    channel.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
    let mut graph = ClipGraphState::from_initial(&initial);
    let state = engine_state(vec![], vec![], ClipLimits::default());
    let change = edit_one_shot(&mut doc);
    channel.enqueue(&doc);
    prepare_next(&channel);
    let edit = channel.take_prepared().unwrap();
    let plan = graph.plan_batch(&edit.batch, &state);
    let sent = channel
        .try_publish(&edit, || {
            doc.replay(&change.inverse).unwrap();
            channel.enqueue(&doc);
            prepare_next(&channel);
            assert!(
                channel
                    .prepared
                    .lock()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .batch
                    .unchanged_clip_ids
                    .contains("one1")
            );
            Ok(1)
        })
        .unwrap();
    assert!(matches!(sent, Publication::Applied));
    graph.commit(
        plan.candidate.unwrap(),
        plan.refusals,
        edit.document_revision,
    );
    assert!(channel.take_prepared().is_none());
    assert!(graph.settled_revision() < channel.requested());
    prepare_next(&channel);
    let undo = channel.take_prepared().unwrap();
    let candidate = graph.plan_batch(&undo.batch, &state).candidate.unwrap();
    let restored = candidate
        .score
        .clips
        .iter()
        .find(|clip| clip.clip_id == "one1")
        .unwrap();
    assert_eq!(restored.events[0].pfields[3], 330.);
    assert_eq!(undo.document_revision, doc.revision());
}

#[test]
fn launch_waits_through_fenced_retry_but_stop_cancels_before_dispatch() {
    use super::super::{
        LauncherChange, LauncherCommand, channel,
        worker::{Dispatch, next_command},
    };
    use blue_host::engine::{ClipEntry, ClipGrid};
    use std::collections::VecDeque;

    let mut doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let refresh = ClipRefreshChannel::new(Arc::default());
    refresh.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
    let mut graph = ClipGraphState::from_initial(&initial);
    let state = engine_state(vec![], vec![], ClipLimits::default());
    let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
    pending.try_recv().unwrap();
    handle.latest.state = Some(Arc::new(engine_state(
        vec![],
        vec![],
        ClipLimits::default(),
    )));
    let old = graph.applied_clip_ids["one1"];
    edit_one_shot(&mut doc);
    refresh.enqueue(&doc);
    handle.latest.revision = doc.revision();
    let launch = LauncherCommand::Scene {
        changes: vec![LauncherChange::Play {
            clip_id: "one1".into(),
            entry: ClipEntry::FromStart,
        }],
        grid: ClipGrid::Immediate,
    };
    let mut launches = VecDeque::new();
    let mut reports = VecDeque::new();
    let mut next = |status: &super::super::LauncherStatus| {
        next_command(
            &pending,
            &mut launches,
            &mut reports,
            Some(&refresh),
            status,
        )
        .unwrap()
    };
    handle.queue(&doc, launch.clone()).unwrap();
    assert!(matches!(next(&handle.latest), Dispatch::Deferred));
    prepare_next(&refresh);
    let item = refresh.take_prepared().unwrap();
    let plan = graph.plan_batch(&item.batch, &state);
    // A fenced publish has no acknowledgement and cannot release the launch.
    assert!(matches!(next(&handle.latest), Dispatch::Idle));
    let stop = handle
        .queue(&doc, LauncherCommand::StopAll(ClipGrid::Immediate))
        .unwrap();
    assert!(matches!(next(&handle.latest), Dispatch::Ready(job) if job.id == stop));
    let interrupted = handle.queue(&doc, launch.clone()).unwrap();
    assert!(matches!(next(&handle.latest), Dispatch::Deferred));
    // This Stop enters the inbox while the accepted publish is returning.
    let during = handle
        .queue(&doc, LauncherCommand::StopAll(ClipGrid::Immediate))
        .unwrap();
    let racing = handle.queue(&doc, launch.clone()).unwrap();
    let stop_racing = handle
        .queue(&doc, LauncherCommand::StopAll(ClipGrid::Immediate))
        .unwrap();
    let request = handle.queue(&doc, launch).unwrap();
    handle.latest.bindings = graph
        .commit(
            plan.candidate.unwrap(),
            plan.refusals,
            item.document_revision,
        )
        .into();
    handle.latest.clip_refresh_revision = graph.settled_revision();
    assert_ne!(graph.applied_clip_ids["one1"], old);
    assert!(matches!(next(&handle.latest), Dispatch::Ready(job) if job.id == during));
    // Both commands arrived before the graph settled. No Play may escape.
    assert!(matches!(next(&handle.latest), Dispatch::Deferred));
    assert!(matches!(next(&handle.latest), Dispatch::Ready(job) if job.id == stop_racing));
    assert!(matches!(next(&handle.latest), Dispatch::Deferred));
    assert!(matches!(next(&handle.latest), Dispatch::Ready(job) if job.id == request));
    assert!(matches!(next(&handle.latest), Dispatch::Idle));
    assert!(reports.iter().any(|r| r.result.request == interrupted));
    assert_eq!(reports.back().unwrap().result.request, racing);
    assert_eq!(
        reports.front().unwrap().result.code,
        super::super::ClipResultCode::Cancelled
    );
}

#[test]
fn scoped_stop_uses_published_targets_and_preserves_unrelated_launch_order() {
    use super::super::{
        LauncherChange, LauncherCommand, channel,
        worker::{Dispatch, next_command},
    };
    use blue_host::engine::{ClipEntry, ClipGrid};
    use std::collections::VecDeque;
    let mut doc = doc_with_clips(sample_xml());
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let refresh = ClipRefreshChannel::new(Arc::default());
    refresh.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
    let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
    pending.try_recv().unwrap();
    handle.latest.state = Some(Arc::new(engine_state(
        vec![],
        vec![],
        ClipLimits::default(),
    )));
    edit_one_shot(&mut doc);
    refresh.enqueue(&doc);
    handle.latest.revision = doc.revision();
    let mut launches = VecDeque::new();
    let mut reports = VecDeque::new();
    let mut next = |status: &super::super::LauncherStatus| {
        next_command(
            &pending,
            &mut launches,
            &mut reports,
            Some(&refresh),
            status,
        )
        .unwrap()
    };
    let scene = |change| LauncherCommand::Scene {
        changes: vec![change],
        grid: ClipGrid::Immediate,
    };
    let mut ids = vec![];
    for clip in ["new", "moved", "other"] {
        ids.push(
            handle
                .queue(
                    &doc,
                    scene(LauncherChange::Play {
                        clip_id: clip.into(),
                        entry: ClipEntry::FromStart,
                    }),
                )
                .unwrap(),
        );
        assert!(matches!(next(&handle.latest), Dispatch::Deferred));
    }
    let stop = handle.queue(&doc, scene(LauncherChange::Stop(2))).unwrap();
    assert!(matches!(next(&handle.latest), Dispatch::Ready(job) if job.id == stop));
    handle.latest.bindings = ["new", "moved", "other"]
        .into_iter()
        .zip(1..)
        .map(|(id, track_key)| LauncherBinding {
            clip_id: id.into(),
            track_key,
            instance_id: u64::from(track_key),
            retained_instances: Arc::from([]),
        })
        .collect();
    handle.latest.clip_refresh_revision = doc.revision();
    assert!(matches!(next(&handle.latest), Dispatch::Ready(job) if job.id == ids[0]));
    assert!(matches!(next(&handle.latest), Dispatch::Deferred));
    assert!(matches!(next(&handle.latest), Dispatch::Ready(job) if job.id == ids[2]));
    assert_eq!(reports.front().unwrap().result.request, ids[1]);
}

fn poison<T>(slot: &Mutex<T>) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = slot.lock().unwrap();
        panic!("injected refresh fault");
    }));
    assert!(result.is_err() && slot.is_poisoned());
}

fn fresh_channel(doc: &ProjectDocument) -> Arc<ClipRefreshChannel> {
    let (score, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let channel = ClipRefreshChannel::new(Arc::default());
    channel.install_base(Arc::new(ClipGraphBase::from_prepared(&score).unwrap()));
    channel
}

#[test]
fn failed_wait_retires_refresh_without_recovering_the_queued_document() {
    let channel = ClipRefreshChannel::new(Arc::default());
    let worker = channel.clone();
    let (send, ready) = std::sync::mpsc::channel();
    let waiting = thread::spawn(move || {
        let mut guard = worker.waiting.lock().unwrap();
        send.send(()).unwrap();
        loop {
            let Some(next) = worker.acquire(worker.wake.wait(guard)) else {
                break;
            };
            guard = next;
        }
    });
    ready.recv().unwrap();
    poison(&channel.waiting);
    channel.wake.notify_all();
    waiting.join().unwrap();
    assert!(channel.failed.load(Ordering::Acquire));
    assert!(!channel.cancelled.load(Ordering::Acquire));
    channel.cancel();
    assert_eq!(channel.check(), Err(REFRESH_FAILED));
}

#[test]
fn worker_unwind_outside_locks_blocks_a_prepared_batch_and_pending_retry() {
    let mut doc = doc_with_clips(sample_xml());
    let channel = fresh_channel(&doc);
    edit_one_shot(&mut doc);
    channel.enqueue(&doc);
    prepare_next(&channel);
    let retry = channel.take_prepared().unwrap();
    channel.enqueue(&doc);
    prepare_next(&channel);
    channel.enqueue(&doc);
    let worker = channel.clone();
    let thread = thread::spawn(move || {
        worker.run(|_, _, _| panic!("injected preparation failure"));
    });
    assert!(thread.join().is_err());
    assert!(!channel.waiting.is_poisoned() && !channel.prepared.is_poisoned());
    assert_eq!(channel.check(), Err(REFRESH_FAILED));
    assert!(!channel.current(retry.document_revision));
    assert!(channel.take_prepared().is_none());
    assert!(!channel.record_applied(&retry.batch));
    channel.enqueue(&doc);
    assert!(!channel.has_waiting());
}

#[test]
fn failed_ack_bookkeeping_fences_undo_until_a_fresh_play() {
    let mut doc = doc_with_clips(sample_xml());
    let channel = fresh_channel(&doc);
    let change = edit_one_shot(&mut doc);
    channel.enqueue(&doc);
    prepare_next(&channel);
    let sent = channel.take_prepared().unwrap();
    assert!(channel.current(sent.document_revision));
    let result = channel.try_publish(&sent, || {
        doc.replay(&change.inverse).unwrap();
        channel.enqueue(&doc);
        assert!(!channel.current(sent.document_revision));
        prepare_next(&channel);
        poison(&channel.known_state);
        Ok(1)
    });
    assert!(matches!(result, Err(REFRESH_FAILED)));
    assert!(channel.take_prepared().is_none());
    assert!(!channel.has_base());
    assert!(channel.check().is_err());
    let next = fresh_channel(&doc);
    channel.cancel();
    edit_one_shot(&mut doc);
    next.enqueue(&doc);
    prepare_next(&next);
    let fresh = next.take_prepared().unwrap();
    assert!(next.current(fresh.document_revision));
    assert!(next.record_applied(&fresh.batch));
    next.cancel();
    assert!(next.check().is_ok());
    assert!(!next.current(fresh.document_revision));
    assert!(!next.record_applied(&fresh.batch));
}

#[test]
fn poisoned_prepared_slot_wakes_engine_and_can_never_publish() {
    let mut doc = doc_with_clips(sample_xml());
    let channel = fresh_channel(&doc);
    edit_one_shot(&mut doc);
    channel.enqueue(&doc);
    let (base, document) = channel.take_next_job().unwrap();
    let prepared = channel.prepare(&base, document).unwrap();
    poison(&channel.prepared);
    let (send, woken) = std::sync::mpsc::channel();
    let engine = thread::spawn(move || {
        thread::park();
        let _ = send.send(());
    });
    channel.set_engine_thread(engine.thread().clone());
    channel.publish_prepared(prepared);
    // A deadlock bound only. No elapsed-time assertion.
    let result = woken.recv_timeout(Duration::from_secs(5));
    engine.thread().unpark();
    engine.join().unwrap();
    result.unwrap();
    assert!(channel.failed.load(Ordering::Acquire));
    assert!(channel.take_prepared().is_none());
    assert!(channel.check().is_err());
}

#[test]
fn a_fenced_batch_is_not_retried_after_a_new_edit_or_stop() {
    use blue_host::engine::DeliveryError;
    let mut doc = doc_with_clips(sample_xml());
    let channel = fresh_channel(&doc);
    let change = edit_one_shot(&mut doc);
    channel.enqueue(&doc);
    prepare_next(&channel);
    let first = channel.take_prepared().unwrap();
    let outcome = channel.try_publish(&first, || Err(DeliveryError::Fenced));
    assert!(matches!(
        outcome,
        Ok(Publication::Rejected(DeliveryError::Fenced))
    ));
    doc.replay(&change.inverse).unwrap();
    channel.enqueue(&doc);
    assert!(matches!(
        channel.try_publish(&first, || panic!("stale retry")),
        Ok(Publication::Superseded)
    ));
    prepare_next(&channel);
    let latest = channel.take_prepared().unwrap();
    channel.cancel();
    assert!(matches!(
        channel.try_publish(&latest, || panic!("retry after Stop")),
        Ok(Publication::Superseded)
    ));
}

#[test]
fn piano_roll_edit_and_undo_refresh_only_the_sounding_bin() {
    use blue_data::project::PianoRollEdit;

    let mut doc = doc_with_clips(include_str!(
        "../../../../../../../rust/fixtures/clip-source-piano-roll.blue"
    ));
    let check = |doc: &ProjectDocument| {
        let diagnostics = doc.check_clip_playback("second", Some("two")).unwrap();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    };
    check(&doc);
    let (initial, _) = doc.prepare_clips(false, ClipHost::default()).unwrap();
    let channel = ClipRefreshChannel::new(Arc::default());
    channel.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
    let mut graph = ClipGraphState::from_initial(&initial);
    let sounding = initial
        .clips
        .iter()
        .find(|clip| clip.clip_id == "two")
        .unwrap();
    assert!(sounding.looping);
    let playing = engine_state(
        vec![ClipTrackState {
            track_key: sounding.track_key,
            source: ClipSource::Clip(sounding.instance_id),
            pending: None,
            phase_frames: None,
        }],
        vec![sounding.instance_id],
        ClipLimits::default(),
    );

    let patch = doc.clips_piano_roll_patch(
        ClipsSlot {
            scene_id: "second".into(),
            group_id: "group".into(),
            track_id: "music".into(),
        },
        "two".into(),
        PianoRollEdit::MoveNote {
            index: 0,
            start: 1.,
            octave: 9,
            scale_degree: 0,
        },
    );
    let change = doc
        .submit(ProjectOperation::ClipsPianoRoll(patch))
        .unwrap()
        .unwrap();
    let mut refresh = |doc: &ProjectDocument, edited: bool| {
        check(doc);
        channel.enqueue(doc);
        prepare_next(&channel);
        let item = channel.take_prepared().unwrap();
        assert_eq!(item.document_revision, doc.revision());
        assert!(item.batch.refusals.is_empty());
        assert_eq!(item.batch.updates.len(), 1);
        assert_eq!(item.batch.updates[0].clip_id, "two");
        assert_eq!(
            item.batch.unchanged_clip_ids,
            BTreeSet::from(["one".into(), "text".into()])
        );

        let plan = graph.plan_batch(&item.batch, &playing);
        assert!(plan.refusals.is_empty());
        let candidate = plan.candidate.unwrap();
        assert_eq!(candidate.score.clips.len(), initial.clips.len());
        for original in &initial.clips {
            let current = candidate
                .score
                .clips
                .iter()
                .find(|clip| clip.instance_id == original.instance_id)
                .unwrap();
            assert_eq!(current.clip_id, original.clip_id);
            assert_eq!(current.looping, original.looping);
            assert_eq!(current.track_key, original.track_key);
            if edited && original.clip_id == "two" {
                assert_eq!(current.events.len(), 1);
                assert_eq!(current.events[0].start_beat, 1.);
                assert_eq!(current.events[0].end_beat, 1.5);
                assert!((current.events[0].pfields[3] - 523.251).abs() < 0.001);
            } else {
                assert_eq!(current.events, original.events);
            }
        }
        // Acknowledge the candidate so undo compares against the edited graph.
        assert!(matches!(
            channel.try_publish(&item, || Ok(1)).unwrap(),
            Publication::Applied
        ));
        graph.commit(candidate, plan.refusals, item.document_revision);
    };
    refresh(&doc, true);
    doc.replay(&change.inverse).unwrap();
    refresh(&doc, false);
}
