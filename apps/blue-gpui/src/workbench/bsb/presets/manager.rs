//! A dialog bound to one instrument and frame. Only the project history
//! owns preset data. Paths, prompts and drag payloads belong to a revision.
mod tree;
mod view;

use super::super::{Binding, BsbSurface, CutContent, PresetClipboard as Clipboard};
use crate::{style::unit, workbench::files::alert};
use blue_data::project::{BsbEdit, BsbPresetEdit, BsbPresetNode};
use gpui_kit::{
    component::{
        WindowExt,
        dialog::{DialogEntrance, DialogId},
        input::{InputEvent, InputState},
    },
    *,
};
use std::{collections::BTreeSet, rc::Rc};
use tree::Row;

const TITLE: &str = "Presets Manager";

pub(super) fn open(surface: &mut BsbSurface, window: &mut Window, cx: &mut Context<BsbSurface>) {
    let (Some(binding), Some(interface), Some(root), Some(owner)) = (
        surface.binding.clone(),
        surface.interface.clone(),
        crate::window_content_id(window, cx),
        surface.owner.upgrade(),
    ) else {
        return;
    };
    if window.has_active_dialog(cx)
        || surface.file_pick.is_some()
        || !surface.current(&binding, window, cx)
        || surface.settle_field_press(window, cx)
    {
        return;
    }
    surface.cancel(cx);
    let source = cx.entity();
    let panel = surface.source.dock_panel();
    let manager = cx.new(|cx| {
        let subscriptions =
            super::observe_host(&owner, &source, panel, window, cx, Manager::refresh);
        let activation = cx.observe_window_activation(window, |manager, window, cx| {
            if !window.is_window_active() {
                manager.stop_drag(window, cx);
                if manager.prompt.take().is_some() {
                    manager.focus.focus(window, cx);
                }
                cx.notify();
            }
        });
        let mut manager = Manager {
            source: source.downgrade(),
            host: window.window_handle(),
            root,
            binding,
            interface,
            dialog: None,
            focus: cx.focus_handle().tab_stop(true),
            dismiss_focus: cx.focus_handle().tab_stop(true),
            confirm_focus: cx.focus_handle().tab_stop(true),
            cancel_focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            collapsed: BTreeSet::new(),
            selected: None,
            rows: Vec::new(),
            prompt: None,
            drag: None,
            _subscriptions: subscriptions,
            _activation: activation,
        };
        manager.rebuild();
        manager
    });
    let dialog_view = manager.clone();
    let id = window.open_dialog(cx, move |dialog, window, _| {
        let weak = dialog_view.downgrade();
        let accept = weak.clone();
        let closed = weak.clone();
        let rem = window.rem_size();
        let height = crate::window_frame::dialog_height(
            unit(560.)
                .to_pixels(rem)
                .min(window.viewport_size().height * 0.8),
            px(2.),
            window,
        );
        crate::style::dialog(dialog)
            .centered()
            .entrance(DialogEntrance::None)
            .w(unit(672.).to_pixels(rem))
            .h(height)
            .p_0()
            .rounded(unit(8.))
            .bg(rgb(crate::style::palette::POPOVER))
            .border_color(rgba(crate::style::palette::MENU_BORDER))
            .close_button(false)
            .on_ok(move |_, window, cx| {
                let _ = accept.update(cx, |manager, cx| manager.accept_key(window, cx));
                false
            })
            .on_cancel(move |_, window, cx| {
                weak.update(cx, |manager, cx| {
                    let dismiss = manager.escape(window, cx);
                    if dismiss {
                        manager.dialog = None;
                    }
                    dismiss
                })
                .unwrap_or(true)
            })
            .on_close(move |_, window, cx| {
                let _ = closed.update(cx, |manager, cx| {
                    manager.dialog = None;
                    manager.prompt = None;
                    manager.stop_drag(window, cx);
                });
            })
            .child(dialog_view.clone())
    });
    manager.update(cx, |manager, cx| {
        manager.dialog = Some(id);
        manager.focus.focus(window, cx);
    });
    surface.preset_manager = Some(manager.downgrade());
}

enum Prompt {
    Rename {
        path: Vec<usize>,
        input: Entity<InputState>,
        _subscription: Subscription,
    },
    Delete {
        path: Vec<usize>,
        label: String,
        cut: bool,
    },
}

#[derive(Clone, Copy)]
enum Command {
    Remove,
    Cut,
    Copy,
    Paste,
    Import,
    Export,
    AddFolder,
    Apply,
    Rename,
}

pub(in crate::workbench::bsb) struct Manager {
    source: WeakEntity<BsbSurface>,
    host: AnyWindowHandle,
    root: EntityId,
    binding: Binding,
    interface: Rc<blue_data::project::BsbInterface>,
    dialog: Option<DialogId>,
    focus: FocusHandle,
    dismiss_focus: FocusHandle,
    confirm_focus: FocusHandle,
    cancel_focus: FocusHandle,
    scroll: ScrollHandle,
    collapsed: BTreeSet<Vec<usize>>,
    selected: Option<Vec<usize>>,
    rows: Vec<Row>,
    prompt: Option<Prompt>,
    drag: Option<WeakEntity<view::DragLabel>>,
    _subscriptions: [Subscription; 4],
    _activation: Subscription,
}

