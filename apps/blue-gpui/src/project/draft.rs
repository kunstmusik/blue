//! A single shared draft captures the selected score, assignment and title
//! against the same document revision. All confirmations check the live buffers.
use super::Preview;
use blue_data::project::{InstrumentEdit, ProjectEdit, ProjectPatch};
use gpui_kit::{
    component::input::{EditorState, InputEvent, TabSize},
    *,
};

#[derive(PartialEq)]
struct Values {
    title: SharedString,
    score: SharedString,
    body: Option<SharedString>,
}

pub(crate) struct EditSnapshot {
    revision: u64,
    values: Option<Values>,
}

pub(crate) enum Target {
    Score(String),
    Instrument(String),
}

pub(crate) struct Selection {
    target: Target,
    pub apply: bool,
    pub reveal_score: bool,
}
impl EventEmitter<Selection> for Preview {}

pub(crate) struct Draft {
    pub(super) base: ProjectPatch,
    _subscriptions: Vec<Subscription>,
    pub(super) title: Entity<EditorState>,
    pub(crate) score: Entity<EditorState>,
    pub(crate) body: Option<Entity<EditorState>>,
    instrument_id: Option<String>,
}

impl Preview {
    pub fn reset_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.build_draft(None, window, cx);
    }

    pub(crate) fn selected_instrument(&self) -> Option<&str> {
        self.draft.as_ref()?.instrument_id.as_deref()
    }

    fn build_draft(&mut self, next: Option<&Target>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(h) = &self.history else { return };
        let score_id = match next {
            Some(Target::Score(id)) => Some(id.as_str()),
            _ => self
                .selected_score()
                .or_else(|| self.targets.first().map(|s| s.id.as_str())),
        };
        let instrument_id = match next {
            Some(Target::Instrument(id)) => Some(id.as_str()),
            _ => self
                .selected_instrument()
                .or_else(|| self.instruments.first().map(|i| i.id.as_str())),
        };
        let target = self
            .targets
            .iter()
            .find(|s| Some(s.id.as_str()) == score_id);
        let instrument = self
            .instruments
            .iter()
            .find(|i| Some(i.id.as_str()) == instrument_id);
        if score_id.is_some() != target.is_some() || instrument_id.is_some() != instrument.is_some()
        {
            return;
        }
        let original = target.map_or("", |t| t.text.as_str());
        let instrument_id = instrument.map(|i| i.id.clone());
        let instrument_edit = instrument.and_then(|i| {
            Some(InstrumentEdit {
                target: i.id.clone(),
                text: i.text.clone()?,
            })
        });
        let title_text = h.document().project().unwrap().view().title;
        let mut make =
            |value: &str| cx.new(|cx| EditorState::new(window, cx).default_value(value.to_owned()));
        let title = make(title_text);
        let score = make(original);
        let body = instrument_edit.as_ref().map(|i| {
            // Keep the cursor, scroll and local undo stack across Apply and Save.
            // Even identical text must not carry editor state to a different voice.
            if let Some(previous) = &self.draft
                && previous.instrument_id == instrument_id
                && let Some(body) = &previous.body
                && body.read(cx).value().as_ref() == i.text
            {
                return body.clone();
            }
            cx.new(|cx| {
                EditorState::new(window, cx)
                    .language(crate::csound::LANGUAGE)
                    .line_number(true)
                    .indent_guides(true)
                    .folding(true)
                    .soft_wrap(false)
                    .tab_size(TabSize {
                        tab_size: 4,
                        hard_tabs: false,
                    })
                    .default_value(i.text.clone())
            })
        });
        if let Some(previous) = &self.draft {
            let focus = if previous.title.focus_handle(cx).is_focused(window) {
                Some(&title)
            } else if previous.score.focus_handle(cx).is_focused(window) {
                Some(&score)
            } else if previous
                .body
                .as_ref()
                .is_some_and(|e| e.focus_handle(cx).is_focused(window))
            {
                body.as_ref()
            } else {
                None
            };
            if let Some(editor) = focus {
                editor.update(cx, |e, cx| e.focus(window, cx));
            }
        }
        let base = h.document().patch(
            target.map(|s| s.id.clone()),
            ProjectEdit {
                title: Some(title_text.into()),
                score_text: Some(original.into()),
                instrument: instrument_edit,
            },
        );
        let subscriptions = [&title, &score]
            .into_iter()
            .chain(body.iter())
            .map(|e| {
                cx.subscribe(e, |this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.revision += 1;
                        cx.notify();
                    }
                })
            })
            .collect();
        self.revision += 1;
        self.draft = Some(Box::new(Draft {
            base,
            title,
            score,
            body,
            instrument_id,
            _subscriptions: subscriptions,
        }));
        cx.notify();
    }

    pub fn pending(&self, cx: &App) -> bool {
        let Some(d) = &self.draft else { return false };
        d.title.read(cx).value().as_ref() != d.base.edit.title.as_deref().unwrap()
            || d.score.read(cx).value().as_ref() != d.base.edit.score_text.as_deref().unwrap()
            || d.body.as_ref().map(|e| e.read(cx).value()).as_deref()
                != d.base.edit.instrument.as_ref().map(|i| i.text.as_str())
    }

    pub(crate) fn begin_prompt(&mut self, cx: &App) -> Option<EditSnapshot> {
        if self.prompting {
            return None;
        }
        self.prompting = true;
        Some(EditSnapshot {
            revision: self.revision,
            values: self.draft_values(cx),
        })
    }

    pub(crate) fn finish_prompt(&mut self, snapshot: EditSnapshot, cx: &App) -> bool {
        self.prompting = false;
        snapshot.revision == self.revision && snapshot.values == self.draft_values(cx)
    }

    pub(crate) fn selected_score(&self) -> Option<&str> {
        self.draft.as_ref()?.base.target.as_deref()
    }

    pub(crate) fn focus_score(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.draft
            && let Some(index) = self
                .targets
                .iter()
                .position(|t| Some(t.id.as_str()) == self.selected_score())
        {
            self.revealed.set(None);
            self.score_scroll.scroll_to_item(index);
            draft
                .score
                .update(cx, |editor, cx| editor.focus(window, cx));
            cx.notify();
        }
    }

    fn matches_target(&self, target: &Target) -> bool {
        match target {
            Target::Score(id) => self.selected_score() == Some(id.as_str()),
            Target::Instrument(id) => self.selected_instrument() == Some(id.as_str()),
        }
    }

    pub(crate) fn accept_selection(
        &mut self,
        selection: &Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.matches_target(&selection.target) {
            self.build_draft(Some(&selection.target), window, cx);
        }
        if selection.reveal_score {
            self.focus_score(window, cx);
        } else if matches!(selection.target, Target::Instrument(_))
            && let Some(body) = self.draft.as_ref().and_then(|d| d.body.as_ref())
        {
            body.update(cx, |editor, cx| editor.focus(window, cx));
        }
    }

    pub(crate) fn request_switch(
        &mut self,
        target: Target,
        reveal_score: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompting || self.draft.is_none() {
            return;
        }
        let same = self.matches_target(&target);
        let selection = Selection {
            target,
            apply: false,
            reveal_score,
        };
        if same || !self.pending(cx) {
            cx.emit(selection);
            return;
        }
        let snapshot = self.begin_prompt(cx).unwrap();
        let project = cx.weak_entity();
        let focus = window.focused(cx);
        let answer = window.prompt(
            PromptLevel::Warning,
            "Switch with pending project edits?",
            Some(
                "Apply or discard all pending title, score and instrument edits before switching.",
            ),
            &["Cancel", "Apply", "Discard"],
            cx,
        );
        window
            .spawn(cx, async move |cx| {
                let answer = answer.await;
                let _ = cx.update(|window, cx| {
                    let _ = project.update(cx, |p, cx| {
                        if !p.finish_prompt(snapshot, cx) {
                            return;
                        }
                        match answer {
                            Ok(1) => cx.emit(Selection {
                                apply: true,
                                ..selection
                            }),
                            Ok(2) => cx.emit(selection),
                            _ => {
                                if let Some(focus) = focus {
                                    window.focus(&focus, cx);
                                }
                            }
                        }
                    });
                });
            })
            .detach();
    }

    // Programmatic buffer replacements can bypass InputEvent::Change.
    fn draft_values(&self, cx: &App) -> Option<Values> {
        let draft = self.draft.as_ref()?;
        Some(Values {
            title: draft.title.read(cx).value(),
            score: draft.score.read(cx).value(),
            body: draft.body.as_ref().map(|e| e.read(cx).value()),
        })
    }

    // The window owns the prompt. Coalesce close requests and never apply an
    // answer to edits made after the prompt was opened.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.prompting {
            return false;
        }
        if !self.pending(cx) && !self.history.as_ref().is_some_and(|h| h.dirty()) {
            return true;
        }
        let snapshot = self.begin_prompt(cx).unwrap();
        let project = cx.weak_entity();
        let answer = window.prompt(
            PromptLevel::Warning,
            "Discard unsaved project changes?",
            Some("Cancel to keep editing or save the project."),
            &["Cancel", "Discard"],
            cx,
        );
        window
            .spawn(cx, async move |cx| {
                let discard = matches!(answer.await, Ok(1));
                let _ = cx.update(|window, cx| {
                    let _ = project.update(cx, |p, cx| {
                        if p.finish_prompt(snapshot, cx) && discard {
                            window.remove_window();
                        }
                    });
                });
            })
            .detach();
        false
    }
}
