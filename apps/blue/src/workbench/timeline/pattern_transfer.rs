//! A cell is a location within a Pattern layer, never a Score placement.
//! Only this Score surface can acquire a keyboard target. The shape belongs
//! to its document and intentionally survives navigation and undo.
use super::*;
use crate::project::Command;
use blue_data::project::{
    LayerEdit, LayerPatch, MAX_PATTERN_CELL_INDEX, MAX_PATTERN_CELL_WRITES, PatternCellUpdate,
};
use structure::StructureScope;

type Shape = Rc<[(i64, i64)]>;

fn map_cells(
    layers: &[TimelineLayer],
    row: &LayerKey,
    index: u32,
    shape: &[(i64, i64)],
) -> Option<Vec<PatternCellUpdate>> {
    let base = layers.iter().position(|layer| &layer.key == row)?;
    let mut seen = HashSet::new();
    let mut updates = Vec::new();
    for &(dy, dx) in shape {
        if dy < 0 || dx < 0 {
            continue;
        }
        let dest = base.checked_add(usize::try_from(dy).ok()?)?;
        let Some(layer) = layers.get(dest) else {
            continue;
        };
        let index = index.checked_add(u32::try_from(dx).ok()?)?;
        if index > MAX_PATTERN_CELL_INDEX {
            return None;
        }
        if seen.insert((dest, index)) {
            if updates.len() == MAX_PATTERN_CELL_WRITES {
                return None;
            }
            updates.push(PatternCellUpdate {
                layer: layer.key.to_opaque_id(),
                index,
                active: true,
            });
        }
    }
    Some(updates)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Cut,
    Copy,
    Paste,
    Delete,
}

impl Action {
    pub(super) const ALL: [Self; 4] = [Self::Cut, Self::Copy, Self::Paste, Self::Delete];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::Delete => "Delete",
        }
    }
}

#[derive(Default)]
pub(super) struct Cells {
    cursor: Option<Target>,
    clipboard: Option<(String, Shape)>,
}

impl Cells {
    pub(super) fn reconcile(&mut self, transport: Option<&Transport>) {
        let current = transport.map(|t| t.patch.document.as_str());
        if self
            .clipboard
            .as_ref()
            .is_some_and(|(id, _)| Some(id.as_str()) != current)
        {
            self.clipboard = None;
        }
        if self
            .cursor
            .as_ref()
            .is_some_and(|t| Some(t.scope.document.as_str()) != current)
        {
            self.forget_target();
        }
    }

    pub(super) fn host_changed(&mut self, host: Option<AnyWindowHandle>) {
        if self
            .cursor
            .as_ref()
            .is_some_and(|c| Some(c.scope.host) != host)
        {
            self.forget_target();
        }
    }

    pub(super) fn forget_target(&mut self) {
        self.cursor = None;
    }

    pub(super) fn set_target(&mut self, target: Target) {
        self.cursor = Some(target);
    }

    fn shape(&self, document: &str) -> Option<&Shape> {
        self.clipboard
            .as_ref()
            .filter(|(doc, _)| doc == document)
            .map(|(_, shape)| shape)
    }

    fn copy(&mut self, document: &str) {
        let shape: Shape = Rc::from([(0, 0)]);
        self.clipboard = Some((document.into(), shape.clone()));
        if let Some(target) = &mut self.cursor {
            target.shape = Some(shape);
        }
    }
}

#[derive(Clone)]
pub(super) struct Target {
    scope: StructureScope,
    row: LayerKey,
    index: u32,
    shape: Option<Shape>,
}

impl Target {
    fn group<'a>(&self, s: &'a Timeline) -> Option<&'a TimelineGroup> {
        s.groups.iter().find(|g| {
            g.pattern_beats_length.is_some() && g.layers.iter().any(|l| l.key == self.row)
        })
    }

    pub(super) fn layer<'a>(&self, s: &'a Timeline) -> Option<&'a TimelineLayer> {
        self.group(s)?.layers.iter().find(|l| l.key == self.row)
    }

    pub(super) fn enabled(&self, s: &Timeline, action: Action) -> bool {
        if action == Action::Paste {
            return self
                .shape
                .as_ref()
                .zip(s.cells.shape(&self.scope.document))
                .is_some_and(|(a, b)| Rc::ptr_eq(a, b))
                && self.layer(s).is_some();
        }
        self.layer(s)
            .is_some_and(|l| l.active_steps.binary_search(&self.index).is_ok())
    }
}

impl Timeline {
    pub(super) fn pattern_target(
        &self,
        scope: &StructureScope,
        row: &LayerKey,
        pos: Point<Pixels>,
        w: &Window,
    ) -> Option<Target> {
        let group = self
            .groups
            .iter()
            .find(|g| g.layers.iter().any(|l| &l.key == row))?;
        let viewport = self.scroll.bounds();
        if !viewport.contains(&pos) {
            return None;
        }
        let index = pattern_layers::hit(
            DragSpace {
                axis: scope.axis,
                rem: w.rem_size(),
            },
            pos.x - viewport.left() - self.scroll.offset().x,
            group.pattern_beats_length?,
        )?;
        Some(Target {
            scope: scope.clone(),
            row: row.clone(),
            index,
            shape: self.cells.shape(&scope.document).cloned(),
        })
    }

