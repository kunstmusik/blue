//! A library Test owns a detached candidate. No project state, execution
//! grants, library connection or player are passed to the worker.
use super::{Item, Origin, draft::Values};
use crate::workbench::score_preview;
use blue_data::project::{
    ChangeKind, ProjectDocument, ProjectOperation, Resource, ResourceFieldKey, SelectionChange,
    SelectionEdit,
};
use blue_host::libraries::{LibraryType, Node};
use gpui_kit::{
    component::{
        WindowExt,
        input::InputEvent,
        notification::{Notification, NotificationType},
    },
    *,
};
use std::{rc::Rc, sync::Arc};

#[derive(Default)]
pub(super) struct Preview {
    // Cancelling a ticket cannot interrupt a synchronous generator.
    // Only the completion of that generator releases its slot.
    running: bool,
    pending: Option<Pending>,
    #[cfg(test)]
    pub(super) launches: usize,
    #[cfg(test)]
    pub(super) panic_next: bool,
}

struct Pending {
    ticket: Rc<()>,
    _inputs: Vec<Subscription>,
    waiting: Option<TestRequest>,
}

struct TestRequest {
    ticket: Rc<()>,
    request: u64,
    host: AnyWindowHandle,
    root: EntityId,
    focus: Option<FocusHandle>,
    prompt: Option<u64>,
    baseline: Arc<Resource>,
    values: Arc<Values>,
}

impl TestRequest {
    fn dialog(
        &self,
        item: &Item,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Rc<score_preview::State>> {
        if crate::window_content_id(window, cx) != Some(self.root)
            || window.focused(cx) != self.focus
            || item.project.read(cx).prompt_epoch() != self.prompt
            || item.draft.as_ref()?.values(cx) != *self.values
        {
            return None;
        }
        item.test_dialog(self.request, window, cx)
    }
}

impl Preview {
    pub(super) fn ticket(&self) -> Option<Rc<()>> {
        self.pending.as_ref().map(|run| run.ticket.clone())
    }

    fn current(&self, ticket: &Rc<()>) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|run| Rc::ptr_eq(&run.ticket, ticket))
    }

    pub(super) fn cancel(&mut self) {
        self.pending = None;
    }
}

impl Item {
    pub(super) fn library_test_source(&self) -> Option<&Node> {
        let content = self.content.as_ref()?;
        let Origin::User { id, revision } = &content.origin else {
            return None;
        };
        let node = content.model.as_ref()?.node.as_ref()?;
        let draft = self.draft.as_ref()?;
        let (field, _) = draft.long.get(draft.source_index()?)?;
        (node.library_type == LibraryType::SoundObject
            && node.id == *id
            && node.revision == *revision
            && content.preview.object_type == "blue.soundObject.GenericScore"
            && *field == ResourceFieldKey::Code)
            .then_some(node)
    }

