use super::{controls::button, *};
use crate::style::{BlueTypography, TextRole};
use gpui_kit::component::{
    Disableable, Size as InputSize,
    input::{Editor, EditorState},
};

const EDITOR_GAP: f32 = 4.;

#[derive(Clone)]
enum Kind {
    LiveCode,
    Score(String),
    Script(String, Option<&'static str>),
}

pub(super) struct Draft {
    kind: Kind,
    document: String,
    base: String,
    pub(super) input: Entity<EditorState>,
    _observe: Subscription,
    evaluation: Option<crate::workbench::evaluation::Pending>,
}

impl Draft {
    fn new(
        kind: Kind,
        doc: &str,
        text: String,
        window: &mut Window,
        cx: &mut Context<BlueLive>,
    ) -> Self {
        let input = Self::input(&kind, &text, window, cx);
        let observe = cx.observe(&input, |_, _, cx| cx.notify());
        Self {
            kind,
            document: doc.into(),
            base: text,
            input,
            _observe: observe,
            evaluation: None,
        }
    }

    fn input(
        kind: &Kind,
        text: &str,
        window: &mut Window,
        cx: &mut Context<BlueLive>,
    ) -> Entity<EditorState> {
        use crate::csound::completion::{self, Cache, Scope};
        let owner = cx.weak_entity();
        cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .line_number(true)
                .soft_wrap(false)
                .default_value(text.to_owned());
            let language = match kind {
                Kind::Script(_, language) => *language,
                Kind::Score(_) | Kind::LiveCode => Some(crate::csound::LANGUAGE),
            };
            if let Some(language) = language {
                editor = editor.language(language);
            }
            if matches!(kind, Kind::LiveCode) {
                let source = cx.entity_id();
                let cache = Cache::default();
                completion::install(&mut editor, cx.weak_entity(), move |window, cx| {
                    let panel = owner.upgrade()?;
                    let live = panel.read(cx);
                    let draft = live.code.as_ref()?;
                    let doc = document(&live.project, cx)?;
                    if !live.code_tab
                        || draft.input.entity_id() != source
                        || draft.document != doc.document_id()
                        || !live.owns_frame(window, cx)
                    {
                        return None;
                    }
                    Some(cache.get(doc.revision(), || {
                        Scope::definitions_only(completion::project(doc))
                    }))
                });
            }
            editor
        })
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        *self.input.read(cx).text() != self.base
    }

    pub(super) fn remount(&mut self, window: &mut Window, cx: &mut Context<BlueLive>) {
        let text = self.input.read(cx).text().to_string();
        self.evaluation = None;
        self.input = Self::input(&self.kind, &text, window, cx);
        self._observe = cx.observe(&self.input, |_, _, cx| cx.notify());
    }

    fn canonical<'a>(&self, projection: &'a Projection) -> Option<&'a str> {
        if self.document != projection.data.document {
            return None;
        }
        match &self.kind {
            Kind::LiveCode => Some(&projection.data.live_code_text),
            Kind::Score(id) => projection.by_id(id)?.score_text.as_deref(),
            Kind::Script(id, language) => {
                let cell = projection.by_id(id)?;
                if crate::script_highlighting::resource(&cell.kind) != *language {
                    return None;
                }
                cell.script_text.as_deref()
            }
        }
    }

    fn edit(&self, text: String) -> BlueLiveEdit {
        match &self.kind {
            Kind::LiveCode => BlueLiveEdit::SetLiveCode { text },
            Kind::Score(id) => BlueLiveEdit::SetScoreText {
                id: id.clone(),
                text,
            },
            Kind::Script(id, _) => BlueLiveEdit::SetScriptText {
                id: id.clone(),
                text,
            },
        }
    }
}

