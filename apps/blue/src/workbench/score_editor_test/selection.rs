//! Workbench integration beyond the timeline's pointer/keyboard tests.
use super::super::timeline::{ClipboardCommand, ScoreClipboardRequest as Request, SelectScores};
use super::*;
use std::sync::atomic::Ordering;

fn sibling_layers() -> String {
    let template = crate::test_support::UNTITLED;
    let start = template.find("<soundLayer ").unwrap();
    let end = template.find("</soundLayer>").unwrap() + "</soundLayer>".len();
    let second = template[start..end]
        .replace("Layer 1", "Layer 2")
        .replace("Sine Melody", "Other")
        .replace("293.66", "111.25");
    format!("{}{second}{}", &template[..end], &template[end..])
}

fn posting(
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
    event: impl FnOnce(&mut gpui::Context<super::super::Timeline>),
) {
    view.update(|_, cx| {
        let timeline = shell.read(cx).timeline.clone().unwrap();
        timeline.update(cx, |_, cx| event(cx));
    });
    view.run_until_parked();
}

fn request(project: &Entity<ProjectEditor>, request: Request, cx: &gpui::App) -> ClipboardCommand {
    let editor = project.read(cx);
    let base = &editor.transport().unwrap().patch;
    ClipboardCommand {
        document: base.document.clone(),
        revision: base.revision,
        targets: editor.score_selection().to_vec(),
        request,
    }
}

#[gpui::test]
fn cut_and_paste_keep_selection_on_their_history_steps(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &sibling_layers(), true);
    let (original, ids, layer, player) = cx.read(|cx| {
        let doc = document(&project, cx);
        let ids: Vec<_> = doc
            .score_targets()
            .into_iter()
            .rev()
            .map(|t| t.id)
            .collect();
        let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
        (
            doc.project().unwrap().save_xml(),
            ids,
            layer,
            shell.read(cx).player.clone(),
        )
    });
    assert_eq!(ids.len(), 2);
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    posting(&shell, &mut view, |cx| cx.emit(SelectScores(ids.clone())));
    let active = |cx: &gpui::App| project.read(cx).score_selection().to_vec();
    assert_eq!(cx.read(active), ids);
    let stale = cx.read(|cx| request(&project, Request::Delete, cx));
    let copy = cx.read(|cx| request(&project, Request::Copy, cx));
    posting(&shell, &mut view, |cx| cx.emit(copy));
    assert!(cx.read(|cx| project.read(cx).has_score_clipboard()));
    assert!(!token.load(Ordering::Acquire));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));

    let cut = cx.read(|cx| request(&project, Request::Cut, cx));
    posting(&shell, &mut view, |cx| cx.emit(cut));
    assert!(token.load(Ordering::Acquire));
    assert!(cx.read(active).is_empty());
    assert!(cx.read(|cx| document(&project, cx).score_targets().is_empty()));
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Cut Score Objects")
    );

    let paste = cx.read(|cx| {
        request(
            &project,
            Request::Paste {
                layer,
                start: 2.,
                generation: crate::workbench::library_transfer::generation(cx),
            },
            cx,
        )
    });
    posting(&shell, &mut view, |cx| cx.emit(paste));
    let pasted = cx.read(active);
    assert_eq!(pasted.len(), 2);
    assert!(pasted.iter().all(|key| !ids.contains(key)));
    history_command(&shell, Command::Save, &mut view);
    let saved = cx.read(|cx| document(&project, cx).project().unwrap().save_xml());
    posting(&shell, &mut view, |cx| {
        cx.emit(SelectScores(vec![pasted[1].clone()]))
    });
    history_command(&shell, Command::Undo, &mut view);
    assert!(cx.read(active).is_empty());
    history_command(&shell, Command::Undo, &mut view);
    assert_eq!(cx.read(active), ids);
    assert_eq!(
        cx.read(|cx| project.read(cx).selected_score().unwrap().to_owned()),
        ids[0]
    );
    assert_eq!(
        cx.read(|cx| document(&project, cx).project().unwrap().save_xml()),
        original
    );
    posting(&shell, &mut view, |cx| cx.emit(stale));
    assert_eq!(cx.read(active), ids);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    history_command(&shell, Command::Redo, &mut view);
    assert!(cx.read(active).is_empty());
    history_command(&shell, Command::Redo, &mut view);
    assert_eq!(cx.read(active), pasted);
    assert_eq!(
        cx.read(|cx| document(&project, cx).project().unwrap().save_xml()),
        saved
    );
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn pending_text_rejects_a_prepared_cut_and_commits_before_a_group_switch(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, &sibling_layers(), true);
    let ids = cx.read(|cx| {
        document(&project, cx)
            .score_targets()
            .into_iter()
            .map(|s| s.id)
            .collect::<Vec<_>>()
    });
    posting(&shell, &mut view, |cx| cx.emit(SelectScores(ids.clone())));
    let buffer = cx.read(|cx| project.read(cx).draft.as_ref().unwrap().score.clone());
    view.update(|window, cx| buffer.update(cx, |e, cx| e.set_value("draft", window, cx)));
    view.run_until_parked();
    let cut = cx.read(|cx| request(&project, Request::Cut, cx));
    posting(&shell, &mut view, |cx| cx.emit(cut));
    assert!(!cx.read(|cx| project.read(cx).has_score_clipboard()));
    posting(&shell, &mut view, |cx| {
        cx.emit(SelectScores(vec![ids[1].clone()]))
    });
    assert!(!cx.has_pending_prompt());
    cx.read(|cx| {
        let editor = project.read(cx);
        assert_eq!(editor.score_selection(), &ids[1..]);
        assert_ne!(editor.draft.as_ref().unwrap().score, buffer);
        assert!(!editor.pending(cx));
        assert!(editor.history().unwrap().dirty());
        assert_eq!(document(&project, cx).score_targets()[0].text, "draft");
    });
}
