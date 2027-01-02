//! Kit paints the selection path below glyphs, without changing their ink.
//! Use foreground-only decorations so syntax returns when selection ends.
use super::palette;
use crate::lifecycle::{begin_observing, focused_input, is_observed, observe_new};
use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable, HighlightStyle,
    base::input::{
        EditorState, InputBaseState, InputEvent, InputMode, InputModeKind, TextDecoration,
        TextDecorationCollection, TextareaExtras, TextareaMode,
    },
    base::text::{RangeHighlight, RenderedText, TextViewState},
    rgb,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) fn foreground() -> HighlightStyle {
    HighlightStyle {
        color: Some(rgb(palette::BRIGHT).into()),
        ..Default::default()
    }
}

pub(crate) fn install(cx: &mut App) {
    markdown(cx);
    fields::<InputMode>(cx);
    fields::<TextareaMode>(cx);
    observe_new::<EditorState>(cx, |editor, cx| {
        observe_editor(editor, cx);
    });
    focused_input::install(cx);
}

struct SelectionInk;

fn observe_editor(editor: &mut EditorState, cx: &mut Context<EditorState>) {
    if begin_observing::<SelectionInk, _>(cx) {
        editor_ink(editor.create_decorations_collection(Vec::new(), cx), cx);
        find_ink(editor.create_decorations_collection(Vec::new(), cx), cx);
    }
}

pub(crate) fn recover_editor(editor: &Entity<EditorState>, cx: &mut App) {
    if !is_observed::<SelectionInk>(editor.entity_id(), cx) {
        editor.update(cx, observe_editor);
        refresh_after_attach(editor, cx);
    }
}

fn refresh_after_attach<T: 'static>(input: &Entity<T>, cx: &mut App) {
    // Focus and selection may already have changed before our observers were
    // attached. Wait for GPUI to activate the new observers before repainting.
    let input = input.downgrade();
    cx.defer(move |cx| {
        if let Some(input) = input.upgrade() {
            cx.notify(input.entity_id());
        }
    });
}

fn editor_ink(layer: TextDecorationCollection, cx: &mut Context<EditorState>) {
    observe(cx, move |_, decorations, cx| {
        // Kit tracks edits on the layer and notifies even on identical writes.
        if layer
            .get_ranges(cx)
            .iter()
            .ne(decorations.iter().map(|d| &d.range))
        {
            layer.set(decorations, cx);
        }
    });
}

// Kit also uses the selection fill for Find. Its matcher publishes a new
// snapshot on edits or a new query. Reuse it across caret blinks and navigation.
fn find_ink(layer: TextDecorationCollection, cx: &mut Context<EditorState>) {
    // Replacing a buffer with identical text moves tracked decorations
    // even when the matcher can reuse its existing snapshot.
    let edited = Rc::new(Cell::new(false));
    let dirty = edited.clone();
    cx.subscribe_self(move |_, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            dirty.set(true);
            cx.notify();
        }
    })
    .detach();
    let mut previous = None;
    let mut host = None;
    let entity = cx.entity();
    App::observe(cx, &entity, move |editor, cx| {
        let search = editor.read(cx).search_session();
        let matches = (search.is_active() && !search.matcher.is_empty())
            .then(|| search.matcher.matched_ranges());
        let active = if matches.is_some() {
            cx.with_window(editor.entity_id(), |window, cx| {
                let handle = window.window_handle();
                if host.as_ref().is_none_or(|(old, _)| *old != handle) {
                    let activation = editor.update(cx, |_, cx| {
                        cx.observe_window_activation(window, |_, _, cx| cx.notify())
                    });
                    host = Some((handle, activation));
                }
                window.is_window_active()
            })
            .unwrap_or(false)
        } else {
            host = None;
            false
        };
        let Some(matches) = matches.filter(|_| active) else {
            if previous.take().is_some() {
                layer.set(Vec::new(), cx);
            }
            return;
        };
        if !edited.replace(false)
            && previous
                .as_ref()
                .is_some_and(|old| Rc::ptr_eq(old, &matches))
        {
            return;
        }
        let decorations = matches
            .iter()
            .filter(|r| !r.is_empty())
            .map(|r| TextDecoration::new(r.clone(), foreground()))
            .collect();
        previous = Some(matches);
        layer.set(decorations, cx);
    })
    .detach();
}

