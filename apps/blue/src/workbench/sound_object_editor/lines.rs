//! The inspected placement owns its curve list and one transient graph drag.
mod fields;
mod graph;
mod split;
mod view;

use super::*;
use blue_data::project::{NamedScoreLine, ScoreLine, ScoreLinePoint, ZakScoreLine};
use fields::FieldInput;
pub(super) use split::LineSplits;

pub(super) struct LineState {
    pub(super) binding: Rc<SoundObjectBinding>,
    active: usize,
    fields: Vec<FieldInput>,
    drag: Option<graph::Drag>,
    graph_focus: FocusHandle,
    table_scroll: ScrollHandle,
    row_focus: Vec<FocusHandle>,
    revealed: std::cell::Cell<Option<usize>>,
}

fn is_curve(content: &SoundObjectContent) -> bool {
    matches!(
        content,
        SoundObjectContent::LineObject { .. } | SoundObjectContent::ZakLineObject { .. }
    )
}

fn length(content: &SoundObjectContent) -> usize {
    match content {
        SoundObjectContent::LineObject { lines } => lines.len(),
        SoundObjectContent::ZakLineObject { lines, .. } => lines.len(),
        _ => 0,
    }
}

fn line(content: &SoundObjectContent, index: usize) -> Option<(&ScoreLine, String)> {
    match content {
        SoundObjectContent::LineObject { lines } => {
            let entry = lines.get(index)?;
            Some((&entry.line, entry.name.clone()))
        }
        SoundObjectContent::ZakLineObject { lines, .. } => {
            let entry = lines.get(index)?;
            Some((&entry.line, format!("zak{}", entry.channel)))
        }
        _ => None,
    }
}

fn curve_mut(content: &mut SoundObjectContent, index: usize) -> Option<&mut ScoreLine> {
    match content {
        SoundObjectContent::LineObject { lines } => Some(&mut lines.get_mut(index)?.line),
        SoundObjectContent::ZakLineObject { lines, .. } => Some(&mut lines.get_mut(index)?.line),
        _ => None,
    }
}

fn add(content: &mut SoundObjectContent) -> Result<usize, &'static str> {
    let index = length(content);
    let line = ScoreLine::authored(index);
    match content {
        SoundObjectContent::LineObject { lines } => {
            let names: std::collections::HashSet<_> =
                lines.iter().map(|entry| entry.name.as_str()).collect();
            let name = (0..=index)
                .map(|i| format!("line{i}"))
                .find(|name| !names.contains(name.as_str()))
                .expect("one candidate per existing name plus one");
            lines.push(NamedScoreLine { name, line });
        }
        SoundObjectContent::ZakLineObject { lines, .. } => {
            let channel = lines
                .iter()
                .map(|entry| entry.channel)
                .fold(0, i64::max)
                .checked_add(1)
                .ok_or("No additional Zak channel is available.")?;
            lines.push(ZakScoreLine { channel, line });
        }
        _ => return Err("No curve editor is available."),
    }
    Ok(index)
}

impl SoundObjectEditor {
    pub(super) fn sync_line_project(
        &mut self,
        next: Option<&Rc<SoundObjectBinding>>,
        editable_changed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(lines) = &self.lines else {
            if next.is_some_and(|next| is_curve(&next.content)) && !self.has_draft(cx) {
                self.reset(window, cx, None);
                return true;
            }
            return false;
        };
        if next.is_some_and(|binding| Rc::ptr_eq(binding, &lines.binding))
            && self.inputs_host == window.window_handle()
        {
            if editable_changed {
                self.cancel_line_drag();
                cx.notify();
            }
            return true;
        }
        let stale_draft = self.line_fields_changed(cx)
            && !next.is_some_and(|binding| {
                binding.document == lines.binding.document
                    && binding.target == lines.binding.target
                    && lines
                        .content(cx)
                        .is_ok_and(|edited| edited == binding.content)
            });
        if stale_draft {
            self.cancel_line_drag();
            cx.notify();
        } else {
            self.reset(window, cx, None);
        }
        true
    }

