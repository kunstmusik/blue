//! The detached voice uses authored values only. Orchestra's live controls
//! require a project assignment, so keep these inputs in the library draft.
use super::*;
use ResourceFieldKey::{BlueX7Algorithm, BlueX7Feedback, BlueX7Transpose};

impl Item {
    pub(super) fn voice_fields(
        &self,
        draft: &Draft,
        automated: &[ResourceFieldKey],
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let number = |key, caption, width| {
            let locked = automated.contains(&key);
            let field = input(draft, key, caption, self.busy || locked, window, cx)?;
            Some(labeled(caption, width, locked, field))
        };
        let algorithm = draft.short_value(BlueX7Algorithm, cx).map(|current| {
            let locked = automated.contains(&BlueX7Algorithm);
            let disabled = self.busy || draft.composing(cx) || locked;
            let button = choice_button(
                "library-editor-blue-x7-algorithm",
                format!("Algorithm {current}"),
                disabled,
            )
            .w_full()
            .justify_between()
            .bg(rgb(INPUT_FILL))
            .accessibility_label(format!("Algorithm, {current}"))
            .child(Icon::new(IconName::ChevronDown).size(unit(14.)));
            if disabled {
                return labeled("Algorithm (1–32)", 148., locked, button);
            }
            let item = cx.weak_entity();
            let request = self.request;
            let select = button.dropdown_menu(move |menu, window, _| {
                (1..=32).fold(crate::menus::bounded_popup(menu, window), |menu, n| {
                    let item = item.clone();
                    menu.item(
                        PopupMenuItem::element(move |_, _| {
                            crate::style::popup::label(format!("Algorithm {n}"))
                                .debug_selector(move || format!("library-blue-x7-algorithm-{n}"))
                        })
                        .accessibility_label(format!("Algorithm {n}"))
                        .checked(current == n.to_string())
                        .on_click(move |_, window, cx| {
                            let _ = item.update(cx, |item, cx| {
                                item.choose_algorithm(request, n, window, cx);
                            });
                        }),
                    )
                })
            });
            labeled("Algorithm (1–32)", 148., locked, select)
        });
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .gap(unit(12.))
            .px(unit(12.))
            .py(unit(8.))
            .bg(rgb(palette::SIDEBAR))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .children(algorithm)
            .children(number(BlueX7Transpose, "Key Transpose (−24…+24 st)", 180.))
            .children(number(BlueX7Feedback, "Feedback (0–7)", 108.))
    }
}

fn labeled(caption: &'static str, width: f32, locked: bool, field: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(unit(width))
        .gap(unit(4.))
        .child(
            div()
                .blue_text(TextRole::Body)
                .text_color(rgb(palette::MUTED))
                .child(caption),
        )
        .child(field)
        .when(locked, |el| el.child(label("Automated · read only")))
}
