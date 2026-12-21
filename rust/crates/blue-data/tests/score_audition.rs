use blue_data::project::{
    CsdOptions, HostReply, HostRequest, ProjectDocument, ProjectOperation, StructureEdit,
};

const XML: &str = include_str!("../../../fixtures/targets.blue");
const TRACK_XML: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "score-audition.blue", "audition-test");
    assert!(report.ok, "{report:?}");
    document
}

fn range(document: &ProjectDocument) -> (f64, f64, bool) {
    let xml = document.project().unwrap().checked_save_xml().unwrap();
    let parsed = roxmltree::Document::parse(&xml).unwrap();
    let property = |name| {
        parsed
            .root_element()
            .children()
            .find(|child| child.has_tag_name(name))
            .unwrap()
            .text()
            .unwrap()
    };
    (
        property("renderStartTime").parse().unwrap(),
        property("renderEndTime").parse().unwrap(),
        property("loopRendering").parse().unwrap(),
    )
}

fn events(document: &ProjectDocument) -> Vec<(f64, f64, f64)> {
    score_events(&document.to_csd().unwrap())
}

fn score_events(csd: &str) -> Vec<(f64, f64, f64)> {
    csd.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != "i1" {
                return None;
            }
            Some((
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
            ))
        })
        .collect()
}

fn pitches(document: &ProjectDocument) -> Vec<f64> {
    events(document)
        .into_iter()
        .map(|(_, _, pitch)| pitch)
        .collect()
}

fn phrase(start: f64, duration: f64) -> String {
    format!(
        r#"<soundObject type="GenericScore"><name>Selected</name>
        <startTime>{start}</startTime><subjectiveDuration>{duration}</subjectiveDuration>
        <score>i1 0 {duration} 550 0.2</score></soundObject>"#
    )
}

fn poly(start: f64, duration: f64, behavior: &str, repeat: Option<f64>, children: &str) -> String {
    let repeat = repeat.map_or_else(String::new, |point| {
        format!("<repeatPoint>{point}</repeatPoint>")
    });
    format!(
        r#"<soundObject type="PolyObject"><name>Container</name>
        <startTime>{start}</startTime><subjectiveDuration>{duration}</subjectiveDuration>
        <timeBehavior>{behavior}</timeBehavior>{repeat}
        <soundLayer name="Inner" muted="true" solo="true">{children}</soundLayer></soundObject>"#
    )
}

fn nested_selection(source: ProjectDocument, parents: usize) -> Result<ProjectDocument, String> {
    let timeline = source.keyed_score_timeline();
    let mut object = &timeline[0].layers[0].objects[0];
    for _ in 0..parents {
        object = &object.layers[0].objects[0];
    }
    source.into_audition_snapshot(&[object.target.clone().unwrap()])
}

fn replace_score(objects: &str) -> ProjectDocument {
    let (head, _) = XML.split_once("<score>").unwrap();
    load(&format!(
        r#"{head}<score><soundObject type="PolyObject">
        <soundLayer name="Root">{objects}</soundLayer></soundObject></score></blueData>"#
    ))
}

#[test]
fn selected_nested_phrase_uses_absolute_range_and_skips_unselected_bad_score() {
    let source = load(
        &XML.replace("i1 0 2 440 0.2", "not-a-note")
            .replace("name=\"Layer 1\"", "name=\"Layer 1\" muted=\"true\"")
            .replace(
                "name=\"Inner\"",
                "name=\"Inner\" muted=\"true\" solo=\"true\"",
            )
            .replace(
                "</blueData>",
                "<loopRendering>true</loopRendering></blueData>",
            ),
    );
    let original = source.project().unwrap().checked_save_xml().unwrap();
    let timeline = source.keyed_score_timeline();
    let nested = &timeline[0].layers[0].objects[1].layers[0].objects[0];
    let audition = source
        .clone()
        .into_audition_snapshot(&[nested.target.clone().unwrap()])
        .unwrap();
    let retained = audition.keyed_score_timeline();
    assert_eq!(retained[0].layers[0].objects.len(), 1);
    let layer = &retained[0].layers[0].objects[0].layers[0];
    assert!(!retained[0].layers[0].muted && !layer.muted && !layer.solo);
    assert_ne!(layer.objects[0].key, nested.key);
    assert_eq!(range(&audition), (2., 4., false));
    assert_eq!(pitches(&audition), [550.]);
    assert_ne!(audition.document_id(), source.document_id());
    assert_eq!(
        source.project().unwrap().checked_save_xml().unwrap(),
        original
    );
}

