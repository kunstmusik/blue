//! The sequential worker owns the cursor. A staged row only becomes successful
//! after the originating window has published both media and history.
use super::*;
use blue_data::project::FreezeMode;
use std::collections::HashMap;

const VISIBLE_ROWS: usize = 4;

#[derive(Clone)]
pub(super) struct Progress {
    items: Arc<[(String, FreezeMode)]>,
    step: Step,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Preparing(usize),
    Rendering(usize, u64),
    Ready,
    Complete,
    Cancelled,
    Failed(Option<usize>),
}

impl Job {
    pub(in crate::workbench) fn start_freeze(
        &self,
        doc: &ProjectDocument,
        items: &[(String, FreezeMode)],
    ) {
        debug_assert!(!items.is_empty());
        let names: HashMap<_, _> = doc
            .keyed_score_timeline()
            .into_iter()
            .flat_map(|group| group.layers)
            .flat_map(|layer| layer.objects)
            .map(|object| (object.key, object.name))
            .collect();
        let rows = items
            .iter()
            .map(|(target, mode)| {
                let name = doc
                    .score_selection_placement_key(target)
                    .and_then(|key| names.get(&key))
                    .map(|name| name.trim())
                    .filter(|name| !name.is_empty())
                    .unwrap_or("SoundObject")
                    .replace(['\r', '\n', '\t'], " ");
                (name, *mode)
            })
            .collect();
        *self.freeze.lock().unwrap_or_else(PoisonError::into_inner) = Some(Progress {
            items: rows,
            step: Step::Preparing(0),
        });
    }

    pub(in crate::workbench) fn staged_item(&self, index: usize) {
        if let Some(progress) = self
            .freeze
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            progress.step = if index + 1 == progress.items.len() {
                Step::Ready
            } else {
                Step::Preparing(index + 1)
            };
        }
        #[cfg(test)]
        if self.cancel_after_first_stage.load(Ordering::Relaxed) {
            self.cancel();
        }
    }

    pub(super) fn render_progress(&self, seconds: f64) {
        if let Some(progress) = self
            .freeze
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
            && let Some(index) = progress.current()
        {
            progress.step = Step::Rendering(index, (seconds * 10.).round() as u64);
        }
    }
}

impl Progress {
    fn current(&self) -> Option<usize> {
        match self.step {
            Step::Preparing(index) | Step::Rendering(index, _) => Some(index),
            _ => None,
        }
    }

    pub(super) fn summary(&self) -> String {
        let count = self.items.len();
        let Some(index) = self.current() else {
            return format!("All {count} staged. Checking project…");
        };
        let phase = match self.step {
            Step::Rendering(_, tenths) => format!(
                "Rendering… {}.{} seconds processed",
                tenths / 10,
                tenths % 10
            ),
            _ if self.items[index].1 == FreezeMode::Unfreeze => "Preparing restore…".into(),
            _ => "Generating disk CSD…".into(),
        };
        format!("{} of {count} · {phase}", index + 1)
    }

    pub(super) fn finish(&mut self, success: bool, cancelled: bool) {
        self.step = if success {
            Step::Complete
        } else if cancelled {
            Step::Cancelled
        } else {
            Step::Failed(self.current())
        };
    }

