//! Transient preview owned by one editor gesture and one leased audio run.
use super::*;
use crate::engine::input::{Port, Press};
use blue_data::project::{PianoAuditionField, PianoAuditionPitch, ProjectDocument};
use blue_host::engine::{ManagedInputField, ManagedInputNote};

pub(super) struct Audition {
    port: Port,
    pitches: Vec<PianoAuditionPitch>,
    press: Press,
    source: Source,
}

enum Source {
    Canvas(Vec<Option<usize>>),
    Header {
        key: Option<String>,
        geometry: Box<EditGeometry>,
        _guards: [Subscription; 3],
    },
}

fn pitch(at: i64, degrees: i64, note_index: Option<usize>) -> PianoAuditionPitch {
    PianoAuditionPitch {
        octave: at.div_euclid(degrees),
        scale_degree: at.rem_euclid(degrees),
        note_index,
    }
}

fn authored(note: &PianoNoteProjection, note_index: usize) -> PianoAuditionPitch {
    PianoAuditionPitch {
        octave: note.octave,
        scale_degree: note.scale_degree,
        note_index: Some(note_index),
    }
}

fn sound_indices(drag: &Gesture, grabbed: Option<usize>) -> Vec<Option<usize>> {
    let Some(grabbed) = grabbed else {
        return vec![None];
    };
    let notes = &drag.binding.roll.notes;
    let primary = &notes[grabbed];
    std::iter::once(Some(grabbed))
        .chain(
            drag.indices
                .iter()
                .copied()
                .filter(|&index| {
                    let other = &notes[index];
                    index != grabbed
                        && other.duration > 0.
                        && primary.duration > 0.
                        && other.start < primary.start + primary.duration
                        && primary.start < other.start + other.duration
                })
                .map(Some),
        )
        .collect()
}

impl Audition {
    pub(super) fn header_geometry(&self) -> Option<&EditGeometry> {
        match &self.source {
            Source::Header { geometry, .. } => Some(geometry),
            Source::Canvas(_) => None,
        }
    }

    pub(super) fn is_pointer(&self) -> bool {
        matches!(self.source, Source::Header { key: None, .. })
    }
}

