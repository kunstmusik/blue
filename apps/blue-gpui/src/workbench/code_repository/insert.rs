//! The chooser borrows one editor selection without granting edit or save
//! authority over the Code Repository.
use super::{Content, Editor, open_in_mode};
use gpui_kit::{
    self as gpui,
    base::input::InputHitArea,
    component::input::{
        Editor as CodeInput, EditorState, InputEvent, Rope, default_context_menu,
        spelling_context_menu,
    },
    *,
};
use std::{cell::Cell, ops::Range, rc::Rc};

#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(namespace = blue_code_repository, no_json, no_register)]
pub(in crate::workbench) struct InsertSnippet {
    source: EntityId,
    window: AnyWindowHandle,
    selection: Range<usize>,
    text: Rope,
    pub(super) capture: bool,
}

impl InsertSnippet {
    pub(super) fn new(input: &Entity<EditorState>, window: &Window, cx: &App) -> Self {
        Self {
            source: input.entity_id(),
            window: window.window_handle(),
            selection: input.read(cx).selected_range(),
            text: input.read(cx).text().clone(),
            capture: false,
        }
    }

    pub(in crate::workbench) fn matches(
        &self,
        source: &Entity<EditorState>,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.source == source.entity_id()
            && self.window == window.window_handle()
            && self.selection == source.read(cx).selected_range()
            && source.read(cx).text() == &self.text
    }
}

type ScopeCheck = dyn Fn(&Window, &App) -> bool;

pub(super) struct Insertion {
    input: WeakEntity<EditorState>,
    window: AnyWindowHandle,
    root: EntityId,
    source: Rope,
    selection: (Range<usize>, bool),
    changed: Rc<Cell<bool>>,
    current: Box<ScopeCheck>,
    _subscription: Subscription,
}

impl Insertion {
    pub(super) fn new(
        input: &Entity<EditorState>,
        current: impl Fn(&Window, &App) -> bool + 'static,
        window: &Window,
        cx: &mut App,
    ) -> Option<Self> {
        let root = crate::window_content_id(window, cx)?;
        let state = input.read(cx);
        if !current(window, cx) || !editable(state) {
            return None;
        }
        let source = state.text().clone();
        let selection = (state.selected_range(), state.is_selection_reversed());
        let changed = Rc::new(Cell::new(false));
        let update = changed.clone();
        let subscription = cx.subscribe(input, move |_, event: &InputEvent, _| {
            if matches!(event, InputEvent::Change) {
                update.set(true);
            }
        });
        Some(Self {
            input: input.downgrade(),
            window: window.window_handle(),
            root,
            source,
            selection,
            changed,
            current: Box::new(current),
            _subscription: subscription,
        })
    }

    fn replace(&self, snippet: &str, window: &mut Window, cx: &mut App) -> bool {
        if self.changed.get()
            || self.window != window.window_handle()
            || crate::window_content_id(window, cx) != Some(self.root)
            || !(self.current)(window, cx)
        {
            return false;
        }
        let Some(input) = self.input.upgrade() else {
            return false;
        };
        input.update(cx, |state, cx| {
            if !editable(state)
                || state.text() != &self.source
                || (state.selected_range(), state.is_selection_reversed()) != self.selection
            {
                return false;
            }
            state.replace(snippet.to_owned(), window, cx);
            true
        })
    }
}

fn editable(input: &EditorState) -> bool {
    input.is_editable() && !input.is_composing() && input.selections().len() == 1
}

pub(in crate::workbench) fn offer(code: CodeInput, input: &Entity<EditorState>) -> CodeInput {
    let input = input.downgrade();
    code.context_menu(move |menu, window, cx| {
        let Some(input) = input.upgrade() else {
            return menu;
        };
        let state = input.read(cx);
        let misspelling = state.context_menu_misspelling(cx);
        let menu = spelling_context_menu(menu, misspelling.as_ref());
        let menu = default_context_menu(menu, state.context_menu_capabilities());
        if state
            .context_menu_hit()
            .is_some_and(|hit| matches!(hit.area, InputHitArea::Gutter { .. }))
        {
            menu
        } else {
            let mut capture = InsertSnippet::new(&input, window, cx);
            capture.capture = true;
            menu.separator()
                .menu_with_disabled(
                    "Add to Code Repository",
                    !editable(state) || capture.selection.is_empty(),
                    Box::new(capture),
                )
                .menu_with_disabled(
                    "Insert Code Repository Snippet…",
                    !editable(state),
                    Box::new(InsertSnippet::new(&input, window, cx)),
                )
        }
    })
}

pub(in crate::workbench) fn choose(
    action: &InsertSnippet,
    input: &Entity<EditorState>,
    current: impl Fn(&Window, &App) -> bool + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    if !action.matches(input, window, cx) {
        return;
    }
    if action.capture {
        if !action.selection.is_empty()
            && current(window, cx)
            && editable(input.read(cx))
            && let Some(text) = action.text.to_string().get(action.selection.clone())
        {
            super::show_new_snippet(text.to_owned(), window, cx);
        }
        return;
    }
    if let Some(target) = Insertion::new(input, current, window, cx) {
        #[cfg(not(test))]
        let profile = None;
        #[cfg(test)]
        let profile = cx
            .try_global::<super::tests::SnippetProfile>()
            .map(|test| test.0.clone());
        open_in_mode(profile, Some(target), window, cx);
    }
}

impl Editor {
    pub(super) fn selected_snippet(&self) -> Option<&str> {
        let node = self.root.as_ref()?.find(&self.selected)?;
        match &node.content {
            Content::Snippet(code) if !code.is_empty() => Some(code.as_str()),
            _ => None,
        }
    }

    pub(super) fn insert_snippet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.dialog.is_none() {
            return;
        }
        let Some((target, snippet)) = self.insertion.as_ref().zip(self.selected_snippet()) else {
            return;
        };
        if target.replace(snippet, window, cx) {
            self.close(window, cx);
        } else {
            self.error = Some("The source editor changed. Close the chooser and try again.".into());
            cx.notify();
        }
    }
}
