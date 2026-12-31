//! Inspect a source coordinate independently of clip playback and trim previews.
use super::super::{Action, Request, Scope, Selection, SoundObjectEditor, State};
use super::Viewport;
use crate::style::{BlueButton, BlueTypography, TextRole, palette, unit};
use blue_data::project::AudioClipEdit;
use blue_host::AudioWaveform;
use gpui_kit::{
    component::{ActiveTheme, Disableable, Sizable, Size as ButtonSize, button::Button},
    *,
};
use std::{ops::Range, sync::Arc};

fn last_frame(rate: u32, duration: f64) -> Option<u64> {
    ((duration * f64::from(rate)).round() as u64).checked_sub(1)
}

pub(super) fn frame_at(
    x: Pixels,
    bounds: Bounds<Pixels>,
    visible: &Range<f64>,
    rate: u32,
    duration: f64,
) -> Option<u64> {
    let last = last_frame(rate, duration)?;
    if bounds.size.width <= px(0.) || visible.start >= visible.end {
        return None;
    }
    let fraction = f64::from(x - bounds.left()) / f64::from(bounds.size.width);
    let second = visible.start + fraction.clamp(0., 1.) * (visible.end - visible.start);
    Some(((second * f64::from(rate)).round() as u64).min(last))
}

pub(super) fn paint(
    second: f64,
    bounds: Bounds<Pixels>,
    visible: &Range<f64>,
    window: &mut Window,
) {
    if second < visible.start
        || second > visible.end
        || visible.start >= visible.end
        || bounds.size.width < px(1.)
    {
        return;
    }
    let fraction = ((second - visible.start) / (visible.end - visible.start)) as f32;
    let x = (bounds.left() + bounds.size.width * fraction).min(bounds.right() - px(1.));
    window.paint_quad(fill(
        Bounds::new(point(x, bounds.top()), size(px(1.), bounds.size.height)),
        rgb(palette::WARNING),
    ));
}

#[derive(Clone)]
pub(super) struct Target {
    selection: Selection,
    presentation: u64,
    wave: Arc<AudioWaveform>,
    viewport: Viewport,
    frame: Option<u64>,
}

impl Target {
    pub(super) fn new(state: &State, presentation: u64, wave: Arc<AudioWaveform>) -> Self {
        Self {
            selection: state.selection.clone(),
            presentation,
            wave,
            viewport: state.viewport,
            frame: state.cursor_frame,
        }
    }

    fn scope(&self, editor: &SoundObjectEditor, window: &Window, cx: &App) -> Option<Scope> {
        let state = editor.track_clip.as_ref()?;
        if !window.is_window_active()
            || state.range_drag.is_some()
            || state.viewport != self.viewport
            || editor.inspector_pending
            || editor.track_field_pending(cx)
            || editor.project.read(cx).project_code_composing(cx)
        {
            return None;
        }
        editor.waveform_scope(&self.selection, self.presentation, &self.wave, window, cx)
    }

    pub(super) fn press(
        &self,
        editor: &mut SoundObjectEditor,
        pos: Point<Pixels>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<SoundObjectEditor>,
    ) {
        // Handle and slip presses are consumed by the canvas before bubbling here.
        let duration = self.wave.duration_seconds;
        if bounds.contains(&pos)
            && self.scope(editor, window, cx).is_some()
            && let Some(frame) = frame_at(
                pos.x,
                bounds,
                &self.viewport.range(duration),
                self.wave.sample_rate,
                duration,
            )
            && let Some(state) = &mut editor.track_clip
        {
            window.focus(&state.wave_focus, cx);
            state.cursor_frame = Some(frame);
            cx.stop_propagation();
            window.prevent_default();
            cx.notify();
        }
    }

