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

fn pitches(document: &ProjectDocument) -> Vec<f64> {
    document
        .to_csd()
        .unwrap()
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != "i1" {
                return None;
            }
            fields.nth(2)?.parse().ok()
        })
        .collect()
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
fn duplicate_foreign_and_transformed_paths_report_an_error() {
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

    let transformed = load(&XML.replace(
        "<name>Nested</name>\n          <timeBehavior>2</timeBehavior>",
        "<name>Nested</name>\n          <timeBehavior>0</timeBehavior>",
    ));
    let target = transformed.keyed_score_timeline()[0].layers[0].objects[1].layers[0].objects[0]
        .target
        .clone()
        .unwrap();
    assert!(
        transformed
            .into_audition_snapshot(&[target])
            .unwrap_err()
            .contains("scaled or repeated")
    );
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