#[test]
fn selected_siblings_and_covered_descendants_play_once_in_timeline_order() {
    let source = load(XML);
    let timeline = source.keyed_score_timeline();
    let group = &timeline[0];
    let objects = &group.layers[0].objects;
    let root_leaf = objects[0].target.clone().unwrap();
    let parent = objects[1].key.to_opaque_id();
    let child = objects[1].layers[0].objects[0].target.clone().unwrap();
    let audition = source
        .clone()
        .into_audition_snapshot(&[child.clone(), parent, root_leaf])
        .unwrap();
    assert_eq!(range(&audition), (0., 4., false));
    assert_eq!(pitches(&audition), [440., 550.]);

    let root = source
        .into_audition_snapshot(&[child, group.key.to_opaque_id()])
        .unwrap();
    assert_eq!(range(&root), (0., 4., false));
    assert_eq!(pitches(&root), [440., 550.]);
}

#[test]
fn duplicate_and_foreign_paths_report_an_error() {
    let source = load(XML);
    let timeline = source.keyed_score_timeline();
    let id = timeline[0].layers[0].objects[0].target.clone().unwrap();
    assert!(
        source
            .clone()
            .into_audition_snapshot(&[])
            .unwrap_err()
            .contains("requires")
    );
    assert!(
        source
            .clone()
            .into_audition_snapshot(&[id.clone(), id.clone()])
            .unwrap_err()
            .contains("duplicate")
    );
    assert!(
        load(XML)
            .into_audition_snapshot(&[id])
            .unwrap_err()
            .contains("different document")
    );
}

#[test]
fn scaled_selection_uses_original_sibling_span_and_full_local_source() {
    let children = format!(
        r#"{}<soundObject type="PythonObject"><startTime>7</startTime>
        <subjectiveDuration>1</subjectiveDuration><pythonCode>unselected</pythonCode>
        </soundObject>"#,
        phrase(3., 1.)
    );
    let source = replace_score(&poly(10., 4., "SCALE", None, &children));
    let original = source.project().unwrap().checked_save_xml().unwrap();
    let timeline = source.keyed_score_timeline();
    let parent = &timeline[0].layers[0].objects[0];
    let selected = &parent.layers[0].objects[0];

    let audition = source
        .clone()
        .into_audition_snapshot(&[selected.target.clone().unwrap()])
        .unwrap();
    assert_eq!(range(&audition), (11.5, 12., false));
    assert_eq!(events(&audition), [(0., 0.5, 550.)]);
    let playback = audition
        .clone()
        .compile_playback_with_host(
            false,
            &Default::default(),
            CsdOptions::default(),
            &mut |request| panic!("unselected source requested host: {request:?}"),
        )
        .unwrap();
    assert_eq!(score_events(&playback.playback.csd_text), [(0., 0.5, 550.)]);
    let snapshot_xml = audition.project().unwrap().checked_save_xml().unwrap();
    assert!(!snapshot_xml.contains("unselected"));
    assert_ne!(audition.document_id(), source.document_id());
    assert_eq!(source.revision(), 0);
    assert_eq!(
        source.project().unwrap().checked_save_xml().unwrap(),
        original
    );
}

#[test]
fn default_repeat_period_tracks_the_original_child_span() {
    let children = format!("{}{}", phrase(1., 1.), phrase(5., 1.));
    let source = replace_score(&poly(2., 12., "REPEAT", None, &children));
    let audition = nested_selection(source, 1).unwrap();
    assert_eq!(range(&audition), (3., 10., false));
    assert_eq!(events(&audition), [(0., 1., 550.), (6., 1., 550.)]);
}

