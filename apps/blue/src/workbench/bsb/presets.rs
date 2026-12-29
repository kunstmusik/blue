//! The preset bar and manager share the current project history. Only a
//! revision-bound dialog owns an uncommitted name.
pub(super) mod files;
pub(super) mod manager;

use super::{Binding, BsbSurface, PanelKey, Workbench};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    style::{palette, unit},
    workbench::listeners::listen,
};
use blue_data::project::{BsbEdit, BsbPresetEdit};
use gpui_kit::{
    component::{
        Disableable, WindowExt,
        button::{Button, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
        input::{Input, InputEvent, InputState},
    },
    *,
};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

fn fresh_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("blue-preset-{time:x}-{serial:x}")
}

/// A dock transfer, another active tab or an assignment change can
/// invalidate a dialog even when no instrument values changed.
fn observe_host<V: 'static>(
    owner: &Entity<Workbench>,
    surface: &Entity<BsbSurface>,
    panel: PanelKey,
    window: &mut Window,
    cx: &mut Context<V>,
    changed: fn(&mut V, &mut Window, &mut Context<V>),
) -> [Subscription; 4] {
    let rails = owner.read(cx).rails.clone();
    let area = owner
        .read(cx)
        .pane_for(panel, cx)
        .and_then(|pane| {
            rails
                .read(cx)
                .host(pane.entity_id().into())
                .map(|(_, area)| area)
        })
        .unwrap_or_else(|| owner.read(cx).area.clone());
    [
        cx.observe_in(surface, window, move |v, _, w, cx| changed(v, w, cx)),
        cx.observe_in(owner, window, move |v, _, w, cx| changed(v, w, cx)),
        cx.observe_in(&area, window, move |v, _, w, cx| changed(v, w, cx)),
        cx.observe_in(&rails, window, move |v, _, w, cx| changed(v, w, cx)),
    ]
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    AddPreset,
    AddFolder,
    Synchronize,
    Manage,
}

impl BsbSurface {
    pub(super) fn preset_command(
        &mut self,
        action: Action,
        binding: &Binding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || self.file_pick.is_some() {
            return;
        }
        match action {
            Action::Manage => manager::open(self, window, cx),
            Action::Synchronize => self.submit(
                binding,
                BsbEdit::Presets {
                    edit: BsbPresetEdit::Synchronize {},
                },
                window,
                cx,
            ),
            Action::AddPreset | Action::AddFolder => {
                let (Some(root), Some(owner)) =
                    (crate::window_content_id(window, cx), self.owner.upgrade())
                else {
                    return;
                };
                self.cancel(cx);
                let source = cx.entity();
                let panel = self.source.dock_panel();
                let folder = matches!(action, Action::AddFolder);
                let form = cx.new(|cx| {
                    let input = cx.new(|cx| InputState::new(window, cx));
                    let listen = listen(
                        cx,
                        &input,
                        window,
                        |prompt: &mut NamePrompt, _, event, window, cx| match event {
                            InputEvent::PressEnter { .. } => prompt.finish(true, window, cx),
                            InputEvent::Change => cx.notify(),
                            _ => {}
                        },
                    );
                    let host_observers =
                        observe_host(&owner, &source, panel, window, cx, NamePrompt::changed);
                    NamePrompt {
                        source: source.downgrade(),
                        _host_observers: host_observers,
                        binding: binding.clone(),
                        root,
                        host: window.window_handle(),
                        folder,
                        input,
                        dialog: None,
                        _listen: listen,
                    }
                });
                let view = form.clone();
                let id = window.open_dialog(cx, move |dialog, window, _| {
                    let submit = view.downgrade();
                    let cancel = submit.clone();
                    crate::style::dialog(dialog)
                        .title(if folder { "Add Folder" } else { "Add Preset" })
                        .centered()
                        .entrance(DialogEntrance::None)
                        .w(unit(420.).to_pixels(window.rem_size()))
                        .close_button(false)
                        .p(unit(20.))
                        .rounded(unit(8.))
                        .bg(rgb(palette::SURFACE))
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .text_color(rgb(palette::BRIGHT))
                        .on_ok(move |_, window, cx| {
                            let _ = submit.update(cx, |form, cx| form.finish(true, window, cx));
                            false
                        })
                        .on_cancel(move |_, window, cx| {
                            let _ = cancel.update(cx, |form, cx| form.finish(false, window, cx));
                            false
                        })
                        .child(view.clone())
                });
                form.update(cx, |form, cx| {
                    form.dialog = Some(id);
                    form.input.update(cx, |input, cx| input.focus(window, cx));
                });
            }
        }
    }
}

struct NamePrompt {
    source: WeakEntity<BsbSurface>,
    binding: Binding,
    root: EntityId,
    host: AnyWindowHandle,
    folder: bool,
    input: Entity<InputState>,
    dialog: Option<DialogId>,
    _listen: Subscription,
    _host_observers: [Subscription; 4],
}

impl NamePrompt {
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self
            .source
            .upgrade()
            .is_some_and(|surface| surface.read(cx).current(&self.binding, window, cx))
            && let Some(id) = self.dialog.take()
            && self.host == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
        {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn finish(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.host != window.window_handle()
            || crate::window_content_id(window, cx) != Some(self.root)
        {
            return;
        }
        let input = self.input.read(cx);
        let name = input.value().trim().to_owned();
        if input.is_composing() || (accept && name.is_empty()) {
            return;
        }
        let Some(id) = self.dialog.take() else {
            return;
        };
        window.close_dialog_by_id(id, cx);
        if accept && window.is_window_active() {
            let edit = if self.folder {
                BsbPresetEdit::AddFolder {
                    parent: vec![],
                    name,
                }
            } else {
                BsbPresetEdit::AddPreset {
                    parent: vec![],
                    name,
                    id: fresh_id(),
                }
            };
            let _ = self.source.update(cx, |surface, cx| {
                surface.submit(&self.binding, BsbEdit::Presets { edit }, window, cx);
            });
        }
    }
}

impl Render for NamePrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = if self.folder {
            "Folder Name"
        } else {
            "Preset Name"
        };
        let disabled = self.input.read(cx).value().trim().is_empty();
        div()
            .flex()
            .flex_col()
            .gap(unit(6.))
            .blue_text(TextRole::Body)
            .child(div().text_color(rgb(palette::MUTED)).child(label))
            .child(
                div().debug_selector(|| "bsb-preset-name".into()).child(
                    Input::new(&self.input)
                        .aria_label(label)
                        .blue_text(TextRole::Body),
                ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(8.))
                    .mt(unit(10.))
                    .child(
                        Button::new("bsb-preset-cancel")
                            .debug_selector(|| "bsb-preset-cancel".into())
                            .blue_label("Cancel")
                            .on_click(cx.listener(|prompt, _, window, cx| {
                                prompt.finish(false, window, cx)
                            })),
                    )
                    .child(
                        Button::new("bsb-preset-ok")
                            .debug_selector(|| "bsb-preset-ok".into())
                            .primary()
                            .blue_label("Add")
                            .disabled(disabled)
                            .on_click(
                                cx.listener(|prompt, _, window, cx| {
                                    prompt.finish(true, window, cx)
                                }),
                            ),
                    ),
            )
    }
}
