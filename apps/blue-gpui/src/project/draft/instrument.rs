use super::{Draft, code_editor};
use crate::project::{DraftReplaced, ProjectEditor};
use blue_data::project::InstrumentEdit;
use gpui_kit::{component::input::EditorState, *};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum InstrumentTab {
    #[default]
    Body,
    Udo,
    GlobalOrc,
    GlobalSco,
    Comments,
}

impl InstrumentTab {
    pub(super) const EDITABLE: [Self; 4] =
        [Self::Body, Self::GlobalOrc, Self::GlobalSco, Self::Comments];

    pub(super) fn value(self, edit: &InstrumentEdit) -> Option<&str> {
        match self {
            Self::Body => Some(&edit.text),
            Self::Udo => None,
            Self::GlobalOrc => edit.global_orc.as_deref(),
            Self::GlobalSco => edit.global_sco.as_deref(),
            Self::Comments => edit.comment.as_deref(),
        }
    }

    fn buffer(self, text: &str, window: &mut Window, cx: &mut App) -> Entity<EditorState> {
        cx.new(|cx| {
            let editor = if self == Self::Comments {
                EditorState::new(window, cx)
                    .placeholder("Instrument comments")
                    .auto_close(false)
                    .smart_indent(false)
                    .line_number(false)
                    .indent_guides(false)
                    .folding(false)
                    .soft_wrap(true)
            } else {
                code_editor(window, cx).placeholder("Enter instrument Csound code")
            };
            // Electron's GenericInstrument editor groups typing for 500 ms.
            editor
                .undo_group_interval(std::time::Duration::from_millis(500))
                .default_value(text.to_owned())
        })
    }
}

pub(super) fn buffers(
    previous: Option<&Draft>,
    edit: Option<&InstrumentEdit>,
    window: &mut Window,
    cx: &mut App,
) -> [Option<Entity<EditorState>>; 4] {
    let previous = previous.filter(|d| {
        d.base.edit.instrument.as_ref().map(|old| &old.target) == edit.map(|next| &next.target)
    });
    InstrumentTab::EDITABLE.map(|tab| {
        let text = tab.value(edit?)?;
        Some(
            previous
                .and_then(|draft| draft.instrument_editor(tab))
                .filter(|editor| editor.read(cx).text() == text)
                .cloned()
                .unwrap_or_else(|| tab.buffer(text, window, cx)),
        )
    })
}

impl Draft {
    pub(super) fn instrument_editor(&self, tab: InstrumentTab) -> Option<&Entity<EditorState>> {
        match tab {
            InstrumentTab::Body => self.body.as_ref(),
            InstrumentTab::Udo => None,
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
            global_orc: value(InstrumentTab::GlobalOrc),
            global_sco: value(InstrumentTab::GlobalSco),
            comment: value(InstrumentTab::Comments),
        })
    }
}

impl ProjectEditor {
    pub(crate) fn instrument_tab(&self) -> InstrumentTab {
        self.instrument_tab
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
        if self.prompt_active() || self.instrument_editor(InstrumentTab::Body).is_none() {
            return;
        }
        if let Some(editor) = self.instrument_editor(tab) {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        } else if self
            .instrument_editor(self.instrument_tab)
            .is_some_and(|editor| editor.focus_handle(cx).is_focused(window))
        {
            window.blur(cx);
        }
        if self.instrument_tab != tab {
            self.instrument_tab = tab;
            cx.emit(DraftReplaced);
            cx.notify();
        }
    }
}
