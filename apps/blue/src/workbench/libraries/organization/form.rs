use super::{Libraries, Mutation, Target};
use crate::style::BlueButton;
use crate::style::DialogButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    base::Disableable,
    component::{
        Sizable, Size, WindowExt as _,
        button::Button,
        dialog::DialogId,
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder,
    *,
};

pub(super) struct Name {
    pub(super) target: Target,
    pub(super) input: Entity<InputState>,
    _events: Subscription,
}

pub(super) enum Kind {
    Create,
    Delete(Vec<String>),
}

pub(super) struct Prompt {
    serial: u64,
    dialog: DialogId,
    target: Target,
    kind: Kind,
    name: Option<Name>,
}

struct PromptBody {
    owner: WeakEntity<Libraries>,
    serial: u64,
    _updates: Subscription,
}

impl Render for PromptBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.owner
            .upgrade()
            .filter(|view| {
                view.read(cx)
                    .organization
                    .dialog
                    .as_ref()
                    .is_some_and(|prompt| prompt.serial == self.serial)
            })
            .map_or_else(div, |view| {
                view.read(cx).organization_prompt_body(&self.owner, cx)
            })
    }
}

fn validated_name(value: &str) -> Result<String, &'static str> {
    let name = value.trim();
    if name.is_empty() {
        return Err("A name is required.");
    }
    if name.encode_utf16().count() > 255 {
        return Err("Names must be 255 characters or fewer.");
    }
    if name
        .chars()
        .any(|character| matches!(character, '/' | '\\') || character.is_ascii_control())
    {
        return Err("Names cannot contain slashes or control characters.");
    }
    Ok(name.to_owned())
}

impl Name {
    fn mount(
        target: Target,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Libraries>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value.to_owned()));
        let events = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            |this, input, event, window, cx| {
                let field = input.entity_id();
                let is_rename = this.organization.rename.as_ref().is_some_and(|name| {
                    name.input.entity_id() == field && name.target.current(this, window)
                });
                let is_create = this.organization.dialog.as_ref().is_some_and(|prompt| {
                    prompt
                        .name
                        .as_ref()
                        .is_some_and(|name| name.input.entity_id() == field)
                        && prompt.target.current(this, window)
                });
                if !is_rename && !is_create {
                    return;
                }
                match event {
                    InputEvent::Change if this.organization.pending.is_none() => {
                        this.organization.issue = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } if !input.read(cx).is_composing() => {
                        if is_rename {
                            this.organization_apply_rename(window, cx);
                        } else {
                            this.organization_apply_prompt(window, cx);
                        }
                    }
                    _ => {}
                }
            },
        );
        Self {
            target,
            input,
            _events: events,
        }
    }
}

impl Libraries {
    pub(super) fn organization_rename(
        &mut self,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(name) = &self.organization.rename
            && name.target.node.id == target.node.id
            && name.target.current(self, window)
        {
            window.focus(&name.input.focus_handle(cx), cx);
            return;
        }
        let value = target.node.display_name.clone();
        let name = Name::mount(target, &value, window, cx);
        name.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.organization.rename = Some(name);
        cx.notify();
    }

    fn organization_apply_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = &self.organization.rename else {
            return;
        };
        if self.organization.pending.is_some() || !name.target.current(self, window) {
            return;
        }
        let target = name.target.clone();
        let value = match validated_name(name.input.read(cx).value().as_ref()) {
            Ok(value) => value,
            Err(error) => {
                self.organization.issue = Some(error.into());
                cx.notify();
                return;
            }
        };
        if target.node.display_name == value {
            self.organization.rename = None;
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        let command = Mutation::Rename {
            id: target.node.id.clone(),
            revision: target.node.revision,
            name: value,
        };
        self.organization_submit(target, command, cx);
    }

