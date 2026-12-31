//! Display two saved grouping choices without requesting a port scan or
//! committing an import. See rust/parity/desktop-audit/midi.mjs for the matching renderer preview.
use super::*;
use crate::settings;
use gpui_kit::component::WindowExt;

#[derive(Clone, Copy)]
pub(super) enum Case {
    Settings(bool),
    Preview(bool),
    InvalidInstrument,
}

impl Case {
    pub(super) const ALL: [Self; 5] = [
        Self::Settings(false),
        Self::Settings(true),
        Self::Preview(false),
        Self::Preview(true),
        Self::InvalidInstrument,
    ];
    pub(super) fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Settings(false) => ("MidiTrack", "settings-midi"),
            Self::Settings(true) => ("MidiSoundObject", "settings-midi"),
            Self::Preview(false) => ("ImportTrack", "midi-preview"),
            Self::InvalidInstrument => ("InvalidInstrument", "midi-zero-instrument"),
            Self::Preview(true) => ("ImportSoundObject", "midi-preview"),
        }
    }

    pub(super) fn open(
        self,
        app: &mut VisualTestAppContext,
        viewport: Size<Pixels>,
        fixture: &Path,
    ) -> io::Result<AnyWindowHandle> {
        let sound_object = matches!(self, Self::Settings(true) | Self::Preview(true));
        let defaults = settings::Defaults {
            midi_import_sound_object: sound_object,
            ..Default::default()
        };
        let profile = fixture.with_file_name("midi-settings.json");
        fs::write(
            &profile,
            serde_json::to_vec(&serde_json::json!({"version":1,"defaults":defaults}))?,
        )?;
        app.update(|cx| {
            settings::install_at(profile, cx);
            assert_eq!(settings::current(cx).midi_import_sound_object, sound_object);
        });
        if matches!(self, Self::Settings(_)) {
            let handle = app
                .open_offscreen_window(viewport, |window, cx| {
                    let view = settings::audit_midi(window, cx);
                    let content = document_content(view, cx);
                    cx.new(|cx| gpui::component::Root::new(content, window, cx))
                })
                .map_err(io::Error::other)?;
            app.run_until_parked();
            return Ok(handle.into());
        }
        // Format 0, 96 PPQ. Channel 1 plays beat 0–1, channel 2 beat 1–2.
        let path = fixture.with_file_name("duet.mid");
        let bytes=b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x1c\
                     \0\xff\x03\x04Duet\0\x90\x3c\x64\x60\x80\x3c\0\0\x91\x40\x64\x60\x81\x40\0\0\xff\x2f\0";
        fs::write(&path, bytes)?;
        let preview = blue_host::midi_import::preview_file(&path).map_err(io::Error::other)?;
        assert_eq!(preview.streams().len(), 2);
        let (handle, shell) = mount(
            app,
            viewport,
            ProjectEditor::open(fixture.to_owned(), true).into(),
        )?;
        app.update_window(handle, |_, window, cx| {
            shell.update(cx, |owner, cx| {
                owner.show_midi_import_preview(
                    preview,
                    path.parent().unwrap().to_owned(),
                    window,
                    cx,
                )
            });
            assert!(window.has_active_dialog(cx));
        })
        .map_err(io::Error::other)?;
        app.run_until_parked();
        if matches!(self, Self::InvalidInstrument) {
            let field = |app: &mut VisualTestAppContext, expected: &str, error: bool| {
                app.update_window(handle, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    assert!(window.has_active_dialog(cx));
                    let fields = gpui::base::test_support::snapshots(window);
                    let instrument = fields
                        .iter()
                        .find(|field| {
                            field.visible() && field.label() == Some("Instrument ID for 0:0")
                        })
                        .expect("instrument ID");
                    assert_eq!(instrument.value(), Some(expected));
                    let submit =
                        gpui::base::test_support::find(window, &[], &"midi-import-submit".into())
                            .unwrap();
                    assert!(submit.visible());
                    let warning = Hsla::from(rgb(crate::style::palette::WARNING));
                    assert_eq!(
                        window.painted_quads().iter().any(|q| {
                            q.border_color == warning
                                && q.bounds.size.width > px(500.).scale(window.scale_factor())
                                && q.content_mask.bounds.intersects(&q.bounds)
                        }),
                        error
                    );
                    (instrument.bounds().center(), submit.bounds().center())
                })
                .map_err(io::Error::other)
            };
            let (at, _) = field(app, "1", false)?;
            app.simulate_click(handle, at, Modifiers::default());
            app.simulate_keystrokes(handle, "cmd-a");
            app.simulate_input(handle, "0");
            app.run_until_parked();
            let (_, submit) = field(app, "0", false)?;
            app.simulate_click(handle, submit, Modifiers::default());
            app.run_until_parked();
            field(app, "0", true)?;
            app.simulate_mouse_move(handle, point(px(1.), px(1.)), None, Modifiers::default());
        }
        Ok(handle)
    }
}
