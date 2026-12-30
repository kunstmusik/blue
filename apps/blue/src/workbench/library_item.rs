//! A single center tab follows the active user or project library selection.
//! Project definitions resolve against their document. User XML is loaded
//! on a worker and may only replace the tab while its pick is current.
mod definitions;
mod draft;
#[cfg(test)]
mod editing_tests;
mod editor_view;
mod publish;
mod roll_ui;
mod score_test;
mod shutdown;
#[cfg(test)]
mod tests;
mod view;

use super::{
    Pane, PaneActivity, PaneFocus, PanelKey, ProjectEditor, Workbench,
    libraries::{Libraries, Preview, StoreReset},
    pane,
    project_sounds::{Pick, ProjectSounds},
};
use blue_data::project::{
    ResourceKind, ResourceOrigin, ResourcePreview, ResourceSource, read_resource_xml,
};
use blue_host::libraries::{LibraryType, SupportStatus};
use gpui_kit::{
    component::{dock::PanelId, input::EditorState},
    *,
};

pub(super) struct LibraryPanels {
    pub(super) user: Entity<Libraries>,
    project: Entity<ProjectSounds>,
    item: Entity<Item>,
    item_id: PanelId,
    user_id: PanelId,
}

#[derive(Clone, PartialEq, Eq)]
enum Origin {
    User {
        id: String,
        revision: u64,
    },
    Project {
        document: String,
        id: String,
        revision: u32,
    },
}

struct Content {
    model: Option<draft::Model>,
    origin: Origin,
    breadcrumb: String,
    preview: ResourcePreview,
    xml: String,
    warning: Option<String>,
}

impl Content {
    fn same_definition(&self, next: &Self) -> bool {
        matches!(self.origin, Origin::Project { .. })
            && self.origin.same_target(&next.origin)
            && next.xml == self.xml
            && next.preview == self.preview
            && match (&self.model, &next.model) {
                (Some(a), Some(b)) => a.resource.same_edit_clock(&b.resource),
                (None, None) => true,
                _ => false,
            }
    }
}

pub(super) struct Item {
    project: Entity<ProjectEditor>,
    user: Entity<Libraries>,
    owner: WeakEntity<Workbench>,
    draft: Option<draft::Draft>,
    roll_ui: Option<roll_ui::RollUi>,
    roll_host: Option<(Entity<super::piano_roll::PianoRollEditor>, PanelId)>,
    parked: Vec<draft::Parked>,
    notice: Option<String>,
    busy: bool,
    #[cfg(test)]
    save_gate: Option<super::libraries::ReplyGate>,
    reload_failed: bool,
    conflict: Option<publish::Conflict>,
    focus: FocusHandle,
    score_test: score_test::Preview,
    request: u64,
    content: Option<Content>,
    tabs: Vec<(&'static str, Entity<EditorState>)>,
    index: usize,
}

impl Item {
    pub(super) fn blocks_exchange(&self, cx: &App) -> bool {
        self.busy
            || self.dirty(cx)
            || !self.parked.is_empty()
            || self.draft.as_ref().is_some_and(|d| d.composing(cx))
    }
    fn new(
        project: Entity<ProjectEditor>,
        user: Entity<Libraries>,
        owner: WeakEntity<Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            project,
            user,
            owner,
            draft: None,
            roll_ui: None,
            roll_host: None,
            parked: Vec::new(),
            notice: None,
            busy: false,
            #[cfg(test)]
            save_gate: None,
            reload_failed: false,
            conflict: None,
            focus: cx.focus_handle(),
            score_test: Default::default(),
            request: 0,
            content: None,
            tabs: Vec::new(),
            index: 0,
        }
    }

    fn invalidate(&mut self) -> u64 {
        self.score_test.cancel();
        self.request += 1;
        self.request
    }