    pub(super) fn organization_open_prompt(
        &mut self,
        target: Target,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !target.current(self, window)
            || self.organization.dialog.is_some()
            || self.organization.pending.is_some()
        {
            return;
        }
        self.organization.ticket += 1;
        let serial = self.organization.ticket;
        let name =
            matches!(kind, Kind::Create).then(|| Name::mount(target.clone(), "", window, cx));
        let owner = cx.weak_entity();
        let navigator = cx.entity();
        let body = cx.new(|cx| PromptBody {
            owner: owner.clone(),
            serial,
            _updates: cx.observe(&navigator, |_, _, cx| cx.notify()),
        });
        // Authored names can be long. Keep them in the scrolling body.
        let title = match kind {
            Kind::Create => "Create Folder",
            Kind::Delete(_) => "Delete from Library?",
        };
        let dialog = window.open_dialog(cx, move |dialog, window, _| {
            let cancel = owner.clone();
            let closed = owner.clone();
            crate::style::dialog(dialog)
                .pb_0()
                .title(title)
                .centered()
                .w(unit(416.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.92))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, cx| {
                    cancel
                        .upgrade()
                        .is_none_or(|this| this.read(cx).organization_prompt_can_close(serial, cx))
                })
                .on_close(move |_, _, cx| {
                    let closed = closed.clone();
                    cx.defer(move |cx| {
                        _ = closed.update(cx, |this, cx| {
                            if this
                                .organization
                                .dialog
                                .as_ref()
                                .is_some_and(|prompt| prompt.serial == serial)
                            {
                                this.organization.dialog = None;
                                this.organization.issue = None;
                                cx.notify();
                            }
                        });
                    });
                })
                .child(body.clone())
        });
        self.organization.dialog = Some(Prompt {
            serial,
            dialog,
            target,
            kind,
            name,
        });
        if let Some(name) = self
            .organization
            .dialog
            .as_ref()
            .and_then(|prompt| prompt.name.as_ref())
        {
            name.input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    fn organization_prompt_can_close(&self, serial: u64, cx: &App) -> bool {
        self.organization.dialog.as_ref().is_none_or(|prompt| {
            prompt.serial != serial
                || (self.organization.pending.is_none()
                    && prompt
                        .name
                        .as_ref()
                        .is_none_or(|name| !name.input.read(cx).is_composing()))
        })
    }

    fn organization_apply_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = &self.organization.dialog else {
            return;
        };
        if self.organization.pending.is_some() {
            return;
        }
        if !prompt.target.current(self, window) {
            self.organization.issue =
                Some("The library changed. Cancel and reopen this command.".into());
            cx.notify();
            return;
        }
        let target = prompt.target.clone();
        let command = match &prompt.kind {
            Kind::Create => {
                let Some(name) = &prompt.name else { return };
                if name.input.read(cx).is_composing() {
                    return;
                }
                let value = match validated_name(name.input.read(cx).value().as_ref()) {
                    Ok(value) => value,
                    Err(error) => {
                        self.organization.issue = Some(error.into());
                        cx.notify();
                        return;
                    }
                };
                Mutation::CreateFolder {
                    kind: target.node.library_type,
                    parent: target.node.id.clone(),
                    name: value,
                }
            }
            Kind::Delete(expected_ids) => Mutation::Delete {
                id: target.node.id.clone(),
                revision: target.node.revision,
                expected_ids: expected_ids.clone(),
            },
        };
        self.organization.issue = None;
        self.organization_submit(target, command, cx);
    }

