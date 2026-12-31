#[cfg(test)]
mod tests;
mod view;

use super::{
    Content, Editor, EditorState, Node, ROOT_ID, Snapshot, TabSize,
    exchange::{self, Work},
    tree,
};
use crate::csound;
use blue_host::code_repository::MAX_DEPTH;
use gpui_kit::{
    component::{
        WindowExt,
        input::InputState,
        notification::{Notification, NotificationType},
        select::{SelectEvent, SelectItem, SelectState},
    },
    *,
};

const DEFAULT_NAME: &str = "New Snippet";

type Fields = (Option<SharedString>, Option<SharedString>);

pub(super) struct Capture {
    pub(super) name: Entity<InputState>,
    groups: Entity<SelectState<Vec<Group>>>,
    original_fields: Fields,
    published: Option<Published>,
}

struct Published {
    group: String,
    snippet: Node,
}

impl Published {
    fn current(&self, snapshot: &Snapshot) -> bool {
        snapshot
            .root
            .find(&self.group)
            .is_some_and(|group| group.children().contains(&self.snippet))
    }
}

#[derive(Clone)]
struct Group {
    id: String,
    label: SharedString,
}

impl SelectItem for Group {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(
            crate::style::control_text(self.title())
                .truncate()
                .into_any_element(),
        )
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        crate::style::control_text(self.title()).truncate()
    }

    fn value(&self) -> &String {
        &self.id
    }
}

fn groups(root: &Node, depth: usize, result: &mut Vec<Group>) {
    if depth >= MAX_DEPTH || matches!(root.content, Content::Snippet(_)) {
        return;
    }
    result.push(Group {
        id: root.id.clone(),
        label: if depth == 0 {
            "Code Repository (root)".into()
        } else {
            format!("{}{}", "\u{00a0}\u{00a0}".repeat(depth), root.name).into()
        },
    });
    for child in root.children() {
        groups(child, depth + 1, result);
    }
}

impl Capture {
    pub(super) fn destination(&self, cx: &App) -> Option<String> {
        self.groups.read(cx).selected_value().cloned()
    }

    pub(super) fn changed(&self, fields: Fields, cx: &App) -> bool {
        fields != self.original_fields
            || (self.published.is_none() && self.destination(cx).is_some_and(|id| id != ROOT_ID))
    }

    fn can_write(&self, snapshot: &Snapshot, cx: &App) -> bool {
        self.published.as_ref().map_or_else(
            || self.destination(cx).is_some(),
            |published| {
                self.destination(cx).as_deref() == Some(published.group.as_str())
                    && published.current(snapshot)
            },
        )
    }
}

