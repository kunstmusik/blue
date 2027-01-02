use super::*;
use crate::settings::{install_at, save_control};
use gpui_kit::{
    self as gpui, AppContext as _, ParentElement as _, TestAppContext,
    component::{
        Root,
        input::{Editor, Input, InputState, TextDecoration},
    },
    div,
};
use std::sync::Mutex;

/// Each listing records its engine path and its cancellation flag.
static LISTED: Mutex<Vec<(String, Arc<AtomicBool>)>> = Mutex::new(Vec::new());

fn fake(
    preferences: RuntimePreferences,
    cancelled: &Arc<AtomicBool>,
) -> Result<Vec<Opcode>, String> {
    let engine = preferences.engine;
    LISTED
        .lock()
        .unwrap()
        .push((engine.clone(), cancelled.clone()));
    if engine.ends_with("broken") {
        return Err("no engine".into());
    }
    Ok(vec![Opcode {
        name: std::path::Path::new(&engine)
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .into(),
        outputs: "a".into(),
        inputs: "k".into(),
        deprecated: false,
    }])
}

fn engine(name: &str, cx: &mut TestAppContext) {
    let path = std::env::temp_dir().join(name).display().to_string();
    cx.update(|cx| save_control(|defaults| defaults.runtime.engine = path, cx).unwrap());
}

fn listed() -> usize {
    LISTED.lock().unwrap().len()
}

fn shows(name: &str, cx: &mut TestAppContext) -> bool {
    cx.read(|cx| format!("{:?}", current(cx)).contains(&format!("a {name} k")))
}

fn scan(cx: &mut TestAppContext) {
    cx.update(request);
    cx.run_until_parked();
}

// One test, because the fake's record is shared.
#[gpui::test]
fn listings_are_kept_per_path_and_failures_are_not_repeated(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        install_at(dir.path().join("settings.json"), cx);
        // Without installation nothing is listed.
        request(cx);
        assert!(Arc::ptr_eq(&current(cx), &menu::bundled()));
        install_with(fake, cx);
    });

    engine("first_op", cx);
    cx.update(|cx| {
        request(cx);
        // The menu does not wait.
        assert!(Arc::ptr_eq(&current(cx), &menu::bundled()));
        request(cx);
    });
    cx.run_until_parked();
    assert_eq!(listed(), 1);
    assert!(shows("first_op", cx));
    let kept = cx.read(current);
    scan(cx);
    assert!(Arc::ptr_eq(&kept, &cx.read(current)));
    assert_eq!(listed(), 1);

    // A result for other paths is not offered.
    engine("broken", cx);
    assert!(Arc::ptr_eq(&cx.read(current), &menu::bundled()));
    scan(cx);
    scan(cx);
    assert_eq!(listed(), 2);
    assert!(Arc::ptr_eq(&cx.read(current), &menu::bundled()));

    // A listing for replaced paths is cancelled and its result discarded.
    engine("older_op", cx);
    cx.update(request);
    engine("newer_op", cx);
    cx.update(request);
    cx.run_until_parked();
    assert!(shows("newer_op", cx) && !shows("older_op", cx));
    for (path, cancelled) in LISTED.lock().unwrap().iter() {
        assert_eq!(
            cancelled.load(Ordering::Acquire),
            !path.ends_with("newer_op"),
            "{path}"
        );
    }

    // Only a Csound editor's focus starts a listing.
    engine("focus_op", cx);
    let before = listed();
    let window = cx.add_window(|_, _| gpui::Empty);
    let [plain, csound_editor] = cx
        .update_window(window.into(), |_, window, cx| {
            gpui_kit::component::init(cx);
            ["text", csound::LANGUAGE]
                .map(|language| cx.new(|cx| EditorState::new(window, cx).language(language)))
        })
        .unwrap();
    for (input, expected) in [(plain, before), (csound_editor, before + 1)] {
        cx.update_window(window.into(), |_, _, cx| {
            input.update(cx, |_, cx| cx.emit(InputEvent::Focus));
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(listed(), expected);
    }
    assert!(shows("focus_op", cx));
}

#[gpui::test]
fn text_selection_hooks_survive_discarding_a_new_editor_on_close(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    cx.update(|cx| install_with(|_, _| Ok(Vec::new()), cx));
    let closing = cx.add_empty_window();
    closing.update(|window, cx| {
        let _editor = cx.new(|cx| EditorState::new(window, cx));
        window.remove_window();
    });
    cx.run_until_parked();

    let (input, view) =
        cx.add_window_view(|window, cx| InputState::new(window, cx).default_value("Blue"));
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.update(|window, cx| {
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.set_selected_range(1..3, cx);
        })
    });
    view.run_until_parked();
    view.update(|_, cx| assert_eq!(input.read(cx).decorations()[0].range, 1..3));
}

#[derive(Default)]
struct Fields {
    author: Option<Entity<InputState>>,
    code: Option<Entity<EditorState>>,
}

impl gpui::Render for Fields {
    fn render(&mut self, _: &mut gpui::Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .children(self.author.as_ref().map(Input::new))
            .children(self.code.as_ref().map(Editor::new))
    }
}

#[gpui::test]
fn text_selection_and_opcode_focus_survive_a_close_in_the_creation_batch(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    cx.update(|cx| {
        install_with(
            |_, _| {
                Ok(vec![Opcode {
                    name: "surviving_editor".into(),
                    outputs: "a".into(),
                    inputs: "k".into(),
                    deprecated: false,
                }])
            },
            cx,
        );
    });
    let mut fields = None;
    let survivor = cx.add_window(|window, cx| {
        let body = cx.new(|_| Fields::default());
        fields = Some(body.clone());
        Root::new(body, window, cx)
    });
    let fields = fields.unwrap();
    let closing = cx.add_window(|_, _| gpui::Empty);
    cx.update(|cx| {
        survivor
            .update(cx, |_, window, _| window.activate_window())
            .unwrap()
    });
    cx.run_until_parked();

    let (author, code) = cx.update(|cx| {
        let code = survivor
            .update(cx, |_, window, cx| {
                cx.new(|cx| EditorState::new(window, cx).language(csound::LANGUAGE))
            })
            .unwrap();
        closing
            .update(cx, |_, window, cx| {
                let _discarded = cx.new(|cx| EditorState::new(window, cx));
                window.remove_window();
            })
            .unwrap();
        let author = survivor
            .update(cx, |_, window, cx| {
                let author = cx.new(|cx| InputState::new(window, cx).default_value("Blue"));
                author.update(cx, |state, cx| {
                    state.focus(window, cx);
                    state.set_selected_range(1..3, cx);
                });
                author
            })
            .unwrap();
        fields.update(cx, |fields, cx| {
            fields.author = Some(author.clone());
            fields.code = Some(code.clone());
            cx.notify();
        });
        (author, code)
    });
    cx.run_until_parked();
    cx.read(|cx| {
        assert_eq!(cx.windows(), [survivor.into()]);
        assert_eq!(
            author.read(cx).decorations(),
            &[TextDecoration::new(
                1..3,
                crate::style::text_selection::foreground()
            )]
        );
        assert!(!is_observed::<Scan>(code.entity_id(), cx));
        assert!(cx.global::<Scan>().paths.is_none());
    });

    cx.update(|cx| {
        survivor
            .update(cx, |_, window, cx| {
                code.update(cx, |state, cx| state.focus(window, cx));
            })
            .unwrap();
    });
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(is_observed::<Scan>(code.entity_id(), cx));
        assert!(author.read(cx).decorations().is_empty());
    });
    assert!(shows("surviving_editor", cx));
}
