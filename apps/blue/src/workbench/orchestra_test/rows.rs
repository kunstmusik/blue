//! Real controls drive the same history, file and generation path as Play.
use super::{Playback, XML, click, edit, setup, show};
use crate::{project::ProjectEditor, test_support::open_score};
use gpui_kit::{
    self as gpui, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
};
use std::sync::atomic::Ordering;

fn input(view: &mut VisualTestContext, id: &'static str, value: &str) {
    click(view, id);
    view.simulate_input(value);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
}

pub(super) fn menu(view: &mut VisualTestContext, row: &'static str) {
    let bounds = view.debug_bounds(row).unwrap();
    let at = point(bounds.left() + px(4.), bounds.center().y);
    view.simulate_mouse_move(at, None, Modifiers::default());
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
}

fn add(view: &mut VisualTestContext) {
    click(view, "orchestra-add");
    click(view, "orchestra-add-generic");
}

#[gpui::test]
fn blank_project_can_author_its_first_instrument_and_score(cx: &mut TestAppContext) {
    let blank = include_str!("../../../samples/NewProject.blue");
    let (dir, shell, mut view) = open_score(cx, blank, true);
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    show(&mut view, &shell);
    add(&mut view);
    let id = cx.read(|cx| project.read(cx).instruments()[0].arrangement_id.clone());
    click(&mut view, "instrument-0");
    edit(
        &mut view,
        &project,
        "aTone poscil 0.08, 523\nout aTone, aTone",
    );
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    view.update(|w, cx| {
        let score = shell.read(cx).groups[0].1[0].entity_id().into();
        shell.update(cx, |s, cx| s.show_panel(score, w, cx));
    });
    view.run_until_parked();
    menu(&mut view, "timeline-lane-0-0");
    view.simulate_keystrokes("down enter enter");
    view.run_until_parked();
    view.update(|w, cx| {
        let p = project.read(cx);
        assert_eq!(p.history().unwrap().document().score_targets().len(), 1);
        let input = p.draft.as_ref().unwrap().score.clone();
        input.update(cx, |e, cx| e.set_value(format!("i{id} 0 1"), w, cx));
    });
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.history().unwrap().dirty());
        p.csd().unwrap()
    });
    assert!(saved.contains("poscil 0.08, 523"));
    let score = saved.split_once("<CsScore>").unwrap().1;
    let instrument = format!("i{id}");
    let event = score
        .lines()
        .find(|line| line.split_whitespace().next() == Some(instrument.as_str()))
        .unwrap_or_else(|| panic!("Missing authored score event in {score}"));
    assert_eq!(
        event.split_whitespace().nth(2).unwrap().parse::<f64>(),
        Ok(4.0)
    );
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(reopened.csd().unwrap(), saved);

    // Continue the same New Project through a second authored object, both
    // map editors, project history and a second save.
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    let at = point(lane.left() + px(460.), lane.center().y);
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    view.simulate_keystrokes("down enter down down enter");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).inspected_piano_roll().is_some()));
    let set_first = |view: &mut VisualTestContext, value: &str| {
        view.run_until_parked();
        click(view, "timing-value-0");
        view.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        });
        view.simulate_input(value);
        view.run_until_parked();
        click(view, "timing-map-ok");
    };
    view.dispatch_action(crate::EditTempoMap);
    set_first(&mut view, "108");
    view.dispatch_action(crate::EditMeterMap);
    set_first(&mut view, "7/8");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    let timing = doc.score_timing().unwrap();
    assert_eq!(timing.tempo_points[0].bpm, 108.);
    assert_eq!(
        (timing.meters[0].numerator, timing.meters[0].denominator),
        (7, 8)
    );
    assert_eq!(doc.score_timeline()[0].layers[0].objects.len(), 2);
    assert!(reopened.csd().unwrap().contains("poscil 0.08, 523"));
}

