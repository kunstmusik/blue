//! Tab onto the second line without activating it or committing an edit.
use super::*;
use gpui_kit::base::test_support::snapshots;

pub(super) fn open(
    app: &mut VisualTestAppContext,
    viewport: Size<Pixels>,
    fixture: &Path,
) -> io::Result<AnyWindowHandle> {
    let (main, shell) = mount(
        app,
        viewport,
        ProjectEditor::open(fixture.to_owned(), true).into(),
    )?;
    activate(app, main, &shell, PanelKey::Score)?;
    app.update_window(main, |_, window, cx| {
        let super::super::Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected line project")
        };
        project.clone().update(cx, |project, cx| {
            let groups = project.history().unwrap().document().keyed_score_timeline();
            let item = &groups[0].layers[0].objects[0];
            assert_eq!(item.name, "Control lines");
            project.accept_selection(&Target::Object(item.key.clone()), window, cx);
            assert!(project.inspected_sound_object().is_some());
        });
        window.dispatch_action(PanelKey::ScoreEditor.action(), cx);
    })
    .map_err(io::Error::other)?;
    app.run_until_parked();
    let max = app
        .update_window(main, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            snapshots(window)
                .into_iter()
                .find(|field| {
                    field.visible() && field.label() == Some("Max") && field.value().is_some()
                })
                .expect("gain maximum")
                .bounds()
                .center()
        })
        .map_err(io::Error::other)?;
    app.simulate_click(main, max, Modifiers::default());
    app.simulate_mouse_move(main, point(px(1.), px(1.)), None, Modifiers::default());
    // The inactive row is a raw GPUI button with no Kit snapshot. Match the
    // painted focus border immediately below the editable first row.
    for _ in 0..8 {
        app.simulate_keystrokes(main, "tab");
        app.run_until_parked();
        let focused = app
            .update_window(main, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                let scale = window.scale_factor();
                let row = crate::style::unit(27.).to_pixels(window.rem_size());
                let inside = point(max.x, max.y + row).scale(scale);
                window.painted_quads().iter().any(|q| {
                    q.border_color == Hsla::from(rgb(crate::style::palette::FOCUS))
                        && q.bounds.contains(&inside)
                        && q.content_mask.bounds.intersects(&q.bounds)
                        && q.bounds.size.width > px(180.).scale(scale)
                        && (q.bounds.size.height.0 - row.scale(scale).0).abs() < 1.1
                })
            })
            .map_err(io::Error::other)?;
        if focused {
            app.update_window(main, |_, window, cx| {
                assert!(snapshots(window).iter().any(|field| field.visible()
                    && field.label() == Some("Line Name")
                    && field.value() == Some("gain")));
                let super::super::Playback::Project(project) = &shell.read(cx).playback else {
                    panic!("expected line project")
                };
                assert!(!project.read(cx).history().unwrap().dirty());
            })
            .map_err(io::Error::other)?;
            return Ok(main);
        }
    }
    Err(io::Error::other("Tab did not focus the second line"))
}
