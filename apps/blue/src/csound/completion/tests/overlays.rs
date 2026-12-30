//! Exercise Kit's deferred popup layout, separate from provider-only tests.
use super::*;
use crate::style::{BlueTypography, TextRole, probe::named_nodes};
use gpui_kit::{
    Bounds, Context, Entity, IntoElement, ParentElement, Pixels, Render, Role, Styled,
    base::test_support::{find, snapshots, texts},
    component::{Root, input::Editor},
    div, px, size,
};

struct Pane(Entity<EditorState>);

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(Editor::new(&self.0).size_full().blue_text(TextRole::Body))
    }
}

fn assert_popup(view: &mut VisualTestContext, id: &'static str) -> Bounds<Pixels> {
    view.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        let popup = find(window, &[], &id.into()).unwrap_or_else(|| panic!("missing {id}"));
        let bounds = popup.bounds();
        let viewport = window.viewport_size();
        assert!(
            popup.visible()
                && !bounds.is_empty()
                && bounds.top() >= px(0.)
                && bounds.left() >= px(0.)
                && bounds.bottom() <= viewport.height
                && bounds.right() <= viewport.width,
            "{id}: {bounds:?} in {viewport:?}"
        );
        bounds
    })
}

// Kit renders the selected completion's Markdown in a sibling card with
// the same element ID as the list. Plain editor text must not count as help.
fn assert_painted(window: &Window, id: &'static str, expected: &str, area: Bounds<Pixels>) {
    let painted = texts(window);
    assert!(
        painted.iter().any(|text| {
            let bounds = text.bounds();
            text.path().contains(&id.into())
                && text.text() == expected
                && !text.is_alternative()
                && text.visible()
                && bounds.left() >= area.left()
                && bounds.top() >= area.top()
                && bounds.right() <= area.right()
                && bounds.bottom() <= area.bottom()
        }),
        "expected {expected} in {id} within {area:?}, saw {painted:?}"
    );
}

fn assert_dismissed(view: &mut VisualTestContext, id: &'static str) {
    view.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
        let id = id.into();
        assert!(find(window, &[], &id).is_none_or(|node| !node.visible()));
        assert!(
            !texts(window)
                .iter()
                .any(|text| text.visible() && text.path().contains(&id))
        );
    });
}

#[gpui::test]
fn transient_overlay_constrained_completions_keep_the_selected_name_help_and_editor_focus(
    cx: &mut TestAppContext,
) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::settings::install_at(dir.path().join("settings.json"), cx);
        crate::settings::save_control(|d| d.read_opcode_help_from_manual = false, cx).unwrap();
        scan::install_with(
            |_, _| {
                Ok(vec![
                    opcode("oscili", "a", "kkjo"),
                    opcode("oscil", "a", "kkjo"),
                ])
            },
            cx,
        );
        scan::request(cx);
    });
    cx.run_until_parked();
    let mut input = None;
    let handle = cx.open_window(size(px(520.), px(420.)), |window, cx| {
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .line_number(true)
                .language(crate::csound::LANGUAGE);
            install(&mut editor, cx.weak_entity(), |_, _| Some(Scope::default()));
            editor
        });
        input = Some(editor.clone());
        let pane = cx.new(|_| Pane(editor));
        Root::new(pane, window, cx)
    });
    let input = input.unwrap();
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.simulate_accessibility_activation();
    view.update(|window, cx| input.update(cx, |editor, cx| editor.focus(window, cx)));
    view.run_until_parked();
    view.simulate_input("osc");
    view.run_until_parked();
    let assert_editor = |view: &mut VisualTestContext, value: &str, open| {
        view.update(|window, cx| {
            let state = input.read(cx);
            assert!(input.focus_handle(cx).is_focused(window));
            assert_eq!(state.value().as_ref(), value);
            assert_eq!(state.completion_menu_state().open, open);
        });
    };
    assert_editor(&mut view, "osc", true);
    for name in ["oscil", "oscili"] {
        let menu = assert_popup(&mut view, "completion-menu");
        assert_eq!(named_nodes(&mut view, Role::MenuItem, name).len(), 1);
        view.update(|window, _| {
            let viewport = Bounds::new(Default::default(), window.viewport_size());
            let docs = Bounds::from_corners(
                gpui::point(viewport.left(), menu.bottom()),
                viewport.bottom_right(),
            );
            assert_painted(window, "completion-menu", name, docs);
            let row = snapshots(window)
                .into_iter()
                .find(|node| node.role() == Some(Role::MenuItem) && node.label() == Some(name))
                .unwrap();
            assert!(row.visible() && row.selected() == Some(true));
            let bounds = row.bounds();
            assert_painted(window, "completion-menu", "Basic Oscillators", bounds);
            assert!(
                bounds.left() >= menu.left()
                    && bounds.right() <= menu.right()
                    && bounds.top() >= menu.top()
                    && bounds.bottom() <= menu.bottom(),
                "{bounds:?} in {menu:?}"
            );
        });
        if name == "oscil" {
            view.simulate_keystrokes("down");
            view.run_until_parked();
        }
    }
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_editor(&mut view, "osc", false);
    assert_dismissed(&mut view, "completion-menu");
    view.simulate_keystrokes("ctrl-space");
    view.run_until_parked();
    view.simulate_keystrokes("down tab");
    view.run_until_parked();
    assert_editor(&mut view, "oscili", false);
    view.simulate_keystrokes("left");
    view.update(|window, cx| input.update(cx, |editor, cx| editor.show_hover(window, cx)));
    view.run_until_parked();
    let card = assert_popup(&mut view, "hover-popover-content");
    view.update(|window, cx| {
        for expected in ["oscili", "Signal Generators:Basic Oscillators"] {
            assert_painted(window, "hover-popover-content", expected, card);
        }
        let help = input.read(cx).hover_popover().unwrap();
        assert_eq!(help.symbol_range, 0..6);
        let HoverContents::Markup(markdown) = &help.hover.contents else {
            panic!("expected generated opcode help")
        };
        assert!(markdown.value.contains("a oscili k, k, j, o"));
        assert!(
            markdown
                .value
                .contains(r"Signal Generators\:Basic Oscillators")
        );
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert_editor(&mut view, "oscili", false);
    assert!(view.read(|cx| input.read(cx).hover_popover().is_none()));
    assert_dismissed(&mut view, "hover-popover-content");
}
