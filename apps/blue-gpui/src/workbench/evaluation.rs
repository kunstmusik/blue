//! Explicit editor commands are local to the focused buffer and current Power session.
use crate::{engine::Player, project::ProjectEditor};
use blue_host::engine::EvaluationLanguage;
use gpui_kit::{
    component::input::{EditorState, InputEvent},
    *,
};
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Editing or replacing the originating buffer withdraws a command which has
/// not yet been sent. Already delivered Csound statements cannot be undone.
pub(super) struct Pending {
    current: Arc<AtomicBool>,
    _changes: Subscription,
    _replacement: Subscription,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.current.store(false, Ordering::Release);
    }
}

pub(super) fn submit(
    pending: &mut Option<Pending>,
    input: &Entity<EditorState>,
    language: EvaluationLanguage,
    project: &Entity<ProjectEditor>,
    player: &Entity<Player>,
    window: &Window,
    cx: &mut App,
) {
    let state = input.read(cx);
    if !input.focus_handle(cx).is_focused(window) || state.is_composing() {
        return;
    }
    let source = state.text().to_string();
    let Some(text) = fragment(
        &source,
        state.selected_range(),
        state.is_selection_reversed(),
        language,
    ) else {
        return;
    };
    let current = Arc::new(AtomicBool::new(true));
    let port = project
        .read(cx)
        .history()
        .and_then(|h| player.read(cx).input_port(h.document()));
    let result = port
        .ok_or_else(|| "Turn Project Audio on before evaluating Csound code.".to_owned())
        .and_then(|port| port.evaluate(language, text.to_owned(), current.clone()));
    if let Err(message) = result {
        player.update(cx, |player, cx| {
            player.new_notice = true;
            player.report_input(message, cx);
        });
        return;
    }
    // Programmatic replacements may skip InputEvent::Change. Rope clones
    // share the original text until a write, unlike the queued fragment.
    let before = input.read(cx).text().clone();
    let valid = current.clone();
    let replacement = cx.observe(input, move |editor, cx| {
        let state = editor.read(cx);
        if state.text() != &before || state.is_composing() {
            valid.store(false, Ordering::Release);
        }
    });
    let live = current.clone();
    let changes = cx.subscribe(input, move |_, event: &InputEvent, _| {
        if matches!(event, InputEvent::Change) {
            live.store(false, Ordering::Release);
        }
    });
    *pending = Some(Pending {
        current,
        _changes: changes,
        _replacement: replacement,
    });
}

fn fragment(
    source: &str,
    selection: Range<usize>,
    reversed: bool,
    language: EvaluationLanguage,
) -> Option<&str> {
    let selected = source.get(selection.clone())?;
    if !selected.trim().is_empty() {
        return Some(selected);
    }
    let cursor = if reversed {
        selection.start
    } else {
        selection.end
    };
    let left = source[..cursor].rfind('\n').map_or(0, |i| i + 1);
    let right = source[cursor..]
        .find('\n')
        .map_or(source.len(), |i| cursor + i);
    if language == EvaluationLanguage::Orchestra {
        // Bound a definition by its nearest markers on both sides. This also
        // prevents crossing into an adjacent opcode on a malformed draft.
        let marker = |line: &str| {
            let line = line.trim_start();
            ["instr", "opcode", "endin", "endop"]
                .into_iter()
                .find(|word| line.starts_with(word))
        };
        let mut start = right;
        let opening = source[..right].rsplit('\n').find_map(|line| {
            let at = start - line.len();
            start = at.saturating_sub(1);
            marker(line).map(|name| (name, at))
        });
        let mut end = left;
        let closing = source[left..].split('\n').find_map(|line| {
            let at = end + line.len();
            end = at + 1;
            marker(line).map(|name| (name, at))
        });
        if let (Some((begin, from)), Some((finish, to))) = (opening, closing)
            && matches!((begin, finish), ("instr", "endin") | ("opcode", "endop"))
        {
            return Some(source[from..to].trim_end_matches('\r'));
        }
    }
    let line = source[left..right].trim_end_matches('\r');
    (!line.trim().is_empty()).then_some(line)
}

#[cfg(test)]
mod tests {
    use super::{
        EvaluationLanguage::{Orchestra, Score},
        fragment,
    };
    #[test]
    fn selection_precedes_context_without_crossing_boundaries() {
        let s = "; λ\r\n  instr 1\r\n kFoo init 1\r\nendin\r\n\r\nopcode A,0,0\nxin\nendop\n";
        let i = s.find("kFoo").unwrap();
        assert_eq!(fragment(s, i..i + 4, false, Orchestra), Some("kFoo"));
        assert_eq!(
            fragment(s, i..i, false, Orchestra),
            Some("  instr 1\r\n kFoo init 1\r\nendin")
        );
        assert_eq!(fragment(s, i..i, false, Score), Some(" kFoo init 1"));
        let p = s.find("xin").unwrap();
        assert_eq!(
            fragment(s, p..p, false, Orchestra),
            Some("opcode A,0,0\nxin\nendop")
        );
        assert_eq!(fragment(s, s.len()..s.len(), false, Orchestra), None);
        assert_eq!(
            fragment("instr 1\n a=2\nendop", 9..9, false, Orchestra),
            Some(" a=2")
        );
        assert_eq!(fragment(" \n", 0..1, true, Score), None);
    }
}