    fn display(&mut self, content: Content, window: &mut Window, cx: &mut Context<Self>) {
        self.retire_library_conflict(cx);
        self.invalidate();
        self.reload_failed = false;
        self.tabs.clear();
        self.index = 0;
        let mut add = |label, text: &str, language: Option<&'static str>| {
            let editor = cx.new(|cx| {
                let editor = EditorState::new(window, cx)
                    .line_number(true)
                    .soft_wrap(false)
                    .default_value(text.to_owned());
                if let Some(language) = language {
                    editor.language(language)
                } else {
                    editor
                }
            });
            self.tabs.push((label, editor));
        };
        if self.draft.is_none()
            && let Some(code) = &content.preview.code
        {
            let syntax = content
                .preview
                .fields
                .iter()
                .find(|(name, _)| name == "Syntax")
                .map(|(_, value)| value.as_str());
            add(
                "Code",
                code,
                crate::script_highlighting::library(&content.preview.object_type, syntax),
            );
        }
        if self.draft.is_none()
            && let Some(comments) = &content.preview.comments
        {
            add("Comments", comments, None);
        }
        add("XML", &content.xml, None);
        self.content = Some(content);
        self.sync_roll_ui(window, cx);
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.retire_library_conflict(cx);
        self.invalidate();
        self.cancel_roll_ui(cx);
        self.draft = None;
        self.content = None;
        self.tabs.clear();
        self.index = 0;
        cx.notify();
    }

    fn follow_definition(
        &mut self,
        source: &Entity<ProjectEditor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Content {
            origin:
                Origin::Project {
                    document,
                    id,
                    revision,
                },
            ..
        }) = self.content.as_ref()
        else {
            return;
        };
        let project = source.read(cx);
        let pending = self.dirty(cx) || self.draft.as_ref().is_some_and(|d| d.composing(cx));
        let Some(history) = project.history().filter(|_| {
            project
                .transport()
                .is_some_and(|t| t.patch.document == *document)
        }) else {
            if pending {
                self.definition_conflict(cx)
            } else {
                self.clear(cx);
            }
            return;
        };
        let doc = history.document();
        if doc.revision() == *revision {
            return;
        }
        let pick = Pick {
            document: document.clone(),
            id: id.clone(),
            revision: doc.revision(),
        };
        match project_content(project, &pick) {
            Some(next)
                if self
                    .content
                    .as_ref()
                    .is_some_and(|old| old.same_definition(&next)) =>
            {
                self.content = Some(next);
                if self
                    .draft
                    .as_ref()
                    .is_some_and(|draft| draft.roll.is_some())
                {
                    self.invalidate();
                    self.sync_roll_ui(window, cx);
                    cx.notify();
                }
            }
            _ if pending => self.definition_conflict(cx),
            Some(next) => self.mount(next, Vec::new(), 0, window, cx),
            None => self.clear(cx),
        }
    }
}

fn project_content(project: &ProjectEditor, pick: &Pick) -> Option<Content> {
    let doc = project.history()?.document();
    if project.transport()?.patch.document != pick.document || doc.revision() != pick.revision {
        return None;
    }
    let preview = doc.project_sound_object_preview(&pick.id)?;
    let xml = doc.project_sound_object_xml(&pick.id)?;
    Some(Content {
        model: definitions::model(doc.project_sound_object_resource(&pick.id)?),
        origin: Origin::Project {
            document: pick.document.clone(),
            id: pick.id.clone(),
            revision: pick.revision,
        },
        breadcrumb: format!("Project Library / SoundObjects / {}", preview.name),
        preview,
        xml,
        warning: None,
    })
}

fn resource_kind(kind: LibraryType) -> ResourceKind {
    match kind {
        LibraryType::Instrument => ResourceKind::Instrument,
        LibraryType::Effect => ResourceKind::Effect,
        LibraryType::Udo => ResourceKind::Udo,
        LibraryType::SoundObject => ResourceKind::SoundObject,
    }
}

