//! All user store writes go through a separate bounded host request. Removing a
//! navigation tab may retire a read, but must not cancel a save in progress.
#[path = "conflict.rs"]
mod conflict;
pub(super) use conflict::{Conflict, ConflictKind};

use super::{Content, Item, Libraries, Origin, Workbench, draft::Model};
use crate::workbench::{frames, libraries::organization::MutationRequest};
use blue_data::project::{ResourceOrigin, ResourceSource, read_resource_xml};
use blue_host::libraries::Error;
use gpui_kit::*;
use std::sync::Arc;

impl Item {
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_library_conflict() {
            self.show_library_conflict(window, cx);
        } else {
            self.publish(false, window, cx);
        }
    }

    pub(super) fn publish(&mut self, reload: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(task) = self.start_publish(reload, window, cx) {
            task.detach();
        }
    }

    // A shutdown pass awaits the acknowledged mount. Ordinary editor saves
    // detach the same task and keep their existing independent lifetime.
    pub(super) fn start_publish(
        &mut self,
        reload: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<Option<u64>>> {
        let draft = self.draft.as_ref()?;
        let content = self.content.as_ref()?;
        let model = content.model.as_ref()?;
        // Undoing to the original text after Cancel still leaves a stale revision.
        let resolving_conflict = reload && self.has_library_conflict();
        if self.busy
            || draft.host != window.window_handle()
            || draft.composing(cx)
            || (!resolving_conflict && !draft.dirty(cx))
        {
            return None;
        }
        let Some(node) = model.node.clone() else {
            self.publish_definition(reload, cx);
            return None;
        };
        if self.user.read(cx).exchange_pending() {
            self.notice = Some("Finish the library operation first.".into());
            cx.notify();
            return None;
        }
        let Some(source) = self.user.read(cx).source() else {
            self.notice = Some("Library storage is unavailable.".into());
            cx.notify();
            return None;
        };
        if !matches!(&content.origin, Origin::User { id, revision }
            if id == &node.id && *revision == node.revision)
        {
            return None;
        }
        let submitted = draft.submission(cx);
        let edits = submitted.fields.clone();
        let private_edits = draft.private_edits(&submitted);
        let knob_edits = draft.knobs.as_ref().map(|k| k.edits()).unwrap_or_default();
        // Private declarations, knobs and BlueX7 parameters belong to this exact payload.
        // Recheck bytes as well as revision before a user-initiated retry.
        let instrument_or_effect = (draft.private.is_some()
            || draft.automated_voice_fields.is_some())
        .then(|| content.xml.clone());
        let baseline = model.resource.clone();
        let submitted_model = Arc::clone(&baseline);
        // Capture the exact note + scalar candidate, never a clone of the
        // editor, history stacks or a later selection. Reload ignores fields.
        let roll_xml = if !reload && let Some(roll) = &draft.roll {
            match roll.edited_xml(&edits) {
                Ok(xml) => Some((xml, content.xml.clone())),
                Err(error) => {
                    self.notice = Some(error);
                    cx.notify();
                    return None;
                }
            }
        } else {
            None
        };
        let breadcrumb = content.breadcrumb.clone();
        let origin = content.origin.clone();
        if let Some(editor) = self.roll_editor() {
            editor.update(cx, |editor, cx| editor.cancel(cx));
        }
        self.busy = true;
        self.notice = None;
        let request = self.invalidate();
        self.sync_knobs(window, cx);
        cx.notify();
        let store = source.clone();
        let task = cx.background_executor().spawn(async move {
            if reload {
                let mut client = source.open(Arc::default())?;
                let snapshot = client.get_snapshot()?;
                let fresh = client.get_node(&node.id)?;
                let payload = client.get_item_payload(&node.id)?;
                let mut breadcrumb = vec![fresh.display_name.clone()];
                let mut parent = fresh.parent_id.clone();
                let mut seen = std::collections::HashSet::new();
                while let Some(id) = parent {
                    if !seen.insert(id.clone()) {
                        return Err(Error::Rejected("Circular folder path".into()));
                    }
                    let folder = client.get_node(&id)?;
                    breadcrumb.push(folder.display_name);
                    parent = folder.parent_id;
                }
                breadcrumb.reverse();
                if fresh.id != node.id
                    || fresh.library_type != node.library_type
                    || payload.node_id != node.id
                    || client.get_snapshot()?.content_revision != snapshot.content_revision
                {
                    return Err(Error::Rejected(
                        "The library changed during reload. Try again.".into(),
                    ));
                }
                let latest = super::user_content(&super::Preview {
                    node: fresh,
                    payload,
                    breadcrumb,
                })
                .await;
                if latest.model.is_none() {
                    return Err(Error::Rejected(latest.warning.unwrap_or_else(|| {
                        "The latest library item cannot be opened for editing.".into()
                    })));
                }
                return Ok(latest);
            }
            let has_instrument_or_effect = instrument_or_effect.is_some();
            let (xml, original) = match roll_xml {
                Some((xml, original)) => (xml, Some(original)),
                None => (
                    baseline
                        .edited_xml_with_bsb(&edits, &private_edits, &knob_edits)
                        .map_err(Error::Rejected)?,
                    instrument_or_effect,
                ),
            };
            let load = read_resource_xml(
                &xml,
                &ResourceSource {
                    kind: super::resource_kind(node.library_type),
                    origin: ResourceOrigin::Library,
                    label: node.display_name.clone(),
                    id_prefix: "library".into(),
                },
            );
            let resource = load
                .value
                .ok_or_else(|| Error::Rejected("Invalid library resource.".into()))?;
            if original.is_some() && !has_instrument_or_effect && resource.save_xml() != xml {
                return Err(Error::Rejected(
                    "The Piano Roll changed on XML reload.".into(),
                ));
            }
            let mut client = source.open(Arc::default())?;
            let mut equivalent = false;
            if let Some(original) = original {
                // Reconcile even an earlier unacknowledged write before a
                // retry. The transactional expected-revision check still
                // arbitrates a competing writer after these reads.
                let current = client.get_node(&node.id)?;
                if current.revision != node.revision
                    || current.library_type != node.library_type
                    || client.get_item_payload(&node.id)?.payload_xml != original
                {
                    return Err(Error::Rejected("Stale revision".into()));
                }
                equivalent = if has_instrument_or_effect {
                    // The editor writer preserves tiny authored fonts.
                    xml == baseline.edited_xml(&[]).map_err(Error::Rejected)?
                } else {
                    xml == baseline.save_xml()
                };
            }
            let saved = if equivalent {
                // Equivalent scalar text (e.g. 4.0) is a local reset.
                // Do not canonicalize legacy bytes or advance revision.
                node
            } else {
                client.update_item(&node.id, node.revision, &node.display_name, &xml)?
            };
            Ok::<_, Error>(Content {
                origin: Origin::User {
                    id: saved.id.clone(),
                    revision: saved.revision,
                },
                breadcrumb,
                preview: resource.preview(),
                xml,
                model: Some(Model {
                    node: Some(saved),
                    resource: Arc::new(resource),
                }),
                warning: None,
            })
        });
        #[cfg(test)]
        let gate = self.save_gate.take();
        Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            // Publish before checking the originating panel or frame. A closed
            // editor cannot undo a write already acknowledged by the store.
            if match &result {
                Ok(saved) => saved.origin != origin,
                Err(error) => !reload && is_stale_item_save(error),
            } {
                cx.update(|cx| store.notify_write(cx));
            }
            #[cfg(test)]
            if let Some(gate) = gate {
                gate.wait().await;
            }
            cx.update(move |cx| {
                let this = this.upgrade()?;
                let owner = this.read(cx).owner.upgrade()?;
                let panels = owner.read(cx).library_panels()?;
                if panels.item != this {
                    return None;
                }
                let host = owner.read(cx).panel_window(panels.item_id, cx);
                let visible = owner.read(cx).active_panel(panels.item_id, cx);
                // Use the current host even if the tab moved or was hidden.
                host.update(cx, |_, window, cx| {
                    this.update(cx, |item, cx| {
                        item.busy = false;
                        // A committed write or proved stale revision retires transfer
                        // previews even if we cannot replace the mounted draft.
                        if match &result {
                            Ok(saved) => reload || saved.origin != origin,
                            Err(error) => !reload && is_stale_item_save(error),
                        } {
                            item.user.update(cx, |u, cx| u.refresh_after_save(cx));
                        }
                        if item.content.as_ref().is_none_or(|content| content.origin != origin) {
                            cx.notify();
                            return None;
                        }
                        let mut acknowledged = None;
                        match result {
                            Ok(saved) => {
                                let draft = item.draft.as_ref()?;
                                let current = draft.submission(cx);
                                let index = draft.index;
                                // Moving a tab rebuilds its inputs while keeping the same
                                // model and submission. Accept that save in its new frame,
                                // but only the original request can continue a close.
                                let same_request = item.request == request;
                                let structured = draft.structured();
                                let same_model = item.content.as_ref().and_then(|c| c.model.as_ref())
                                    .is_some_and(|m| Arc::ptr_eq(&submitted_model, &m.resource));
                                let unchanged = current == submitted && !draft.composing(cx);
                                let acknowledged_mount = unchanged && same_request;
                                let equivalent = !reload && saved.origin == origin && structured;
                                if equivalent && (!unchanged || !same_model) {
                                    // No write occurred and a later edit still belongs
                                    // to this draft. Do not report a revision conflict.
                                    item.sync_roll_ui(window, cx);
                                    item.sync_knobs(window, cx);
                                    cx.notify();
                                    return None;
                                }
                                if (reload && !acknowledged_mount)
                                    || (structured && (!unchanged || !same_model)) {
                                    item.notice = Some(
                                        "The editor changed during the library request. Your draft is still open."
                                            .into(),
                                    );
                                    item.sync_roll_ui(window, cx);
                                    item.sync_knobs(window, cx);
                                    if !reload {
                                        item.note_library_conflict(ConflictKind::ChangedDuringSave,window, cx, false);
                                    }
                                    cx.notify();
                                    return None;
                                }
                                let remaining = if current == submitted {
                                    Vec::new()
                                } else {
                                    current.fields
                                };
                                item.notice = None;
                                // Preserve the focused parent or private text field only
                                // on a same-item save. A reload can reorder declarations.
                                let saved_viewport = (!reload).then(|| draft.viewport.clone());
                                let voice_focus = (!reload && draft.automated_voice_fields.is_some()
                                    && visible && window.is_window_active())
                                    .then(|| draft.voice_focus(window, cx)).flatten();
                                let selection = draft.private.as_ref().map(|p| {
                                    let caret = draft.visible_text().filter(|editor| {
                                        visible && window.is_window_active()
                                            && editor.focus_handle(cx).is_focused(window)
                                    }).map(|editor| editor.read(cx).selected_range());
                                    (p.selected, p.comments, caret)
                                });
                                if equivalent {
                                    // Keep the original resource and its local history,
                                    // but normalize equivalent spellings in the inputs.
                                    item.rebind_fields(Vec::new(), window, cx);
                                } else {
                                    item.mount(saved, remaining, index, window, cx);
                                }
                                if let Some(viewport) = saved_viewport && let Some(draft) = &mut item.draft {
                                    draft.viewport = viewport;
                                }
                                if let Some((key, range)) = voice_focus && let Some(draft) = &item.draft {
                                    draft.restore_voice_focus(key, range, window, cx);
                                }
                                if !reload && let Some((selected, comments, caret)) = selection
                                    && let Some(draft) = item.draft.as_mut()
                                    && let Some(private) = &mut draft.private
                                {
                                    if selected < private.rows.len() {
                                        private.selected = selected;
                                        private.comments = comments;
                                        private.scroll.scroll_to_item(selected);
                                    }
                                    if let Some(range) = caret && let Some(editor) = draft.visible_text() {
                                        editor.update(cx, |state, cx| state.set_selected_range(range, cx));
                                        window.focus(&editor.focus_handle(cx), cx);
                                    }
                                }
                                if acknowledged_mount { acknowledged = Some(item.request); }
                            }
                            Err(error) => {
                                item.reload_failed = reload;
                                item.notice = Some(error.to_string());
                                item.sync_roll_ui(window, cx);
                                item.sync_knobs(window, cx);
                                if !reload && is_stale_item_save(&error) {
                                    item.note_library_conflict(ConflictKind::StaleRevision,window, cx, visible);
                                }
                            }
                        }
                        cx.notify();
                        acknowledged
                    })
                }).ok().flatten()
            })
        }))
    }
}

