//! Non-playing comparison of Mixer moves, Send menus and chain focus.
use super::*;
use blue_data::project::MixerTap;

#[derive(PartialEq)]
pub(super) enum Study {
    Move,
    Send,
    Focus,
}

pub(super) const STUDY: &str = include_str!("../../../../../rust/fixtures/live-delay.blue");

pub(super) const SEND_STUDY: &str =
    include_str!("../../../../../rust/fixtures/live-send-study.blue");

pub(super) fn capture(
    app: &mut VisualTestAppContext,
    handle: AnyWindowHandle,
    shell: &Entity<Workbench>,
    folder: &Path,
    study: Study,
    mut record: impl FnMut(&str, f32, u32, u32) -> io::Result<()>,
) -> io::Result<()> {
    let snapshot = |app: &VisualTestAppContext| {
        app.read(|cx| {
            let super::super::Playback::Project(project) = &shell.read(cx).playback else {
                panic!("project")
            };
            project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .mixer_snapshot()
        })
    };
    let mut moved = snapshot(app);
    if study == Study::Move {
        moved.channels[1].post.swap(0, 1);
    }
    let chain = |app: &VisualTestAppContext, tap| {
        app.read(|cx| {
            shell
                .read(cx)
                .mixer
                .as_ref()
                .unwrap()
                .read(cx)
                .audit_chain(usize::from(study == Study::Move), tap)
        })
    };
    let draw = |app: &mut VisualTestAppContext| {
        app.update_window(handle, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.scale_factor()
        })
        .map_err(io::Error::other)
    };
    draw(app)?;
    let mut save = |app: &mut VisualTestAppContext, name: &str| -> io::Result<()> {
        let scale = draw(app)?;
        let image = app.capture_screenshot(handle).map_err(io::Error::other)?;
        let png = tempfile::Builder::new()
            .suffix(".png")
            .tempfile_in(folder)?;
        image.save(png.path()).map_err(io::Error::other)?;
        png.persist_noclobber(folder.join(format!("{name}.png")))?;
        record(name, scale, image.width(), image.height())
    };
    let (scroll, rows, post) = chain(app, MixerTap::Post);
    if study == Study::Focus {
        let (_, pre, pre_focus) = chain(app, MixerTap::Pre);
        let at = pre.bounds().center();
        assert!(scroll.bounds().contains(&at));
        app.simulate_click(handle, at, Modifiers::default());
        assert!(
            app.update_window(handle, |_, window, _| pre_focus.is_focused(window))
                .map_err(io::Error::other)?
        );
        save(app, "Pre")?;
        for _ in 0..16 {
            app.simulate_keystrokes(handle, "tab");
            draw(app)?;
            if app
                .update_window(handle, |_, window, _| post.is_focused(window))
                .map_err(io::Error::other)?
            {
                let list = rows.bounds();
                assert!(
                    scroll.bounds().top() <= list.top()
                        && list.bottom() <= scroll.bounds().bottom()
                );
                return save(app, "Post");
            }
        }
        return Err(io::Error::other("Tab did not reach the source Post chain"));
    }
    if study == Study::Send {
        // Keep a separate view of the idle stereo meters. Opening the
        // Send chooser scrolls past them in a shallow bottom dock.
        scroll.set_offset(point(px(0.), -scroll.max_offset().y * 0.5));
        save(app, "Meters")?;
    }
    scroll.scroll_to_bottom();
    draw(app)?;
    save(app, "Mixer")?;
    let row = |index| rows.bounds_for_item(index).unwrap().center() + rows.offset();
    let first = row(0);
    if study == Study::Send {
        let mods = Modifiers::default();
        app.simulate_mouse_move(handle, first, None, mods);
        app.simulate_click(handle, first, mods);
        app.simulate_keystrokes(handle, "alt-m");
        return save(app, "Chooser");
    }
    let target = row(1) + point(px(0.), px(5.));
    assert!(scroll.bounds().contains(&first) && scroll.bounds().contains(&target));
    let mods = Modifiers::default();
    app.simulate_mouse_move(handle, first, None, mods);
    app.simulate_click(handle, first, mods);
    save(app, "Selected")?;
    app.simulate_mouse_down(handle, first, MouseButton::Left, mods);
    app.simulate_mouse_move(
        handle,
        first + point(px(10.), px(0.)),
        MouseButton::Left,
        mods,
    );
    app.simulate_mouse_move(handle, target, MouseButton::Left, mods);
    assert!(app.read(|cx| cx.has_active_drag()));
    save(app, "Hover")?;
    app.simulate_mouse_up(handle, target, MouseButton::Left, mods);
    save(app, "Moved")?;
    assert_eq!(snapshot(app), moved);
    app.simulate_keystrokes(handle, "alt-m");
    save(app, "Chooser")
}