fn user_content(event: &Preview) -> impl std::future::Future<Output = Content> + Send + 'static {
    let Preview {
        node,
        payload,
        breadcrumb,
    } = event;
    let title = node.display_name.clone();
    let origin = Origin::User {
        id: node.id.clone(),
        revision: node.revision,
    };
    let kind = resource_kind(node.library_type);
    let node = node.clone();
    let xml = payload.payload_xml.clone();
    let object_type = payload.object_type.clone();
    let supported = payload.support_status == SupportStatus::Supported;
    let message = payload.support_message.clone();
    let breadcrumb = format!("User Library / {}", breadcrumb.join(" / "));
    async move {
        let mut diagnostics: Vec<String> = message.into_iter().collect();
        let resource = if supported {
            let load = read_resource_xml(
                &xml,
                &ResourceSource {
                    kind,
                    origin: ResourceOrigin::Library,
                    label: title.clone(),
                    id_prefix: "library".into(),
                },
            );
            diagnostics.extend(load.report.diagnostics.into_iter().map(|d| {
                let issue = d.issue;
                format!(
                    "{} at {} — {} {}",
                    issue.code, issue.path, issue.message, issue.recovery
                )
            }));
            load.value
        } else {
            None
        };
        if resource.is_none() && diagnostics.is_empty() {
            diagnostics.push("This item can only be inspected as XML.".into());
        }
        let warning = (!diagnostics.is_empty()).then(|| diagnostics.join("\n"));
        let model = resource
            .as_ref()
            .filter(|r| !r.editor_fields().is_empty())
            .map(|r| draft::Model {
                node: Some(node),
                resource: std::sync::Arc::new(r.clone()),
            });
        let preview = resource.map(|r| r.preview()).unwrap_or(ResourcePreview {
            name: title,
            object_type,
            code: None,
            comments: None,
            fields: Vec::new(),
        });
        Content {
            model,
            origin,
            breadcrumb,
            preview,
            xml,
            warning,
        }
    }
}

