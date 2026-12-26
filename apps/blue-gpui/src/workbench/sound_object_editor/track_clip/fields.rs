//! Track clip inputs stage one local value. Workbench owns publication and
//! uses the same preparation path for Enter, blur, Save and Apply.
use super::{Action, Request, Scope, Selection, SoundObjectEditor, State, TimeValue, row};
use crate::style::unit;
use crate::style::{BlueTypography, TextRole};
use blue_data::project::{AudioClipEdit, AudioClipPatch, AudioClipSpeedMode};
use gpui_kit::{
    component::{
        Disableable,
        button::Button,
        input::{Input, InputEvent, InputState},
    },
    *,
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Field {
    Duration,
    Beats,
    Bpm,
    SourceStart,
    SourceEnd,
}

pub(super) struct Draft {
    field: Field,
    scope: Scope,
    input: Entity<InputState>,
    clean: String,
    _events: Subscription,
}

impl Draft {
    fn new(
        field: Field,
        scope: Scope,
        clean: String,
        value: SharedString,
        window: &mut Window,
        cx: &mut Context<SoundObjectEditor>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let events = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            SoundObjectEditor::track_field_event,
        );
        Self {
            field,
            scope,
            input,
            clean,
            _events: events,
        }
    }

    fn changed(&self, cx: &App) -> bool {
        let input = self.input.read(cx);
        input.is_composing() || input.text() != self.clean.as_str()
    }
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Duration => "Duration (s)",
            Self::Beats => "Beats",
            Self::Bpm => "Source BPM",
            Self::SourceStart => "Source In (s)",
            Self::SourceEnd => "Source Out (s)",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Duration => "track-clip-duration",
            Self::Beats => "track-clip-beats",
            Self::Bpm => "track-clip-bpm",
            Self::SourceStart => "track-clip-source-in",
            Self::SourceEnd => "track-clip-source-out",
        }
    }

    fn value(self, track: &State) -> Option<f64> {
        let clip = &track.clip;
        let media = &clip.media;
        match self {
            Self::Duration => match clip.duration {
                TimeValue::Seconds(seconds) => Some(seconds),
                _ => None,
            },
            Self::Beats => media
                .source_bpm
                .zip(track.source_end())
                .map(|(bpm, end)| (end - media.source_start_seconds) * (bpm / 60.))
                .or(match clip.duration {
                    TimeValue::Beats(beats) => Some(beats),
                    _ => None,
                }),
            Self::Bpm => media.source_bpm,
            Self::SourceStart => Some(media.source_start_seconds),
            Self::SourceEnd => track.source_end(),
        }
    }

    pub(super) fn supported(self, track: &State) -> bool {
        let media = &track.clip.media;
        match self {
            Self::Duration => {
                media.speed_mode == AudioClipSpeedMode::Original
                    && media.source_end_seconds.is_some()
            }
            Self::Bpm | Self::Beats => track.can_calibrate(),
            Self::SourceStart => media.looping || track.source_end().is_some(),
            Self::SourceEnd => true,
        }
    }

    fn edit(self, value: f64, track: &State) -> Result<AudioClipEdit, &'static str> {
        if !value.is_finite() || value < 0. || (value == 0. && self != Self::SourceStart) {
            return Err(if self == Self::SourceStart {
                "Enter a nonnegative source start in seconds."
            } else {
                "Enter a finite positive value."
            });
        }
        let media = &track.clip.media;
        Ok(match self {
            Self::Duration => AudioClipEdit::SetDuration { seconds: value },
            Self::Beats => AudioClipEdit::FitToBeats { beats: value },
            Self::Bpm => AudioClipEdit::SetBpm { bpm: value },
            Self::SourceStart => AudioClipEdit::SetSourceRange {
                start_seconds: value,
                end_seconds: if media.looping && media.source_end_seconds.is_none() {
                    None
                } else {
                    track.source_end()
                },
            },
            Self::SourceEnd => {
                let end_seconds = match track.recording_duration() {
                    Some(length) if value > length && value - length <= 1e-6 => length,
                    _ => value,
                };
                AudioClipEdit::SetSourceRange {
                    start_seconds: media.source_start_seconds,
                    end_seconds: Some(end_seconds),
                }
            }
        })
    }

    fn value_text(self, track: &State) -> String {
        self.value(track)
            .map(|value| value.to_string())
            .unwrap_or_default()
    }
}

