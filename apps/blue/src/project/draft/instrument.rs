use super::{Draft, code_editor};
use crate::{
    csound::completion::{self, Cache, Definition, Scope, Source},
    project::{DraftReplaced, Edit, ProjectEditor},
};
use blue_data::project::{
    InstrumentEdit, InstrumentTarget, ProjectEdit, ProjectOperation, ProjectPatch,
};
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
                    .language(if python { "python" } else { "javascript" })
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
            if self.is_code() && !python && !javascript {
                let source = cx.entity_id();
                let target = edit.target.clone();
                if self == Self::GlobalSco {
                    let cache = Cache::default();
                    completion::install_score(&mut editor, cx.weak_entity(), move |_, cx| {
                        let owner = owner.upgrade()?;
                        let project = owner.read(cx);
                        if project.tab_of(&target) != self
                            || project.editor_of(&target, self)?.entity_id() != source
                        {
                            return None;
                        }
                        let document = project.history()?.document();
                        Some(
                            cache
                                .get(document.revision(), || Scope {
                                    definitions: Vec::new(),
                                    widget_keys: document
                                        .instrument_replacement_keys(&target)
                                        .unwrap_or_default(),
                                })
                                .widget_keys,
                        )
                    });
                } else {
                    let cache = Cache::default();
                    completion::install(&mut editor, cx.weak_entity(), move |_, cx| {
                        let owner = owner.upgrade()?;
                        let project = owner.read(cx);
                        if project.tab_of(&target) != self
                            || project.editor_of(&target, self)?.entity_id() != source
                        {
                            return None;
                        }
                        let document = project.history()?.document();
                        Some(cache.get(document.revision(), || {
                            let mut definitions = completion::project(document);
                            if let Ok(state) = document.instrument_opcode_state(&target) {
                                definitions.extend(state.opcodes.iter().filter_map(|udo| {
                                    Definition::snapshot(udo, Source::Instrument)
                                }));
                            }
                            Scope {
                                definitions,
                                widget_keys: document
                                    .instrument_replacement_keys(&target)
                                    .unwrap_or_default(),
                            }
                        }))
                    });
                }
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

    fn shown(&self) -> InstrumentTab {
        if self.comments {
            InstrumentTab::Comments
        } else {
            self.content
        }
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

/// The text buffers of one instrument, in the order of `EDITABLE`.
pub(super) type Editors = [Option<Entity<EditorState>>; InstrumentTab::EDITABLE.len()];

pub(super) fn buffers(
    previous: Option<(&InstrumentEdit, &Editors)>,
    edit: Option<&InstrumentEdit>,
    kind: Option<&str>,
    owner: WeakEntity<ProjectEditor>,
    window: &mut Window,
    cx: &mut App,
) -> Editors {
    // Conversion preserves the assignment key but changes the editor's
    // kind. Release the old buffers and their local undo history.
    let previous = previous
        .filter(|(old, _)| {
            edit.is_some_and(|next| {
                old.target == next.target && old.always_on.is_some() == next.always_on.is_some()
            })
        })
        .map(|(_, editors)| editors);
    let mut index = 0;
    InstrumentTab::EDITABLE.map(|tab| {
        let slot = index;
        index += 1;
        let edit = edit?;
        let text = tab.value(edit)?;
        Some(
            previous
                .and_then(|editors| editors[slot].as_ref())
                .filter(|editor| editor.read(cx).text() == text)
                .cloned()
                .unwrap_or_else(|| tab.buffer(text, edit, kind, owner.clone(), window, cx)),
        )
    })
}

pub(super) fn instrument_edit(
    target: &InstrumentEdit,
    editors: &Editors,
    cx: &App,
) -> Option<InstrumentEdit> {
    let value = |tab: InstrumentTab| {
        let slot = InstrumentTab::EDITABLE
            .iter()
            .position(|item| *item == tab)?;
        editors[slot]
            .as_ref()
            .map(|editor| editor.read(cx).text().to_string())
    };
    Some(InstrumentEdit {
        target: target.target.clone(),
        text: value(InstrumentTab::Body)?,
        always_on: value(InstrumentTab::AlwaysOn),
        global_orc: value(InstrumentTab::GlobalOrc),
        global_sco: value(InstrumentTab::GlobalSco),
        comment: value(InstrumentTab::Comments),
    })
}

pub(super) fn edit_of(row: &InstrumentTarget) -> Option<InstrumentEdit> {
    Some(InstrumentEdit {
        target: row.id.clone(),
        text: row.text.clone()?,
        always_on: row.always_on.clone(),
        global_orc: row.global_orc.clone(),
        global_sco: row.global_sco.clone(),
        comment: row.comment.clone(),
    })
}

/// The buffers of one open Track instrument editor.
pub(super) struct TrackDraft {
    pub(super) row: InstrumentTarget,
    pub(super) edit: Option<InstrumentEdit>,
    pub(super) editors: Editors,
    revision: u64,
}

impl TrackDraft {
    pub(super) fn same_instrument(&self, other: &Self) -> bool {
        self.revision == other.revision
            && self.row.always_on.is_some() == other.row.always_on.is_some()
    }

    pub(super) fn pending_except(&self, except: Option<InstrumentTab>, cx: &App) -> bool {
        let Some(baseline) = &self.edit else {
            return false;
        };
        InstrumentTab::EDITABLE
            .into_iter()
            .zip(&self.editors)
            .filter(|(tab, _)| Some(*tab) != except)
            .any(|(tab, editor)| {
                match (
                    editor.as_ref().map(|editor| editor.read(cx).text()),
                    tab.value(baseline),
                ) {
                    (Some(current), Some(saved)) => current != saved,
                    (None, None) => false,
                    _ => true,
                }
            })
    }

    pub(super) fn change(&self, cx: &App) -> Option<(InstrumentEdit, InstrumentEdit)> {
        let base = self.edit.as_ref()?;
        let next = instrument_edit(base, &self.editors, cx)?;
        (next != *base).then(|| (base.clone(), next))
    }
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
        let value = |tab| {
            self.instrument_editor(tab)
                .map(|editor| editor.read(cx).text().to_string())
        };
        Some(InstrumentEdit {
            target: self.base.edit.instrument.as_ref()?.target.clone(),
            text: value(InstrumentTab::Body)?,
            always_on: value(InstrumentTab::AlwaysOn),
            global_orc: value(InstrumentTab::GlobalOrc),
            global_sco: value(InstrumentTab::GlobalSco),
            comment: value(InstrumentTab::Comments),
        })
    }

    pub(in crate::project) fn closing_track(
        &self,
        target: &str,
        cx: &App,
    ) -> Result<Edit<'_>, &'static str> {
        const STALE: &str = "The Track instrument changed. Review its text before closing.";
        let track = self.tracks.get(target).ok_or(STALE)?;
        if track
            .editors
            .iter()
            .flatten()
            .any(|editor| editor.read(cx).is_composing())
        {
            return Err("Finish composing text in this Track instrument first.");
        }
        let (before, next) = track.change(cx).ok_or(STALE)?;
        let label = crate::history::instrument_label(&before, &next, Some(track.row.kind));
        let patch = ProjectPatch {
            document: self.base.document.clone(),
            revision: self.base.revision,
            target: None,
            edit: ProjectEdit {
                instrument: Some(next),
                ..Default::default()
            },
        };
        Ok(Edit::Operation(ProjectOperation::Text(patch), label, None))
    }

    pub(in crate::project) fn track_changes(
        &self,
        cx: &App,
    ) -> Vec<(InstrumentEdit, InstrumentEdit)> {
        self.tracks
            .values()
            .filter_map(|track| track.change(cx))
            .collect()
    }
}

/// Open editor buffers for a Track instrument, keeping what `previous` holds
/// for the same instrument.
pub(super) fn track_draft(
    project: &ProjectEditor,
    target: &str,
    previous: Option<&TrackDraft>,
    window: &mut Window,
    cx: &mut Context<ProjectEditor>,
) -> Option<TrackDraft> {
    let document = project.history()?.document();
    let row = document.track_instrument_target(target)?;
    let revision = document.track_instrument_revision(target);
    let edit = edit_of(&row);
    let previous = previous.filter(|previous| previous.revision == revision);
    let editors = buffers(
        previous.and_then(|track| Some((track.edit.as_ref()?, &track.editors))),
        edit.as_ref(),
        Some(row.kind),
        cx.weak_entity(),
        window,
        cx,
    );
    Some(TrackDraft {
        row,
        edit,
        editors,
        revision,
    })
}

// `selected_instrument` names the Orchestra's instrument. The `_of` methods
// take either that or the Track of an open Track instrument editor.
impl ProjectEditor {
    fn tabs_of(&self, target: &str) -> Option<&InstrumentTabs> {
        if self.selected_instrument() == Some(target) {
            Some(&self.instrument_tabs)
        } else {
            self.track_tabs.get(target)
        }
    }

    pub(crate) fn tab_of(&self, target: &str) -> InstrumentTab {
        self.tabs_of(target)
            .map_or(InstrumentTab::Body, InstrumentTabs::shown)
    }

    pub(crate) fn content_tab_of(&self, target: &str) -> InstrumentTab {
        self.tabs_of(target)
            .map_or(InstrumentTab::Body, |tabs| tabs.content)
    }

    pub(crate) fn code_tab_of(&self, target: &str) -> InstrumentTab {
        self.tabs_of(target)
            .map_or(InstrumentTab::Body, |tabs| tabs.code)
    }

    pub(crate) fn editor_of(
        &self,
        target: &str,
        tab: InstrumentTab,
    ) -> Option<&Entity<EditorState>> {
        if self.selected_instrument() == Some(target) {
            return self.instrument_editor(tab);
        }
        let slot = InstrumentTab::EDITABLE
            .iter()
            .position(|item| *item == tab)?;
        self.draft.as_ref()?.tracks.get(target)?.editors[slot].as_ref()
    }

    pub(crate) fn row_of(&self, target: &str) -> Option<&InstrumentTarget> {
        self.instruments()
            .iter()
            .find(|row| row.id == target)
            .or_else(|| Some(&self.draft.as_ref()?.tracks.get(target)?.row))
    }

    pub(crate) fn instrument_tab(&self) -> InstrumentTab {
        self.instrument_tabs.shown()
    }

    pub(crate) fn instrument_editor(&self, tab: InstrumentTab) -> Option<&Entity<EditorState>> {
        self.draft.as_ref()?.instrument_editor(tab)
    }

    #[cfg(test)]
    pub(crate) fn set_instrument_tab(
        &mut self,
        tab: InstrumentTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(target) = self.selected_instrument().map(str::to_owned) {
            self.set_tab_of(&target, tab, window, cx);
        }
    }

    pub(crate) fn set_tab_of(
        &mut self,
        target: &str,
        tab: InstrumentTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompt_active()
            || self.editor_of(target, InstrumentTab::Body).is_none()
            || (tab == InstrumentTab::Interface
                && self.editor_of(target, InstrumentTab::AlwaysOn).is_none())
            || (tab.is_code() && self.editor_of(target, tab).is_none())
        {
            return;
        }
        let shown = self.tab_of(target);
        if let Some(editor) = self.editor_of(target, tab) {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        } else if self
            .editor_of(target, shown)
            .is_some_and(|editor| editor.focus_handle(cx).is_focused(window))
        {
            window.blur(cx);
        }
        if shown != tab {
            if let Some(editor) = self.editor_of(target, shown) {
                editor.update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
            }
            if self.selected_instrument() == Some(target) {
                self.instrument_tabs.show(tab);
            } else {
                self.track_tabs
                    .entry(target.to_owned())
                    .or_default()
                    .show(tab);
            }
            cx.emit(DraftReplaced);
            cx.notify();
        }
    }
}
