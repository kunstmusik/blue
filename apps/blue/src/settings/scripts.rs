//! The Java helper's path and the projects that may always run scripts.
use super::{Settings, disk::heading, view::action};
use crate::style::{BlueTypography, TextRole};
use crate::{
    script_permission::{permission_label, store, visible},
    style::{palette, unit},
};
use gpui_kit::{
    component::input::{Input, InputState},
    *,
};

impl Settings {
    fn choose_java_helper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = {
            let value = self.java_helper.read(cx).value();
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| std::path::PathBuf::from(trimmed))
        };
        let paths = crate::file_dialog::open_paths(
            crate::file_dialog::specs::JAVA_HELPER
                .request()
                .starting_folder(current),
            window,
            cx,
        );
        let field = self.java_helper.downgrade();
        cx.spawn_in(window, async move |settings, cx| {
            let Ok(Some(paths)) = paths.await else {
                return;
            };
            let Some(path) = paths.first().and_then(|path| path.to_str()) else {
                return;
            };
            let path = path.to_owned();
            let _ = cx.update(|window, cx| {
                let _ = field.update(cx, |input, cx| input.set_value(path, window, cx));
                let _ = settings.update(cx, |settings, cx| settings.changed(cx));
            });
        })
        .detach();
    }

    pub(super) fn scripts_panel(
        &self,
        panel: Div,
        input: &Entity<InputState>,
        cx: &Context<Self>,
    ) -> Div {
        let path_input = |field: &Entity<InputState>, label: &'static str| {
            Input::new(field)
                .aria_label(label)
                .h(unit(30.))
                .px(unit(10.))
                .w_full()
                .blue_text(TextRole::Body)
                .rounded(unit(6.))
                .bg(rgb(palette::CANVAS))
                .border_1()
                .border_color(rgb(palette::CONTROL_EDGE))
        };
        // Label, explanation, then the field with its button, as in Electron.
        panel
            .child(heading("Java Helper"))
            .child(
                div()
                    .debug_selector(|| "settings-java-helper-help".into())
                    .flex()
                    .flex_col()
                    .child("Path to blue-java.jar")
                    .child(div().text_color(rgb(palette::MUTED)).child(
                        "Leave this empty to use the helper that comes with Blue. Choosing a helper does not give any project permission to run scripts.",
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(|| "settings-java-helper".into())
                            .child(
                                path_input(input, "Path to blue-java.jar"),
                            ),
                    )
                    .child(
                        action("settings-java-helper-choose", "Choose…", false, true)
                            .flex_none()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.choose_java_helper(window, cx)
                            })),
                    ),
            )
            .child(heading("Python Library"))
            .child(div().flex().flex_col()
                .child("User folder (optional)")
                .child(div().text_color(rgb(palette::MUTED)).child(
                    "Enter the full path to a trusted folder of Python modules. Reopen projects to use this setting. Packaged top-level modules take priority.",
                )))
            .child(div().debug_selector(|| "settings-user-python-lib".into())
                .child(path_input(&self.user_python_lib, "Python library folder")))
            .child(heading("Allowed Projects"))
            .children(self.allowed.is_empty().then(|| {
                div()
                    .text_color(rgb(palette::MUTED))
                    .child("No project may always run scripts.")
            }))
            .children(self.allowed.iter().enumerate().map(|(index, entry)| {
                let path = visible(&entry.path.display().to_string());
                let kind = entry.kind;
                let name = format!("Withdraw {} permission for {path}", permission_label(kind));
                let target = entry.path.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(unit(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(path))
                            .child(
                                div()
                                    .text_color(rgb(palette::MUTED))
                                    .child(permission_label(kind)),
                            ),
                    )
                    .child(
                        div()
                            .id(("settings-allowed-remove", index))
                            .debug_selector(move || format!("settings-allowed-remove-{index}"))
                            .role(accesskit::Role::Button)
                            .aria_label(name)
                            .tab_index(0)
                            .cursor_pointer()
                            .flex_none()
                            .rounded(unit(6.))
                            .border_1()
                            .border_color(rgb(palette::CONTROL_EDGE))
                            .px(unit(16.))
                            .py(unit(5.))
                            .hover(|style| style.border_color(rgb(palette::PRIMARY)))
                            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
                            .child("Withdraw")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.error = store::remove(cx, &target, kind)
                                    .err()
                                    .map(|error| format!("Could not remove the project: {error}"));
                                cx.notify();
                            })),
                    )
            }))
    }
}
