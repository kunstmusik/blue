//! Isolated source editors and Csound completion with bundled names and generated help.
//! No engine scanner, manual client, evaluation handler or project is installed.
use super::*;
use crate::{
    csound::completion::{self, Scope},
    settings,
    style::{BlueTypography, TextRole},
};
use gpui_kit::component::input::{Editor, EditorState};

struct Frame(Entity<EditorState>);
impl Render for Frame {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(500.))
            .h_full()
            .child(Editor::new(&self.0).size_full().blue_text(TextRole::Body))
    }
}

pub(super) fn open(
    app: &mut VisualTestAppContext,
    viewport: Size<Pixels>,
    help: bool,
) -> io::Result<AnyWindowHandle> {
    let path = app.read(|cx| cx.global::<Audit>().home.join("completion.json"));
    let defaults = settings::Defaults {
        read_opcode_help_from_manual: false,
        ..Default::default()
    };
    fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({"version":1,"defaults":defaults}))?,
    )?;
    app.update(|cx| {
        settings::install_at(path, cx);
        assert!(!settings::read_opcode_help_from_manual(cx));
    });
    let mut input = None;
    let handle = app
        .open_offscreen_window(viewport, |window, cx| {
            let editor = cx.new(|cx| {
                let mut editor = EditorState::new(window, cx)
                    .line_number(true)
                    .soft_wrap(false)
                    .language(crate::csound::LANGUAGE);
                completion::install(&mut editor, cx.weak_entity(), |_, _| Some(Scope::default()));
                editor
            });
            input = Some(editor.clone());
            let frame = cx.new(|_| Frame(editor));
            cx.new(|cx| gpui::component::Root::new(frame, window, cx))
        })
        .map_err(io::Error::other)?
        .into();
    let input = input.unwrap();
    app.run_until_parked();
    app.update_window(handle, |_, window, cx| {
        input.update(cx, |editor, cx| editor.focus(window, cx))
    })
    .map_err(io::Error::other)?;
    app.run_until_parked();
    app.simulate_input(handle, if help { "oscili" } else { "osc" });
    app.run_until_parked();
    if help {
        app.simulate_keystrokes(handle, "escape left");
        app.update_window(handle, |_, window, cx| {
            input.update(cx, |editor, cx| editor.show_hover(window, cx))
        })
        .map_err(io::Error::other)?;
    } else if !app.read(|cx| input.read(cx).completion_menu_state().open) {
        app.simulate_keystrokes(handle, "ctrl-space");
    }
    app.run_until_parked();
    app.read(|cx| {
        let state = input.read(cx);
        assert_eq!(state.value().as_ref(), if help { "oscili" } else { "osc" });
        assert_eq!(state.completion_menu_state().open, !help);
        assert_eq!(state.hover_popover().is_some(), help);
    });
    Ok(handle)
}

/// Paired with rust/parity/desktop-audit/scripts.mjs. No script host or project.
pub(super) fn script(
    app: &mut VisualTestAppContext,
    viewport: Size<Pixels>,
    python: bool,
) -> io::Result<AnyWindowHandle> {
    let (language, source) = if python {
        ("python", "# café\nlevel = 42\nif level:\n    name = '音'")
    } else {
        (
            "javascript",
            "// café\nconst level = 42;\nif (level) {\n    const name = '音';\n}",
        )
    };
    let handle = app
        .open_offscreen_window(viewport, |window, cx| {
            let editor = cx.new(|cx| {
                EditorState::new(window, cx)
                    .line_number(true)
                    .soft_wrap(false)
                    .default_value(source)
                    .language(language)
            });
            let frame = cx.new(|_| Frame(editor));
            cx.new(|cx| gpui::component::Root::new(frame, window, cx))
        })
        .map_err(io::Error::other)?;
    app.run_until_parked();
    Ok(handle.into())
}