impl Manager {
    pub(super) fn accepts_file_completion(&self, window: &Window, cx: &App) -> bool {
        self.dialog.is_some() && self.prompt.is_none() && self.in_host(window, cx)
    }

    fn in_host(&self, window: &Window, cx: &App) -> bool {
        window.window_handle() == self.host
            && crate::window_content_id(window, cx) == Some(self.root)
    }

    fn valid(&self, binding: &Binding, window: &Window, cx: &App) -> bool {
        self.dialog.is_some()
            && &self.binding == binding
            && self.in_host(window, cx)
            && window.is_window_active()
            && self
                .source
                .upgrade()
                .is_some_and(|source| source.read(cx).current(binding, window, cx))
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            return;
        }
        let latest = self.source.upgrade().and_then(|source| {
            let surface = source.read(cx);
            let binding = surface.binding.as_ref()?;
            (self.in_host(window, cx)
                && self.binding.target == binding.target
                && surface.current(binding, window, cx))
            .then(|| (binding.clone(), surface.interface.clone()))
        });
        let Some((binding, Some(interface))) = latest else {
            self.close(window, cx);
            return;
        };
        if self.binding == binding {
            return;
        }
        self.stop_drag(window, cx);
        if self.prompt.take().is_some() {
            self.focus.focus(window, cx);
        }
        if self.interface.preset_tree != interface.preset_tree {
            // Folder indices have no durable identity. Preserve selected
            // presets by ID and discard old folder paths after tree changes.
            self.selected = self.selected.take().and_then(|path| {
                let preset = tree::node(self.interface.preset_tree.as_ref(), &path)?
                    .preset_id
                    .as_deref()?;
                tree::preset_path(interface.preset_tree.as_ref()?, preset)
            });
            self.collapsed.clear();
        }
        self.binding = binding;
        self.interface = interface;
        self.rebuild();
        cx.notify();
    }

    fn rebuild(&mut self) {
        self.rows = tree::rows(
            self.interface.preset_tree.as_ref(),
            self.interface.selected_preset_id.as_deref(),
            &self.collapsed,
        );
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_drag(window, cx);
        self.prompt = None;
        if let Some(id) = self.dialog.take()
            && self.in_host(window, cx)
        {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn stop_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.drag
            .take()
            .is_some_and(|label| label.upgrade().is_some())
            && cx.stop_active_drag(window)
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.stop_drag(window, cx) {
            return false;
        }
        if let Some(Prompt::Rename { input, .. }) = self.prompt.as_ref()
            && input.read(cx).is_composing()
        {
            return false;
        }
        !self.cancel_prompt(window, cx)
    }

    fn cancel_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.prompt.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
            true
        } else {
            false
        }
    }

    fn edit(&self, edit: BsbEdit, window: &mut Window, cx: &mut Context<Self>) {
        if self.valid(&self.binding, window, cx) {
            let _ = self.source.update(cx, |surface, cx| {
                surface.submit(&self.binding, edit, window, cx);
            });
        }
    }

    fn export(
        &self,
        path: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let source = self.source.upgrade()?;
        match source.read(cx).export_preset_at(&self.binding, path, cx) {
            Ok(xml) => Some(xml),
            Err(error) => {
                alert(&error.to_string(), window, cx);
                None
            }
        }
    }

    fn choose(
        &mut self,
        binding: &Binding,
        path: &[usize],
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.valid(binding, window, cx) || self.prompt.is_some() {
            return;
        }
        let Some(row) = self.rows.iter().find(|row| row.path == path) else {
            return;
        };
        if self.interface.preset_tree.is_none()
            && matches!(command, Command::Rename | Command::Copy | Command::Export)
        {
            return;
        }
        let folder = row.folder;
        let label = row.name.clone();
        let preset = tree::node(self.interface.preset_tree.as_ref(), path)
            .and_then(|node| node.preset_id.clone());
        self.selection(path.to_vec(), cx);
        match command {
            Command::Remove | Command::Cut if !path.is_empty() => {
                self.cancel_focus.focus(window, cx);
                self.prompt = Some(Prompt::Delete {
                    path: path.to_vec(),
                    label,
                    cut: matches!(command, Command::Cut),
                });
            }
            Command::Copy => {
                if let Some(xml) = self.export(path, window, cx) {
                    cx.set_global(Clipboard(xml));
                }
            }
            Command::Paste if folder => {
                if let Some(Clipboard(xml)) = cx.try_global::<Clipboard>() {
                    let edit = BsbPresetEdit::Import {
                        parent: path.to_vec(),
                        xml: xml.clone(),
                        seed: super::fresh_id(),
                    };
                    self.edit(BsbEdit::Presets { edit }, window, cx);
                }
            }
            Command::Import if folder => {
                let _ = self.source.update(cx, |surface, cx| {
                    surface.import_presets(path.to_vec(), window, cx);
                });
            }
            Command::Export => {
                let _ = self.source.update(cx, |surface, cx| {
                    surface.export_preset(path.to_vec(), window, cx);
                });
            }
            Command::AddFolder if folder => {
                self.collapsed.remove(path);
                self.rebuild();
                let edit = BsbPresetEdit::AddFolder {
                    parent: path.to_vec(),
                    name: "New Folder".into(),
                };
                self.edit(BsbEdit::Presets { edit }, window, cx);
            }
            Command::Apply => {
                if let Some(preset) = preset {
                    self.edit(BsbEdit::Recall { preset }, window, cx);
                }
            }
            Command::Rename => {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(label));
                let weak = input.downgrade();
                let subscription = crate::workbench::listeners::listen(
                    cx,
                    &input,
                    window,
                    move |manager, _, event, window, cx| {
                        if matches!(event, InputEvent::PressEnter { .. })
                            && matches!(manager.prompt.as_ref(), Some(Prompt::Rename { input, .. })
                                if weak.upgrade().as_ref() == Some(input))
                        {
                            manager.confirm(window, cx);
                        }
                    },
                );
                input.update(cx, |input, cx| {
                    input.focus(window, cx);
                    input.set_selected_range(0..input.text().len(), cx);
                });
                self.prompt = Some(Prompt::Rename {
                    path: path.to_vec(),
                    input,
                    _subscription: subscription,
                });
            }
            _ => {}
        }
        cx.notify();
    }

    fn accept_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dismiss_focus.is_focused(window) {
            self.close(window, cx);
        } else if self.prompt.is_none() {
            if self.confirm_focus.is_focused(window) {
                self.close(window, cx);
            } else {
                self.activate(window, cx);
            }
        } else if self.cancel_focus.is_focused(window) {
            self.cancel_prompt(window, cx);
        } else if self.confirm_focus.is_focused(window)
            || matches!(self.prompt.as_ref(), Some(Prompt::Rename { input, .. })
                if input.read(cx).focus_handle(cx).is_focused(window))
        {
            self.confirm(window, cx);
        }
    }

    fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) || !self.valid(&self.binding, window, cx) {
            return;
        }
        let path = self.selected.clone().unwrap_or_default();
        let Some(row) = self.rows.iter().find(|row| row.path == path) else {
            return;
        };
        if row.folder {
            if row.children > 0 {
                self.toggle(&path, cx);
            }
        } else {
            self.choose(&self.binding.clone(), &path, Command::Apply, window, cx);
        }
    }

    fn clipboard_key(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus.is_focused(window) {
            let path = self.selected.clone().unwrap_or_default();
            self.choose(&self.binding.clone(), &path, command, window, cx);
        } else {
            cx.propagate();
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.valid(&self.binding, window, cx) {
            return;
        }
        if let Some(Prompt::Rename { input, .. }) = self.prompt.as_ref()
            && (input.read(cx).is_composing() || input.read(cx).value().trim().is_empty())
        {
            return;
        }
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        self.focus.focus(window, cx);
        cx.notify();
        let edit = match prompt {
            Prompt::Rename { path, input, .. } => BsbPresetEdit::Rename {
                path,
                name: input.read(cx).value().trim().into(),
            },
            Prompt::Delete { path, cut, .. } => {
                if cut {
                    let Some(xml) = self.export(&path, window, cx) else {
                        return;
                    };
                    let edit = BsbEdit::Presets {
                        edit: BsbPresetEdit::Remove { path },
                    };
                    let _ = self.source.update(cx, |surface, cx| {
                        if let Some(op) = surface.operation(&self.binding, edit, window, cx) {
                            surface.emit_edit(
                                &self.binding,
                                op,
                                Some(CutContent::Presets(xml)),
                                window,
                                cx,
                            );
                        }
                    });
                    return;
                }
                BsbPresetEdit::Remove { path }
            }
        };
        self.edit(BsbEdit::Presets { edit }, window, cx);
    }

    fn selection(&mut self, path: Vec<usize>, cx: &mut Context<Self>) {
        if let Some(index) = self.rows.iter().position(|row| row.path == path) {
            self.selected = Some(path);
            self.scroll.scroll_to_item(index);
            cx.notify();
        }
    }

    fn toggle(&mut self, path: &[usize], cx: &mut Context<Self>) {
        if !self.collapsed.remove(path) {
            self.collapsed.insert(path.to_vec());
            if self.selected.as_ref().is_some_and(|p| p.starts_with(path)) {
                self.selected = Some(path.to_vec());
            }
        }
        self.rebuild();
        cx.notify();
    }
}
