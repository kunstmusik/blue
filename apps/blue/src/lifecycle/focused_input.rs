use crate::{style::text_selection, workbench::code_repository::opcodes::scan};
use gpui_kit::{
    App, Context, Empty, IntoElement, Render, WeakFocusHandle, Window,
    base::{Root, RootPlugin},
    component::{WindowExt as _, input::AnyInputState},
};

pub(crate) fn install(cx: &mut App) {
    Root::register_plugin(cx, |_, _| FocusedInput::default());
}

#[derive(Default)]
struct FocusedInput {
    last_focus: Option<WeakFocusHandle>,
    #[cfg(test)]
    lookups: usize,
}

impl RootPlugin for FocusedInput {
    fn prepare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = window.focused(cx).filter(|_| window.is_window_active());
        let focus = focus.map(|focus| focus.downgrade());
        if self.last_focus == focus {
            return;
        }
        self.last_focus = focus.clone();
        let Some(focus) = focus else { return };
        let Some(root) = window.root::<Root>().flatten() else {
            return;
        };
        // Kit publishes the focused state while rendering the input. Recover
        // creation hooks after the draw, once that state can be resolved.
        let owner = root.entity_id();
        cx.defer_in(window, move |this, window, cx| {
            if this.last_focus.as_ref() != Some(&focus)
                || window
                    .root::<Root>()
                    .flatten()
                    .is_none_or(|root| root.entity_id() != owner)
            {
                return;
            }
            let rendered = focus.upgrade().is_some_and(|focus| {
                window.is_window_active() && focus.is_focused(window) && focus.is_rendered(window)
            });
            if !rendered {
                this.last_focus = None;
                return;
            }
            #[cfg(test)]
            {
                this.lookups += 1;
            }
            if let Some(input) = window.focused_input(cx) {
                recover(input, cx);
            }
        });
    }

    fn has_open_layers(&self, _: &App) -> bool {
        false
    }
}

impl Render for FocusedInput {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

fn recover(input: AnyInputState, cx: &mut App) {
    match input {
        AnyInputState::Input(input) => text_selection::recover_field(input, cx),
        AnyInputState::Textarea(input) => text_selection::recover_field(input, cx),
        AnyInputState::Editor(editor) => {
            text_selection::recover_editor(&editor, cx);
            scan::recover_focus(&editor, cx);
        }
        AnyInputState::Otp(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        self as gpui, AppContext as _, FocusHandle, InteractiveElement as _, TestAppContext, div,
    };

    struct Control(FocusHandle);

    impl Render for Control {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().id("non-input").track_focus(&self.0)
        }
    }

    #[gpui::test]
    fn unchanged_non_input_focus_skips_text_selection_recovery(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let focus = cx.update(|cx| cx.focus_handle());
        let handle = cx.add_window(|window, cx| {
            let control = cx.new(|_| Control(focus.clone()));
            Root::new(control, window, cx)
        });
        cx.update(|cx| {
            handle
                .update(cx, |_, window, cx| {
                    window.activate_window();
                    focus.focus(window, cx);
                })
                .unwrap();
        });
        cx.run_until_parked();

        for _ in 0..3 {
            cx.update(|cx| {
                handle
                    .update(cx, |root, window, cx| {
                        assert!(focus.is_focused(window) && focus.is_rendered(window));
                        assert_eq!(root.plugin::<FocusedInput>().unwrap().read(cx).lookups, 1);
                        window.refresh();
                    })
                    .unwrap();
            });
        }
    }
}
