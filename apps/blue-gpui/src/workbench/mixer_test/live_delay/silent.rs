//! A disabled duplicate has authored identity before its first audio owner.
//! Feed a silent Subchannel using Add Send, then bypass and resume the copy.
use super::*;
use blue_data::project::{MixerEdit, MixerTap, ProjectDocument, ProjectOperation};

fn silent_room(tap: MixerTap) -> String {
    // One exact binary cycle takes 524,288 frames, longer than the study.
    let xml = occupied::study(tap)
        .replace("aSlow phasor 46.875", "aSlow phasor 0.091552734375")
        .replace("aPulse * 0.5 - aWitness", "aPulse * 0.5 + aWitness");
    assert!(xml.contains("aSlow phasor 0.091552734375"));
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "silent.blue", "study").ok);
    let [source, room, master] = doc.mixer_snapshot().channels.try_into().unwrap();
    let send = match tap {
        MixerTap::Pre => &source.pre[1],
        MixerTap::Post => &source.post[1],
    };
    let delay = master.post[0].id.clone();
    for edit in [
        MixerEdit::RemoveEntry {
            target: send.id.clone(),
        },
        MixerEdit::MoveEntryTo {
            target: delay.clone(),
            channel: room.id,
            tap,
            index: 0,
        },
        MixerEdit::SetEntryEnabled {
            target: delay,
            enabled: false,
        },
    ] {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
    }
    doc.project().unwrap().checked_save_xml().unwrap()
}

#[gpui::test]
fn silent_subchannel_pre(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Pre, false);
}

#[gpui::test]
fn silent_subchannel_post(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Post, false);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn silent_subchannel_pre_playback(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Pre, true);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced file capture only"]
fn silent_subchannel_post_playback(cx: &mut TestAppContext) {
    exercise(cx, MixerTap::Post, true);
}