#[test]
fn repeat_clips_at_period_boundaries_and_the_partial_last_cycle() {
    let source = replace_score(&poly(0., 9., "REPEAT", Some(4.), &phrase(0.5, 5.)));
    let audition = nested_selection(source, 1).unwrap();
    assert_eq!(range(&audition), (0.5, 9., false));
    assert_eq!(
        events(&audition),
        [(0., 3.5, 550.), (4., 3.5, 550.), (8., 0.5, 550.)]
    );
}

#[test]
fn classic_repeat_keeps_late_overhang_through_unscaled_ancestors() {
    let inner = poly(0., 9., "REPEAT_CLASSIC", Some(4.), &phrase(10., 1.));
    let source = replace_score(&poly(6., 9., "NONE", None, &inner));
    let audition = nested_selection(source, 2).unwrap();
    assert_eq!(range(&audition), (16., 21., false));
    assert_eq!(events(&audition), [(0., 1., 550.), (4., 1., 550.)]);
    // The expanded overlap window is transient. The authored duration still
    // determines the repeat and is the value serialized for each ancestor.
    let saved = audition.project().unwrap().checked_save_xml().unwrap();
    let xml = roxmltree::Document::parse(&saved).unwrap();
    assert_eq!(
        xml.descendants()
            .filter(|node| node.has_tag_name("subjectiveDuration"))
            .filter_map(|node| node.first_element_child()?.text()?.parse::<f64>().ok())
            .filter(|beats| *beats == 9.)
            .count(),
        2,
        "{saved}"
    );
}

#[test]
fn classic_parent_tail_uses_individual_inner_cycles() {
    let inner = poly(0., 6., "REPEAT", Some(2.), &phrase(0., 1.));
    let source = replace_score(&poly(8., 7., "REPEAT_CLASSIC", Some(4.), &inner));
    let audition = nested_selection(source, 2).unwrap();
    assert_eq!(range(&audition), (8., 15., false));
    assert_eq!(
        events(&audition),
        [0., 2., 4., 4., 6.].map(|start| (start, 1., 550.))
    );
}

#[test]
fn classic_tail_stops_at_the_first_incomplete_selected_occurrence() {
    let children = format!("{}{}", phrase(0.5, 3.5), phrase(1., 1.));
    let source = replace_score(&poly(2., 7., "REPEAT_CLASSIC", Some(4.), &children));
    let timeline = source.keyed_score_timeline();
    let targets: Vec<_> = timeline[0].layers[0].objects[0].layers[0]
        .objects
        .iter()
        .map(|object| object.target.clone().unwrap())
        .collect();
    let audition = source.into_audition_snapshot(&targets).unwrap();
    assert_eq!(range(&audition), (2.5, 6., false));
    assert_eq!(events(&audition), [(0., 3.5, 550.), (0.5, 1., 550.)]);
}

#[test]
fn fractional_classic_cycles_keep_the_same_accumulated_offsets() {
    let source = replace_score(&poly(0., 1., "REPEAT_CLASSIC", Some(0.1), &phrase(0., 0.2)));
    let audition = nested_selection(source, 1).unwrap();
    assert!((range(&audition).1 - 1.1).abs() < 1e-12);
    let events = events(&audition);
    assert_eq!(events.len(), 10);
    assert!((events[9].0 - 0.9).abs() < 1e-12);
}

#[test]
fn repeated_selection_can_have_no_playable_span() {
    for (behavior, duration, start, length) in [
        ("REPEAT", 12., 4., 1.),
        ("REPEAT", 3., 3., 1.),
        ("REPEAT", 0., 0., 1.),
        ("REPEAT_CLASSIC", 4., 1., 5.),
    ] {
        let source = replace_score(&poly(
            0.,
            duration,
            behavior,
            Some(4.),
            &phrase(start, length),
        ));
        assert!(
            nested_selection(source, 1)
                .unwrap_err()
                .contains("no playable render range")
        );
    }
}

#[test]
fn selected_parent_counts_once_per_repeat_even_with_a_covered_child() {
    let inner = poly(0., 1., "NONE", None, &phrase(0., 1.));
    let source = replace_score(&poly(0., 8192., "REPEAT", Some(1.), &inner));
    let timeline = source.keyed_score_timeline();
    let parent = &timeline[0].layers[0].objects[0].layers[0].objects[0];
    let child = &parent.layers[0].objects[0];
    let parent = parent.key.to_opaque_id();
    for selection in [
        vec![parent.clone()],
        vec![parent, child.target.clone().unwrap()],
    ] {
        let audition = source.clone().into_audition_snapshot(&selection).unwrap();
        assert_eq!(range(&audition), (0., 8192., false));
        let rendered = events(&audition);
        assert_eq!(rendered.len(), 8192);
        assert_eq!(rendered.last(), Some(&(8191., 1., 550.)));
    }
}