impl Editor {
    pub(super) fn setup_capture(
        &mut self,
        code: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = cx.new(|cx| InputState::new(window, cx).default_value(DEFAULT_NAME));
        let code = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(csound::LANGUAGE)
                .line_number(true)
                .soft_wrap(false)
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: true,
                })
                .default_value(code)
        });
        let groups = cx.new(|cx| SelectState::new(Vec::<Group>::new(), None, window, cx));
        self.subscriptions.extend([
            cx.observe(&name, |_, _, cx| cx.notify()),
            cx.observe(&code, |_, _, cx| cx.notify()),
            cx.subscribe(&groups, |_, _, _: &SelectEvent<Vec<Group>>, cx| cx.notify()),
        ]);
        let original_fields = (Some(name.read(cx).value()), Some(code.read(cx).value()));
        self.code = Some(code);
        self.capture = Some(Capture {
            name,
            groups,
            original_fields,
            published: None,
        });
    }

    pub(super) fn install_capture_snapshot(
        &mut self,
        saved: Snapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(capture) = &self.capture else {
            return;
        };
        let first_load = self.baseline.is_none();
        // XML exchange can reuse IDs for different groups. A conflicting
        // revision retires any nested destination until the user chooses again.
        let destination = capture
            .destination(cx)
            .filter(|id| id == ROOT_ID || self.recovery.is_none())
            .or_else(|| first_load.then(|| ROOT_ID.into()));
        let mut available = Vec::new();
        groups(&saved.root, 0, &mut available);
        if let Some(published) = &capture.published {
            available.retain(|group| group.id == published.group);
        }
        capture.groups.update(cx, |groups, cx| {
            groups.set_items(available, window, cx);
            if let Some(destination) = destination {
                groups.set_selected_value(&destination, window, cx);
            } else {
                groups.set_selected_index(None, window, cx);
            }
        });
        self.error = if capture
            .published
            .as_ref()
            .is_some_and(|published| !published.current(&saved))
        {
            Some(
                "The saved snippet was changed or removed. Your edits are still available here."
                    .into(),
            )
        } else {
            None
        };
        self.recovery = None;
        self.baseline = Some(saved);
        if first_load {
            capture.name.read(cx).focus_handle(cx).focus(window, cx);
        }
    }

    fn can_save_capture(&self, capture: &Capture, cx: &App) -> bool {
        !self.pending
            && self.discard_prompt.is_none()
            && !self.composing(cx)
            && self.recovery.is_none()
            && self.profile.is_some()
            && self
                .baseline
                .as_ref()
                .is_some_and(|saved| capture.can_write(saved, cx))
    }

    pub(super) fn save_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.has_active_dialog(cx) {
            return;
        }
        let Some(capture) = self
            .capture
            .as_ref()
            .filter(|capture| self.can_save_capture(capture, cx))
        else {
            return;
        };
        let fields = self.field_text(cx);
        let (Some(name), Some(code)) = (&fields.0, &fields.1) else {
            return;
        };
        let updating = capture.published.is_some();
        let name = name.trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
        if name.is_empty() {
            self.error = Some("Enter a snippet name.".into());
            cx.notify();
            return;
        }
        let (Some(profile), Some(expected)) = (self.profile.clone(), self.baseline.clone()) else {
            return;
        };
        let mut draft = expected.root.clone();
        let group = capture
            .published
            .as_ref()
            .map(|published| published.group.clone())
            .or_else(|| capture.destination(cx));
        let Some(group) = group else {
            return;
        };
        if tree::depth_of(&draft, &group).is_none_or(|depth| depth >= MAX_DEPTH) {
            return;
        }
        let id = capture
            .published
            .as_ref()
            .map(|published| published.snippet.id.clone())
            .unwrap_or_else(|| tree::next_id(&draft, expected.revision, &mut self.serial));
        let node = Node {
            id: id.clone(),
            name: name.to_owned(),
            content: Content::Snippet(code.to_string()),
        };
        if let Some(existing) = draft.find_mut(&id) {
            *existing = node.clone();
        } else if let Some(children) = draft.find_mut(&group).and_then(Node::children_mut) {
            children.push(node.clone());
        } else {
            return;
        }
        let Some(ticket) = self.begin(Work::Save, window, cx) else {
            return;
        };
        let worker = cx
            .background_executor()
            .spawn(async move { profile.save(&expected, &draft) });
        cx.spawn_in(window, async move |owner, cx| {
            let result = worker.await;
            exchange::with_job(&owner, &ticket, cx, |editor, window, cx| {
                editor.clear_job();
                match result {
                    Ok(saved) if fields == editor.field_text(cx) && !editor.composing(cx) => {
                        editor.baseline = Some(saved);
                        editor.close(window, cx);
                        let message = if updating {
                            "Snippet saved"
                        } else {
                            "Added to Code Repository"
                        };
                        window.push_notification(
                            Notification::new()
                                .with_type(NotificationType::Success)
                                .content(move |_, _, _| {
                                    use crate::style::{BlueTypography, TextRole};
                                    div()
                                        .blue_text(TextRole::Body)
                                        .child(crate::style::measured(message))
                                        .into_any_element()
                                }),
                            cx,
                        );
                    }
                    Ok(saved) => {
                        if let Some(capture) = &mut editor.capture {
                            // A late field event may be newer than the committed
                            // values. A further save updates the same snippet.
                            capture.groups.update(cx, |groups, cx| {
                                groups.set_selected_value(&group, window, cx);
                            });
                            capture.published = Some(Published {
                                group,
                                snippet: node,
                            });
                            capture.original_fields = fields;
                        }
                        editor.baseline = Some(saved);
                        editor.notice = Some("Review the newer edits before saving again.".into());
                    }
                    Err(error) => editor.report_error(error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