fn author_instrument(cx: &mut TestAppContext) -> String {
    let (dir, shell, mut view) = open_score(cx, XML, true);
    show(&mut view, &shell);
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    let active = cx.read(|cx| project.read(cx).instruments()[0].id.clone());
    add(&mut view);
    let new_key = cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments().len(), 2);
        assert_eq!(p.history().unwrap().undo_label(), Some("Add Instrument"));
        assert_eq!(p.selected_instrument(), Some(active.as_str()));
        p.instruments()[1].id.clone()
    });
    input(&mut view, "instrument-name-1", "Authored Sine");
    input(&mut view, "instrument-id-1", "7");
    click(&mut view, "instrument-1");
    edit(
        &mut view,
        &project,
        "aTone poscil 0.08, 440\nout aTone, aTone",
    );
    view.update(|w, cx| {
        let p = project.read(cx);
        assert_eq!(p.selected_instrument(), Some(new_key.as_str()));
        let input = p.draft.as_ref().unwrap().score.clone();
        input.update(cx, |e, cx| e.set_value("i7 0 0.5", w, cx));
    });
    view.run_until_parked();
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let saved = cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[1].name, "Authored Sine");
        assert_eq!(p.instruments()[1].arrangement_id, "7");
        assert_eq!(p.instruments()[1].id, new_key);
        assert!(!p.history().unwrap().dirty());
        assert_eq!(
            p.history().unwrap().undo_label(),
            Some("Edit score and instrument")
        );
        p.csd().unwrap()
    });
    for _ in 0..4 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.history().unwrap().dirty());
        assert_eq!(p.instruments().len(), 1);
        assert_eq!(p.selected_instrument(), Some(active.as_str()));
    });
    for _ in 0..4 {
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[1].id, new_key);
        assert_eq!(p.csd().unwrap(), saved);
        assert!(!p.history().unwrap().dirty());
    });
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(reopened.instruments()[1].name, "Authored Sine");
    assert_eq!(reopened.instruments()[1].arrangement_id, "7");
    let csd = reopened.csd().unwrap();
    assert_eq!(csd, saved);
    assert!(csd.contains("poscil 0.08, 440"));
    csd.to_string()
}

#[gpui::test]
fn add_name_renumber_compose_and_save_replay_as_four_history_entries(cx: &mut TestAppContext) {
    author_instrument(cx);
}

#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, renders only to a temporary file"]
fn offline_arrangement_plays_the_authored_instrument_after_reopening(cx: &mut TestAppContext) {
    let csd = author_instrument(cx);
    let peak = tone_peak(&csd);
    assert!(
        (2600..=2640).contains(&peak),
        "unexpected sample peak {peak}"
    );
}

pub(super) fn render_pcm(csd: &str) -> Vec<u8> {
    let wave = crate::engine::Player::render_test_wave(csd);
    assert_eq!(&wave[..4], b"RIFF");
    assert_eq!(&wave[8..12], b"WAVE");
    let mut chunks = &wave[12..];
    loop {
        let len = u32::from_le_bytes(chunks[4..8].try_into().unwrap()) as usize;
        if &chunks[..4] == b"data" {
            return chunks[8..8 + len].to_vec();
        }
        chunks = &chunks[8 + len + len % 2..];
    }
}

pub(super) fn tone_peak(csd: &str) -> u16 {
    let samples = render_pcm(csd);
    // Count rising zero crossings on the left channel in the
    // first quarter second of stereo 44.1 kHz, 16-bit PCM.
    let left: Vec<_> = samples
        .as_chunks::<4>()
        .0
        .iter()
        .take(11025)
        .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
        .collect();
    assert_eq!(left.len(), 11025);
    let cycles = left
        .windows(2)
        .filter(|pair| pair[0] <= 0 && pair[1] > 0)
        .count();
    assert!(
        (109..=111).contains(&cycles),
        "unexpected zero crossings {cycles}"
    );
    samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|v| i16::from_le_bytes([v[0], v[1]]).unsigned_abs())
        .max()
        .unwrap()
}