impl PianoRollEditor {
    fn audition_document<'a>(&self, cx: &'a App) -> Option<&'a ProjectDocument> {
        let editor = self.project.read(cx);
        if !editor.can_read_piano_notes() || !editor.inspected_piano_roll()?.placed() {
            return None;
        }
        Some(editor.history()?.document())
    }

    fn audition_port(&self, cx: &App) -> Option<Port> {
        self.player.read(cx).input_port(self.audition_document(cx)?)
    }

    pub(super) fn sync_audition(&mut self, cx: &mut Context<Self>) {
        if self.audition.as_ref().is_some_and(|active| {
            !active.press.active()
                || self
                    .audition_port(cx)
                    .is_none_or(|port| !active.port.same_run(&port))
        }) {
            self.audition = None;
            cx.notify();
        }
    }

    fn prepare_audition(
        &self,
        port: &Port,
        pitches: &[PianoAuditionPitch],
        cx: &App,
    ) -> Result<Press, String> {
        let document = self
            .audition_document(cx)
            .ok_or("The Piano Roll editor changed.")?;
        let binding = self
            .binding
            .as_ref()
            .filter(|binding| {
                self.current_binding(binding, cx)
                    && binding.document == document.document_id()
                    && binding.revision == document.revision()
            })
            .ok_or("The Piano Roll editor changed.")?;
        let notes = document
            .prepare_piano_audition(&binding.roll.id, pitches)
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|note| ManagedInputNote {
                instrument: managed_field(note.instrument),
                onset_seconds: 0.,
                duration_seconds: -1.,
                pfields: note.pfields.into_iter().map(managed_field).collect(),
            })
            .collect();
        port.press_notes(notes)
    }

    fn start_audition(
        &mut self,
        source: Source,
        pitches: Vec<PianoAuditionPitch>,
        cx: &mut Context<Self>,
    ) {
        self.audition = None;
        let Some(port) = self.audition_port(cx) else {
            return;
        };
        self.publish_audition(source, port, pitches, cx);
    }

    fn replace_audition(&mut self, pitches: Vec<PianoAuditionPitch>, cx: &mut Context<Self>) {
        let Some(active) = self.audition.take() else {
            return;
        };
        if active.pitches == pitches {
            self.audition = Some(active);
            return;
        }
        let Audition {
            port,
            press,
            source,
            ..
        } = active;
        drop(press);
        // A replacement belongs to the original lease, including after panic
        // or a rapid stop and replay where the current editor is unchanged.
        if self
            .audition_port(cx)
            .is_some_and(|next| port.same_run(&next))
        {
            self.publish_audition(source, port, pitches, cx);
        }
    }

    fn publish_audition(
        &mut self,
        source: Source,
        port: Port,
        pitches: Vec<PianoAuditionPitch>,
        cx: &mut Context<Self>,
    ) {
        match self.prepare_audition(&port, &pitches, cx) {
            Ok(press) => {
                self.audition = Some(Audition {
                    port,
                    pitches,
                    press,
                    source,
                })
            }
            Err(error) => self
                .player
                .update(cx, |player, cx| player.report_input(error, cx)),
        }
        cx.notify();
    }

    pub(super) fn begin_canvas_audition(&mut self, grabbed: Option<usize>, cx: &mut Context<Self>) {
        let Some(drag) = &self.gesture else { return };
        let indices = sound_indices(drag, grabbed);
        let pitches = match &drag.mode {
            GestureMode::Move { .. } => indices
                .iter()
                .flatten()
                .map(|&index| authored(&drag.binding.roll.notes[index], index))
                .collect(),
            GestureMode::Create(note) => vec![PianoAuditionPitch {
                octave: note.octave,
                scale_degree: note.scale_degree,
                note_index: None,
            }],
            _ => return,
        };
        self.start_audition(Source::Canvas(indices), pitches, cx);
    }

    pub(super) fn replace_canvas_audition(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let Some(Audition {
            source: Source::Canvas(indices),
            ..
        }) = self.audition.as_ref()
        else {
            return;
        };
        let Some(drag) = self.gesture.as_ref() else {
            return;
        };
        if let GestureMode::Create(_) = &drag.mode {
            let space = drag.geometry.space;
            self.replace_audition(
                vec![pitch(space.pitch_at(y), space.domain.degrees, None)],
                cx,
            );
            return;
        }
        let Some(Preview::Group(notes)) = drag.preview.as_ref() else {
            return;
        };
        let pitches = indices
            .iter()
            .flatten()
            .filter_map(|&index| {
                let slot = drag.indices.binary_search(&index).ok()?;
                Some(authored(notes.get(slot)?, index))
            })
            .collect::<Vec<_>>();
        if pitches.len() == indices.len() {
            self.replace_audition(pitches, cx);
        }
    }

    fn valid_header(&self, window: &Window, cx: &App) -> bool {
        self.host == window.window_handle()
            && self.tab == RollTab::Notes
            && window.is_window_active()
            && self.pitch_focus.is_focused(window)
            && !self.inspector_pending
            && self
                .binding
                .as_ref()
                .is_some_and(|binding| self.current_binding(binding, cx))
            && self.project.read(cx).can_read_piano_notes()
    }

    fn start_header(
        &mut self,
        at: i64,
        key: Option<String>,
        geometry: EditGeometry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.header_pitch = Some(at);
        let pitches = vec![pitch(at, geometry.space.domain.degrees, None)];
        let guards = self.gesture_guards(&self.pitch_focus, window, cx);
        self.start_audition(
            Source::Header {
                key,
                geometry: Box::new(geometry),
                _guards: guards,
            },
            pitches,
            cx,
        );
    }

    pub(super) fn header_press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.modifiers != Modifiers::default() {
            return;
        }
        let Some(geometry) = self.measured_geometry(window, cx) else {
            return;
        };
        let grid = geometry.space.visible_grid();
        if event.position.y < grid.top() || event.position.y >= grid.bottom() {
            return;
        }
        self.cancel(cx);
        window.focus(&self.pitch_focus, cx);
        if self.valid_header(window, cx) {
            self.start_header(
                geometry.space.pitch_at(event.position.y),
                None,
                geometry,
                window,
                cx,
            );
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn header_drag(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(active) = self.audition.as_ref() else {
            return;
        };
        let Some(geometry) = active.header_geometry() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left)
            || !self.valid_header(window, cx)
            || !self.valid_geometry(geometry, window, cx)
        {
            self.audition = None;
            cx.notify();
            return;
        }
        let at = geometry.space.pitch_at(event.position.y);
        self.header_pitch = Some(at);
        self.replace_audition(vec![pitch(at, geometry.space.domain.degrees, None)], cx);
    }

    pub(super) fn header_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers != Modifiers::default() || !self.valid_header(window, cx) {
            return;
        }
        let Some(geometry) = self.measured_geometry(window, cx) else {
            return;
        };
        let space = geometry.space;
        let at = self
            .header_pitch
            .unwrap_or_else(|| space.domain.pitch_at_row(space.rows().start))
            .clamp(0, space.domain.rows - 1);
        let key = event.keystroke.key.as_str();
        match key {
            "space" | "enter" => {
                if !event.is_held && self.audition.is_none() {
                    self.start_header(at, Some(key.to_owned()), geometry, window, cx);
                }
            }
            "up" | "down" | "home" | "end" => {
                self.audition = None;
                let next = match key {
                    "up" => (at + 1).min(space.domain.rows - 1),
                    "down" => (at - 1).max(0),
                    "home" => space.domain.rows - 1,
                    _ => 0,
                };
                self.header_pitch = Some(next);
                let row = (space.domain.rows - 1 - next) as f64;
                let span = space.ends().1 / space.row_px;
                self.scroll.offset.set(space.clamped_scroll(Scroll {
                    row: space.scroll.row.clamp((row + 1. - span).min(row), row),
                    ..space.scroll
                }));
                cx.notify();
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn header_key_up(
        &mut self,
        event: &KeyUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.audition.as_ref().is_some_and(|active| {
            matches!(&active.source, Source::Header { key: Some(key), .. } if key == &event.keystroke.key)
        }) {
            self.audition = None;
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }
    }
}

fn managed_field(field: PianoAuditionField) -> ManagedInputField {
    match field {
        PianoAuditionField::Number(n) => ManagedInputField::Number(n),
        PianoAuditionField::Text(text) => ManagedInputField::Text(text),
    }
}