    pub(super) fn cancel_library_test(&mut self, cx: &mut Context<Self>) {
        if self.score_test.pending.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn cancel_library_ticket(
        &mut self,
        ticket: &Rc<()>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.score_test.current(ticket) {
            self.cancel_library_test(cx);
            return true;
        }
        false
    }

    // The result borrows the workbench's Generated Score dialog marker.
    // Opening it can blur a Pattern or Piano Roll field in the same window.
    // Those editors suppress blur publication while this marker is alive.
    fn test_dialog(
        &self,
        request: u64,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Rc<score_preview::State>> {
        if self.request != request || self.busy || window.has_active_prompt() {
            return None;
        }
        self.library_test_source()?;
        let draft = self.draft.as_ref()?;
        if draft.host != window.window_handle() || draft.composing(cx) {
            return None;
        }
        self.owner
            .update(cx, |owner, cx| {
                let panel = owner.library_panels()?.item_id;
                if owner.retired
                    || owner.picking
                    || owner.frame_prompt_active(cx)
                    || owner.script_prompt_open(cx)
                    || owner.project_has_modal(window, cx)
                    || owner.panel_window(panel, cx) != draft.host
                    || !owner.performance_panel_visible(panel, cx)
                {
                    return None;
                }
                let score = owner.score_panel()?;
                if !score.score_test.available() {
                    return None;
                }
                // Other panels can submit or discard a field on blur. Keep
                // their focus rather than making Test an implicit edit.
                let owns_focus = |id| owner.pane_by_id(id).is_some_and(|pane|
                    pane.focus_handle(cx).contains_focused(window, cx));
                let protected = owns_focus(panel) || (owns_focus(score.id)
                    && (owner.pattern_draft(cx) || owner.piano_property_draft(cx)));
                if !protected && (owner.competing_project_draft(cx)
                    || owner.timeline_renaming(cx) || self.project.read(cx).pending(cx))
                {
                    window.push_notification(
                        Notification::new().with_type(NotificationType::Warning)
                            .content(|_,_,_| {
                                use crate::style::{BlueTypography, TextRole};
                                div().blue_text(TextRole::Body)
                                    .child(crate::style::measured("Finish or cancel the current edit before testing the library score."))
                                    .into_any_element()
                            }), cx);
                    return None;
                }
                Some(score.score_test.clone())
            })
            .ok()
            .flatten()
    }

    pub(super) fn start_library_test(
        &mut self,
        request: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.score_test.pending.is_some() || self.test_dialog(request, window, cx).is_none() {
            return;
        }
        let (Some(draft), Some(model), Some(root)) = (
            &self.draft,
            self.content.as_ref().and_then(|c| c.model.as_ref()),
            crate::window_content_id(window, cx),
        ) else {
            return;
        };
        let focus = window.focused(cx);
        let host = draft.host;
        let prompt = self.project.read(cx).prompt_epoch();
        let baseline = model.resource.clone();
        let values = draft.values(cx);
        let ticket = Rc::new(());
        // An edit followed by Undo still retires this request. Programmatic
        // changes can skip Change, so also compare the fields on completion.
        let mut inputs = Vec::new();
        for (_, editor) in &draft.long {
            let ticket = ticket.clone();
            inputs.push(
                cx.subscribe(editor, move |item, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        item.cancel_library_ticket(&ticket, cx);
                    }
                }),
            );
        }
        for (_, input) in &draft.short {
            let ticket = ticket.clone();
            inputs.push(cx.subscribe(input, move |item, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    item.cancel_library_ticket(&ticket, cx);
                }
            }));
        }
        let test = TestRequest {
            ticket: ticket.clone(),
            request,
            host,
            root,
            focus,
            prompt,
            baseline,
            values: Arc::new(values),
        };
        let pending = self.score_test.pending.insert(Pending {
            ticket,
            _inputs: inputs,
            waiting: None,
        });
        cx.notify();
        if self.score_test.running {
            pending.waiting = Some(test);
        } else {
            self.run_library_test(test, cx);
        }
    }

    fn run_library_test(&mut self, test: TestRequest, cx: &mut Context<Self>) {
        debug_assert!(!self.score_test.running);
        self.score_test.running = true;
        #[cfg(test)]
        {
            self.score_test.launches += 1;
        }
        let baseline = test.baseline.clone();
        let values = test.values.clone();
        #[cfg(test)]
        let panic_next = std::mem::take(&mut self.score_test.panic_next);
        let task = cx.background_executor().spawn(async move {
            // Only the isolated generator can unwind here. The editor and
            // publication guards stay on the foreground executor.
            std::panic::catch_unwind(|| {
                #[cfg(test)]
                assert!(!panic_next, "injected generator failure");
                generate(&baseline, &values)
            })
            .ok()
        });
        cx.spawn(async move |item, cx| {
            let result = task.fallible().await.flatten().unwrap_or_else(|| {
                Err("Library score generation stopped. Try Test again.".to_owned())
            });
            // Release independently of the old frame. A new ticket can
            // belong to a different window after docking or switching items.
            let Ok(next) = item.update(cx, |item, _| {
                item.score_test.running = false;
                item.score_test.pending.as_mut()?.waiting.take()
            }) else {
                return;
            };
            let (test, result) = match next {
                Some(next) => (next, None),
                None => (test, Some(result)),
            };
            let ticket = test.ticket.clone();
            if test
                .host
                .update(cx, |_, window, cx| {
                    let _ = item.update(cx, |item, cx| {
                        if !item.score_test.current(&ticket) {
                            return;
                        }
                        if let Some(result) = result {
                            item.cancel_library_test(cx);
                            if let Some(dialog) = test.dialog(item, window, cx) {
                                score_preview::show(result, &dialog, window, cx);
                            }
                        } else if test.dialog(item, window, cx).is_some() {
                            item.run_library_test(test, cx);
                        } else {
                            item.cancel_library_test(cx);
                        }
                    });
                })
                .is_err()
            {
                let _ = item.update(cx, |item, cx| item.cancel_library_ticket(&ticket, cx));
            }
        })
        .detach();
    }
}

fn generate(resource: &Resource, values: &Values) -> Result<String, String> {
    let xml = resource.edited_xml(values)?;
    // Use the standalone library clock, not the active composition's tempo
    // or routing. As in Electron's library preview, place the object at zero.
    let mut preview = ProjectDocument::default();
    let unavailable = "Could not prepare the library score preview.";
    if !preview
        .load_xml("<blueData/>", "Library preview", "library-test")
        .ok
    {
        return Err(unavailable.into());
    }
    let layer = preview
        .editable_score_layers()
        .first()
        .ok_or(unavailable)?
        .id
        .clone();
    let patch = preview.selection_patch(SelectionEdit::InsertSoundObject {
        xml,
        layer,
        start: 0.,
    });
    let change = preview
        .submit(ProjectOperation::Selection(patch))
        .map_err(|e| e.to_string())?
        .ok_or(unavailable)?;
    let ChangeKind::Selection(SelectionChange::Added { targets }) = change.kind else {
        return Err(unavailable.into());
    };
    let [target] = targets.as_slice() else {
        return Err(unavailable.into());
    };
    preview.test_score_object(target).map_err(|e| e.to_string())
}
