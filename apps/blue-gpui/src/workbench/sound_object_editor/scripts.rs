//! Script authoring and Test use the same detached draft snapshot as other
//! score editors. The Workbench owns the request and the native host runs it.
use super::*;
use crate::{style::unit, workbench::score_preview};
use blue_data::project::ScoreScriptLanguage;
use gpui_kit::{
    component::{Disableable, checkbox::Checkbox, highlighter::LanguageRegistry},
    prelude::FluentBuilder,
};

pub(super) fn editor_language(language: ScoreScriptLanguage) -> Option<&'static str> {
    let name = match language {
        ScoreScriptLanguage::Python => "python",
        ScoreScriptLanguage::JavaScript => "javascript",
        ScoreScriptLanguage::Clojure => "clojure",
    };
    LanguageRegistry::singleton().language(name).map(|_| name)
}

impl SoundObjectEditor {
    pub(super) fn script_toolbar(
        &self,
        header: Div,
        draft: &Draft,
        language: ScoreScriptLanguage,
        readonly: bool,
        cx: &Context<Self>,
    ) -> Div {
        let binding = draft.binding.clone();
        let test_binding = binding.clone();
        let presentation = self.presentation;
        let input = draft.code.entity_id();
        let checkbox = Checkbox::new(("score-script-process-on-load", draft.code.entity_id()))
            .debug_selector(|| "score-script-process-on-load".into())
            .label("Process on Load")
            .checked(draft.process_on_load.unwrap_or(false))
            .disabled(readonly)
            .on_click(cx.listener(move |view, checked: &bool, window, cx| {
                if view.readonly(cx)
                    || view
                        .rendered_scope(&binding, presentation, window, cx)
                        .is_none()
                {
                    return;
                }
                let Some(draft) = view.draft.as_mut().filter(|draft| {
                    Rc::ptr_eq(&draft.binding, &binding)
                        && draft.code.entity_id() == input
                        && !draft.composing(cx)
                }) else {
                    return;
                };
                draft.process_on_load = Some(*checked);
                // Keep Escape and typing in the shared editor's focus scope.
                draft.code.focus_handle(cx).focus(window, cx);
                view.notice = None;
                view.cancel_script_test(cx);
                cx.notify();
            }));
        let running = self.score_test.script_ticket();
        let test = score_preview::button(
            "score-script-test",
            &test_binding.target,
            test_binding.revision,
        )
        .when(running.is_some(), |button| {
            button.label("Cancel Test").tooltip("Cancel score test")
        })
        .disabled(readonly)
        .on_click(cx.listener(move |view, _, window, cx| {
            if let Some(ticket) = &running {
                if view
                    .rendered_scope(&test_binding, presentation, window, cx)
                    .is_some_and(|scope| view.current(&scope, window, cx))
                    && view.score_test.cancel_script_ticket(ticket)
                {
                    cx.notify();
                }
            } else {
                view.test_script(&test_binding, presentation, window, cx);
            }
        }));
        header
            .flex_wrap()
            .min_h(unit(30.))
            .when(language != ScoreScriptLanguage::Python, |header| {
                header.child(div().flex_1())
            })
            .child(checkbox)
            .when(language == ScoreScriptLanguage::Python, |header| {
                header.child(div().flex_1())
            })
            .child(test)
    }

    pub(super) fn test_script(
        &self,
        binding: &Rc<SoundObjectBinding>,
        presentation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.score_test.script_running()
            && let Some(scope) = self.rendered_scope(binding, presentation, window, cx)
            && self.current(&scope, window, cx)
        {
            cx.emit(Request::Test(scope));
        }
    }
}

#[cfg(test)]
mod tests;