fn is_stale_item_save(error: &Error) -> bool {
    matches!(error, Error::Rejected(message) if message == "Stale revision"
        || message.starts_with("Stale revision: expected "))
}

impl Workbench {
    pub(in crate::workbench) fn library_composing(&self, cx: &App) -> bool {
        self.library_panels()
            .is_some_and(|panels| panels.user.read(cx).exchange_writing())
            || self
                .library_panels()
                .and_then(|p| p.item.read(cx).draft.as_ref())
                .is_some_and(|d| d.composing(cx))
    }
    pub(in crate::workbench) fn library_pending(&self, cx: &App) -> bool {
        self.library_panels().is_some_and(|panels| {
            let item = panels.item.read(cx);
            panels.user.read(cx).exchange_writing()
                || item.busy
                || item.dirty(cx)
                || !item.parked.is_empty()
        })
    }

    pub(super) fn organize_library(
        &mut self,
        user: &Entity<Libraries>,
        request: &MutationRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panels) = self.library_panels() else {
            return;
        };
        let item = panels.item.read(cx);
        let conflict = item
            .parked
            .iter()
            .map(|p| &p.content)
            .chain(item.content.iter())
            .filter_map(Content::user_id)
            .any(|id| request.mutation.conflicts_with_draft(id) && item.holds(id, cx));
        let ticket = request.ticket;
        let source = user.read(cx).source();
        if item.busy || conflict || source.is_none() || !self.active_panel(panels.user_id, cx) {
            user.update(cx,|user,cx|user.organization_completed(ticket,Err(Error::Rejected(
                "Finish any pending library operation or save or revert the affected draft first.".into()
            )),window,cx));
            return;
        }
        let request = request.clone();
        let writing = request.mutation.is_write();
        panels.item.update(cx, |item, cx| {
            if let Some(editor) = item.knob_editor() {
                editor.update(cx, |s, cx| s.cancel(cx));
            }
            item.busy = true;
            cx.notify();
        });
        let main = self.main_window;
        let store = source.clone();
        let job = cx.background_executor().spawn(async move {
            let mut client = source.ok_or(Error::Closed)?.open(Arc::default())?;
            request.execute(&mut client)
        });
        cx.spawn(async move |owner, cx| {
            let outcome = job.await;
            let refresh = writing && outcome.is_ok();
            cx.update(move |cx| {
                if refresh && let Some(store) = store {
                    store.notify_write(cx);
                }
                frames::with_main(&owner, main, cx, |owner, window, cx| {
                    let Some(panels) = owner.library_panels() else {
                        return;
                    };
                    panels.item.update(cx, |item, cx| {
                        item.busy = false;
                        cx.notify();
                    });
                    owner.in_panel_window(panels.user_id, window, cx, |window, cx| {
                        panels.user.update(cx, |user, cx| {
                            let live = user.organization_pending(ticket);
                            user.organization_completed(ticket, outcome, window, cx);
                            if refresh && live {
                                user.refresh(cx);
                            }
                        });
                    });
                });
            });
        })
        .detach();
    }
}
