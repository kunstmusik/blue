//! Script authoring and Test use the same detached draft snapshot as other
//! score editors. The Workbench owns the request and the native host runs it.
use super::*;
use crate::style::BlueButton;
use crate::style::unit;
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
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let binding = draft.binding.clone();
        let presentation = self.presentation;
        let input = draft.code.entity_id();
        let checkbox = Checkbox::new(("score-script-process-on-load", draft.code.entity_id()))
            .debug_selector(|| "score-script-process-on-load".into())
            .blue_label("Process on Load")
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
                view.cancel_object_test(cx);
                view.schedule_edit(window, cx);
                cx.notify();
            }));
        let test = self.test_button(
            "score-script-test",
            self.rendered_scope(&draft.binding, presentation, window, cx)
                .filter(|scope| self.current(scope, window, cx))
                .map(TestScope::Content),
            cx,
        );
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
        if let Some(scope) = self.rendered_scope(binding, presentation, window, cx) {
            self.test(&TestScope::Content(scope), window, cx);
        }
    }
}

#[cfg(test)]
mod tests;