impl BlueLive {
    pub(super) fn switch_tab(&mut self, code: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.code_tab == code {
            return;
        }
        self.cancel(cx);
        if let Some(draft) = self.code.as_mut() {
            draft.evaluation = None;
        }
        self.code_tab = code;
        self.notice = None;
        if code {
            self.sync_code(window, cx);
            if let Some(draft) = &self.code {
                draft.input.focus_handle(cx).focus(window, cx);
            }
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn sync_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = &self.projection {
            if (self.code_tab || self.code.is_some())
                && self.code.as_ref().is_none_or(|draft| !draft.dirty(cx))
            {
                if let Some(draft) = self
                    .code
                    .as_mut()
                    .filter(|draft| draft.document == view.data.document)
                {
                    if draft.base != view.data.live_code_text {
                        draft.base.clone_from(&view.data.live_code_text);
                        let next = draft.base.clone();
                        draft
                            .input
                            .update(cx, |input, cx| input.set_value(next, window, cx));
                    }
                } else {
                    self.code = Some(Draft::new(
                        Kind::LiveCode,
                        &view.data.document,
                        view.data.live_code_text.clone(),
                        window,
                        cx,
                    ));
                }
            }
            if let Some(draft) = self.score.as_mut().filter(|draft| !draft.dirty(cx)) {
                if let Some(value) = draft.canonical(view) {
                    if value != draft.base {
                        draft.base = value.into();
                        let next = draft.base.clone();
                        draft
                            .input
                            .update(cx, |input, cx| input.set_value(next, window, cx));
                    }
                } else {
                    self.score = None;
                }
            }
        }
    }

    pub(super) fn open_score(
        &mut self,
        scope: Scope,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.score.as_ref().is_some_and(|draft| draft.dirty(cx)) {
            if !self
                .score
                .as_ref()
                .is_some_and(|draft| matches!(&draft.kind, Kind::Score(current) | Kind::Script(current, _) if current == &id))
            {
                self.report(
                    "Apply or revert the open Live source draft before editing another cell.",
                    cx,
                );
                return;
            }
        } else {
            let Some(view) = self.projection.as_ref() else {
                return;
            };
            let Some(cell) = view.by_id(&id) else {
                return;
            };
            if shared_editor(cell).is_some() {
                let target = crate::project::Target::LiveCell(cell.slot, id);
                self.project
                    .update(cx, |project, cx| project.request_switch(target, window, cx));
                return;
            }
            let (kind, text) = if let Some(text) = &cell.score_text {
                (Kind::Score(id), text.clone())
            } else if let Some(text) = &cell.script_text {
                (
                    Kind::Script(id, crate::script_highlighting::resource(&cell.kind)),
                    text.clone(),
                )
            } else {
                return;
            };
            self.score = Some(Draft::new(kind, &scope.document, text, window, cx));
        }
        self.focus_score(window, cx);
        cx.notify();
    }

    pub(super) fn focus_score(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.score {
            draft.input.focus_handle(cx).focus(window, cx);
        }
    }

    fn apply_text(&mut self, code: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scope) = self.scope(window, cx) else {
            return;
        };
        let Some(draft) = self.draft(code) else {
            return;
        };
        if draft.input.read(cx).is_composing() {
            return;
        }
        let Some(view) = self.projection.as_ref() else {
            return;
        };
        if draft.canonical(view) != Some(draft.base.as_str())
            || view.data.revision != scope.revision
        {
            self.report(
                "This Live source changed. Copy your draft or revert to the current project text.",
                cx,
            );
            return;
        }
        let text = draft.input.read(cx).text().to_string();
        if text == draft.base {
            return;
        }
        let edit = draft.edit(text.clone());
        if self.apply(&scope, edit, window, cx)
            && let Some(draft) = self.draft_mut(code)
        {
            draft.base = text;
        }
        cx.notify();
    }

    fn revert_text(&mut self, code: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.owns_frame(window, cx) {
            return;
        }
        if code {
            self.code = None;
            self.sync_code(window, cx);
            if let Some(draft) = &self.code {
                draft.input.focus_handle(cx).focus(window, cx);
            }
        } else {
            self.score = None;
            self.focus.focus(window, cx);
        }
        self.notice = None;
        cx.notify();
    }

    fn draft(&self, code: bool) -> Option<&Draft> {
        if code {
            self.code.as_ref()
        } else {
            self.score.as_ref()
        }
    }

    fn draft_mut(&mut self, code: bool) -> Option<&mut Draft> {
        if code {
            self.code.as_mut()
        } else {
            self.score.as_mut()
        }
    }