    pub(super) fn reset_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let previous = self.lines.take();
        let Some(binding) = self
            .project
            .read(cx)
            .inspected_sound_object()
            .filter(|binding| is_curve(&binding.content))
        else {
            return false;
        };
        let active = previous
            .filter(|view| {
                view.binding.document == binding.document && view.binding.target == binding.target
            })
            .map_or(0, |view| {
                view.active.min(length(&binding.content).saturating_sub(1))
            });
        let fields = LineState::make_fields(&binding, active, window, cx);
        let table_scroll = ScrollHandle::new();
        let row_focus: Vec<_> = (0..length(&binding.content))
            .map(|_| cx.focus_handle().tab_index(0).tab_stop(true))
            .collect();
        if !row_focus.is_empty() {
            table_scroll.scroll_to_item(active + 1);
        }
        self.lines = Some(LineState {
            fields,
            table_scroll,
            row_focus,
            revealed: Default::default(),
            binding,
            active,
            drag: None,
            graph_focus: cx.focus_handle(),
        });
        true
    }

    pub(in crate::workbench) fn line_commit_applied(
        &mut self,
        active: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = &mut self.lines {
            view.active = active;
        }
        self.reset(window, cx, None);
    }

    pub(super) fn cancel_line_drag(&mut self) -> bool {
        self.lines
            .as_mut()
            .and_then(|lines| lines.drag.take())
            .is_some()
    }

    pub(super) fn cancel_line_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.lines.is_none() || self.scope(window, cx).is_none() {
            return false;
        }
        if self.cancel_line_drag() {
            cx.notify();
            return true;
        }
        let lines = self.lines.as_ref().expect("curve editor remains installed");
        if let Some(field) = lines.fields.iter().find(|field| {
            field.input.focus_handle(cx).is_focused(window) && !field.input.read(cx).is_composing()
        }) && self.line_fields_changed(cx)
        {
            let name = field.kind;
            self.reset(window, cx, None);
            if let Some(field) = self.lines.as_ref().and_then(|lines| lines.field(name)) {
                field.input.focus_handle(cx).focus(window, cx);
            }
            return true;
        }
        false
    }

    fn select_line(
        &mut self,
        scope: &Scope,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(scope, window, cx) || self.has_draft(cx) {
            return;
        }
        let Some(view) = &mut self.lines else { return };
        if index != view.active && index < length(&view.binding.content) {
            view.active = index;
            self.presentation += 1;
            self.reset(window, cx, None);
        }
    }

    fn change_lines(
        &mut self,
        scope: &Scope,
        window: &Window,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut SoundObjectContent, usize) -> Result<usize, &'static str>,
    ) {
        if !self.current(scope, window, cx) || self.has_draft(cx) {
            return;
        }
        self.cancel_line_drag();
        let Some(view) = &self.lines else { return };
        let mut content = view.binding.content.clone();
        match edit(&mut content, view.active) {
            Ok(active) if content != view.binding.content => {
                cx.emit(Request::CommitLine {
                    scope: scope.clone(),
                    content,
                    active,
                });
            }
            Ok(_) => {}
            Err(message) => self.report(message.into(), cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ScoreLine, SoundObjectContent, ZakScoreLine, add, line};

    #[test]
    fn definitions_choose_first_free_name_and_next_channel() {
        let mut lines = SoundObjectContent::LineObject { lines: vec![] };
        assert_eq!(add(&mut lines), Ok(0));
        assert_eq!(add(&mut lines), Ok(1));
        let SoundObjectContent::LineObject { lines: selected } = &mut lines else {
            unreachable!()
        };
        assert_eq!(selected[0].name, "line0");
        assert_eq!(selected[1].name, "line1");
        selected.remove(0);
        assert_eq!(add(&mut lines), Ok(1));
        assert_eq!(line(&lines, 1).unwrap().1, "line0");

        let mut zak = SoundObjectContent::ZakLineObject {
            zak_space: 7,
            lines: vec![ZakScoreLine {
                channel: 11,
                line: ScoreLine::authored(0),
            }],
        };
        assert_eq!(add(&mut zak), Ok(1));
        assert_eq!(line(&zak, 1).unwrap().1, "zak12");
    }
}