    pub(super) fn key(
        &self,
        editor: &mut SoundObjectEditor,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<SoundObjectEditor>,
    ) {
        let key = event.keystroke.key.as_str();
        if !matches!(key, "left" | "right" | "d")
            || event.keystroke.modifiers != Modifiers::none()
            || !editor
                .track_clip
                .as_ref()
                .is_some_and(|state| state.wave_focus.is_focused(window))
        {
            return;
        }
        cx.stop_propagation();
        window.prevent_default();
        if key == "d" {
            if !event.is_held {
                self.apply(editor, window, cx);
            }
            return;
        }
        let rate = self.wave.sample_rate;
        let duration = self.wave.duration_seconds;
        if self.scope(editor, window, cx).is_none() {
            return;
        }
        if let Some(last) = last_frame(rate, duration)
            && let Some(state) = &mut editor.track_clip
        {
            let initial = (state.clip.media.source_start_seconds * f64::from(rate)).round() as u64;
            let frame = state.cursor_frame.unwrap_or(initial).min(last);
            let next = if key == "left" {
                frame.saturating_sub(1)
            } else {
                (frame + 1).min(last)
            };
            state.cursor_frame = Some(next);
            let visible = state.viewport.range(duration);
            let second = next as f64 / f64::from(rate);
            if second < visible.start || second > visible.end {
                let span = visible.end - visible.start;
                state.viewport.start = (second - span / 2.).clamp(0., (duration - span).max(0.));
            }
            cx.notify();
        }
    }

    fn edit(&self, state: &State) -> Option<AudioClipEdit> {
        let media = &state.clip.media;
        let frame = self.frame?;
        let rate = self.wave.sample_rate;
        if frame > last_frame(rate, self.wave.duration_seconds)? || state.cursor_frame != self.frame
        {
            return None;
        }
        let start_seconds = frame as f64 / f64::from(rate);
        let limit = state.recording_duration()?;
        if start_seconds == media.source_start_seconds
            || start_seconds >= limit
            || media.source_start_seconds >= limit
        {
            return None;
        }
        if let Some(end) = media.source_end_seconds {
            // The model accepts rounded numeric entries up to 1 µs beyond the
            // stored duration and clamps them. A downbeat must never move Out.
            if end > limit || end < (frame + 1) as f64 / f64::from(rate) {
                return None;
            }
        } else if !media.looping {
            return None;
        }
        Some(AudioClipEdit::SetSourceRange {
            start_seconds,
            end_seconds: media.source_end_seconds,
        })
    }

    fn apply(
        &self,
        editor: &mut SoundObjectEditor,
        window: &Window,
        cx: &mut Context<SoundObjectEditor>,
    ) {
        if editor.project_editable
            && let Some(scope) = self.scope(editor, window, cx)
            && let Some(state) = &editor.track_clip
            && let Some(edit) = self.edit(state)
        {
            match editor.checked_track_edit(edit, state, cx) {
                Ok(patch) => cx.emit(Request::TrackClip(scope, Action::Edit(patch))),
                Err(error) => editor.track_field_error(error, cx),
            }
        }
    }

