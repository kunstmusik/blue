//! Exercise Sine dialogs without accepting changes or opening a native sheet.
use super::*;
use gpui_kit::{
    base::test_support::{find, snapshots},
    component::{WindowExt, input::InputState},
};

#[derive(Clone, Copy)]
pub(super) enum Case {
    Ruler,
    Tempo,
    Meter,
    Keep,
    Color,
    Revert,
}

impl Case {
    pub(super) const ALL: [Self; 6] = [
        Self::Ruler,
        Self::Tempo,
        Self::Meter,
        Self::Keep,
        Self::Color,
        Self::Revert,
    ];

    pub(super) fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Ruler => ("Ruler", "sine-ruler"),
            Self::Tempo => ("Tempo", "tempo-105"),
            Self::Meter => ("Meter", "meter-9-8"),
            Self::Keep => ("Keep", "tempo-discard"),
            Self::Color => ("Color", "tab-orange"),
            Self::Revert => ("Revert", "revert-cancel"),
        }
    }

    pub(super) fn open(
        self,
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
        let draw = |app: &mut VisualTestAppContext| {
            app.update_window(main, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .map_err(io::Error::other)
        };
        draw(app)?;
        let click = |app: &mut VisualTestAppContext, id: &'static str| -> io::Result<()> {
            let at = app
                .update_window(main, |_, window, _| {
                    let button =
                        find(window, &[], &id.into()).unwrap_or_else(|| panic!("Missing {id}"));
                    assert!(button.visible());
                    button.bounds().center()
                })
                .map_err(io::Error::other)?;
            app.simulate_click(main, at, Modifiers::default());
            app.run_until_parked();
            draw(app)
        };
        match self {
            Self::Ruler => {
                click(app, "timeline-ruler-menu")?;
                app.simulate_keystrokes(main, "end up up up up enter");
                app.run_until_parked();
                draw(app)?;
                app.update_window(main, |_, window, cx| {
                    assert!(window.has_active_dialog(cx));
                    assert!(
                        snapshots(window)
                            .iter()
                            .any(|entry| entry.role() == Some(Role::Dialog)
                                && entry.label() == Some("Ruler Configuration"))
                    );
                    assert_eq!(
                        find(window, &[], &"score-ruler-enabled".into())
                            .unwrap()
                            .checked(),
                        Some(false)
                    );
                })
                .map_err(io::Error::other)?;
            }
            Self::Tempo | Self::Keep | Self::Meter => {
                let (label, value) = if matches!(self, Self::Meter) {
                    app.dispatch_action(main, crate::EditMeterMap);
                    ("Time signature for row 1", "9/8")
                } else {
                    app.dispatch_action(main, crate::EditTempoMap);
                    ("Tempo BPM for row 1", "105")
                };
                app.run_until_parked();
                draw(app)?;
                app.simulate_keystrokes(main, "cmd-a");
                app.simulate_input(main, value);
                app.run_until_parked();
                draw(app)?;
                app.update_window(main, |_, window, cx| {
                    assert!(window.has_active_dialog(cx));
                    assert!(snapshots(window).iter().any(|field| {
                        field.label() == Some(label)
                            && field.value() == Some(value)
                            && field.visible()
                            && field.focused() == Some(true)
                    }));
                })
                .map_err(io::Error::other)?;
                if matches!(self, Self::Keep) {
                    click(app, "timing-map-cancel")?;
                    app.update_window(main, |_, window, _| {
                        let keep = find(window, &[], &"draft-keep-editing".into()).unwrap();
                        assert!(keep.visible());
                        assert_eq!(keep.focused(), Some(true));
                    })
                    .map_err(io::Error::other)?;
                }
            }
            Self::Color => {
                app.update_window(main, |_, window, cx| {
                    let input = cx.new(|cx| InputState::new(window, cx).default_value("#467db6"));
                    let picker =
                        cx.new(|cx| crate::color_picker::ColorPicker::new(input, window, cx));
                    window.open_dialog(cx, move |dialog, window, _| {
                        crate::style::dialog(dialog)
                            .centered()
                            .close_button(false)
                            .w(crate::style::unit(274.).to_pixels(window.rem_size()))
                            .child(picker.clone())
                    });
                })
                .map_err(io::Error::other)?;
                app.run_until_parked();
                draw(app)?;
                // Kit focuses the first preset when the frame opens.
                app.simulate_keystrokes(main, "tab");
            }
            Self::Revert => {
                app.update_window(main, |_, window, cx| {
                    let reply = crate::prompt::confirm_revert(window, cx);
                    cx.spawn(async move |_| {
                        assert!(!reply.await);
                    })
                    .detach();
                    assert!(window.has_active_prompt());
                })
                .map_err(io::Error::other)?;
            }
        }
        app.run_until_parked();
        draw(app)?;
        app.read(|cx| {
            let super::super::Playback::Project(project) = &shell.read(cx).playback else {
                panic!("project")
            };
            assert!(!project.read(cx).history().unwrap().dirty());
        });
        Ok(main)
    }
}

// Raw GPUI preset divs have no Kit snapshot. Check the actual focus color
// on both sides of a substantial orange span on multiple interior scanlines.
// A neighboring focused swatch can supply one edge, but never both.
pub(super) fn assert_orange_focus(pixels: &[u8], width: u32, scale: f32) {
    let rgb = |p: &[u8]| u32::from_be_bytes([0, p[0], p[1], p[2]]);
    let focused = |p: &[u8]| rgb(p) == crate::style::palette::FOCUS;
    let margin = (6. * scale).ceil() as usize;
    let rows = pixels
        .chunks_exact(width as usize * 4)
        .filter(|row| {
            let orange = |p: &[u8]| rgb(p) == crate::color_picker::PRESETS[1];
            let Some(start) = row.chunks_exact(4).position(orange) else {
                return false;
            };
            let end = start
                + row[start * 4..]
                    .chunks_exact(4)
                    .take_while(|p| orange(p))
                    .count();
            end - start >= 16
                && row[..start * 4].rchunks_exact(4).take(margin).any(focused)
                && row[end * 4..].chunks_exact(4).take(margin).any(focused)
        })
        .take(8)
        .count();
    assert_eq!(rows, 8, "expected a focus ring on the second color preset");
}
