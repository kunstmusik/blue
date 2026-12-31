//! The inspector owns a single placement projection. Dialog drafts stay staged.
//! Only replace rendered rows after the project accepts a structural edit.
use super::*;
use crate::workbench::properties::ScoreObjectProperties;
use std::cell::Cell;

pub(in crate::workbench) struct Inline {
    pub(in crate::workbench) draft: Entity<Draft>,
    // History availability can be queried synchronously during publication,
    // while the child entity itself is borrowed.
    pending: Rc<Cell<bool>>,
    _observe: Subscription,
    _keys: Subscription,
}

impl Inline {
    pub(in crate::workbench) fn pending(&self) -> bool {
        self.pending.get()
    }

    pub(in crate::workbench) fn refresh(
        slot: &mut Option<Self>,
        timeline: Option<&Entity<Timeline>>,
        window: &mut Window,
        cx: &mut Context<ScoreObjectProperties>,
    ) {
        let next = timeline.and_then(|source| {
            let timeline = source.read(cx);
            let editor = timeline.project.read(cx);
            if !editor.can_prepare_edit() && !slot.as_ref().is_some_and(Inline::pending) {
                return None;
            }
            let key = editor.processor_placement()?;
            let mut scope = timeline.note_processor_scope(
                NoteProcessorTarget::Placement {
                    target: key.to_opaque_id(),
                },
                "Score Object",
                window,
                cx,
            )?;
            scope.inline = true;
            Some((source, scope))
        });
        if let (Some(existing), Some((_, scope))) = (slot.as_ref(), &next)
            && &existing.draft.read(cx).scope == scope
        {
            return;
        }
        if let Some(old) = slot.take() {
            old.draft.update(cx, |draft, cx| {
                // A retained menu or input cannot reactivate even after reselecting this placement.
                draft.inline = None;
                draft.close(window, cx);
            });
            cx.notify();
        }
        let Some((source, scope)) = next else { return };
        let timeline = source.read(cx);
        let Some(history) = timeline.project.read(cx).history() else {
            return;
        };
        let Ok(processors) = history.document().note_processor_chain(&scope.target) else {
            return;
        };
        let presets = history.document().note_processor_presets();
        let owner = timeline.owner.clone();
        let pending = Rc::new(Cell::new(false));
        let draft = cx.new(|cx| {
            let mut draft = Draft {
                initial: Vec::new(),
                discard: Default::default(),
                inline: Some(pending.clone()),
                list_scroll: ScrollHandle::new(),
                title: scope.title.clone(),
                scope,
                source: source.downgrade(),
                owner,
                rows: Vec::new(),
                selected: None,
                presets,
                preset: None,
                code_dialog: None,
                dialog: None,
                error: None,
                save_focus: cx.focus_handle().tab_stop(true),
                cancel_focus: cx.focus_handle().tab_stop(true),
                next_id: 0,
            };
            draft.rebind(processors, None, window, cx);
            draft
        });
        let observe = cx.observe(&draft, |_, _, cx| cx.notify());
        // Kit textareas indent on Tab. These single-row parameters should
        // traverse like Properties inputs while preserving pasted text.
        let source = draft.downgrade();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            let mods = event.keystroke.modifiers;
            if (key == "escape" && mods != Modifiers::default())
                || mods.control
                || mods.alt
                || mods.platform
                || !matches!(key, "tab" | "enter" | "escape")
            {
                return;
            }
            _ = source.update(cx, |draft, cx| {
                if !draft.scope.in_frame(window, cx)
                    || !draft
                        .selected
                        .and_then(|i| draft.rows.get(i))
                        .is_some_and(|r| r.focused(window, cx))
                {
                    return;
                }
                if draft.composing(cx) {
                    if key == "tab" {
                        cx.stop_propagation();
                    }
                    return;
                }
                if key == "escape" && !draft.inline_pending() {
                    return;
                }
                cx.stop_propagation();
                if key == "escape" {
                    draft.reset_inline(window, cx);
                    return;
                }
                if !draft.current(window, cx) {
                    return;
                }
                if draft.inline_pending() {
                    draft.accept_fields(window, cx);
                }
                if key == "tab" && !draft.inline_pending() {
                    if mods.shift {
                        window.focus_prev(cx)
                    } else {
                        window.focus_next(cx)
                    }
                }
            });
        });
        *slot = Some(Self {
            _keys: keys,
            draft,
            pending,
            _observe: observe,
        });
        cx.notify();
    }
}

impl Draft {
    pub(super) fn pending(&self, pending: bool) {
        if let Some(state) = &self.inline {
            state.set(pending)
        }
    }

    pub(super) fn inline_pending(&self) -> bool {
        self.inline.as_ref().is_some_and(|pending| pending.get())
    }

    pub(super) fn rebind(
        &mut self,
        values: Vec<NoteProcessor>,
        selected: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pending(false);
        self.selected = selected;
        if let Some(index) = selected {
            self.list_scroll.scroll_to_item(index);
        }
        self.rows = values
            .into_iter()
            .map(|value| {
                let row = fields::Row::new(self.next_id, value, window, cx);
                self.next_id += 1;
                row.listen(window, cx);
                row
            })
            .collect();
    }

    pub(super) fn reset_inline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inline.is_none() || self.busy(cx) {
            return;
        }
        self.preset = None;
        self.error = None;
        let originals = self.rows.iter().map(|row| row.original.clone()).collect();
        self.rebind(originals, self.selected, window, cx);
        self.save_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn accept_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inline.is_none()
            || !self.current(window, cx)
            || self.busy(cx)
            || self.preset.is_some()
        {
            return;
        }
        match self.values(cx) {
            Ok(values) => {
                let accepted = if values.iter().eq(self.rows.iter().map(|row| &row.original)) {
                    Some(values)
                } else {
                    self.commit_inline(values, window, cx)
                };
                if let Some(values) = accepted {
                    for (row, value) in self.rows.iter_mut().zip(values) {
                        row.accepted(value, cx);
                    }
                    self.pending(false);
                    self.error = None;
                    cx.notify();
                }
            }
            Err(error) => {
                self.error = Some(error);
                cx.notify();
            }
        }
    }

    pub(super) fn replace_inline(
        &mut self,
        processors: Vec<NoteProcessor>,
        selected: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(values) = self.commit_inline(processors, window, cx) else {
            return false;
        };
        self.rebind(values, selected, window, cx);
        true
    }

    fn commit_inline(
        &mut self,
        processors: Vec<NoteProcessor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<NoteProcessor>> {
        let result = self.publish(
            NoteProcessorEdit::Replace {
                processors,
                save_preset: None,
            },
            window,
            cx,
        );
        cx.notify();
        match result {
            Ok((revision, presets)) => {
                self.scope.revision = revision;
                self.presets = presets;
                self.error = None;
                // Reload the authoritative spelling (e.g. signed seeds normalize).
                self.source.upgrade().and_then(|source| {
                    source
                        .read(cx)
                        .project
                        .read(cx)
                        .history()?
                        .document()
                        .note_processor_chain(&self.scope.target)
                        .ok()
                })
            }
            Err(error) => {
                self.error = Some(error);
                None
            }
        }
    }

    pub(super) fn append_inline(
        &mut self,
        values: impl IntoIterator<Item = NoteProcessor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inline_pending() {
            return;
        }
        let mut chain: Vec<_> = self.rows.iter().map(|row| row.original.clone()).collect();
        chain.extend(values);
        if chain.len() > self.rows.len() {
            let selected = chain.len() - 1;
            self.replace_inline(chain, Some(selected), window, cx);
        }
    }
}
