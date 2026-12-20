//! All user store writes go through a separate bounded host request. Removing a
//! navigation tab may retire a read, but must not cancel a save in progress.
#[path = "conflict.rs"]
mod conflict;
pub(super) use conflict::Conflict;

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
        let Some(draft) = &self.draft else { return };
        let Some(content) = self.content.as_ref() else {
            return;
        };
        let Some(model) = &content.model else { return };
        // Undoing to the original text after Cancel still leaves a stale revision.
        let resolving_conflict = reload && self.has_library_conflict();
        if self.busy
            || draft.host != window.window_handle()
            || draft.composing(cx)
            || (!resolving_conflict && !draft.dirty(cx))
        {
            return;
        }
        let Some(node) = model.node.clone() else {
            self.publish_definition(reload, cx);
            return;
        };
        if self.user.read(cx).exchange_pending() {
            self.notice = Some("Finish the library operation first.".into());
            cx.notify();
            return;
        }
        let Some(source) = self.user.read(cx).source() else {
            self.notice = Some("Library storage is unavailable.".into());
            cx.notify();
            return;
        };
        let submitted = draft.values(cx);
        let edits = submitted.clone();
        let resource = model.resource.clone();
        let breadcrumb = content.breadcrumb.clone();
        let origin = content.origin.clone();
        self.busy = true;
        self.notice = None;
        let request = self.invalidate();
        cx.notify();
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
                        return Err(Error::Protocol("Circular folder path".into()));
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
            let xml = resource.edited_xml(&edits).map_err(Error::Rejected)?;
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
            let mut client = source.open(Arc::default())?;
            let saved = client.update_item(&node.id, node.revision, &node.display_name, &xml)?;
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
        cx.spawn(async move |this, cx| {
            let result = task.await;
            cx.update(move |cx| {
                let Some(this) = this.upgrade() else { return };
                let Some(owner) = this.read(cx).owner.upgrade() else {
                    return;
                };
                let Some(panels) = owner.read(cx).library_panels() else {
                    return;
                };
                if panels.item != this {
                    return;
                }
                let host = owner.read(cx).panel_window(panels.item_id, cx);
                let visible = owner.read(cx).active_panel(panels.item_id, cx);
                // Use the current host even if the tab moved or was hidden.
                let _ = host.update(cx, |_, window, cx| {
                    this.update(cx, |item, cx| {
                        item.busy = false;
                        if item.content.as_ref().is_none_or(|content| content.origin != origin) {
                            cx.notify();
                            return;
                        }
                        match result {
                            Ok(saved) => {
                                let current = item
                                    .draft
                                    .as_ref()
                                    .map(|d| d.values(cx))
                                    .unwrap_or_default();
                                let index = item.draft.as_ref().map_or(0, |d| d.index);
                                if reload && (item.request != request || current != submitted) {
                                    item.notice = Some(
                                        "The editor changed during reload. Your draft is still open."
                                            .into(),
                                    );
                                    cx.notify();
                                    return;
                                }
                                let remaining = if current == submitted {
                                    Vec::new()
                                } else {
                                    current
                                };
                                item.notice = None;
                                item.mount(saved, remaining, index, window, cx);
                                item.user.update(cx, |u, cx| u.refresh_after_save(cx));
                            }
                            Err(error) => {
                                if matches!(error, Error::UnconfirmedMutation { .. }) {
                                    item.user.update(cx, |u, cx| u.refresh_after_save(cx));
                                }
                                item.reload_failed = reload;
                                item.notice = Some(error.to_string());
                                if !reload && is_stale_item_save(&error) {
                                    item.note_library_conflict(window, cx, visible);
                                }
                            }
                        }
                        cx.notify();
                    });
                });
            });
        })
        .detach();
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

    pub(in crate::workbench) fn reveal_library_draft(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panels) = self.library_panels() else {
            return;
        };
        if panels.user.read(cx).exchange_writing() {
            crate::workbench::files::alert(
                "Wait for the library operation to finish before closing.",
                window,
                cx,
            );
            return;
        }
        self.show_panel(panels.item_id, window, cx);
        self.in_panel_window(panels.item_id, window, cx, |window, cx| {
            panels.item.update(cx, |item, cx| {
                if !item.dirty(cx) {
                    item.next_draft(window, cx);
                }
                item.notice = Some(
                    if item.busy {
                        "Wait for the library operation to finish before closing."
                    } else {
                        "Save or revert the library draft before closing."
                    }
                    .into(),
                );
                cx.notify();
            });
        });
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
            item.busy = true;
            cx.notify();
        });
        let main = self.main_window;
        let job = cx.background_executor().spawn(async move {
            let mut client = source.ok_or(Error::Closed)?.open(Arc::default())?;
            request.execute(&mut client)
        });
        cx.spawn(async move |owner, cx| {
            let outcome = job.await;
            let refresh = writing
                && (outcome.is_ok() || matches!(outcome, Err(Error::UnconfirmedMutation { .. })));
            cx.update(move |cx| {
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