    pub(super) fn organization_close_prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(prompt) = self.organization.dialog.take() else {
            return;
        };
        let host = prompt.target.host;
        if host == window.window_handle() {
            window.close_dialog_by_id(prompt.dialog, cx);
        } else {
            cx.defer(move |cx| {
                _ = host.update(cx, |_, window, cx| {
                    window.close_dialog_by_id(prompt.dialog, cx)
                });
            });
        }
    }

    pub(super) fn organization_retire_prompt(&mut self, cx: &mut Context<Self>) {
        if let Some(prompt) = self.organization.dialog.take() {
            cx.defer(move |cx| {
                _ = prompt.target.host.update(cx, |_, window, cx| {
                    window.close_dialog_by_id(prompt.dialog, cx)
                });
            });
        }
    }

    fn organization_prompt_body(&self, owner: &WeakEntity<Libraries>, cx: &App) -> Div {
        let Some(prompt) = &self.organization.dialog else {
            return div();
        };
        let waiting = self.organization.pending.is_some();
        let (description, confirm_title) = match &prompt.kind {
            Kind::Create => (None, "Create"),
            Kind::Delete(ids) => {
                let count = ids.len();
                let affected = if count == 1 {
                    "1 library node".into()
                } else {
                    format!("{count} library nodes")
                };
                (
                    Some(format!(
                        "Delete “{}”? This removes {affected} and cannot be undone.",
                        prompt.target.node.display_name
                    )),
                    "Delete",
                )
            }
        };
        let deleting = matches!(prompt.kind, Kind::Delete(_));
        let label = prompt.name.as_ref().map(|name| name.input.clone());
        let issue = self.organization.issue.clone();
        let serial = prompt.serial;
        let cancel = owner.clone();
        let confirm = owner.clone();
        div()
            .debug_selector(|| "library-organization-dialog".into())
            .flex()
            .flex_col()
            .gap(unit(12.))
            .blue_text(TextRole::Body)
            .when_some(description, |body, text| {
                body.child(
                    div()
                        .id("library-delete-description")
                        .role(Role::Label)
                        .aria_label(text.clone())
                        .text_color(rgb(palette::MUTED))
                        .child(text),
                )
            })
            .when_some(label, |body, field| {
                body.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(unit(4.))
                        .child(div().text_color(rgb(palette::MUTED)).child("Folder name"))
                        .child(
                            Input::new(&field)
                                .with_size(Size::Small)
                                .readonly(waiting)
                                .aria_label("Folder name")
                                .blue_text(TextRole::Body),
                        ),
                )
            })
            .when_some(issue, |body, issue| {
                body.child(
                    div()
                        .debug_selector(|| "library-organization-error".into())
                        .text_color(rgb(palette::DANGER))
                        .child(issue),
                )
            })
            .child(
                crate::style::inset_dialog_footer()
                    .child(
                        div()
                            .debug_selector(|| "library-organization-cancel".into())
                            .child(
                                Button::new("library-organization-cancel")
                                    .with_size(Size::Small)
                                    .when(!waiting, |button| button.dialog_cancel(cx))
                                    .disabled(waiting)
                                    .blue_label("Cancel")
                                    .on_click(move |_, window, cx| {
                                        _ = cancel.update(cx, |this, cx| {
                                            if this.organization_prompt_can_close(serial, cx) {
                                                this.organization.issue = None;
                                                this.organization_close_prompt(window, cx);
                                                cx.notify();
                                            }
                                        });
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .debug_selector(|| "library-organization-apply".into())
                            .child(
                                Button::new("library-organization-apply")
                                    .with_size(Size::Small)
                                    .when(!waiting, |button| {
                                        if deleting {
                                            button.dialog_danger(cx)
                                        } else {
                                            button.dialog_confirm(cx)
                                        }
                                    })
                                    .disabled(waiting)
                                    .blue_label(confirm_title)
                                    .on_click(move |_, window, cx| {
                                        _ = confirm.update(cx, |this, cx| {
                                            if this
                                                .organization
                                                .dialog
                                                .as_ref()
                                                .is_some_and(|prompt| prompt.serial == serial)
                                            {
                                                this.organization_apply_prompt(window, cx);
                                            }
                                        });
                                    }),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::validated_name;

    #[test]
    fn folder_and_node_names_match_visible_validation() {
        assert_eq!(validated_name("  Studies  "), Ok("Studies".to_owned()));
        assert!(validated_name(" ").is_err());
        assert!(validated_name("A/B").is_err());
        assert!(validated_name("A\\B").is_err());
        assert!(validated_name("A\tB").is_err());
        assert!(validated_name(&"𝄞".repeat(128)).is_err());
    }
}