impl SoundObjectEditor {
    pub(in crate::workbench) fn track_field_pending(&self, cx: &App) -> bool {
        self.track_clip
            .as_ref()
            .and_then(|state| state.field.as_ref())
            .is_some_and(|draft| draft.changed(cx))
    }

    pub(in crate::workbench) fn track_field_error(
        &mut self,
        error: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(track) = &mut self.track_clip {
            track.field_error = Some(error);
            cx.notify();
        }
    }

    pub(in crate::workbench) fn clear_track_field(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = &mut self.track_clip {
            track.field_error = None;
            track.field = None;
            cx.notify();
        }
    }

    pub(in crate::workbench::sound_object_editor) fn cancel_track_field(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(draft) = self
            .track_clip
            .as_ref()
            .and_then(|state| state.field.as_ref())
        else {
            return false;
        };
        if draft.input.read(cx).is_composing() || !draft.input.focus_handle(cx).is_focused(window) {
            return false;
        }
        self.clear_track_field(cx);
        true
    }

    pub(in crate::workbench) fn prepare_track_field(
        &self,
        cx: &App,
    ) -> Result<Option<AudioClipPatch>, String> {
        let Some((track, draft)) = self
            .track_clip
            .as_ref()
            .and_then(|track| track.field.as_ref().map(|draft| (track, draft)))
        else {
            return Ok(None);
        };
        let input = draft.input.read(cx);
        if input.is_composing() {
            return Err("Finish composing the AudioClip value first.".into());
        }
        let text = input.text();
        if text == draft.clean.as_str() {
            return Ok(None);
        }
        if !self.track_selection_current(&draft.scope.selection, cx) || self.inspector_pending {
            return Err(
                "The selected audio clip changed. Press Escape to discard the pending value."
                    .into(),
            );
        }
        let value = text
            .to_string()
            .trim()
            .parse::<f64>()
            .map_err(|_| "Enter a finite number.")?;
        let edit = draft.field.edit(value, track)?;
        self.checked_track_edit(edit, track, cx).map(Some)
    }

    pub(super) fn checked_track_edit(
        &self,
        edit: AudioClipEdit,
        track: &State,
        cx: &App,
    ) -> Result<AudioClipPatch, String> {
        let project = self.project.read(cx);
        let (target, doc) = project
            .selected_track_clip_document()
            .ok_or("The audio clip is no longer selected.")?;
        let (_, candidate) = doc
            .preview_audio_clip(target, &edit)
            .map_err(|error| error.to_string())?;
        if let Some(length) = track.recording_duration()
            && (candidate.source_start_seconds >= length
                || candidate
                    .source_end_seconds
                    .is_some_and(|end| end > length + 1e-6))
        {
            return Err("Choose an end after the start and within the recording.".into());
        }
        Ok(doc.audio_clip_patch(target.to_owned(), edit))
    }

