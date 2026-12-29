//! A Fit to Beats draft is owned by its dialog. It publishes only while its
//! original Score frame, selection, document and revision still match.
use super::*;
use crate::style::{BlueButton, BlueTypography, TextRole};
use blue_data::project::{AudioClipSpeedMode, EditError};
use gpui_kit::component::{
    WindowExt,
    dialog::{DialogEntrance, DialogId},
    input::{Input, InputEvent, InputState},
};

pub(super) fn items(
    mut menu: PopupMenu,
    timeline: &WeakEntity<Timeline>,
    scope: &StructureScope,
    generation: u64,
    target: &str,
    cx: &App,
) -> PopupMenu {
    let Some(timeline_view) = timeline.upgrade() else {
        return menu;
    };
    let Some(clip) = timeline_view.read(cx).track_clip(target) else {
        return menu;
    };
    let Some(beats) = clip.duration_beats.filter(|beats| *beats > 0.) else {
        return menu;
    };
    if clip.media.source_end_seconds.is_none() {
        return menu;
    }
    let fit = FitTarget {
        timeline: timeline.clone(),
        scope: scope.clone(),
        clip: target.to_owned(),
    };
    let dialog_target = fit.clone();
    menu = menu.separator().item(
        PopupMenuItem::element(|_, _| {
            div()
                .debug_selector(|| "score-fit-to-beats".into())
                .child("Fit to Beats…")
        })
        .accessibility_label("Fit to Beats…")
        .on_click(move |_, window, cx| {
            if dialog_target.current(Some(generation), window, cx) {
                dialog_target.open(beats, window, cx);
            }
        }),
    );
    for (mode, label) in [
        (AudioClipSpeedMode::Original, "Original Speed"),
        (AudioClipSpeedMode::Sync, "Sync Speed"),
        (AudioClipSpeedMode::Repitch, "Re-Pitch Speed"),
    ] {
        if mode == clip.media.speed_mode
            || (mode != AudioClipSpeedMode::Original && clip.media.source_bpm.is_none())
        {
            continue;
        }
        let target = fit.clone();
        menu = menu.item(
            PopupMenuItem::element(move |_, _| div().child(label))
                .accessibility_label(label)
                .on_click(move |_, window, cx| {
                    if target.current(Some(generation), window, cx) {
                        target.submit(AudioClipEdit::SetSpeedMode { mode }, cx);
                    }
                }),
        );
    }
    menu
}

#[derive(Clone)]
struct FitTarget {
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    clip: String,
}

impl FitTarget {
    fn current(&self, generation: Option<u64>, window: &Window, cx: &App) -> bool {
        self.timeline.upgrade().is_some_and(|timeline| {
            let timeline = timeline.read(cx);
            window.is_window_active()
                && generation.is_none_or(|generation| timeline.structure_generation == generation)
                && timeline.structure_current(&self.scope, window, cx)
                && !timeline.inline_draft_blocked(cx)
                && timeline.track_clip(&self.clip).is_some()
                && timeline
                    .owner
                    .upgrade()
                    .is_some_and(|owner| !owner.read(cx).competing_project_draft(cx))
        })
    }

    fn preview(&self, op: &AudioClipEdit, cx: &App) -> Result<(), EditError> {
        let timeline = self
            .timeline
            .upgrade()
            .ok_or(EditError::MissingClipTarget)?;
        let history = timeline
            .read(cx)
            .project
            .read(cx)
            .history()
            .ok_or(EditError::NoProject)?;
        history
            .document()
            .preview_audio_clip(&self.clip, op)
            .map(|_| ())
    }

    fn submit(&self, op: AudioClipEdit, cx: &mut App) {
        let _ = self.timeline.update(cx, |timeline, cx| {
            let Some(history) = timeline.project.read(cx).history() else {
                return;
            };
            let patch = history.document().audio_clip_patch(self.clip.clone(), op);
            cx.emit(ProjectOperation::AudioClip(patch));
        });
    }

    fn open(&self, beats: f64, window: &mut Window, cx: &mut App) {
        // Restore focus to the Score when the transient menu has gone away.
        let Some(timeline) = self.timeline.upgrade() else {
            return;
        };
        window.focus(&timeline.read(cx).surface_focus(), cx);
        let target = self.clone();
        let view = cx.new(|cx| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(beats.to_string()));
            let input_subscription = cx.subscribe_in(
                &input,
                window,
                |draft: &mut FitDraft, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => draft.finish(true, window, cx),
                    InputEvent::Change => {
                        draft.error = None;
                        cx.notify();
                    }
                    _ => {}
                },
            );
            FitDraft {
                input,
                target,
                dialog: None,
                error: None,
                _input_subscription: input_subscription,
            }
        });
        let content = view.clone();
        let dialog = window.open_dialog(cx, move |dialog, window, _| {
            let confirm = content.downgrade();
            let cancel = confirm.clone();
            crate::style::dialog(dialog)
                .title("Fit Audio Clip to Beats")
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(360.).to_pixels(window.rem_size()))
                .overlay_closable(false)
                .close_button(false)
                .on_ok(move |_, window, cx| {
                    let _ = confirm.update(cx, |draft, cx| draft.finish(true, window, cx));
                    false
                })
                .on_cancel(move |_, window, cx| {
                    let _ = cancel.update(cx, |draft, cx| draft.finish(false, window, cx));
                    false
                })
                .child(content.clone())
        });
        view.update(cx, |draft, cx| {
            draft.dialog = Some(dialog);
            draft.input.update(cx, |input, cx| input.focus(window, cx));
        });
    }
}

struct FitDraft {
    input: Entity<InputState>,
    target: FitTarget,
    dialog: Option<DialogId>,
    error: Option<String>,
    _input_subscription: Subscription,
}

impl FitDraft {
    fn beats(&self, cx: &App) -> Option<f64> {
        self.input
            .read(cx)
            .value()
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|beats| beats.is_finite() && *beats > 0.)
    }

    fn finish(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let beats = self.beats(cx);
        if self.input.read(cx).is_composing() || (accept && beats.is_none()) {
            return;
        }
        let edit = beats
            .filter(|_| accept && self.target.current(None, window, cx))
            .map(|beats| AudioClipEdit::FitToBeats { beats });
        if let Some(edit) = &edit
            && let Err(error) = self.target.preview(edit, cx)
        {
            self.error = Some(error.to_string());
            cx.notify();
            return;
        }
        if let Some(dialog) = self.dialog.take() {
            window.close_dialog_by_id(dialog, cx);
            if let Some(edit) = edit {
                self.target.submit(edit, cx);
            }
        }
    }
}

impl Render for FitDraft {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(unit(6.))
            .child("Beats")
            .child(
                div().debug_selector(|| "audio-fit-beats".into()).child(
                    Input::new(&self.input)
                        .aria_label("Beats")
                        .blue_text(TextRole::Body),
                ),
            )
            .when_some(self.error.clone(), |dialog, error| dialog.child(error))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .mt(unit(10.))
                    .child(
                        Button::new("audio-fit-cancel")
                            .debug_selector(|| "audio-fit-cancel".into())
                            .blue_label("Cancel")
                            .on_click(
                                cx.listener(|draft, _, window, cx| draft.finish(false, window, cx)),
                            ),
                    )
                    .child(
                        Button::new("audio-fit-apply")
                            .primary()
                            .blue_label("Fit")
                            .disabled(self.beats(cx).is_none())
                            .on_click(
                                cx.listener(|draft, _, window, cx| draft.finish(true, window, cx)),
                            ),
                    ),
            )
    }
}