// Csound hover help uses Kit's Markdown view. A multi-click selection is
// resolved during paint, so read its final source range on the next frame.
fn markdown(cx: &App) {
    observe_new::<TextViewState>(cx, |_, cx| {
        let painted = Rc::new(RefCell::new(None));
        let entity = cx.entity();
        App::observe(cx, &entity, move |view, cx| {
            let view = view.downgrade();
            let painted = painted.clone();
            cx.with_window(view.entity_id(), |window, _| {
                // Frame callbacks precede drawing. Let one draw settle the range.
                window.on_next_frame(move |window, _| {
                    window.on_next_frame(move |_, cx| {
                        let _ = view.update(cx, |state, cx| {
                            sync_markdown(state, &mut painted.borrow_mut(), cx);
                        });
                    });
                });
            });
        })
        .detach();
    });
}

type MarkdownSelection = (RenderedText, std::ops::Range<usize>);

fn sync_markdown(
    state: &mut TextViewState,
    painted: &mut Option<MarkdownSelection>,
    cx: &mut Context<TextViewState>,
) {
    let next = state.selected_source_range().and_then(|source| {
        let text = state.rendered_text();
        text.range_for_source(source).map(|range| (text, range))
    });
    if *painted == next {
        return;
    }
    if let Some((_, range)) = &next {
        let ink = RangeHighlight::new(range.clone(), gpui_kit::transparent_black())
            .with_foreground(rgb(palette::BRIGHT));
        if state.set_range_highlights([ink], cx).is_err() {
            state.clear_range_highlights(cx);
            *painted = None;
            return;
        }
    } else {
        state.clear_range_highlights(cx);
    }
    *painted = next;
}

// Kit gives plain fields a single decoration layer. Blue reserves it for selection.
fn fields<M: InputModeKind<Extras = TextareaExtras>>(cx: &App) {
    observe_new::<InputBaseState<M>>(cx, observe_field::<M>);
}

fn observe_field<M: InputModeKind<Extras = TextareaExtras>>(
    _: &mut InputBaseState<M>,
    cx: &mut Context<InputBaseState<M>>,
) {
    if begin_observing::<SelectionInk, _>(cx) {
        observe(cx, |field, decorations, cx| {
            field.update(cx, |state, cx| state.set_decorations(decorations, cx));
        });
    }
}

pub(crate) fn recover_field<M: InputModeKind<Extras = TextareaExtras>>(
    field: Entity<InputBaseState<M>>,
    cx: &mut App,
) {
    if !is_observed::<SelectionInk>(field.entity_id(), cx) {
        field.update(cx, observe_field);
        refresh_after_attach(&field, cx);
    }
}