#[test]
fn selected_parent_window_uses_authored_duration_with_a_late_child() {
    let inner = poly(4., 1., "NONE", None, &phrase(0., 1.));
    let source = replace_score(&poly(0., 1., "NONE", None, &inner));
    let timeline = source.keyed_score_timeline();
    let parent = &timeline[0].layers[0].objects[0];
    let child = &parent.layers[0].objects[0];
    for selection in [
        vec![parent.key.to_opaque_id()],
        vec![parent.key.to_opaque_id(), child.key.to_opaque_id()],
    ] {
        let audition = source.clone().into_audition_snapshot(&selection).unwrap();
        assert_eq!(range(&audition), (0., 1., false));
        let retained = audition.keyed_score_timeline();
        let outer_layer = &retained[0].layers[0].objects[0].layers[0];
        let inner_layer = &outer_layer.objects[0].layers[0];
        assert!(!outer_layer.muted && !outer_layer.solo);
        assert!(!inner_layer.muted && !inner_layer.solo);
        assert_eq!(inner_layer.objects.len(), 1);
    }
}

#[test]
fn repeat_projection_honors_compiler_work_boundary() {
    for duration in [8192., 8193.] {
        let source = replace_score(&poly(0., duration, "REPEAT", Some(1.), &phrase(0., 1.)));
        let result = nested_selection(source, 1);
        if duration == 8192. {
            assert_eq!(range(&result.unwrap()), (0., 8192., false));
        } else {
            assert!(result.unwrap_err().contains("8192 candidate events"));
        }
    }
}

#[test]
fn selected_voices_keep_master_mute_and_mixer_tail() {
    let xml = include_str!("../../../fixtures/automation-gain.blue")
        .replace("<level>-6</level>", "<level>-6</level><muted>true</muted>")
        .replace("<extraRenderTime>0", "<extraRenderTime>1.5");
    let doc = load(&xml);
    let targets = doc.score_targets();
    let snapshot = doc
        .into_audition_snapshot(&[targets[0].id.clone()])
        .unwrap();
    let saved = snapshot.project().unwrap().checked_save_xml().unwrap();
    let root = roxmltree::Document::parse(&saved).unwrap();
    let master = root
        .descendants()
        .find(|n| {
            n.has_tag_name("channel")
                && n.children()
                    .any(|c| c.has_tag_name("name") && c.text() == Some("Master"))
        })
        .unwrap();
    assert!(
        master
            .children()
            .any(|n| n.has_tag_name("muted") && n.text() == Some("true"))
    );
    assert_eq!(range(&snapshot), (0., 7.5, false));
}

