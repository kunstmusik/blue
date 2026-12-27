//! Empty-area selection uses committed rows, including items outside the viewport.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Query {
    Layer,
    Before,
    After,
}

impl Query {
    fn includes(self, start: Option<f64>, duration: Option<f64>, beat: f64) -> bool {
        match self {
            Self::Layer => true,
            Self::Before => start.zip(duration).is_some_and(|(s, d)| s + d <= beat),
            Self::After => start.is_some_and(|s| s >= beat),
        }
    }

    fn targets(self, sections: &[Section<'_>], layer: &str, beat: f64) -> Option<Vec<String>> {
        let mut found = false;
        let mut targets = Vec::new();
        for row in sections
            .iter()
            .filter(|s| s.placement_enabled)
            .flat_map(|s| s.layers)
        {
            let here = row.key.to_opaque_id() == layer;
            found |= here;
            if self == Self::Layer && !here {
                continue;
            }
            // A clip's slot counts both kinds of items. The two projections
            // are already in authored order, even for coincident starts.
            let mut clips = row.clips.iter().peekable();
            let mut objects = row.objects.iter();
            for slot in 0..row.objects.len() + row.clips.len() {
                if let Some(clip) = clips.next_if(|clip| clip.slot == slot) {
                    if self.includes(clip.start_beat, clip.duration_beats, beat) {
                        targets.push(clip.key.to_opaque_id());
                    }
                } else {
                    let object = objects.next()?;
                    if self.includes(Some(object.start_beat), Some(object.duration_beats), beat) {
                        targets.push(selection::object_selection_target(object));
                    }
                }
            }
        }
        // Missing row is stale. An empty result is a valid replacement.
        found.then_some(targets)
    }
}

pub(super) struct BlankSelection {
    layer: String,
    beat: f64,
    bounds: Bounds<Pixels>,
    offset: Point<Pixels>,
    rem: Pixels,
    zoom: u8,
    editor: u64,
}

impl BlankSelection {
    pub(super) fn capture(
        s: &Timeline,
        layer: String,
        beat: f64,
        window: &Window,
        cx: &App,
    ) -> Self {
        Self {
            layer,
            beat,
            bounds: s.scroll.bounds(),
            offset: s.scroll.offset(),
            rem: window.rem_size(),
            zoom: s.zoom,
            editor: s.project.read(cx).editor_revision(),
        }
    }

    pub(super) fn items(
        self,
        menu: PopupMenu,
        timeline: WeakEntity<Timeline>,
        scope: StructureScope,
        generation: u64,
    ) -> PopupMenu {
        let press = Rc::new(self);
        [
            ("Select Layer", Query::Layer),
            ("Select All Before", Query::Before),
            ("Select All After", Query::After),
        ]
        .into_iter()
        .fold(menu.separator(), |menu, (label, query)| {
            let press = press.clone();
            let timeline = timeline.clone();
            let scope = scope.clone();
            menu.item(
                PopupMenuItem::element(move |_, _| {
                    div()
                        .debug_selector(move || format!("score-select-{label}"))
                        .blue_text(TextRole::Body)
                        .child(label)
                })
                .accessibility_label(label)
                .on_click(move |_, window, cx| {
                    let _ = timeline.update(cx, |s, cx| {
                        if s.structure_generation != generation
                            || !s.structure_current(&scope, window, cx)
                            || !window.is_window_active()
                            || window.has_active_dialog(cx)
                            || s.audio_gesture.is_some()
                            || s.timing_rows.drag_axis().is_some()
                            || s.inline_draft_blocked(cx)
                            || s.scroll.bounds() != press.bounds
                            || s.scroll.offset() != press.offset
                            || window.rem_size() != press.rem
                            || s.zoom != press.zoom
                            || s.project.read(cx).editor_revision() != press.editor
                            || s.resolve_path(|_| {}).1 != s.path.len()
                        {
                            return;
                        }
                        if let Some(targets) =
                            query.targets(&s.sections(), &press.layer, press.beat)
                        {
                            s.advance_structure_generation();
                            cx.emit(SelectScores(targets));
                        }
                    });
                }),
            )
        })
    }
}

#[cfg(test)]
mod tests;