#[gpui::test]
fn sorting_and_enable_follow_the_same_assignment_and_reach_the_render(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx);
    let before = cx.read(|cx| p.read(cx).instruments().to_vec());
    let token = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    input(&mut view, "instrument-id-0", "5");
    assert!(token.load(Ordering::Acquire));
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments()[0], before[1]);
        assert_eq!(p.instruments()[2].id, before[0].id);
        assert_eq!(p.selected_instrument(), Some(before[0].id.as_str()));
        assert_eq!(
            p.history().unwrap().undo_label(),
            Some("Renumber Instrument")
        );
    });
    click(&mut view, "instrument-use-0");
    cx.read(|cx| {
        let p = p.read(cx);
        assert!(!p.instruments()[0].enabled);
        assert_eq!(p.instruments()[0].id, before[1].id);
        assert_eq!(p.selected_instrument(), Some(before[0].id.as_str()));
        assert_eq!(
            p.history().unwrap().undo_label(),
            Some("Disable Instrument")
        );
    });
    for _ in 0..2 {
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
    }
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments(), before);
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn pasted_instrument_is_independent_and_undo_restores_its_key(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx);
    let original = cx.read(|cx| p.read(cx).instruments()[0].clone());
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-copy");
    assert!(!cx.read(|cx| p.read(cx).history().unwrap().dirty()));
    input(&mut view, "instrument-name-0", "Original only");
    edit(&mut view, &p, "; changed after copy");
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    menu(&mut view, "instrument-2");
    click(&mut view, "orchestra-paste");
    let copied = cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments().len(), 4);
        let copied = &p.instruments()[3];
        assert_eq!(copied.arrangement_id, "4");
        assert_eq!(copied.name, original.name);
        assert_eq!(copied.text, original.text);
        assert_ne!(copied.id, original.id);
        assert_eq!(p.history().unwrap().undo_label(), Some("Paste Instrument"));
        copied.clone()
    });
    click(&mut view, "instrument-3");
    menu(&mut view, "instrument-3");
    click(&mut view, "orchestra-remove");
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments().len(), 3);
        assert_eq!(p.selected_instrument(), Some(original.id.as_str()));
        assert_eq!(p.history().unwrap().undo_label(), Some("Remove Instrument"));
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| p.read(cx).instruments()[3].clone()), copied);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| p.read(cx).instruments().len()), 3);
}

#[gpui::test]
fn a_table_paste_respects_id_gaps_and_leaves_focused_text_alone(cx: &mut TestAppContext) {
    use gpui::component::input;
    let (_dir, shell, p, mut view) = setup(cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-copy");
    let shortcut = if cfg!(target_os = "macos") {
        "cmd-v"
    } else {
        "ctrl-v"
    };
    click(&mut view, "orchestra-table");
    view.simulate_keystrokes(shortcut);
    view.run_until_parked();
    // There is no integer strictly between 1 and 2.
    assert_eq!(cx.read(|cx| p.read(cx).instruments().len()), 3);
    input(&mut view, "instrument-id-1", "5");
    click(&mut view, "orchestra-table");
    view.simulate_keystrokes(shortcut);
    view.run_until_parked();
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments().len(), 4);
        assert_eq!(p.instruments()[1].arrangement_id, "2");
        assert_eq!(p.instruments()[1].text, p.instruments()[0].text);
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    view.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("Text paste".into()))
    });
    click(&mut view, "instrument-name-0");
    view.dispatch_action(input::Paste);
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).arrangement_dirty(cx)));
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| p.read(cx).instruments()[0].name.clone()),
        "Text paste"
    );
    click(&mut view, "orchestra-table");
    view.dispatch_action(input::Paste);
    view.run_until_parked();
    assert_eq!(cx.read(|cx| p.read(cx).instruments().len()), 4);
}

#[gpui::test]
fn an_added_instrument_gets_a_strip_routed_to_master(cx: &mut TestAppContext) {
    let blank = include_str!("../../../samples/NewProject.blue");
    let (_dir, shell, mut view) = open_score(cx, blank, true);
    view.simulate_keystrokes("shift-f5");
    view.run_until_parked();
    assert!(view.debug_bounds("mixer-master").is_some());
    // A new project has the strips of its Track and of Master.
    assert!(view.debug_bounds("mixer-strip-1").is_some());
    assert!(view.debug_bounds("mixer-strip-2").is_none());
    show(&mut view, &shell);
    add(&mut view);
    assert!(view.debug_bounds("mixer-strip-2").is_some());
    cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        let p = p.read(cx);
        let channels = p.history().unwrap().document().mixer_snapshot().channels;
        assert_eq!(channels.len(), 3);
        let id = &p.instruments()[0].arrangement_id;
        let added = channels.iter().find(|c| &c.association == id).unwrap();
        assert_eq!(added.output, "Master");
    });
}