#[test]
fn clip_preview_keeps_its_excerpt_clock_and_skips_other_track_items() {
    for (timing, duration, end) in [
        (
            "mode=\"original\"",
            "<subjectiveDuration type=\"SECONDS\"><totalSeconds>0.5</totalSeconds></subjectiveDuration>",
            7.,
        ),
        (
            "mode=\"sync\" sourceBpm=\"480\"",
            "<duration>4</duration>",
            10.,
        ),
        (
            "mode=\"repitch\" sourceBpm=\"480\"",
            "<duration>4</duration>",
            10.,
        ),
    ] {
        let xml = TRACK_XML
            .replace(
                "<name>Second Mono clip</name><audioFile>mono.wav</audioFile><numChannels>1</numChannels><startTime>6</startTime><duration>1</duration>",
                &format!(
                    "<name>Second Mono clip</name><audioFile>selected.wav</audioFile><numChannels>1</numChannels><startTime>6</startTime>{duration}<fileStart>0.25</fileStart><audioTiming version=\"1\" {timing} endSeconds=\"0.75\"/><fadeIn>0.1</fadeIn><fadeOut>0.15</fadeOut>"
                ),
            )
            .replace(
                "<startTime>4</startTime><subjectiveDuration>1</subjectiveDuration><score>i1 0 1</score>",
                "<startTime>6</startTime><subjectiveDuration>1</subjectiveDuration><score>not-a-note</score>",
            );
        let source = load(&xml);
        let original = source.project().unwrap().checked_save_xml().unwrap();
        let timeline = source.keyed_score_timeline();
        let selected = &timeline[0].layers[0].clips[1];
        let key = selected.key.to_opaque_id();
        assert_eq!(selected.slot, 2);
        let snapshot = source
            .clone()
            .into_audition_snapshot(std::slice::from_ref(&key))
            .unwrap();
        let retained = snapshot.keyed_score_timeline();
        let [group] = retained.as_slice() else {
            panic!("preview should retain only the selected Track group");
        };
        let [track] = group.layers.as_slice() else {
            panic!("preview should retain only the selected Track");
        };
        assert!(track.objects.is_empty());
        let [clip] = track.clips.as_slice() else {
            panic!("preview should retain only the requested AudioClip");
        };
        assert_eq!(clip.slot, 0);
        assert_eq!(clip.media, selected.media);
        assert_eq!(clip.start_beat, Some(6.));
        assert_ne!(clip.key, selected.key);
        assert_eq!(range(&snapshot), (6., end, false));
        assert_eq!(source.revision(), 0);
        assert_eq!(
            source.project().unwrap().checked_save_xml().unwrap(),
            original
        );

        let mut requests = vec![];
        let plan = snapshot
            .compile_playback_with_host(
                false,
                &Default::default(),
                CsdOptions::default(),
                &mut |request| {
                    requests.push(request);
                    Ok(HostReply::Audio {
                        path: "/verified/selected.wav".into(),
                        channels: 1,
                        sample_rate: 44100,
                        frames: 44100,
                    })
                },
            )
            .unwrap();
        assert_eq!(
            requests,
            [HostRequest::Audio {
                path: "selected.wav".into(),
            }]
        );
        let csd = plan.playback.csd_text;
        assert!(csd.contains("/verified/selected.wav"));
        assert!(csd.contains("aFadeIn limit aClipTime / 0.1"));
        assert!(csd.contains("aFadeOut limit"));
        let event = if end == 7. {
            "\t0.0\t1\t0.25\t0\t0.5"
        } else {
            assert!(csd.contains("SRecording, 0.25, 0, 1"));
            "\t0.0\t4\t0\t2"
        };
        assert!(
            csd.lines()
                .any(|line| line.starts_with('i') && line.ends_with(event)),
            "{csd}"
        );
    }
}

#[test]
fn clip_preview_rejects_mixed_foreign_and_removed_targets() {
    let (head, rest) = TRACK_XML.split_once("<mixer ").unwrap();
    let (_, tail) = rest.split_once("</mixer>").unwrap();
    let mut source = load(&format!("{head}{tail}"));
    let timeline = source.keyed_score_timeline();
    let track = &timeline[0].layers[0];
    let clip = track.clips[1].key.to_opaque_id();
    let object = track.objects[0].key.to_opaque_id();
    assert!(
        source
            .clone()
            .into_audition_snapshot(&[object, clip.clone()])
            .unwrap_err()
            .contains("individually")
    );
    assert!(
        load(TRACK_XML)
            .into_audition_snapshot(std::slice::from_ref(&clip))
            .unwrap_err()
            .contains("Invalid AudioClip target")
    );
    let change = source
        .submit(ProjectOperation::Structure(source.structure_patch(
            StructureEdit::RemoveLayer {
                layer: track.key.to_opaque_id(),
            },
        )))
        .unwrap()
        .unwrap();
    assert!(
        source
            .clone()
            .into_audition_snapshot(std::slice::from_ref(&clip))
            .unwrap_err()
            .contains("Missing AudioClip target")
    );
    source.replay(&change.inverse).unwrap();
    let snapshot = source.into_audition_snapshot(&[clip]).unwrap();
    assert_eq!(
        snapshot.keyed_score_timeline()[0].layers[0].clips[0].name,
        "Second Mono clip"
    );
}