    fn begin_track_field(
        &mut self,
        field: Field,
        selection: &Selection,
        presentation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = self.track_scope(selection, presentation, window, cx) else {
            return;
        };
        let Some(state) = self.track_clip.as_ref() else {
            return;
        };
        if self.inspector_pending || !self.project_editable || !field.supported(state) {
            return;
        }
        if let Some(active) = &state.field
            && active.changed(cx)
        {
            active.input.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        let clean = field.value_text(state);
        let draft = Draft::new(field, scope, clean.clone(), clean.into(), window, cx);
        let input = draft.input.clone();
        if let Some(track) = &mut self.track_clip {
            track.field = Some(draft);
        }
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    fn track_field_event(
        &mut self,
        source: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self
            .track_clip
            .as_ref()
            .and_then(|track| track.field.as_ref())
            .filter(|draft| draft.input == *source)
        else {
            return;
        };
        if !self.track_scope_current(&draft.scope, window, cx) {
            return;
        }
        if matches!(event, InputEvent::Change) {
            if let Some(track) = &mut self.track_clip {
                track.field_error = None;
            }
            cx.notify();
        } else if matches!(
            event,
            InputEvent::PressEnter { shift: false, .. } | InputEvent::Blur
        ) && !source.read(cx).is_composing()
        {
            cx.emit(Request::TrackClip(
                draft.scope.clone(),
                Action::FinishField(source.entity_id()),
            ));
        }
    }

    pub(in crate::workbench::sound_object_editor) fn resume_track_field_on_presentation(
        &self,
        cx: &mut Context<Self>,
    ) {
        if !self.visible
            || self
                .track_clip
                .as_ref()
                .is_none_or(|track| track.field.is_none())
        {
            return;
        }
        let (host, presentation, editor) = (self.host, self.presentation, cx.weak_entity());
        // The dock observer can run while this window is still updating.
        cx.defer(move |cx| {
            _ = host.update(cx, |_, window, cx| {
                _ = editor.update(cx, |editor, cx| {
                    if editor.presentation == presentation {
                        editor.rebind_track_field(window, cx);
                    }
                });
            });
        });
    }

    pub(in crate::workbench::sound_object_editor) fn rebind_track_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.visible || self.host != window.window_handle() {
            return;
        }
        let Some(root) = crate::window_content_id(window, cx) else {
            return;
        };
        let Some(draft) = self
            .track_clip
            .as_mut()
            .and_then(|track| track.field.as_mut())
        else {
            return;
        };
        if draft.scope.presentation == self.presentation
            && draft.scope.host == self.host
            && draft.scope.root == root
        {
            return;
        }
        let scope = Scope {
            waveform: None,
            selection: draft.scope.selection.clone(),
            host: self.host,
            root,
            presentation: self.presentation,
        };
        let input = draft.input.read(cx);
        if input.is_composing() && draft.scope.host == self.host {
            // Keep an ongoing composition in its original native window.
            // Blur cannot submit until that composition has ended.
            draft.scope = scope;
            return;
        }
        let value = input.value();
        let selections = input.selections();
        let offset = input.scroll_offset();
        let next = Draft::new(draft.field, scope, draft.clean.clone(), value, window, cx);
        next.input.update(cx, |input, cx| {
            input.set_selections(selections, cx);
            input.set_scroll_offset(offset, cx);
        });
        *draft = next;
        cx.notify();
    }

    pub(in crate::workbench) fn track_field_is_current(&self, id: EntityId, cx: &App) -> bool {
        self.track_clip
            .as_ref()
            .and_then(|track| track.field.as_ref())
            .is_some_and(|draft| {
                draft.input.entity_id() == id && !draft.input.read(cx).is_composing()
            })
    }

    pub(super) fn track_field(
        &self,
        field: Field,
        state: &State,
        can_edit: bool,
        cx: &Context<Self>,
    ) -> Div {
        let label = field.label();
        let selector = field.selector();
        if let Some(draft) = state.field.as_ref().filter(|draft| draft.field == field) {
            let input = Styled::h(Input::new(&draft.input), unit(25.))
                .px(unit(6.))
                .py(unit(2.))
                .aria_label(label)
                .blue_text(TextRole::Body);
            return row(
                label,
                div().debug_selector(move || selector.into()).child(input),
            );
        }
        let selection = state.selection.clone();
        let presentation = self.presentation;
        let enabled = can_edit && field.supported(state);
        row(
            label,
            div().debug_selector(move || selector.into()).child(
                Button::new(selector)
                    .outline()
                    .w_full()
                    .h(unit(25.))
                    .accessibility_label(label)
                    .disabled(!enabled)
                    .child(
                        div()
                            .w_full()
                            .text_left()
                            .truncate()
                            .child(field.value_text(state)),
                    )
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.begin_track_field(field, &selection, presentation, window, cx);
                    })),
            ),
        )
    }
}