#[gpui::test]
fn removing_an_instrument_removes_its_strip_until_undone(cx: &mut TestAppContext) {
    let xml = XML
        .replace("<enabled>false</enabled>", "<enabled>true</enabled>")
        .replace("</mixer>", r#"<channelList list="channels"><channel association="1"><name>Sends</name></channel></channelList></mixer>"#);
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    show(&mut view, &shell);
    let names = |cx: &mut TestAppContext| {
        cx.read(|cx| {
            let Playback::Project(p) = &shell.read(cx).playback else {
                panic!()
            };
            let document = p.read(cx).history().unwrap().document();
            let channels = document.mixer_snapshot().channels;
            channels.into_iter().map(|c| c.name).collect::<Vec<_>>()
        })
    };
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-remove");
    assert!(cx.pending_prompt().is_none());
    assert_eq!(names(cx), ["Master"]);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(names(cx), ["Sends", "Master"]);
}

#[gpui::test]
fn empty_orchestra_acquires_an_editor_and_undo_returns_to_guidance(cx: &mut TestAppContext) {
    let mut xml = XML.to_owned();
    xml.replace_range(
        xml.find("<arrangement>").unwrap()
            ..xml.find("</arrangement>").unwrap() + "</arrangement>".len(),
        "<arrangement/>",
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    show(&mut view, &shell);
    add(&mut view);
    assert!(view.debug_bounds("instrument-body").is_some());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(view.debug_bounds("instrument-info").is_some());
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(view.debug_bounds("instrument-body").is_some());
}

#[gpui::test]
fn starting_another_action_settles_a_changed_cell_before_capturing_its_revision(
    cx: &mut TestAppContext,
) {
    let (_dir, _shell, p, mut view) = setup(cx);
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    click(&mut view, "instrument-name-0");
    view.simulate_input("After click");
    click(&mut view, "instrument-use-1");
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments()[0].name, "After click");
        assert!(!p.instruments()[1].enabled);
    });
    assert!(cx.pending_prompt().is_none());
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-copy");
    click(&mut view, "instrument-name-1");
    view.simulate_input("The other copy");
    menu(&mut view, "instrument-1");
    click(&mut view, "orchestra-copy");
    menu(&mut view, "instrument-2");
    click(&mut view, "orchestra-paste");
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments()[1].name, "The other copy");
        assert_eq!(p.instruments()[3].name, "The other copy");
    });
    click(&mut view, "instrument-name-1");
    view.simulate_input("Before add");
    add(&mut view);
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments()[1].name, "Before add");
        assert_eq!(p.instruments().len(), 5);
    });
}

#[gpui::test]
fn another_buffer_changing_before_blur_leaves_both_edits_recoverable(cx: &mut TestAppContext) {
    let (_dir, shell, p, mut view) = setup(cx);
    view.update(|w, _| w.activate_window());
    view.run_until_parked();
    click(&mut view, "instrument-name-0");
    view.simulate_input("A new name");
    view.run_until_parked();
    view.update(|window, cx| {
        let score = p.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |e, cx| e.set_value("i1 0 1 320", window, cx));
    });
    view.run_until_parked();
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("Press Escape in the instrument field")
    );
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert!(cx.pending_prompt().is_none());
    cx.read(|cx| {
        assert!(shell.read(cx).arrangement_dirty(cx));
        assert!(p.read(cx).pending(cx));
        assert!(!p.read(cx).history().unwrap().dirty());
    });
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| p.read(cx).pending(cx)));
    assert!(cx.read(|cx| shell.read(cx).arrangement_dirty(cx)));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments()[0].name, "A new name");
        assert_eq!(p.history().unwrap().undo_label(), Some("Rename Instrument"));
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn a_context_action_cannot_remove_the_assignment_that_moved_under_it(cx: &mut TestAppContext) {
    use blue_data::project::{ArrangementEdit, ProjectOperation};
    let (_dir, shell, p, mut view) = setup(cx);
    menu(&mut view, "instrument-0");
    assert!(view.debug_bounds("orchestra-remove").is_some());
    view.update(|window, cx| {
        let project = p.read(cx);
        let doc = project.history().unwrap().document();
        let op = ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Renumber {
            target: project.instruments()[0].id.clone(),
            id: "8".into(),
        }));
        shell.update(cx, |s, cx| s.project_command(op.into(), window, cx));
    });
    view.run_until_parked();
    if view.debug_bounds("orchestra-remove").is_some() {
        click(&mut view, "orchestra-remove");
    }
    cx.read(|cx| {
        let p = p.read(cx);
        assert_eq!(p.instruments().len(), 3);
        assert_eq!(p.instruments()[2].arrangement_id, "8");
        assert_eq!(
            p.history().unwrap().undo_label(),
            Some("Renumber Instrument")
        );
    });
}

