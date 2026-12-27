//! Selection is local to the visible header list. Keep the membership as well
//! as the endpoints so an insertion or undo never selects a different layer.
use super::*;
use blue_data::project::StructureEdit;

#[derive(Default)]
pub(super) struct LayerSelection {
    pub(super) keys: HashSet<LayerKey>,
    anchor: Option<LayerKey>,
    focus: Option<LayerKey>,
    pub(super) reveal: bool,
}

impl LayerSelection {
    pub(super) fn context(&self, key: &LayerKey) -> Self {
        Self {
            keys: if self.contains(key) {
                self.keys.clone()
            } else {
                HashSet::from([key.clone()])
            },
            ..Self::default()
        }
    }

    pub(super) fn contains(&self, key: &LayerKey) -> bool {
        self.keys.contains(key)
    }

    pub(super) fn focused(&self, key: &LayerKey) -> bool {
        self.focus.as_ref() == Some(key)
    }

    pub(super) fn take_reveal(&mut self) -> Option<LayerKey> {
        if std::mem::take(&mut self.reveal) {
            self.focus.clone()
        } else {
            None
        }
    }

    fn select(&mut self, rows: &[LayerKey], index: usize, extend: bool) {
        let anchor = if extend {
            rows.iter()
                .position(|key| Some(key) == self.anchor.as_ref())
                .unwrap_or(index)
        } else {
            index
        };
        self.anchor = Some(rows[anchor].clone());
        self.focus = Some(rows[index].clone());
        self.keys = rows[anchor.min(index)..=anchor.max(index)]
            .iter()
            .cloned()
            .collect();
    }

    pub(super) fn push(&self, groups: &[Section<'_>], down: bool) -> Option<StructureEdit> {
        // Moving the adjacent sibling to the opposite edge shifts the entire
        // block in a single reversible operation, preserving its internal order.
        let group = groups
            .iter()
            .find(|group| group.layers.iter().any(|row| self.contains(&row.key)))?;
        let first = group
            .layers
            .iter()
            .position(|row| self.contains(&row.key))?;
        let end = first + self.keys.len();
        if !group
            .layers
            .get(first..end)?
            .iter()
            .all(|row| self.contains(&row.key))
        {
            return None;
        }
        let (outside, index) = if down {
            (end, first)
        } else {
            (first.checked_sub(1)?, end - 1)
        };
        Some(StructureEdit::MoveLayer {
            layer: group.layers.get(outside)?.key.to_opaque_id(),
            index,
        })
    }
}

// Use the actual post-edit layout, including overlap lanes, group labels and
// spacers. A row taller than the viewport should still expose its controls.
pub(super) fn reveal_header(scroll: &ScrollHandle, row: Bounds<Pixels>) {
    let viewport = scroll.bounds();
    // The measured lane excludes the fixed bottom divider on both rows.
    let divider = px(1.);
    let delta = if row.top() < viewport.top() || row.size.height + divider >= viewport.size.height {
        viewport.top() - row.top()
    } else {
        (viewport.bottom() - row.bottom() - divider).min(px(0.))
    };
    if delta != px(0.) {
        let offset = scroll.offset();
        scroll.set_offset(point(offset.x, offset.y + delta));
    }
}

impl Timeline {
    fn visible_layer_keys(&self) -> Vec<LayerKey> {
        self.sections()
            .into_iter()
            .flat_map(|section| section.layers)
            .map(|row| row.key.clone())
            .collect()
    }

    pub(super) fn reconcile_layer_selection(&mut self) {
        if self.layer_selection.keys.is_empty() {
            return;
        }
        let rows = self.visible_layer_keys();
        let selection = &mut self.layer_selection;
        let first = rows.iter().find(|key| selection.contains(key)).cloned();
        selection.keys = rows
            .into_iter()
            .filter(|key| selection.contains(key))
            .collect();
        if !selection
            .anchor
            .as_ref()
            .is_some_and(|key| selection.contains(key))
        {
            selection.anchor = first;
        }
        if !selection
            .focus
            .as_ref()
            .is_some_and(|key| selection.contains(key))
        {
            selection.focus = selection.anchor.clone();
        }
    }

    pub(super) fn select_layer(&mut self, target: &LayerKey, extend: bool) {
        let rows = self.visible_layer_keys();
        if let Some(index) = rows.iter().position(|key| key == target) {
            self.layer_selection.select(&rows, index, extend);
        }
    }

    pub(super) fn layer_shortcut(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        let down = match event.keystroke.key.as_str() {
            "up" => false,
            "down" => true,
            _ => return,
        };
        if modifiers.control
            || modifiers.platform
            || !self.layer_focus.is_focused(window)
            || !self.curve_host(window, cx)
            || window.has_active_dialog(cx)
        {
            return;
        }
        cx.stop_propagation();
        if self.gesture.is_some()
            || self.marker_activity.is_some()
            || self.audio_gesture.is_some()
            || self.placement.is_some()
            || self.layer_activity.is_some()
            || self.timing_rows.drag_axis().is_some()
            || self.curves.editor.active()
            || self.multi.active()
            || self.structure_popup.is_some()
        {
            return;
        }
        if modifiers.alt {
            let project = self.project.read(cx);
            if self.placement_mode()
                && (self.path.is_empty()
                    || self
                        .sections()
                        .iter()
                        .all(|section| section.placement_enabled))
                && !self.inline_draft_blocked(cx)
                && project.can_set_range(cx)
                && let Some(history) = project.history()
                && let Some(edit) = self.layer_selection.push(&self.sections(), down)
            {
                self.layer_selection.reveal = true;
                self.advance_structure_generation();
                cx.emit(ProjectOperation::Structure(
                    history.document().structure_patch(edit),
                ));
            }
            return;
        }
        let rows = self.visible_layer_keys();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let current = rows
            .iter()
            .position(|key| self.layer_selection.focused(key));
        let index = if down {
            current.map_or(0, |i| (i + 1).min(last))
        } else {
            current.map_or(last, |i| i.saturating_sub(1))
        };
        self.layer_selection.select(&rows, index, modifiers.shift);
        self.layer_selection.reveal = true;
        cx.notify();
    }
}
