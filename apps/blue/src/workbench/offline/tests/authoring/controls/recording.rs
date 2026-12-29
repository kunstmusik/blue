//! Import through the existing Track and trim the same excerpt as the exchange study.
use super::{
    Entity, FIRST, ProjectDocument, ProjectEditor, TestAppContext, VisualTestContext, click,
    context_menu, field, fs, keys, point, px, read, shortcut, test_support,
};
use blue_data::{project::AudioClipSpeedMode, time::TimeValue};
use std::path::Path;

const MEDIA: &str = "media/source.wav";

pub(super) fn consent(
    cx: &mut TestAppContext,
    view: &mut VisualTestContext,
    project: &Entity<ProjectEditor>,
    dir: &Path,
) {
    assert!(cx.read(|cx| project.read(cx).track_audio_root().is_none()));
    view.simulate_prompt_answer("Choose Folder…");
    view.run_until_parked();
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![dir.to_owned()])
    });
    view.run_until_parked();
    let root = dir.canonicalize().unwrap();
    cx.read(|cx| assert_eq!(project.read(cx).track_audio_root(), Some(root.as_path())));
}

fn add(view: &mut VisualTestContext) {
    // Just beyond the four-beat Pattern, on the original empty Track.
    let pattern = view.debug_bounds(FIRST).unwrap();
    let lane = view.debug_bounds("timeline-lane-1-0").unwrap();
    let at = point(pattern.right() + px(4.), lane.center().y);
    assert!(lane.contains(&at));
    context_menu(view, at);
    click(view, "score-add-audio-clip");
}

pub(super) fn author(
    cx: &mut TestAppContext,
    view: &mut VisualTestContext,
    project: &Entity<ProjectEditor>,
    dir: &Path,
) {
    let external = test_support::project_dir();
    let source = external.path().join("source.wav");
    super::super::exchange::recording(&source);
    click(view, "timeline-snap-toggle");
    let xml = |doc: &ProjectDocument| doc.project().unwrap().save_xml();
    let before = read(view, project, xml);
    let timeline = ProjectDocument::keyed_score_timeline;
    let empty = read(view, project, timeline);
    assert!(empty[1].layers[0].clips.is_empty());
    assert!(cx.read(|cx| project.read(cx).track_audio_root().is_none()));
    add(view);
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert!(!cx.did_prompt_for_paths());
    assert!(cx.read(|cx| project.read(cx).track_audio_root().is_none()));
    assert_eq!(read(view, project, xml), before);
    assert!(!dir.join(MEDIA).exists());

    add(view);
    consent(cx, view, project, dir);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![source.clone()])
    });
    view.run_until_parked();
    assert!(fs::read(dir.join(MEDIA)).unwrap() == fs::read(source).unwrap());
    drop(external);
    let added = read(view, project, timeline);
    assert_eq!(added[1].layers[0].clips.len(), 1);
    assert_eq!(added[1].layers[0].clips[0].start_beat, Some(4.));
    shortcut(view, "z");
    assert_eq!(read(view, project, timeline), empty);
    assert_eq!(read(view, project, xml), before);
    shortcut(view, "shift-z");
    assert_eq!(read(view, project, timeline), added);
    click(view, "timeline-snap-toggle");

    click(view, "timeline-clip-1-0-0");
    shortcut(view, "shift-e");
    keys(view, "shift-escape");
    field(view, "track-clip-source-in", "0.125");
    field(view, "track-clip-source-out", "0.625");
    keys(view, "shift-escape");
    shortcut(view, "1");
    read(view, project, check);
}

pub(super) fn check(doc: &ProjectDocument) {
    let groups = doc.keyed_score_timeline();
    assert_eq!(groups[1].kind, "tracks");
    let [clip] = groups[1].layers[0].clips.as_slice() else {
        panic!("expected one recording on the original Track")
    };
    assert_eq!(clip.start_beat, Some(4.));
    assert_eq!(clip.duration_beats, Some(0.5));
    let details = doc.track_clip_details(&clip.key.to_opaque_id()).unwrap();
    assert_eq!(details.start, TimeValue::Beats(4.));
    assert_eq!(details.duration, TimeValue::Seconds(0.5));
    assert_eq!(details.recording_duration_seconds, Some(1.));
    assert_eq!(clip.media.path, MEDIA);
    assert_eq!(clip.media.source_start_seconds, 0.125);
    assert_eq!(clip.media.source_end_seconds, Some(0.625));
    assert_eq!(clip.media.speed_mode, AudioClipSpeedMode::Original);
    assert!(!clip.media.looping && !clip.media.reverse);
}
