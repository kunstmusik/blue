use crate::csound;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        ActiveTheme, WindowExt,
        input::{Editor, EditorState, GutterStyle, InputEvent, TabSize},
    },
    *,
};

pub struct Source {
    pub name: String,
    readonly: bool,
    original: Option<SharedString>,
    closing: bool,
    pub editor: Entity<EditorState>,
    tree: Option<tree_sitter::Tree>,
    issue: Option<usize>,
    _subscriptions: [Subscription; 2],
}

impl Source {
    pub fn new(name: String, source: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tree = csound::inspect(&source);
        let issue = tree.as_ref().and_then(csound::recovery_line);
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(csound::LANGUAGE)
                .line_number(true)
                .indent_guides(true)
                .folding(true)
                .soft_wrap(false)
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: false,
                })
                .default_value(source)
        });
        let change = cx.subscribe(&editor, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.tree = csound::inspect(&state.read(cx).value());
                this.issue = this.tree.as_ref().and_then(csound::recovery_line);
                cx.notify();
            }
        });
        let cursor = cx.observe(&editor, |_, _, cx| cx.notify());
        Self {
            name,
            readonly: false,
            original: Some(editor.read(cx).value()),
            closing: false,
            editor,
            tree,
            issue,
            _subscriptions: [change, cursor],
        }
    }

    pub fn generated(csd: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut source = Self::new("Generated realtime CSD".into(), csd.into(), window, cx);
        source.readonly = true;
        source.original = None;
        source
            .editor
            .update(cx, |editor, cx| editor.set_selected_range(0..0, cx));
        source
    }

    pub(crate) fn refresh_generated(
        &mut self,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        debug_assert!(self.readonly);
        // set_value suppresses InputEvent::Change, including the inspector update.
        self.tree = csound::inspect(&text);
        self.issue = self.tree.as_ref().and_then(csound::recovery_line);
        self.editor
            .update(cx, |editor, cx| editor.set_value(text, window, cx));
        cx.notify();
    }

    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.closing {
            return false;
        }
        let text = self.editor.read(cx).value();
        if self
            .original
            .as_ref()
            .is_none_or(|original| original == &text)
        {
            return true;
        }
        self.closing = true;
        let owner = crate::window_content_id(window, cx);
        let answer = window.prompt(
            PromptLevel::Warning,
            "Discard unsaved source edits?",
            Some("Standalone source edits are only in memory. Cancel to copy your changes."),
            &["Cancel", "Discard"],
            cx,
        );
        cx.spawn_in(window, async move |source, cx| {
            let discard = matches!(answer.await, Ok(1));
            _ = source.update_in(cx, |source, window, cx| {
                source.closing = false;
                if discard
                    && owner == crate::window_content_id(window, cx)
                    && !window.has_active_dialog(cx)
                    && source.editor.read(cx).value() == text
                {
                    window.remove_window();
                }
            });
        })
        .detach();
        false
    }

    pub fn status(&self) -> (String, Rgba) {
        match (&self.tree, self.issue) {
            (None, _) => ("Inspector paused".into(), rgb(palette::SYNTAX_PAUSED)),
            (_, Some(line)) => (
                format!("Recovery on line {line}"),
                rgb(palette::SYNTAX_RECOVERY),
            ),
            _ => ("Parsed".into(), rgb(palette::SYNTAX_VALID)),
        }
    }
}

impl Render for Source {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.editor.read(cx);
        let pos = state.cursor_position();
        let offset = state.cursor();
        let node = self
            .tree
            .as_ref()
            .and_then(|tree| {
                tree.root_node()
                    .named_descendant_for_byte_range(offset, offset)
            })
            .map_or("", |node| node.kind());
        let (status, color) = self.status();
        let theme = cx.theme();
        // On the shortest windows prefer a source line over secondary metadata.
        let height = crate::window_frame::content_size(window).height;
        let show_status = height / window.rem_size()
            >= crate::menus::row_rem(height, window.rem_size()) + crate::style::rem_value(174.);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .debug_selector(|| "source-editor".into())
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        Editor::new(&self.editor)
                            .readonly(self.readonly)
                            .aria_label("Csound source")
                            .bordered(false)
                            .h(relative(1.))
                            .gutter_style(GutterStyle::default().with_gap(unit(6.)))
                            .blue_text(TextRole::Body),
                    ),
            )
            .children(show_status.then(|| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_none()
                    .px_3()
                    .id("source-status")
                    .debug_selector(|| "source-status".into())
                    .h(unit(27.))
                    .blue_text(TextRole::Callout)
                    .bg(rgb(palette::SIDEBAR))
                    .border_t_1()
                    .border_color(theme.border)
                    .text_color(theme.muted_foreground)
                    .whitespace_nowrap()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(div().text_color(color).child(format!("●  {status}")))
                            .child(
                                div()
                                    .font_family(theme.mono_font_family.clone())
                                    .child(node.to_owned()),
                            ),
                    )
                    .child(format!(
                        "Ln {}, Col {}     ·     {}     ·     {}",
                        pos.line + 1,
                        pos.character + 1,
                        self.name,
                        if self.readonly {
                            "Read only"
                        } else {
                            "In memory"
                        }
                    ))
            }))
    }
}
