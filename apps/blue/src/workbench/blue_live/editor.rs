use super::*;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::component::{
    Size as InputSize,
    input::{Editor, EditorState, InputEvent},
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
    _events: Subscription,
    timer: Option<Task<()>>,
    generation: u64,
    revision: u32,
    evaluation: Option<crate::workbench::evaluation::Pending>,
}

impl Draft {
    fn new(
        kind: Kind,
        view: &Projection,
        text: String,
        window: &mut Window,
        cx: &mut Context<BlueLive>,
    ) -> Self {
        let input = Self::input(&kind, &text, window, cx);
        let events = Self::listen(&input, window, cx);
        Self {
            kind,
            document: view.data.document.clone(),
            revision: view.data.revision,
            base: text,
            input,
            _events: events,
            timer: None,
            generation: 0,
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
                .undo_group_interval(Duration::from_millis(500))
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
        self.input.read(cx).is_composing() || *self.input.read(cx).text() != self.base
    }

    pub(super) fn remount(&mut self, window: &mut Window, cx: &mut Context<BlueLive>) {
        let text = self.input.read(cx).text().to_string();
        self.evaluation = None;
        self.input = Self::input(&self.kind, &text, window, cx);
        self.timer = None;
        self._events = Self::listen(&self.input, window, cx);
    }

    fn listen(
        input: &Entity<EditorState>,
        window: &Window,
        cx: &mut Context<BlueLive>,
    ) -> Subscription {
        crate::workbench::listeners::listen(cx, input, window, |live, input, event, window, cx| {
            if !matches!(
                event,
                InputEvent::Change | InputEvent::Blur | InputEvent::Focus
            ) {
                return;
            }
            let Some(scope) = live.scope(window, cx) else {
                return;
            };
            let target = live.target.clone();
            let code = live.code_tab;
            let Some(draft) = live.draft_mut(code).filter(|d| d.input == *input) else {
                return;
            };
            draft.timer = None;
            // A deferred blur can arrive after another edit in the same input.
            draft.generation = draft.generation.wrapping_add(1);
            let generation = draft.generation;
            cx.notify();
            let blur = matches!(event, InputEvent::Blur);
            if !draft.dirty(cx)
                || input.read(cx).is_composing()
                || cx.active_window() != Some(scope.window)
                || input.focus_handle(cx).is_focused(window) == blur
            {
                return;
            }
            let source = input.entity_id();
            let settle = move |panel: Entity<BlueLive>, window: &mut Window, cx: &mut App| {
                let live = panel.read(cx);
                if live.current(&scope, window, cx)
                    && cx.active_window() == Some(scope.window)
                    && live.target == target
                    && live.code_tab == code
                    && !live.project.read(cx).prompt_active()
                    && live.draft(code).is_some_and(|draft| {
                        draft.input.entity_id() == source
                            && draft.generation == generation
                            && draft.input.focus_handle(cx).is_focused(window) != blur
                    })
                {
                    BlueLive::settle_from_host(&panel, Settlement::Automatic, window, cx);
                }
            };
            if blur {
                let weak = cx.weak_entity();
                window.defer(cx, move |window, cx| {
                    if let Some(panel) = weak.upgrade() {
                        settle(panel, window, cx);
                    }
                });
            } else {
                let timer = cx.background_executor().timer(Duration::from_millis(500));
                draft.timer = Some(cx.spawn_in(window, async move |weak, cx| {
                    timer.await;
                    _ = cx.update(|window, cx| {
                        if let Some(panel) = weak.upgrade() {
                            settle(panel, window, cx);
                        }
                    });
                }));
            }
        })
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
                    draft.revision = view.data.revision;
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
                        view,
                        view.data.live_code_text.clone(),
                        window,
                        cx,
                    ));
                }
            }
            if let Some(draft) = self.score.as_mut().filter(|draft| !draft.dirty(cx)) {
                draft.revision = view.data.revision;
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

    pub(super) fn open_score(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.score.as_ref().is_some_and(|draft| draft.dirty(cx)) {
            if !self
                .score
                .as_ref()
                .is_some_and(|draft| matches!(&draft.kind, Kind::Score(current) | Kind::Script(current, _) if current == &id))
            {
                self.report(
                    "Finish the open Live source edit before editing another cell.",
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
            self.score = Some(Draft::new(kind, view, text, window, cx));
        }
        self.focus_score(window, cx);
        cx.notify();
    }

    pub(super) fn focus_score(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.score {
            draft.input.focus_handle(cx).focus(window, cx);
        }
    }

    pub(super) fn settle_from_host(
        panel: &Entity<Self>,
        settlement: Settlement,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let live = panel.read(cx);
        if !live.draft(live.code_tab).is_some_and(|d| d.dirty(cx)) {
            return true;
        }
        let Some(owner) = live.owner.upgrade() else {
            return false;
        };
        let main = live.main;
        let settle = |window: &mut Window, cx: &mut App| {
            owner.update(cx, |shell, cx| {
                shell.blue_live.as_ref() == Some(panel)
                    && shell.publish_live_text(settlement, window, cx)
            })
        };
        // Automatic publication checks sibling windows for modals. Keep the
        // host as the issuing frame so that check never re-enters it.
        if matches!(settlement, Settlement::Automatic) || window.window_handle() == main {
            settle(window, cx)
        } else {
            main.update(cx, |_, window, cx| settle(window, cx))
                .unwrap_or(false)
        }
    }

    pub(super) fn prepare_text(
        &self,
        cx: &App,
    ) -> Result<Option<(EntityId, String, BlueLiveEdit)>, &'static str> {
        let Some(draft) = self.draft(self.code_tab).filter(|d| d.dirty(cx)) else {
            return Ok(None);
        };
        if draft.input.read(cx).is_composing() {
            return Err("Finish composing the Blue Live text first.");
        }
        let stale =
            "This Live source changed. Copy your edits before choosing Reload project text.";
        let view = self.projection.as_ref().ok_or(stale)?;
        let doc = document(&self.project, cx).ok_or(stale)?;
        if draft.canonical(view) != Some(draft.base.as_str())
            || doc.document_id() != draft.document
            || doc.revision() != draft.revision
            || view.data.revision != draft.revision
            || !matches!(&draft.kind, Kind::LiveCode)
                && !matches!((&draft.kind, &self.target), (Kind::Score(id) | Kind::Script(id, _), Some(Target::Cell(target))) if id == target)
        {
            return Err(stale);
        }
        let text = draft.input.read(cx).text().to_string();
        Ok(Some((
            draft.input.entity_id(),
            text.clone(),
            draft.edit(text),
        )))
    }

    pub(super) fn finish_text(&mut self, source: EntityId, text: String, cx: &mut Context<Self>) {
        if let Some(draft) = self.draft_mut(self.code_tab)
            && draft.input.entity_id() == source
            && *draft.input.read(cx).text() == text
        {
            draft.base = text;
            draft.timer = None;
            self.notice = None;
            cx.notify();
        }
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

    fn stale_source(&self, draft: &Draft, cx: &App) -> bool {
        self.projection.as_ref().is_some_and(|view| {
            draft.revision != view.data.revision || draft.document != view.data.document
        }) && draft.dirty(cx)
    }

    fn reload_source(&mut self, source: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.draft(self.code_tab) else {
            return;
        };
        if draft.input.entity_id() != source
            || !self.owns_frame(window, cx)
            || self.project.read(cx).prompt_active()
            || draft.input.read(cx).is_composing()
            || !self.stale_source(draft, cx)
        {
            return;
        }
        let same_cell = self
            .projection
            .as_ref()
            .and_then(|view| draft.canonical(view))
            .is_some();
        self.notice = None;
        if self.code_tab {
            self.code = None;
            self.sync_code(window, cx);
            if let Some(draft) = &self.code {
                draft.input.focus_handle(cx).focus(window, cx);
            }
        } else {
            self.score = None;
            if same_cell && let Some(id) = self.selected_id() {
                self.open_score(id, window, cx);
            } else {
                self.focus.focus(window, cx);
            }
        }
        cx.notify();
    }

    fn editor(
        &self,
        draft: &Draft,
        code: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + Styled + use<> {
        let source = draft.input.entity_id();
        let stale = self.stale_source(draft, cx);
        let caption = if code {
            "Use Cmd/Ctrl+Enter to evaluate in Project Audio."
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
            .when(stale, |editor| {
                editor.child(
                    controls::button("blue-live-reload", "Reload project text").on_click(
                        cx.listener(move |live, _, window, cx| {
                            live.reload_source(source, window, cx);
                        }),
                    ),
                )
            })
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
            .when(code, |bar| {
                bar.when_some(self.notice.clone(), |bar, notice| {
                    bar.child(div().text_color(rgb(palette::DANGER)).child(notice))
                })
            })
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
        // Keep the caption and two source lines as the pane shrinks.
        let scalable =
            TextRole::Callout.line_height() + EDITOR_GAP + 2. * TextRole::Body.line_height();
        // The wrapper and Kit input borders and padding stay in pixels.
        let fixed = (px(2.) + InputSize::default().input_py()) * 2.;
        let editor_minimum = unit(scalable).to_pixels(window.rem_size()) + fixed;
        let pane_minimum = editor_minimum + unit(PADDING).to_pixels(window.rem_size()) + px(1.);
        self.score.as_ref().map(|draft| {
            div()
                .flex()
                .flex_col()
                .h(unit(158.))
                .min_h(pane_minimum)
                .flex_initial()
                .border_t_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .bg(rgb(palette::SURFACE))
                .px(unit(PADDING))
                .pt(unit(PADDING))
                .child(self.editor(draft, false, cx).min_h(editor_minimum))
                // Yield the bottom inset so scrolling to the end can reveal
                // the whole editor in a viewport as short as the editor itself.
                .child(div().h(unit(PADDING)).min_h_0().flex_initial())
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