    pub(super) fn focused_cell(&self, row: &LayerKey, cx: &App) -> Option<u32> {
        let target = self.cells.cursor.as_ref()?;
        let patch = &self.project.read(cx).transport()?.patch;
        (&target.row == row
            && self.path.is_empty()
            && target.scope.revision == patch.revision
            && target.scope.document == patch.document)
            .then_some(target.index)
    }

    pub(super) fn pattern_shortcut(
        &mut self,
        e: &KeyDownEvent,
        layout: &ScoreLayout,
        axis: Axis,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = e.keystroke.modifiers;
        let action = match (
            m.secondary(cx) && !m.alt && !m.shift,
            e.keystroke.key.as_str(),
        ) {
            (true, "c") => Action::Copy,
            (true, "x") => Action::Cut,
            (true, "v") => Action::Paste,
            (false, "delete" | "backspace") if !m.modified() => Action::Delete,
            _ => return,
        };
        cx.stop_propagation();
        if let Some(target) = self.cells.cursor.clone()
            && self.structure_popup.is_none()
            && let Some(bounds) = layout.layer_bounds(&target.row)
            && let Some(step) = target.group(self).and_then(|g| g.pattern_beats_length)
        {
            let start = f64::from(step) * f64::from(target.index);
            let left = bounds.left() + w.rem_size() * axis.x(start);
            let right = bounds.left() + w.rem_size() * axis.x(start + f64::from(step));
            let viewport = self.scroll.bounds();
            if right <= viewport.left()
                || left >= viewport.right()
                || bounds.bottom() <= viewport.top()
                || bounds.top() >= viewport.bottom()
            {
                self.cells.forget_target();
                cx.notify();
                return;
            }
            self.transfer_cell(&target, action, w, cx);
        }
    }

    pub(super) fn transfer_cell(
        &mut self,
        target: &Target,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.structure_current(&target.scope, w, cx)
            || !w.is_window_active()
            || w.has_active_dialog(cx)
            || self.stroke.is_some()
            || self.audio_gesture.is_some()
            || self.timing_rows.drag_axis().is_some()
            || self.pattern_draft_blocked(cx)
            || !target.enabled(self, action)
        {
            return;
        }
        if action == Action::Copy {
            self.cells.copy(&target.scope.document);
            return;
        }
        let Some(group) = target.group(self) else {
            return;
        };
        let updates = if action == Action::Paste {
            let Some(updates) = target
                .shape
                .as_ref()
                .and_then(|shape| map_cells(&group.layers, &target.row, target.index, shape))
            else {
                return;
            };
            if updates.is_empty() {
                return;
            }
            updates
        } else {
            vec![PatternCellUpdate {
                layer: target.row.to_opaque_id(),
                index: target.index,
                active: false,
            }]
        };
        let Some(history) = self.project.read(cx).history() else {
            return;
        };
        let patch = history.document().layer_patch(
            group.key.to_opaque_id(),
            LayerEdit::SetPatternCells { updates },
        );
        cx.emit(CellEdit {
            patch,
            target: target.clone(),
            action: Some(action),
        });
    }
}

// Workbench owns draft settlement and history. A Cut does not replace
// the clipboard before that owner confirms a successful publication.
pub(in crate::workbench) struct CellEdit {
    patch: LayerPatch,
    target: Target,
    action: Option<Action>,
}
impl EventEmitter<CellEdit> for Timeline {}

impl CellEdit {
    pub(super) fn paint(
        patch: LayerPatch,
        scope: StructureScope,
        row: LayerKey,
        index: u32,
    ) -> Self {
        Self {
            patch,
            target: Target {
                scope,
                row,
                index,
                shape: None,
            },
            action: None,
        }
    }

    pub(in crate::workbench) fn host(&self) -> AnyWindowHandle {
        self.target.scope.host
    }

    pub(in crate::workbench) fn current(&self, s: &Timeline, cx: &App) -> bool {
        let project = s.project.read(cx);
        project.can_set_range(cx)
            && project.transport().is_some_and(|t| {
                t.patch.document == self.patch.document && t.patch.revision == self.patch.revision
            })
            && self.target.layer(s).is_some()
            && self.action.is_none_or(|a| self.target.enabled(s, a))
    }

    pub(in crate::workbench) fn command(&self) -> Command<'static> {
        let op = ProjectOperation::Layer(self.patch.clone());
        let label = match self.action {
            Some(Action::Cut) => "Cut Pattern Cell",
            Some(Action::Paste) => "Paste Pattern Cells",
            Some(Action::Delete) => "Delete Pattern Cell",
            _ => return op.into(),
        };
        Command::Operation(Box::new(op), label)
    }

    pub(in crate::workbench) fn finish(&self, s: &mut Timeline, cx: &App) {
        let Some(t) = s.project.read(cx).transport() else {
            return;
        };
        if t.patch.document != self.patch.document || t.patch.revision == self.patch.revision {
            return;
        }
        let mut target = self.target.clone();
        target.scope.revision = t.patch.revision;
        target.shape = s.cells.shape(&self.patch.document).cloned();
        s.cells.cursor = Some(target);
        if self.action == Some(Action::Cut) {
            s.cells.copy(&self.patch.document);
        }
    }
}

#[cfg(test)]
mod tests;