    pub(super) fn bar(
        &self,
        state: &State,
        can_edit: bool,
        cx: &Context<SoundObjectEditor>,
    ) -> Div {
        let target = self.clone();
        let label = match self.frame {
            Some(frame) => format!(
                "Frame {frame} · {:.7} s",
                frame as f64 / f64::from(self.wave.sample_rate)
            ),
            None => "Click waveform · ←/→ 1 frame".to_owned(),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(unit(4.))
            .px(unit(4.))
            .border_t_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .child(
                div()
                    .id("track-wave-cursor")
                    .debug_selector(|| "track-wave-cursor".into())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .blue_text(TextRole::Callout)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(rgb(palette::MUTED))
                    .child(label.clone())
                    .tooltip(move |window, cx| crate::style::hint(label.clone()).build(window, cx)),
            )
            .child(
                Button::new("track-wave-downbeat")
                    .debug_selector(|| "track-wave-downbeat".into())
                    .with_size(ButtonSize::Small)
                    .outline()
                    .blue_label("Set Downbeat")
                    .accessibility_label("Set Downbeat at source cursor (D)")
                    .tooltip("Set source start to cursor (D)")
                    .disabled(!can_edit || state.range_drag.is_some() || self.edit(state).is_none())
                    .on_click(
                        cx.listener(move |editor, _, window, cx| target.apply(editor, window, cx)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Target, frame_at};
    use gpui_kit::{App, Bounds, KeyDownEvent, Keystroke, TestAppContext, gpui, point, px, size};

    #[test]
    fn cursor_maps_panned_source_coordinates_and_clamps_to_the_last_sample() {
        let bounds = Bounds::new(point(px(20.), px(8.)), size(px(640.), px(100.)));
        for rate in [44100, 48000, 96000] {
            let visible = 3600.5..3601.;
            assert_eq!(
                frame_at(px(340.), bounds, &visible, rate, 3601.),
                Some((3600.75 * f64::from(rate)) as u64)
            );
            assert_eq!(
                frame_at(bounds.right(), bounds, &visible, rate, 3601.),
                Some(3601 * u64::from(rate) - 1)
            );
        }
        assert_eq!(frame_at(px(340.), bounds, &(0.0..1.), 0, 1.), None);
    }

    #[gpui::test]
    fn downbeat_refuses_rounded_out_and_stale_actions_without_consuming_redo(
        cx: &mut TestAppContext,
    ) {
        use super::super::super::tests::click;
        use crate::{
            Input,
            project::{ProjectEditor, WaveformPreview},
            test_support,
        };
        test_support::init(cx);
        for duration in ["0.6279995", "1"] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let path = root.join("cursor.blue");
            let xml =
                include_str!("../../../../../../../rust/fixtures/scheduled-track-excerpt.blue")
                    .replace(
                        "<fileStart>",
                        &format!("<audioDuration>{duration}</audioDuration><fileStart>"),
                    );
            std::fs::write(&path, xml).unwrap();
            let source = root.join("source.wav");
            test_support::write_track_wave(&source, 2000, -1000);
            let (shell, mut view) = test_support::open(
                cx,
                Input::from(ProjectEditor::with_runtime(path, true, None, Some(root))),
            );
            view.simulate_resize(size(px(1320.), px(960.)));
            view.update(|window, _| window.activate_window());
            view.run_until_parked();
            click(&mut view, "timeline-clip-0-0-0");
            view.dispatch_action(crate::ShowScoreEditor);
            view.run_until_parked();
            view.dispatch_action(crate::ToggleGroupZoom);
            view.run_until_parked();
            let panel = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
            let project = cx.read(|cx| panel.read(cx).project.clone());
            let snapshot = |cx: &App| {
                let project = project.read(cx);
                let history = project.history().unwrap();
                let doc = history.document();
                (
                    doc.project().unwrap().save_xml(),
                    doc.revision(),
                    history.dirty(),
                    history.undo_label(),
                    history.redo_label(),
                )
            };
            click(&mut view, "track-clip-source-out");
            view.simulate_input("0.5");
            view.simulate_keystrokes("enter");
            view.run_until_parked();
            view.dispatch_action(crate::UndoProject);
            view.run_until_parked();
            let before = cx.read(snapshot);
            assert!(!before.2 && before.4.is_some());
            click(&mut view, "track-wave-source");
            let captured = cx.read(|cx| {
                let editor = panel.read(cx);
                let state = editor.track_clip.as_ref().unwrap();
                let Some(WaveformPreview::Ready(wave)) = &state.waveform else {
                    unreachable!()
                };
                assert_eq!(state.clip.media.source_end_seconds, Some(0.628));
                assert_eq!(wave.duration_seconds, 1.);
                let target = Target::new(state, editor.presentation, wave.clone());
                assert!(target.frame.is_some());
                assert_eq!(target.edit(state).is_some(), duration == "1");
                target
            });
            if duration == "1" {
                test_support::write_track_wave(&source, 1000, -2000);
                view.update(|_, cx| {
                    project.update(cx, |p, cx| p.reload_waveform("source.wav", cx))
                });
                view.run_until_parked();
                // Recreate the same cursor and focus on the new observation.
                click(&mut view, "track-wave-source");
                view.update(|window, cx| {
                    panel.update(cx, |editor, cx| {
                        let state = editor.track_clip.as_ref().unwrap();
                        assert!(state.wave_focus.is_focused(window));
                        assert!(captured.edit(state).is_some());
                        assert!(captured.scope(editor, window, cx).is_none());
                        captured.key(
                            editor,
                            &KeyDownEvent {
                                keystroke: Keystroke {
                                    key: "d".into(),
                                    ..Default::default()
                                },
                                is_held: false,
                                prefer_character_input: false,
                            },
                            window,
                            cx,
                        );
                        captured.apply(editor, window, cx);
                    })
                });
            } else {
                view.simulate_keystrokes("d");
                view.run_until_parked();
                click(&mut view, "track-wave-downbeat");
            }
            view.run_until_parked();
            assert_eq!(cx.read(snapshot), before);
            view.dispatch_action(crate::RedoProject);
            view.run_until_parked();
            assert_eq!(
                cx.read(|cx| panel
                    .read(cx)
                    .track_clip
                    .as_ref()
                    .unwrap()
                    .clip
                    .media
                    .source_end_seconds),
                Some(0.5)
            );
        }
    }
}