fn exercise(cx: &mut TestAppContext, tap: MixerTap, play: bool) {
    let (original, second, trim) = match tap {
        MixerTap::Pre => (
            "mixer-entry-1-pre-0",
            "mixer-entry-1-pre-1",
            "mixer-entry-0-pre-0",
        ),
        MixerTap::Post => (
            "mixer-entry-1-post-0",
            "mixer-entry-1-post-1",
            "mixer-entry-0-post-0",
        ),
    };
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &silent_room(tap), original);
    let initial = mixer(cx, &project);
    let entries = |snapshot: &blue_data::project::MixerSnapshot, strip: usize| match tap {
        MixerTap::Pre => snapshot.channels[strip].pre.clone(),
        MixerTap::Post => snapshot.channels[strip].post.clone(),
    };
    let source = entries(&initial, 0);
    let room = entries(&initial, 1);
    assert_eq!(source.len(), 1);
    assert_eq!(room.len(), 1);
    assert!(!room[0].enabled);
    assert!(initial.channels[2].post.is_empty());
    let base = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let path = dir.path().join("silent.pcm");
    let playing = play.then(|| Performance::start(&shell, &mut view, &path));
    let check = |step: u32, cursor: usize, label| {
        assert_history(cx, &project, cursor != 0, label);
        let at = cx.read(|cx| project.read(cx).history().unwrap().position());
        assert_eq!(at.revision, base + step);
        assert_eq!(at.cursor, cursor);
    };

    insertion::command(&mut view, original, "mixer-duplicate");
    check(1, 1, Some("Duplicate Project Effect"));
    let copied = mixer(cx, &project);
    let mut pair = entries(&copied, 1);
    assert_eq!(pair.len(), 2);
    assert_eq!(pair[0], room[0]);
    assert_ne!(pair[1].id, pair[0].id);
    assert_eq!(pair[1].name, pair[0].name);
    assert!(!pair[1].enabled);
    let trim_key = source[0].id.clone();
    let copy_key = pair[1].id.clone();
    let assert_owners = |view: &mut VisualTestContext, pass: &Performance, copy: Option<bool>| {
        let mut expected = vec![(trim_key.clone(), true)];
        if let Some(enabled) = copy {
            expected.push((copy_key.clone(), enabled));
        }
        let owners = view.update(|_, cx| pass.player.read(cx).installed_mixer_processors());
        assert_eq!(owners, expected);
    };
    if let Some(pass) = &playing {
        let unchanged = format!("Live mixer revision {} · audio unchanged", base + 1);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            drive(&mut view);
            if view.update(|_, cx| {
                let player = pass.player.read(cx);
                assert!(
                    player.active() && player.runs_score(&pass.token) && Instant::now() < deadline,
                    "waiting for {unchanged}: {}",
                    player.messages()
                );
                player.messages().contains(&unchanged)
            }) {
                break;
            }
        }
        assert_owners(&mut view, pass, None);
    }
    let settle = |view: &mut VisualTestContext, pass: &Performance, audible: u32, enabled: bool| {
        let frame = occupied::settled_frame(pass, view, base + audible + 1, audible);
        assert_owners(view, pass, Some(enabled));
        frame
    };

    insertion::command(&mut view, second, "mixer-toggle-entry");
    check(2, 2, Some("Enable Mixer Entry"));
    let enabled = mixer(cx, &project);
    pair[1].enabled = true;
    assert_eq!(entries(&enabled, 1), pair);
    assert_eq!(entries(&enabled, 0), source);
    let activation = playing
        .as_ref()
        .map(|pass| settle(&mut view, pass, 1, true));

    insertion::command(&mut view, trim, "mixer-add-send");
    click(&mut view, "mixer-send-choice-0");
    check(3, 3, Some("Add Send"));
    let fed = mixer(cx, &project);
    let routed = entries(&fed, 0);
    assert_eq!(routed.len(), 2);
    assert_eq!(routed[0], source[0]);
    assert!(routed[1].enabled);
    assert_eq!(routed[1].name, initial.channels[1].name);
    let send = routed[1].send.as_ref().unwrap();
    assert_eq!(send.amount, 1.);
    assert_eq!(send.destination.as_ref(), Some(&initial.channels[1].id));
    assert!(send.issue.is_none() && !send.amount_automated);
    assert_eq!(entries(&fed, 1), pair);
    let first_input = playing
        .as_ref()
        .map(|pass| settle(&mut view, pass, 2, true));

    insertion::command(&mut view, second, "mixer-toggle-entry");
    check(4, 4, Some("Bypass Mixer Entry"));
    let bypassed = mixer(cx, &project);
    assert_eq!(entries(&bypassed, 0), routed);
    assert_eq!(entries(&bypassed, 1), entries(&copied, 1));
    let bypass = playing
        .as_ref()
        .map(|pass| settle(&mut view, pass, 3, false));

    insertion::command(&mut view, second, "mixer-toggle-entry");
    check(5, 5, Some("Enable Mixer Entry"));
    assert_eq!(mixer(cx, &project), fed);
    if let Some(pass) = playing {
        let resume = settle(&mut view, &pass, 4, true);
        pass.finish(&mut view, 10.1);
        occupied::reference::silent::verify(
            &path,
            tap == MixerTap::Pre,
            [
                activation.unwrap(),
                first_input.unwrap(),
                bypass.unwrap(),
                resume,
            ],
        );
    }

    // Exercise history only after capturing the complete resumed tail.
    for (i, (key, cursor, label, expected)) in [
        ("z", 4, Some("Bypass Mixer Entry"), &bypassed),
        ("z", 3, Some("Add Send"), &fed),
        ("z", 2, Some("Enable Mixer Entry"), &enabled),
        ("z", 1, Some("Duplicate Project Effect"), &copied),
        ("z", 0, None, &initial),
        ("shift-z", 1, Some("Duplicate Project Effect"), &copied),
        ("shift-z", 2, Some("Enable Mixer Entry"), &enabled),
        ("shift-z", 3, Some("Add Send"), &fed),
        ("shift-z", 4, Some("Bypass Mixer Entry"), &bypassed),
        ("shift-z", 5, Some("Enable Mixer Entry"), &fed),
    ]
    .into_iter()
    .enumerate()
    {
        project_key(&mut view, key);
        check(6 + i as u32, cursor, label);
        assert_eq!(&mixer(cx, &project), expected);
    }
    let (disk, restored) =
        occupied::save_reopen_disk(cx, &project, &mut view, dir.path(), "Enable Mixer Entry");
    // Compare with the authored pair, independently of the XML writer.
    // The two definitions sound identical even if their switches are swapped.
    let restored_pair = entries(&restored, 1);
    assert_eq!(restored_pair.len(), 2);
    assert!(!restored_pair[0].enabled && restored_pair[1].enabled);
    for (actual, expected) in restored_pair.iter().zip(&pair) {
        assert_eq!(actual.name, expected.name);
        assert!(actual.send.is_none());
    }
    let restored_source = entries(&restored, 0);
    assert_eq!(restored_source.len(), 2);
    assert!(restored_source[1].enabled);
    let restored_send = restored_source[1].send.as_ref().unwrap();
    assert_eq!(
        restored_send.destination.as_ref(),
        Some(&restored.channels[1].id)
    );
    assert_eq!(restored_send.amount, 1.);
    assert!(restored_send.issue.is_none() && !restored_send.amount_automated);
    if play {
        occupied::reference::silent::verify_disk(&disk, tap == MixerTap::Pre);
    }
}