    fn status(&self, index: usize) -> &'static str {
        match self.step {
            Step::Complete => "Complete",
            Step::Cancelled => "Cancelled",
            Step::Failed(Some(failed)) if failed == index => "Failed",
            Step::Failed(_) => "Not applied",
            Step::Ready => "Staged",
            Step::Preparing(active) | Step::Rendering(active, _) if index < active => "Staged",
            Step::Preparing(active) | Step::Rendering(active, _) if index > active => "Queued",
            Step::Preparing(_) => "Preparing",
            Step::Rendering(_, _) => "Rendering",
        }
    }

    fn label(&self, index: usize) -> String {
        let (name, mode) = &self.items[index];
        let action = if *mode == FreezeMode::Freeze {
            "Freeze"
        } else {
            "Unfreeze"
        };
        format!("{}. {action} · {name}", index + 1)
    }

    // The list may be scrolled to inspect a different item. Keep the active
    // or failed item visible without taking over the user's scroll position.
    fn pinned_item(&self) -> Option<String> {
        if self.items.len() <= VISIBLE_ROWS {
            return None;
        }
        let index = match self.step {
            Step::Failed(index) => index,
            _ => self.current(),
        }?;
        Some(self.label(index))
    }

    pub(super) fn rows(self) -> impl IntoElement {
        let count = self.items.len();
        let pinned = self.pinned_item();
        let columns = |name: String, status: Div| {
            div()
                .w_full()
                .min_w_0()
                .h(unit(24.))
                .px(unit(8.))
                .flex()
                .items_center()
                .gap(unit(8.))
                .child(div().flex_1().min_w_0().truncate().child(name))
                .child(status.w(unit(96.)).flex_shrink_0())
        };
        let header = columns("Object".into(), div().child("Status"))
            .blue_text(TextRole::Callout)
            .bg(rgb(palette::PANEL_HEADER))
            .text_color(rgb(palette::MUTED));
        let rows = uniform_list("freeze-items", count, move |range, _, _| {
            range
                .map(|index| {
                    let status = div().child(crate::style::observed(
                        "freeze-item-status",
                        self.status(index),
                    ));
                    columns(self.label(index), status)
                        .blue_text(TextRole::Body)
                        .bg(rgb(if self.current() == Some(index) {
                            palette::SELECTED_TAB
                        } else {
                            palette::DIALOG_BACKGROUND
                        }))
                        .into_any_element()
                })
                .collect()
        })
        .h(unit(24. * count.min(VISIBLE_ROWS) as f32))
        .w_full();
        div()
            .min_w_0()
            .w_full()
            .when_some(pinned, |el, label| {
                el.child(
                    div()
                        .debug_selector(|| "freeze-current-item".into())
                        .h(unit(24.))
                        .px(unit(8.))
                        .blue_text(TextRole::Body)
                        .truncate()
                        .child(label),
                )
            })
            .child(header)
            .child(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, FreezeMode, Job, Progress, Step};

    #[test]
    fn freeze_progress_names_the_current_and_failed_item_beyond_the_visible_rows() {
        let job = Job::default();
        *job.freeze.lock().unwrap() = Some(Progress {
            items: Arc::from([
                ("Phrase".into(), FreezeMode::Freeze),
                ("Phrase".into(), FreezeMode::Unfreeze),
                ("Bass".into(), FreezeMode::Freeze),
                ("Lead".into(), FreezeMode::Freeze),
                ("Bass".into(), FreezeMode::Unfreeze),
                ("Lead".into(), FreezeMode::Freeze),
            ]),
            step: Step::Preparing(0),
        });
        let snapshot = || job.freeze.lock().unwrap().clone().unwrap();
        for i in 0..4 {
            job.staged_item(i);
        }
        assert_eq!(
            snapshot().pinned_item().as_deref(),
            Some("5. Unfreeze · Bass")
        );
        job.staged_item(4);
        job.render_progress(0.5);
        let mut batch = snapshot();
        assert_eq!(batch.pinned_item().as_deref(), Some("6. Freeze · Lead"));
        batch.finish(false, false);
        assert_eq!(batch.pinned_item().as_deref(), Some("6. Freeze · Lead"));
        assert_eq!(batch.status(5), "Failed");
        assert_eq!(batch.status(4), "Not applied");
        let mut cancelled = snapshot();
        cancelled.finish(false, true);
        assert_eq!(cancelled.pinned_item(), None);
    }

    #[test]
    fn freeze_progress_resets_clocks_and_distinguishes_staging_from_commit() {
        let job = Job::default();
        let snapshot = || job.freeze.lock().unwrap().clone().unwrap();
        *job.freeze.lock().unwrap() = Some(Progress {
            items: Arc::from([
                ("Phrase".into(), FreezeMode::Freeze),
                ("Phrase".into(), FreezeMode::Unfreeze),
                ("Phrase".into(), FreezeMode::Freeze),
            ]),
            step: Step::Preparing(0),
        });
        job.render_progress(7.98);
        let first = snapshot();
        assert_eq!(first.summary(), "1 of 3 · Rendering… 8.0 seconds processed");
        assert_eq!(first.status(0), "Rendering");
        assert_eq!(first.status(1), "Queued");
        job.staged_item(0);
        assert_eq!(snapshot().summary(), "2 of 3 · Preparing restore…");
        job.staged_item(1);
        let mut failure = snapshot();
        assert_eq!(failure.summary(), "3 of 3 · Generating disk CSD…");
        assert_eq!(failure.status(0), "Staged");
        assert_eq!(failure.status(1), "Staged");
        assert_eq!(failure.status(2), "Preparing");
        failure.finish(false, false);
        assert_eq!(failure.status(0), "Not applied");
        assert_eq!(failure.status(2), "Failed");
        job.render_progress(0.);
        assert_eq!(
            snapshot().summary(),
            "3 of 3 · Rendering… 0.0 seconds processed"
        );
        job.staged_item(2);
        let mut batch = snapshot();
        assert_eq!(batch.status(2), "Staged");
        for (success, cancelled, expected) in [
            (false, true, "Cancelled"),
            (false, false, "Not applied"),
            (true, false, "Complete"),
        ] {
            batch = snapshot();
            batch.finish(success, cancelled);
            assert!((0..3).all(|i| batch.status(i) == expected));
        }
    }
}