#[gpui::test]
fn leaving_focused_code_commits_before_the_next_structural_edit(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let before = cx.read(|cx| project.read(cx).instruments()[0].clone());
    view.update(|window, cx| {
        let body = project
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .body
            .clone()
            .unwrap();
        body.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..input.text().len(), cx);
        });
    });
    view.run_until_parked();
    view.simulate_input("; edited body");
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    view.update(|window, cx| window.blur(cx));
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(!p.pending(cx));
        assert_eq!(p.instruments()[0].text.as_deref(), Some("; edited body"));
        assert!(p.history().unwrap().dirty());
    });
    click(&mut view, "instrument-use-0");
    assert!(!cx.has_pending_prompt());
    assert!(!cx.read(|cx| project.read(cx).instruments()[0].enabled));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert!(p.instruments()[0].enabled);
        assert_eq!(p.instruments()[0].text.as_deref(), Some("; edited body"));
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instruments()[0], before);
        assert!(!p.history().unwrap().dirty());
    });
}

#[gpui::test]
fn pending_code_blocks_structural_edits_without_discarding_text(cx: &mut TestAppContext) {
    let (_dir, _shell, p, mut view) = setup(cx);
    edit(&mut view, &p, "; unfinished");
    click(&mut view, "instrument-use-0");
    if let Some((_, message, ..)) = cx.pending_prompt() {
        assert!(message.contains("Finish editing the project text"));
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    cx.read(|cx| {
        let p = p.read(cx);
        assert!(p.pending(cx));
        assert!(p.instruments()[0].enabled);
        assert!(!p.history().unwrap().dirty());
    });
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    click(&mut view, "instrument-use-0");
    cx.read(|cx| {
        let p = p.read(cx);
        assert!(!p.instruments()[0].enabled);
        assert_eq!(p.instruments()[0].text.as_deref(), Some("; unfinished"));
    });
}

#[gpui::test]
fn library_orchestra_paste_keeps_its_row_and_rechecks_the_clipboard(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_host::libraries::LibraryType;

    let (_dir, _shell, project, mut view) = setup(cx);
    let resource = |name: &str| {
        Transfer::detached(
            LibraryType::Instrument,
            name.into(),
            format!(
                r#"<instrument type="blue.orchestra.GenericInstrument">
                      <name>{name}</name><instrumentText>aSignal = 0</instrumentText>
                    </instrument>"#,
            ),
        )
    };

    view.update(|_, cx| library_transfer::copy(resource("First clipboard item"), cx));
    menu(&mut view, "instrument-2");
    let before = cx.read(|cx| project.read(cx).instruments().to_vec());
    view.update(|_, cx| library_transfer::copy(resource("Replacement resource"), cx));
    click(&mut view, "orchestra-paste");
    assert_eq!(
        cx.read(|cx| project.read(cx).instruments().to_vec()),
        before
    );
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    menu(&mut view, "instrument-2");
    click(&mut view, "orchestra-paste");
    let result = cx.read(|cx| {
        let project = project.read(cx);
        assert_eq!(&project.instruments()[..3], before.as_slice());
        let inserted = &project.instruments()[3];
        assert_eq!(inserted.name, "Replacement resource");
        assert_eq!(inserted.arrangement_id, "4");
        assert_eq!(
            project.history().unwrap().undo_label(),
            Some("Paste Instrument")
        );
        inserted.clone()
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| project.read(cx).instruments().to_vec()),
        before
    );
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(
        cx.read(|cx| project.read(cx).instruments()[3].clone()),
        result
    );
}

#[gpui::test]
fn row_import_uses_clicked_anchor_and_preserves_redo_after_a_late_reply(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx);
    click(&mut view, "instrument-1");
    let (original, standalone) = cx.read(|cx| {
        let editor = project.read(cx);
        let rows = editor.instruments();
        let standalone = editor
            .history()
            .unwrap()
            .document()
            .copy_library_instrument(&rows[1].id)
            .unwrap();
        (rows.to_vec(), standalone)
    });
    let path = dir.path().join("copy.binstr");
    std::fs::write(&path, standalone.xml()).unwrap();
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-import");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    let added = cx.read(|cx| {
        let editor = project.read(cx);
        let rows = editor.instruments();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0], original[0]);
        assert_eq!(rows[2..], original[1..]);
        assert_eq!(editor.selected_instrument(), Some(original[1].id.as_str()));
        let added = &rows[1];
        assert_eq!(added.arrangement_id, "4");
        assert_eq!(added.text, original[1].text);
        assert_ne!(added.id, original[1].id);
        assert_eq!(
            editor.history().unwrap().undo_label(),
            Some("Import Instrument")
        );
        added.clone()
    });
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    menu(&mut view, "instrument-0");
    click(&mut view, "orchestra-import");
    assert!(cx.did_prompt_for_paths());
    edit(&mut view, &project, "; new draft while chooser is open");
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        assert_eq!(editor.instruments(), original);
        assert_eq!(editor.selected_instrument(), Some(original[1].id.as_str()));
        assert!(editor.pending(cx));
        assert!(!editor.prompt_active());
        let history = editor.history().unwrap();
        assert_eq!(history.redo_label(), Some("Import Instrument"));
        assert!(!history.dirty());
    });
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    cx.read(|cx| assert_eq!(project.read(cx).instruments()[1], added));
}

