//! A library draft owns only detached buffers. A hidden dirty item keeps its
//! baseline and typed values, never a GPUI input tied to an obsolete window.
use super::{Content, Item, Origin};
use crate::csound::{self, completion};
use blue_data::project::{ProjectOpcodeStyle, Resource, ResourceFieldKey as Key};
use blue_host::libraries::{LibraryType, Node};
use gpui_kit::{
    component::{
        highlighter::LanguageRegistry,
        input::{EditorState, TextareaState},
    },
    *,
};
use std::sync::Arc;

pub(super) struct Model {
    pub node: Option<Node>,
    pub resource: Arc<Resource>,
}

pub(super) struct Parked {
    pub content: Content,
    values: Values,
    index: usize,
}

pub(super) type Values = Vec<(Key, String)>;

pub(super) struct Draft {
    pub kind: LibraryType,
    pub short: Vec<(Key, Entity<TextareaState>)>,
    pub long: Vec<(Key, Entity<EditorState>)>,
    pub index: usize,
    pub host: AnyWindowHandle,
    pub udo_style: Option<ProjectOpcodeStyle>,
    pub process_on_load: Option<bool>,
    baseline: Values,
    _subscriptions: Vec<Subscription>,
}

impl Draft {
    fn new(
        model: &Model,
        values: Values,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Item>,
    ) -> Self {
        let mut short = Vec::new();
        let mut long = Vec::new();
        let mut subscriptions = Vec::new();
        let baseline = model
            .resource
            .editor_fields()
            .into_iter()
            .map(|f| (f.key, f.value))
            .collect::<Values>();
        let mut udo_style = None;
        let mut process_on_load = None;
        let object_type = model.resource.preview().object_type;
        let source_language = match object_type.rsplit('.').next() {
            Some("PythonInstrument" | "PythonObject") => Some("python"),
            Some("JavaScriptInstrument" | "JavaScriptObject") => Some("javascript"),
            Some("ClojureObject") => Some("clojure"),
            Some("External") => None,
            _ => Some(csound::LANGUAGE),
        };
        for (key, original) in &baseline {
            let text = values
                .iter()
                .find(|(k, _)| k == key)
                .map_or(original, |(_, v)| v)
                .clone();
            if *key == Key::UdoStyle {
                udo_style = ProjectOpcodeStyle::try_from(text).ok();
            } else if *key == Key::ProcessOnLoad {
                process_on_load = text.parse().ok();
            } else if key.is_multiline() {
                let item = cx.weak_entity();
                let recursive = *key == Key::Code
                    && model
                        .node
                        .as_ref()
                        .is_some_and(|node| node.library_type == LibraryType::Udo);
                let editor = cx.new(|cx| {
                    let mut editor = EditorState::new(window, cx)
                        .line_number(true)
                        .soft_wrap(*key == Key::Comments)
                        .default_value(text);
                    let language = match key {
                        Key::Code => source_language,
                        Key::Comments => None,
                        _ => Some(csound::LANGUAGE),
                    };
                    if let Some(language) = language
                        && LanguageRegistry::singleton().language(language).is_some()
                    {
                        editor = editor.language(language);
                    }
                    if recursive {
                        let source = cx.entity_id();
                        completion::install(&mut editor, cx.weak_entity(), move |window, cx| {
                            item.upgrade()?
                                .read(cx)
                                .udo_completion_scope(source, window, cx)
                                .map(completion::Scope::definitions_only)
                        });
                    }
                    editor
                });
                subscriptions.push(cx.observe(&editor, |_, _, cx| cx.notify()));
                long.push((*key, editor));
            } else {
                let input = cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .rows(1)
                        .soft_wrap(false)
                        .default_value(text)
                });
                subscriptions.push(cx.observe(&input, |_, _, cx| cx.notify()));
                short.push((*key, input));
            }
        }
        Self {
            kind: model
                .node
                .as_ref()
                .map_or(LibraryType::SoundObject, |n| n.library_type),
            index: index.min(long.len()),
            host: window.window_handle(),
            udo_style,
            process_on_load,
            short,
            long,
            baseline,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.short.iter().any(|(_, e)| e.read(cx).is_composing())
            || self.long.iter().any(|(_, e)| e.read(cx).is_composing())
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.composing(cx)
            || self.baseline.iter().any(|(key, v)| {
                if *key == Key::SoundRepeat && !self.repeat_active(cx) {
                    return false;
                }
                if *key == Key::UdoStyle {
                    return self.udo_style.map(style_value) != Some(v.as_str());
                }
                if *key == Key::ProcessOnLoad {
                    return self.process_on_load.map(bool_text) != Some(v.as_str());
                }
                self.short
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, e)| e.read(cx).text())
                    .or_else(|| {
                        self.long
                            .iter()
                            .find(|(k, _)| k == key)
                            .map(|(_, e)| e.read(cx).text())
                    })
                    .is_some_and(|text| text != v.as_str())
            })
    }

    fn repeat_active(&self, cx: &App) -> bool {
        matches!(
            self.short_value(Key::SoundBehavior, cx).as_deref(),
            Some("Repeat" | "Repeat (Classic)")
        )
    }

    pub(super) fn values(&self, cx: &App) -> Values {
        let repeat = self.repeat_active(cx);
        self.short
            .iter()
            .filter(|(key, _)| repeat || *key != Key::SoundRepeat)
            .map(|(k, e)| (*k, e.read(cx).value().to_string()))
            .chain(
                self.long
                    .iter()
                    .map(|(k, e)| (*k, e.read(cx).value().to_string())),
            )
            .chain(
                self.udo_style
                    .map(|style| (Key::UdoStyle, style_value(style).into())),
            )
            .chain(
                self.process_on_load
                    .map(|checked| (Key::ProcessOnLoad, bool_text(checked).into())),
            )
            .collect()
    }

    pub(super) fn short_value(&self, key: Key, cx: &App) -> Option<String> {
        let (_, field) = self.short.iter().find(|(field_key, _)| *field_key == key)?;
        Some(field.read(cx).value().to_string())
    }
}

fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

fn style_value(style: ProjectOpcodeStyle) -> &'static str {
    match style {
        ProjectOpcodeStyle::Classic => "CLASSIC",
        ProjectOpcodeStyle::Modern => "MODERN",
    }
}

impl Content {
    pub(super) fn user_id(&self) -> Option<&str> {
        if let Origin::User { id, .. } = &self.origin {
            Some(id)
        } else {
            None
        }
    }
}

impl Item {
    pub(super) fn convert_udo_style(
        &mut self,
        request: u64,
        style: ProjectOpcodeStyle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = &self.draft else { return };
        let Some(model) = self
            .content
            .as_ref()
            .and_then(|content| content.model.as_ref())
        else {
            return;
        };
        if self.request != request
            || self.busy
            || draft.host != window.window_handle()
            || !self.active_udo_editor(cx)
            || draft.composing(cx)
            || draft.udo_style.is_none_or(|current| current == style)
        {
            return;
        }
        match model
            .resource
            .converted_udo_fields(&draft.values(cx), style)
        {
            Ok(fields) => {
                let values = fields
                    .into_iter()
                    .map(|field| (field.key, field.value))
                    .collect();
                self.draft = Some(Draft::new(model, values, draft.index, window, cx));
                self.invalidate();
                self.notice = None;
            }
            Err(error) => self.notice = Some(error),
        }
        cx.notify();
    }

    pub(super) fn udo_completion_scope(
        &self,
        source: EntityId,
        window: &Window,
        cx: &App,
    ) -> Option<Vec<completion::Definition>> {
        let draft = self.draft.as_ref()?;
        let (key, editor) = draft.long.get(draft.index)?;
        if self.busy
            || draft.host != window.window_handle()
            || !self.active_udo_editor(cx)
            || *key != Key::Code
            || editor.entity_id() != source
        {
            return None;
        }
        // The active library draft supplies its own signature for recursion.
        // It never borrows the open project's opcode list.
        Some(
            completion::Definition::new(
                &draft.short_value(Key::Name, cx)?,
                style_value(draft.udo_style?),
                &draft.short_value(Key::UdoInputs, cx)?,
                &draft.short_value(Key::UdoOutputs, cx)?,
                completion::Source::Code,
            )
            .into_iter()
            .collect(),
        )
    }

    fn active_udo_editor(&self, cx: &App) -> bool {
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let owner = owner.read(cx);
        owner
            .library_panels()
            .is_some_and(|panels| owner.active_panel(panels.item_id, cx))
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.draft.as_ref().is_some_and(|d| d.dirty(cx))
    }

    pub(in crate::workbench) fn holds(&self, id: &str, cx: &App) -> bool {
        (self.content.as_ref().and_then(Content::user_id) == Some(id) && self.dirty(cx))
            || self.parked.iter().any(|p| p.content.user_id() == Some(id))
    }

    fn park(&mut self, cx: &App) {
        if let Some(draft) = self.draft.take()
            && draft.dirty(cx)
            && let Some(content) = self.content.take()
        {
            self.parked.push(Parked {
                content,
                values: draft.values(cx),
                index: draft.index,
            });
        }
    }

    pub(super) fn switch(
        &mut self,
        mut content: Content,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.draft.as_ref().is_some_and(|d| d.composing(cx)) {
            self.notice = Some("Finish the current library edit before switching items.".into());
            cx.notify();
            return;
        }
        self.park(cx);
        self.notice = None;
        let mut values = Vec::new();
        let mut index = 0;
        if let Some(at) = self
            .parked
            .iter()
            .position(|p| p.content.origin.same_target(&content.origin))
        {
            let previous = self.parked.remove(at);
            if previous.content.origin != content.origin {
                self.notice =
                    Some("The saved item changed. Your earlier draft is still open.".into());
            }
            content = previous.content;
            values = previous.values;
            index = previous.index;
        }
        self.mount(content, values, index, window, cx);
    }

    pub(super) fn next_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy
            || self.draft.as_ref().is_some_and(|d| d.composing(cx))
            || self.parked.is_empty()
        {
            return;
        }
        let old = self.parked.remove(0);
        self.park(cx);
        self.notice = None;
        self.mount(old.content, old.values, old.index, window, cx);
    }

    pub(super) fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(d) = &mut self.draft
            && !d.composing(cx)
            && index <= d.long.len()
        {
            d.index = index;
            cx.notify();
        }
    }

    pub(super) fn mount(
        &mut self,
        content: Content,
        values: Values,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.draft = content
            .model
            .as_ref()
            .map(|m| Draft::new(m, values, index, window, cx));
        self.display(content, window, cx);
    }

    pub(super) fn remount(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &self.draft
            && draft.host != window.window_handle()
            && let Some(content) = self.content.take()
        {
            self.mount(content, draft.values(cx), draft.index, window, cx);
        }
    }

    pub(super) fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.draft.as_ref().is_none_or(|d| d.composing(cx)) {
            return;
        }
        if self.user.read(cx).source().is_some()
            || self
                .content
                .as_ref()
                .is_some_and(|c| matches!(c.origin, Origin::Project { .. }))
        {
            self.publish(true, window, cx);
            return;
        }
        if let Some(content) = self.content.take() {
            let index = self.draft.as_ref().map_or(0, |d| d.index);
            self.notice = None;
            self.mount(content, Vec::new(), index, window, cx);
        }
    }
}