    fn editor(&self, draft: &Draft, code: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let dirty = draft.dirty(cx);
        let caption = if code {
            "Use Cmd/Ctrl+Enter to evaluate in Project Audio. Apply saves the draft."
        } else {
            match &draft.kind {
                Kind::Script(..) => "Live script source",
                _ => "GenericScore",
            }
        };
        div()
            .id(if code {
                "blue-live-code-editor"
            } else {
                "blue-live-score-editor"
            })
            .debug_selector(move || {
                if code {
                    "blue-live-code-editor".into()
                } else {
                    "blue-live-score-editor".into()
                }
            })
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .flex_1()
            .gap(unit(EDITOR_GAP))
            .child(div().blue_text(TextRole::Callout).child(caption))
            .child(
                div()
                    .min_h_0()
                    .flex_1()
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child({
                        let editor = Editor::new(&draft.input)
                            .size_full()
                            .blue_text(TextRole::Body)
                            .aria_label(if code {
                                "Blue Live code editor"
                            } else if matches!(&draft.kind, Kind::Script(..)) {
                                "Live script editor"
                            } else {
                                "Live score editor"
                            });
                        if code {
                            crate::workbench::code_repository::offer(editor, &draft.input)
                        } else {
                            editor
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(6.))
                    .child(
                        button("blue-live-apply-text", "Apply")
                            .disabled(!dirty)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.apply_text(code, window, cx)
                            })),
                    )
                    .child(
                        button(
                            "blue-live-revert-text",
                            if code { "Revert" } else { "Close" },
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| this.revert_text(code, window, cx),
                        )),
                    )
                    .when(code, |bar| {
                        bar.when_some(self.notice.clone(), |bar, notice| {
                            bar.child(div().text_color(rgb(palette::DANGER)).child(notice))
                        })
                    }),
            )
    }

    pub(super) fn code_view(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .key_context("CsoundEvaluation")
            .on_action(cx.listener(|live, _: &crate::EvaluateCsound, window, cx| {
                if !live.code_tab || !live.owns_frame(window, cx) {
                    return;
                }
                let Some(draft) = live.code.as_mut() else {
                    return;
                };
                let Some(scope) = document(&live.project, cx) else {
                    return;
                };
                if scope.document_id() != draft.document
                    || live.projection.as_ref().is_none_or(|view| {
                        view.data.revision != scope.revision()
                            || draft.canonical(view) != Some(draft.base.as_str())
                    })
                {
                    return;
                }
                crate::workbench::evaluation::submit(
                    &mut draft.evaluation,
                    &draft.input,
                    blue_host::engine::EvaluationLanguage::Orchestra,
                    &live.project,
                    &live.player,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(
                |live, action: &crate::workbench::code_repository::InsertSnippet, window, cx| {
                    let Some(scope) = live.scope(window, cx) else {
                        return;
                    };
                    let Some(draft) = live.code.as_ref() else {
                        return;
                    };
                    let input = draft.input.clone();
                    let source = input.entity_id();
                    let owner = cx.weak_entity();
                    let action = action.clone();
                    window.defer(cx, move |window, cx| {
                        crate::workbench::code_repository::choose(
                            &action,
                            &input,
                            move |window, cx| {
                                let Some(owner) = owner.upgrade() else {
                                    return false;
                                };
                                let live = owner.read(cx);
                                let Some(draft) = live.code.as_ref() else {
                                    return false;
                                };
                                live.code_tab
                                    && live.current(&scope, window, cx)
                                    && !live.project.read(cx).prompt_active()
                                    && draft.input.entity_id() == source
                                    && draft.document == scope.document
                                    && live.projection.as_ref().is_some_and(|view| {
                                        view.data.revision == scope.revision
                                            && draft.canonical(view) == Some(draft.base.as_str())
                                    })
                            },
                            window,
                            cx,
                        );
                    });
                },
            ))
            .children(self.code.as_ref().map(|draft| {
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(self.editor(draft, true, cx).into_any_element())
            }))
    }

    pub(super) fn score_view(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        const PADDING: f32 = 6.;
        // Yield space to the wrapped toolbar and minimum grid before scrolling
        // Live Space. Keep the caption, two lines of source and actions.
        let scalable = 2. * PADDING
            + TextRole::Callout.line_height()
            + 2. * EDITOR_GAP
            + 2. * TextRole::Body.line_height()
            + controls::BUTTON_HEIGHT;
        // The top rule, wrapper and Kit input borders and padding stay in pixels.
        let fixed = px(1.) + (px(2.) + InputSize::default().input_py()) * 2.;
        let minimum = unit(scalable).to_pixels(window.rem_size()) + fixed;
        self.score.as_ref().map(|draft| {
            div()
                .flex()
                .flex_col()
                .h(unit(158.))
                .min_h(minimum)
                .flex_initial()
                .border_t_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .bg(rgb(palette::SURFACE))
                .p(unit(PADDING))
                .child(self.editor(draft, false, cx))
                .into_any_element()
        })
    }
}

#[cfg(test)]
impl BlueLive {
    pub(in crate::workbench) fn live_code_input_for_test(&self) -> Entity<EditorState> {
        self.code.as_ref().unwrap().input.clone()
    }
}