#[gpui::test]
fn instrument_file_dropped_on_the_arrangement_adds_a_copy(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = open_score(cx, XML, true);
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        p.clone()
    });
    show(&mut view, &shell);
    let ids = |cx: &TestAppContext| {
        cx.read(|cx| {
            project
                .read(cx)
                .instruments()
                .iter()
                .map(|row| row.arrangement_id.clone())
                .collect::<Vec<_>>()
        })
    };
    let before = ids(cx);
    let good = dir.path().join("voice.binstr");
    std::fs::write(&good, "<instrument type=\"blue.orchestra.GenericInstrument\"><name>Voice</name><instrumentText>out a1</instrumentText></instrument>").unwrap();
    use crate::workbench::file_drop::{
        CHANGED,
        tests::{drop_files_then_edit, said},
    };
    for (name, content) in [
        ("broken.binstr", "<instrument"),
        ("other.binstr", "<udo/>"),
        ("empty.binstr", ""),
        ("a.xml", "<a/>"),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        crate::test_support::drop_files(&mut view, "orchestra-table", &[path]);
        assert_eq!(ids(cx), before, "{name}");
        said(&mut view, cx, "");
    }
    drop_files_then_edit(
        &mut view,
        &shell,
        "orchestra-table",
        std::slice::from_ref(&good),
    );
    said(&mut view, cx, CHANGED);
    // Only the other edit's instrument arrived.
    assert_eq!(ids(cx).len(), before.len() + 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(ids(cx), before);
    crate::test_support::drop_files(&mut view, "orchestra-table", std::slice::from_ref(&good));
    assert_eq!(ids(cx).len(), before.len() + 1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(ids(cx), before);
    // A project prompt blocks the edit although nothing changed.
    let kept = ids(cx);
    view.update(|_, cx| {
        project.update(cx, |project, cx| {
            project.begin_prompt(cx).unwrap();
        })
    });
    crate::test_support::drop_files(&mut view, "orchestra-table", std::slice::from_ref(&good));
    said(&mut view, cx, crate::workbench::file_drop::PENDING);
    assert_eq!(ids(cx), kept);
}