fn observe<M: InputModeKind>(
    cx: &mut Context<InputBaseState<M>>,
    paint: impl Fn(Entity<InputBaseState<M>>, Vec<TextDecoration>, &mut App) + 'static,
) {
    // A selection survives blur. Focus can restore it without moving the caret.
    cx.subscribe_self(|_, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Focus | InputEvent::Blur) {
            cx.notify();
        }
    })
    .detach();
    let mut tracking = None;
    let mut painted = false;
    let entity = cx.entity();
    App::observe(cx, &entity, move |field, cx| {
        let state = field.read(cx);
        let mut spans = Vec::new();
        if M::MULTI_LINE || !state.selected_range().is_empty() {
            spans = state
                .selections()
                .into_iter()
                .skip(usize::from(state.is_composing()))
                .filter(|(range, _)| !range.is_empty())
                .map(|(range, _)| TextDecoration::new(range, foreground()))
                .collect();
        }
        // Buffers can move to another frame. Resolve the current host and
        // use the same popup and window focus checks as Kit's selection path.
        if !spans.is_empty() {
            let mut focused = |window: &mut gpui_kit::Window, cx: &mut App| {
                let state = field.read(cx);
                if !state.has_selection_focus(window, cx) {
                    return false;
                }
                // Kit's focus subscriptions stay in the creation window when
                // an editor is detached. Follow its selection into the new host.
                let host = window.window_handle();
                if tracking.as_ref().is_none_or(|(old, _)| *old != host) {
                    tracking = Some((
                        host,
                        field.update(cx, |state, cx| {
                            let focus = &state.focus_handle(cx);
                            [
                                cx.on_focus(focus, window, |_, _, cx| cx.notify()),
                                cx.on_blur(focus, window, |_, _, cx| cx.notify()),
                                cx.observe_window_activation(window, |_, _, cx| cx.notify()),
                            ]
                        }),
                    ));
                }
                window.is_window_active()
            };
            let visible = match cx.active_window() {
                Some(host) => cx
                    .update_window(host, |_, window, cx| focused(window, cx))
                    .ok(),
                None => cx.with_window(field.entity_id(), focused),
            };
            if visible != Some(true) {
                spans.clear();
            }
        } else {
            tracking = None;
        }
        if painted || !spans.is_empty() {
            painted = !spans.is_empty();
            paint(field, spans, cx);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{self as gpui, TestAppContext, base::input::TextareaState};

    #[gpui::test]
    fn text_selection_maps_help_to_rendered_text(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let help = cx.new(|cx| TextViewState::markdown("**oscili**", cx).selectable(true));
        cx.run_until_parked();
        help.update(cx, |state, cx| {
            let mut painted = None;
            state.select_all(cx);
            sync_markdown(state, &mut painted, cx);
            assert_eq!(painted.as_ref().unwrap().1, 0..6);
            state.clear_selection(cx);
            sync_markdown(state, &mut painted, cx);
            assert!(painted.is_none());
        });
    }

    #[gpui::test]
    fn text_selection_keeps_secondary_ranges_with_a_collapsed_caret(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let (area, view) = cx
            .add_window_view(|window, cx| TextareaState::new(window, cx).default_value("one\ntwo"));
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        view.update(|window, cx| {
            area.update(cx, |state, cx| {
                state.focus(window, cx);
                state.set_selections(vec![(0..0, false), (4..7, true)], cx);
            })
        });
        view.run_until_parked();
        view.update(|_, cx| {
            assert_eq!(
                area.read(cx).decorations(),
                &[TextDecoration::new(4..7, foreground())]
            );
        });
    }

    #[gpui::test]
    fn text_selection_editor_settles_and_restores_syntax(cx: &mut TestAppContext) {
        cx.update(gpui::init);
        let mut ink = None;
        let mut matches = None;
        let (editor, view) = cx.add_window_view(|window, cx| {
            let mut state = EditorState::new(window, cx).default_value("one\ntwo");
            let layer = state.create_decorations_collection(Vec::new(), cx);
            editor_ink(layer.clone(), cx);
            ink = Some(layer);
            let find = state.create_decorations_collection(Vec::new(), cx);
            find_ink(find.clone(), cx);
            matches = Some(find);
            state
        });
        let ink = ink.unwrap();
        view.update(|window, _| window.activate_window());
        view.run_until_parked();
        for range in [1..6, 1..6, 0..3, 3..3] {
            view.update(|window, cx| {
                editor.update(cx, |state, cx| {
                    state.focus(window, cx);
                    state.set_selected_range(range.clone(), cx);
                    cx.notify();
                })
            });
            view.run_until_parked();
            view.update(|_, cx| {
                let expected = (!range.is_empty()).then_some(range);
                assert!(ink.get_ranges(cx).into_iter().eq(expected));
            });
        }
        let matches = matches.unwrap();
        view.update(|_, cx| editor.update(cx, |state, cx| state.set_search_query("o", false, cx)));
        view.run_until_parked();
        view.update(|window, cx| {
            assert_eq!(matches.get_ranges(cx), [0..1, 6..7]);
            editor.update(cx, |state, cx| {
                state.select_all(window, cx);
                state.replace("one\ntwo", window, cx);
            });
        });
        view.run_until_parked();
        view.update(|_, cx| assert_eq!(matches.get_ranges(cx), [0..1, 6..7]));
        view.deactivate_window();
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(matches.get_ranges(cx).is_empty());
            window.activate_window();
        });
        view.run_until_parked();
        view.update(|_, cx| {
            assert_eq!(matches.get_ranges(cx), [0..1, 6..7]);
            editor.update(cx, |state, cx| state.close_search(cx));
        });
        view.run_until_parked();
        view.update(|_, cx| assert!(matches.get_ranges(cx).is_empty()));
    }
}