impl LibraryPanels {
    pub(super) fn install(
        project: &Entity<ProjectEditor>,
        score_roll: &Entity<super::piano_roll::PianoRollEditor>,
        center: &mut Vec<Entity<Pane>>,
        right: &mut Vec<Entity<Pane>>,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Self {
        let user = cx.new(|cx| Libraries::new(window, cx));
        let sounds = cx.new(|cx| ProjectSounds::new(project.clone(), cx));
        let owner = cx.weak_entity();
        let item = cx.new(|cx| Item::new(project.clone(), user.clone(), owner, cx));
        user.update(cx, |panel, _| panel.item = Some(item.downgrade()));
        sounds.update(cx, |panel, _| panel.item = Some(item.downgrade()));
        let user_tab = pane(
            PanelKey::Libraries,
            user.clone(),
            PaneFocus::TrackContainer,
            cx,
        );
        let project_tab = pane(
            PanelKey::ProjectSounds,
            sounds.clone(),
            PaneFocus::TrackContainer,
            cx,
        );
        let item_tab = pane(
            PanelKey::LibraryItem,
            item.clone(),
            PaneFocus::TrackContainer,
            cx,
        );
        let user_id = user_tab.entity_id().into();
        let project_id = project_tab.entity_id().into();
        let item_id = item_tab.entity_id().into();
        item.update(cx, |item, _| {
            item.roll_host = Some((score_roll.clone(), item_id))
        });
        subscriptions.push(Workbench::subscribe_panel(
            &item_tab,
            item_id,
            cx,
            move |owner, _, activity: &PaneActivity, _, cx| {
                if !activity.0
                    && let Some(panels) = owner.library_panels()
                {
                    panels
                        .item
                        .update(cx, |item, cx| item.cancel_library_test(cx));
                }
            },
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &user_tab,
            user_id,
            cx,
            move |w, _, activity: &PaneActivity, window, cx| {
                let Some(panels) = w.library_panels() else {
                    return;
                };
                if activity.0 == w.active_panel(user_id, cx) {
                    panels.user.update(cx, |view, cx| {
                        if activity.0 {
                            view.activate(window, cx)
                        } else {
                            view.cancel_exchange(cx);
                            view.invalidate_preview(cx);
                        }
                    });
                }
            },
        ));
        subscriptions.push(Workbench::subscribe_main(
            cx,
            &user,
            window,
            Workbench::preview_user,
        ));
        subscriptions.push(Workbench::subscribe_main(
            cx,
            &user,
            window,
            |owner, _, _: &StoreReset, _, cx| {
                if let Some(panels) = owner.library_panels() {
                    panels.item.update(cx, |item, cx| {
                        if matches!(
                            item.content.as_ref().map(|v| &v.origin),
                            Some(Origin::User { .. })
                        ) {
                            item.cancel_library_test(cx);
                            if !item.busy
                                && !item.dirty(cx)
                                && !item.draft.as_ref().is_some_and(|d| d.composing(cx))
                            {
                                item.clear(cx);
                            } else {
                                item.notice =
                                    Some("Libraries refreshed. Your draft is retained.".into());
                                cx.notify();
                            }
                        }
                    });
                }
            },
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &user,
            user_id,
            cx,
            Workbench::organize_library,
        ));
        subscriptions.push(Workbench::subscribe_main(
            cx,
            &item,
            window,
            Workbench::save_definition,
        ));
        subscriptions.push(Workbench::subscribe_main(
            cx,
            &sounds,
            window,
            move |owner, _, change: &super::project_sounds::Change, window, cx| {
                if owner.active_panel(project_id, cx) {
                    owner.change_definition(change, window, cx);
                }
            },
        ));
        subscriptions.push(Workbench::subscribe_panel(
            &user,
            user_id,
            cx,
            move |owner, view, event: &super::libraries::exchange::Requested, window, cx| {
                if !owner.active_panel(user_id, cx) {
                    return;
                }
                if owner.library_pending(cx) || owner.library_composing(cx) {
                    super::files::alert(
                        "Finish, save or revert the library draft first.",
                        window,
                        cx,
                    );
                    return;
                }
                view.update(cx, |panel, cx| panel.begin_exchange(event.0, window, cx));
            },
        ));
        let source = project.clone();
        subscriptions.push(Workbench::subscribe_main(
            cx,
            &sounds,
            window,
            move |owner, sounds, pick: &Pick, window, cx| {
                if owner.active_panel(project_id, cx)
                    && let Some(content) = project_content(source.read(cx), pick)
                {
                    let Some(panels) = owner.library_panels() else {
                        return;
                    };
                    panels
                        .user
                        .update(cx, |view, cx| view.invalidate_preview(cx));
                    let switched = owner.present_item(content, window, cx);
                    let item = panels.item.read(cx);
                    // A rejected keyboard pick can already have moved the tree
                    // cursor. Restore the actual owner, even for duplicate names.
                    if let Some(Origin::Project { document, id, .. }) =
                        item.content.as_ref().map(|c| &c.origin)
                        && *document == pick.document
                    {
                        let id = id.clone();
                        let focus_tree = switched && item.roll_editor().is_none();
                        sounds.update(cx, |tree, cx| tree.select_definition(&id, cx));
                        if focus_tree {
                            owner.in_panel_window(project_id, window, cx, |window, cx| {
                                window.focus(&sounds.focus_handle(cx), cx);
                            });
                        }
                    }
                }
            },
        ));
        subscriptions.push(Workbench::observe_main(
            cx,
            project,
            window,
            |owner, source, window, cx| {
                if let Some(panels) = owner.library_panels() {
                    owner.in_panel_window(panels.item_id, window, cx, |window, cx| {
                        panels
                            .item
                            .update(cx, |item, cx| item.follow_definition(&source, window, cx));
                    });
                }
            },
        ));
        right.extend([user_tab, project_tab]);
        center.push(item_tab);
        Self {
            user,
            project: sounds,
            item,
            item_id,
            user_id,
        }
    }

    fn restore_user_selection(&self, cx: &mut App) {
        self.user.update(cx, |user, cx| {
            let id = self
                .item
                .read(cx)
                .content
                .as_ref()
                .and_then(Content::user_id)
                .map(str::to_owned);
            user.restore_preview_selection(id.as_deref(), cx);
        });
    }

    pub(super) fn focus(&self, key: PanelKey, window: &mut Window, cx: &mut App) -> FocusHandle {
        match key {
            PanelKey::Libraries => {
                self.user.update(cx, |view, cx| view.activate(window, cx));
                self.user.focus_handle(cx)
            }
            PanelKey::ProjectSounds => self.project.focus_handle(cx),
            _ => self.item.update(cx, |item, cx| {
                // A frame reveal can precede its first render.
                item.remount(window, cx);
                item.surface_focus(window, cx)
                    .unwrap_or_else(|| item.focus.clone())
            }),
        }
    }
}

impl Workbench {
    pub(super) fn library_panels(&self) -> Option<&LibraryPanels> {
        self.project_panels.as_ref()?.libraries.as_ref()
    }

