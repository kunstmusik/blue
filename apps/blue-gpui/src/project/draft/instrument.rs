use super::{Draft, code_editor};
use crate::{
    csound::completion::{self, Cache, Definition, Source},
    project::{DraftReplaced, ProjectEditor},
};
use blue_data::project::InstrumentEdit;
use gpui_kit::{
    component::input::{EditorState, TabSize},
    *,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum InstrumentTab {
    #[default]
    Body,
    Interface,
    AlwaysOn,
    Udo,
    GlobalOrc,
    GlobalSco,
    Comments,
}

impl InstrumentTab {
    pub(super) const EDITABLE: [Self; 5] = [
        Self::Body,
        Self::AlwaysOn,
        Self::GlobalOrc,
        Self::GlobalSco,
        Self::Comments,
    ];

    fn is_code(self) -> bool {
        matches!(
            self,
            Self::Body | Self::AlwaysOn | Self::GlobalOrc | Self::GlobalSco
        )
    }

    pub(super) fn value(self, edit: &InstrumentEdit) -> Option<&str> {
        match self {
            Self::Body => Some(&edit.text),
            Self::Interface | Self::Udo => None,
            Self::AlwaysOn => edit.always_on.as_deref(),
            Self::GlobalOrc => edit.global_orc.as_deref(),
            Self::GlobalSco => edit.global_sco.as_deref(),
            Self::Comments => edit.comment.as_deref(),
        }
    }

    fn buffer(
        self,
        text: &str,
        edit: &InstrumentEdit,
        kind: Option<&str>,
        owner: WeakEntity<ProjectEditor>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<EditorState> {
        cx.new(|cx| {
            let python = self == Self::Body && kind == Some("blue.orchestra.PythonInstrument");
            let javascript =
                self == Self::Body && kind == Some("blue.orchestra.JavaScriptInstrument");
            let mut editor = if python || javascript {
                EditorState::new(window, cx)
                    .line_number(python)
                    .indent_guides(false)
                    .folding(false)
                    .auto_close(false)
                    .soft_wrap(true)
                    .tab_size(TabSize {
                        tab_size: 4,
                        hard_tabs: false,
                    })
                    .placeholder(if python {
                        "Enter Python instrument source"
                    } else {
                        "Enter JavaScript instrument source"
                    })
            } else if self == Self::Comments {
                EditorState::new(window, cx)
                    .placeholder("Instrument comments")
                    .auto_close(false)
                    .smart_indent(false)
                    .line_number(false)
                    .indent_guides(false)
                    .folding(false)
                    .soft_wrap(true)
            } else {
                code_editor(window, cx).placeholder(if edit.always_on.is_some() {
                    "Enter BlueSynthBuilder Csound code"
                } else {
                    "Enter instrument Csound code"
                })
            };
            if self.is_code() && self != Self::GlobalSco && !python && !javascript {
                let source = cx.entity_id();
                let target = edit.target.clone();
                let cache = Cache::default();
                completion::install(&mut editor, move |_, cx| {
                    let owner = owner.upgrade()?;
                    let project = owner.read(cx);
                    if project.selected_instrument() != Some(target.as_str())
                        || project.instrument_tab() != self
                        || project.instrument_editor(self)?.entity_id() != source
                    {
                        return None;
                    }
                    let document = project.history()?.document();
                    Some(cache.get(document.revision(), || {
                        let mut definitions = completion::project(document);
                        if let Ok(state) = document.instrument_opcode_state(&target) {
                            definitions.extend(
                                state.opcodes.iter().filter_map(|udo| {
                                    Definition::snapshot(udo, Source::Instrument)
                                }),
                            );
                        }
                        definitions
                    }))
                });
            }
            // Electron instrument editors group typing for 500 ms.
            editor
                .undo_group_interval(std::time::Duration::from_millis(500))
                .default_value(text.to_owned())
        })
    }
}

// Comments covers the instrument editor without changing its active page.
// A builder's Interface and UDO pages also remember the last code buffer.
#[derive(Default)]
pub(in crate::project) struct InstrumentTabs {
    comments: bool,
    content: InstrumentTab,
    code: InstrumentTab,
}

impl InstrumentTabs {
    pub(super) fn reset_content(&mut self, builder: bool) {
        self.content = if builder {
            InstrumentTab::Interface
        } else {
            InstrumentTab::Body
        };
        self.code = InstrumentTab::Body;
    }

    fn show(&mut self, tab: InstrumentTab) {
        self.comments = tab == InstrumentTab::Comments;
        if !self.comments {
            self.content = tab;
        }
        if tab.is_code() {
            self.code = tab;
        }
    }
}

pub(super) fn buffers(
    previous: Option<&Draft>,
    edit: Option<&InstrumentEdit>,
    kind: Option<&str>,
    owner: WeakEntity<ProjectEditor>,
    window: &mut Window,
    cx: &mut App,
) -> [Option<Entity<EditorState>>; InstrumentTab::EDITABLE.len()] {
    // Conversion preserves the assignment key but changes the editor's
    // kind. Release the old buffers and their local undo history.
    let previous = previous.filter(|draft| {
        draft
            .base
            .edit
            .instrument
            .as_ref()
            .zip(edit)
            .is_some_and(|(old, next)| {
                old.target == next.target && old.always_on.is_some() == next.always_on.is_some()
            })
    });
    InstrumentTab::EDITABLE.map(|tab| {
        let edit = edit?;
        let text = tab.value(edit)?;
        Some(
            previous
                .and_then(|draft| draft.instrument_editor(tab))
                .filter(|editor| editor.read(cx).text() == text)
                .cloned()
                .unwrap_or_else(|| tab.buffer(text, edit, kind, owner.clone(), window, cx)),
        )
    })
}

impl Draft {
    pub(super) fn instrument_editor(&self, tab: InstrumentTab) -> Option<&Entity<EditorState>> {
        match tab {
            InstrumentTab::Body => self.body.as_ref(),
            InstrumentTab::Interface | InstrumentTab::Udo => None,
            InstrumentTab::AlwaysOn => self.always_on.as_ref(),
            InstrumentTab::GlobalOrc => self.global_orc.as_ref(),
            InstrumentTab::GlobalSco => self.global_sco.as_ref(),
            InstrumentTab::Comments => self.comments.as_ref(),
        }
    }

    pub(in crate::project) fn instrument_edit(&self, cx: &App) -> Option<InstrumentEdit> {
        let baseline = self.base.edit.instrument.as_ref()?;
        let value = |tab| {
            self.instrument_editor(tab)
                .map(|editor| editor.read(cx).text().to_string())
        };
        Some(InstrumentEdit {
            target: baseline.target.clone(),
            text: value(InstrumentTab::Body)?,
            always_on: value(InstrumentTab::AlwaysOn),
            global_orc: value(InstrumentTab::GlobalOrc),
            global_sco: value(InstrumentTab::GlobalSco),
            comment: value(InstrumentTab::Comments),
        })
    }
}

impl ProjectEditor {
    pub(crate) fn instrument_tab(&self) -> InstrumentTab {
        if self.instrument_tabs.comments {
            InstrumentTab::Comments
        } else {
            self.instrument_tabs.content
        }
    }

    pub(crate) fn instrument_content_tab(&self) -> InstrumentTab {
        self.instrument_tabs.content
    }

    pub(crate) fn instrument_code_tab(&self) -> InstrumentTab {
        self.instrument_tabs.code
    }

    pub(crate) fn instrument_editor(&self, tab: InstrumentTab) -> Option<&Entity<EditorState>> {
        self.draft.as_ref()?.instrument_editor(tab)
    }

    pub(crate) fn set_instrument_tab(
        &mut self,
        tab: InstrumentTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompt_active()
            || self.instrument_editor(InstrumentTab::Body).is_none()
            || (tab == InstrumentTab::Interface
                && self.instrument_editor(InstrumentTab::AlwaysOn).is_none())
            || (tab.is_code() && self.instrument_editor(tab).is_none())
        {
            return;
        }
        if let Some(editor) = self.instrument_editor(tab) {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        } else if self
            .instrument_editor(self.instrument_tab())
            .is_some_and(|editor| editor.focus_handle(cx).is_focused(window))
        {
            window.blur(cx);
        }
        if self.instrument_tab() != tab {
            if let Some(editor) = self.instrument_editor(self.instrument_tab()) {
                editor.update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
            }
            self.instrument_tabs.show(tab);
            cx.emit(DraftReplaced);
            cx.notify();
        }
    }
}
