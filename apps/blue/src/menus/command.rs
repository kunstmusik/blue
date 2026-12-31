//! In-window commands share Kit's popup navigation, selection and dismissal.
//! Kit draws its own key badge at 12/12 even on an element with an action.
//! Supply the hint and the corresponding dispatch together so there is one
//! binding lookup path, one visible shortcut and one activation.
use crate::style::{BlueTypography, TextRole, measured, unit};
use gpui_kit::{
    component::{ActiveTheme, kbd::Kbd, menu::PopupMenuItem},
    *,
};

#[derive(Clone)]
pub(super) struct CommandContext {
    pub target: Option<FocusHandle>,
    pub trigger: FocusHandle,
    pub output: Option<WeakEntity<crate::panels::Output>>,
}

impl CommandContext {
    pub(super) fn item(
        &self,
        name: SharedString,
        action: Box<dyn Action>,
        popup: FocusHandle,
    ) -> PopupMenuItem {
        let context = self.clone();
        let target = self.target.clone();
        let label = name.clone();
        let binding = action.boxed_clone();
        let output = self.output.clone();
        PopupMenuItem::element(move |window, cx| {
            let shortcut = context.shortcut(&*binding, &popup, window);
            command_label(label.clone(), shortcut, cx)
        })
        .accessibility_label(name)
        .on_click(move |_, window, cx| {
            // Pressing the menu dismisses an Output preview. Its entity
            // still owns the range but its focus handle no longer dispatches.
            if action.as_any().is::<gpui_kit::component::input::Copy>()
                && let Some(output) = &output
            {
                let _ = output.update(cx, |output, cx| output.copy(cx));
                return;
            }
            if let Some(target) = &target {
                target.focus(window, cx);
            }
            window.dispatch_action(action.boxed_clone(), cx);
        })
    }

    // DropdownMenu has no separate previous-focus override. Resolve against
    // actual handles each frame, including in a submenu, never the key context
    // of the element the window happened to paint last.
    fn shortcut(
        &self,
        action: &dyn Action,
        popup: &FocusHandle,
        window: &Window,
    ) -> Option<String> {
        let binding = self
            .target
            .iter()
            .chain([&self.trigger, popup])
            .find_map(|handle| window.highest_precedence_binding_for_action_in(action, handle))
            .or_else(|| {
                window
                    .highest_precedence_binding_for_action_in_context(action, KeyContext::default())
            })?;
        // Keep Kit's first-stroke convention and the displayed modifiers on Windows.
        let key = binding.keystrokes().first()?;
        Some(Kbd::format(&Keystroke {
            key: key.key().into(),
            modifiers: *key.modifiers(),
            key_char: None,
        }))
    }
}

fn command_label(label: SharedString, shortcut: Option<String>, cx: &App) -> Div {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .min_h(unit(28.))
        .items_center()
        .gap(unit(12.))
        .font_family(cx.theme().font_family.clone())
        .font_weight(FontWeight::NORMAL)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .blue_text(TextRole::Body)
                .child(measured(label)),
        )
        .children(shortcut.map(|text| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_color(cx.theme().muted_foreground)
                .blue_text(TextRole::Callout)
                .child(measured(text))
        }))
}