    pub(super) fn share_source(
        &self,
        cx: &App,
    ) -> Option<(super::libraries::worker::Source, Entity<Libraries>)> {
        let user = &self.library_panels()?.user;
        Some((user.read(cx).source()?, user.clone()))
    }

    pub(super) fn sync_library_transfers(&self, cx: &mut App) {
        if let Some(panels) = self.library_panels() {
            let host = self
                .performance_panel_visible(panels.user_id, cx)
                .then(|| self.panel_window(panels.user_id, cx));
            panels
                .user
                .update(cx, |user, cx| user.transfer_presentation_changed(host, cx));
        }
    }

    pub(super) fn retire_closed_libraries(&self, cx: &mut App) {
        let Some(panels) = self.library_panels() else {
            return;
        };
        let id = panels.user_id;
        if !self.frames.pending()
            && self.frames.host(id).is_none()
            && super::locations::locate(self.area.read(cx), id).is_none()
            && !self.rail_origins(cx).iter().any(|(key, _)| *key == id)
        {
            panels.user.update(cx, |view, cx| view.retire(cx));
        }
    }

    fn present_item(&self, content: Content, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.reveal_item(content, true, window, cx)
    }

    fn reveal_item(
        &self,
        content: Content,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(panels) = self.library_panels() else {
            return false;
        };
        self.show_panel(panels.item_id, window, cx);
        self.in_panel_window(panels.item_id, window, cx, |window, cx| {
            panels.item.update(cx, |item, cx| {
                if !item.switch(content, window, cx) {
                    return false;
                }
                // Async tree previews must not take focus from the tree,
                // search box or another editor while a read is pending.
                if focus && let Some(handle) = item.surface_focus(window, cx) {
                    window.focus(&handle, cx);
                }
                true
            })
        })
        .unwrap_or(false)
    }

    fn preview_user(
        &mut self,
        view: &Entity<Libraries>,
        event: &Preview,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panels) = self.library_panels() else {
            return;
        };
        if &panels.user != view
            || !self.active_panel(panels.user_id, cx)
            || !view
                .read(cx)
                .preview_current(&event.node.id, event.node.revision)
            || event.payload.node_id != event.node.id
        {
            return;
        }
        let Some(receipt) = view
            .read(cx)
            .preview_receipt(&event.node.id, event.node.revision)
        else {
            return;
        };
        // The receipt orders reads. A cancelled read must not retire any
        // mounted editor's callbacks before the item actually changes.
        if panels.item.read(cx).busy {
            panels.restore_user_selection(cx);
            return;
        }
        let request = panels.item.read(cx).request;
        let next = cx.background_executor().spawn(user_content(event));
        let main = self.main_window;
        cx.spawn(async move |owner, cx| {
            let content = next.await;
            cx.update(move |cx| {
                super::frames::with_main(&owner, main, cx, |owner, window, cx| {
                    let Some(panels) = owner.library_panels() else {
                        return;
                    };
                    if owner.active_panel(panels.user_id, cx)
                        && let Origin::User { id, revision } = &content.origin
                        && panels.user.read(cx).preview_receipt(id, *revision) == Some(receipt)
                    {
                        if request == panels.item.read(cx).request
                            && owner.reveal_item(content, false, window, cx)
                        {
                            panels
                                .user
                                .update(cx, |user, _| user.accept_preview(receipt));
                        } else {
                            panels.restore_user_selection(cx);
                        }
                    }
                });
            });
        })
        .detach();
    }
}
