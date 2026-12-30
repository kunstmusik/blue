//! The picker holds the project prompt only while choosing and decoding.
//! The review owns immutable bytes and rechecks its original frame and revision.
use super::super::{Orchestra, menu::Scope};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    style::{palette, unit},
    workbench::files::alert,
};
use blue_data::project::{ArrangementEdit, BlueX7Edit, BlueX7SysexPreview, inspect_blue_x7_sysex};
use gpui_kit::{
    component::{
        WindowExt as _,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        dialog::Confirm,
    },
    *,
};
use std::{cell::Cell, fs, io::Read, path::Path, rc::Rc};

#[cfg(test)]
mod tests;

struct Review {
    scope: Scope,
    target: String,
    epoch: Option<u64>,
    bytes: Vec<u8>,
    preview: BlueX7SysexPreview,
    done: Cell<bool>,
}

// Keep the same tab stops when a resize or app zoom changes the row layout.
#[derive(Default)]
struct BankFocus {
    slots: Vec<FocusHandle>,
    scroll: ScrollHandle,
    last: Cell<Option<(usize, Size<Pixels>, Pixels)>>,
}

impl BankFocus {
    fn reveal(&self, columns: usize, window: &Window) {
        let focus = self
            .slots
            .iter()
            .position(|slot| slot.is_focused(window))
            .map(|slot| (slot, window.viewport_size(), window.rem_size()));
        // A manual scroll must survive unrelated renders.
        if self.last.replace(focus) != focus
            && let Some((slot, ..)) = focus
        {
            self.scroll.scroll_to_item(slot / columns);
        }
    }

    fn navigate(&self, event: &KeyDownEvent, columns: usize, window: &mut Window, cx: &mut App) {
        if event.keystroke.modifiers != Modifiers::default() {
            return;
        }
        let Some(slot) = self
            .slots
            .iter()
            .position(|handle| handle.is_focused(window))
        else {
            return;
        };
        let last = self.slots.len() - 1;
        let next = match event.keystroke.key.as_str() {
            "home" => 0,
            "end" => last,
            "left" => slot.saturating_sub(1),
            "right" => (slot + 1).min(last),
            "up" => slot.checked_sub(columns).unwrap_or(slot),
            "down" if slot + columns <= last => slot + columns,
            "down" => slot,
            _ => return,
        };
        cx.stop_propagation();
        if next == slot {
            // Repeated End/Home can restore a focused row scrolled out by hand.
            self.scroll.scroll_to_item(slot / columns);
            window.refresh();
        } else {
            window.focus(&self.slots[next], cx);
        }
    }
}

fn read_voice(path: &Path) -> Result<(Vec<u8>, BlueX7SysexPreview), String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || !matches!(meta.len(), 163 | 4104) {
        return Err("Expected a 163-byte DX7 voice or a 4,104-byte 32-voice bank.".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    fs::File::open(path)
        .and_then(|file| file.take(meta.len() + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 != meta.len() {
        return Err("SysEx file changed during import.".into());
    }
    let preview = inspect_blue_x7_sysex(&bytes).map_err(|e| e.to_string())?;
    Ok((bytes, preview))
}

impl Orchestra {
    pub(super) fn blue_x7_import(
        &mut self,
        target: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = Scope::new(self, window, cx) else {
            return;
        };
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if owner.read(cx).picking
            || !scope.current(self, window, cx)
            || !self.copy_ready(&target, cx)
            || self.target(self.project.read(cx)) != Some(target.as_str())
        {
            return;
        }
        let Some(prompt) = self
            .project
            .update(cx, |project, cx| project.begin_prompt(cx))
        else {
            return;
        };
        let epoch = self.project.read(cx).prompt_epoch();
        let project = self.project.downgrade();
        owner.update(cx, |owner, cx| {
            owner.picking = true;
            cx.notify();
        });
        let owner = owner.downgrade();
        let host = window.window_handle();
        let project_folder = self.project.read(cx).directory().map(Path::to_path_buf);
        let picker = crate::file_dialog::open_paths(
            crate::file_dialog::specs::SYSEX_IMPORT
                .request()
                .project_folder(project_folder),
            window,
            cx,
        );
        let worker = cx.background_executor().clone();
        cx.spawn(async move |source, cx| {
            let chosen = picker.await.map_err(|e| e.to_string());
            let _ = owner.update(cx, |owner, cx| {
                owner.picking = false;
                cx.notify();
            });
            let result = match chosen {
                Ok(Some(paths)) if paths.len() == 1 => worker
                    .spawn(async move { read_voice(&paths[0]) })
                    .await
                    .map(Some),
                Ok(_) => Ok(None),
                Err(e) => Err(e),
            };
            if !project
                .update(cx, |project, cx| project.finish_prompt(prompt, cx))
                .unwrap_or(false)
            {
                return;
            }
            let _ = host.update(cx, |_, window, cx| {
                let Some(entity) = source.upgrade() else {
                    return;
                };
                let panel = entity.read(cx);
                if !scope.current(panel, window, cx)
                    || !panel.copy_ready(&target, cx)
                    || panel.target(panel.project.read(cx)) != Some(target.as_str())
                {
                    return;
                }
                match result {
                    Ok(Some((bytes, preview))) => Rc::new(Review {
                        scope,
                        target,
                        epoch,
                        bytes,
                        preview,
                        done: Cell::new(false),
                    })
                    .show(source, window, cx),
                    Err(e) => alert(&format!("SysEx import: {e}"), window, cx),
                    Ok(None) => {}
                }
            });
        })
        .detach();
    }
}

impl Review {
    fn accept(
        &self,
        source: &WeakEntity<Orchestra>,
        slot: Option<u8>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.done.get() {
            return;
        }
        if let Some(owner) = source.upgrade().and_then(|v| v.read(cx).owner.upgrade())
            && !owner.update(cx, |owner, cx| {
                owner.arrangement_transaction_ready(window, cx)
            })
        {
            return;
        }
        self.done.set(true);
        window.close_dialog(cx);
        let _ = source.update(cx, |panel, cx| {
            let project = panel.project.read(cx);
            if !self.scope.current(panel, window, cx)
                || project.prompt_epoch() != self.epoch
                || panel.target(project) != Some(self.target.as_str())
                || !panel.copy_ready(&self.target, cx)
            {
                return;
            }
            cx.emit(self.scope.operation(ArrangementEdit::BlueX7 {
                target: self.target.clone(),
                edit: BlueX7Edit::ImportSysex {
                    bytes: self.bytes.clone(),
                    slot,
                },
            }));
        });
    }

    fn bank(
        self: &Rc<Self>,
        names: &[String],
        focus: Rc<BankFocus>,
        source: &WeakEntity<Orchestra>,
        window: &Window,
    ) -> Div {
        let columns = if window.viewport_size().width >= unit(640.).to_pixels(window.rem_size()) {
            2
        } else {
            1
        };
        focus.reveal(columns, window);
        let rows = names.chunks(columns).enumerate().map(|(row, pair)| {
            let buttons = pair.iter().enumerate().map(|(col, name)| {
                let slot = row * columns + col;
                let review = self.clone();
                let source = source.clone();
                let confirm = review.clone();
                let origin = source.clone();
                let name = if name.trim().is_empty() {
                    "(Untitled)"
                } else {
                    name.trim()
                };
                div()
                    .id(("sysex-slot", slot))
                    .role(Role::Button)
                    .aria_label(format!("Import Bank Slot {}: {name}", slot + 1))
                    .track_focus(&focus.slots[slot])
                    // Kit routes Enter to dialog confirmation before button click.
                    .on_action(move |_: &Confirm, window, cx| {
                        cx.stop_propagation();
                        confirm.accept(&origin, Some(slot as u8), window, cx);
                    })
                    .focus_visible(|el| el.border_color(rgb(palette::FOCUS)))
                    .debug_selector(move || format!("sysex-slot-{slot}"))
                    .flex_1()
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap(unit(6.))
                    .p(unit(10.))
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgb(palette::BORDER))
                    .bg(rgb(palette::SURFACE))
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(rgb(palette::PRIMARY))
                            .bg(rgb(palette::SELECTED_TAB))
                    })
                    .child(format!("{}: {name}", slot + 1))
                    .child(
                        div()
                            .blue_text(TextRole::Subheadline)
                            .text_color(rgb(palette::MUTED))
                            .child(format!("Slot {}", slot + 1)),
                    )
                    .on_click(move |_, window, cx| {
                        review.accept(&source, Some(slot as u8), window, cx)
                    })
            });
            div().flex().flex_shrink_0().gap(unit(8.)).children(buttons)
        });
        div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .children(rows)
            .on_key_down(move |event, window, cx| focus.navigate(event, columns, window, cx))
    }

    fn show(self: Rc<Self>, source: WeakEntity<Orchestra>, window: &mut Window, cx: &mut App) {
        let focus = Rc::new(BankFocus {
            slots: match &self.preview {
                BlueX7SysexPreview::Bank { names } => names
                    .iter()
                    .map(|_| cx.focus_handle().tab_stop(true))
                    .collect(),
                BlueX7SysexPreview::Single { .. } => Vec::new(),
            },
            ..Default::default()
        });
        window.open_dialog(cx, move |dialog, window, cx| {
            let close = self.clone();
            let cancel = self.clone();
            let cancel_button = Button::new("cancel-sysex")
                .debug_selector(|| "cancel-sysex".into())
                .outline()
                .blue_label("Cancel")
                .on_click(move |_, window, cx| {
                    if !cancel.done.replace(true) {
                        window.close_dialog(cx);
                    }
                });
            let mut actions = div()
                .flex()
                .justify_end()
                .gap(unit(8.))
                .child(cancel_button);
            let (width, title, content) = match &self.preview {
                BlueX7SysexPreview::Single { name } => {
                    let review = self.clone();
                    let source = source.clone();
                    let variant = ButtonCustomVariant::new(cx)
                        .foreground(rgb(palette::ON_PRIMARY).into())
                        .hover(rgb(palette::PRIMARY_HOVER).into())
                        .active(rgb(palette::FOCUS).into());
                    let import = Button::new("confirm-sysex")
                        .debug_selector(|| "confirm-sysex".into())
                        .custom(variant)
                        .bg(rgb(palette::PRIMARY))
                        .text_color(rgb(palette::ON_PRIMARY))
                        .blue_label("Import Voice")
                        .on_click(move |_, window, cx| review.accept(&source, None, window, cx));
                    actions = actions.child(import);
                    let warning = "Importing replaces the voice parameters and Csound post code. \
                                   The instrument name and comment are preserved.";
                    let text = div()
                        .flex()
                        .flex_col()
                        .gap(unit(12.))
                        .child(format!("Detected single DX7 voice: {name}."))
                        .child(div().text_color(rgb(palette::MUTED)).child(warning));
                    (448., "Import Single DX7 Voice", text)
                }
                BlueX7SysexPreview::Bank { names } => (
                    672.,
                    "Select Voice from 32-Voice Bank",
                    self.bank(names, focus.clone(), &source, window),
                ),
            };
            // Reserve the Kit title band, instructions, actions and dialog
            // margins so the bank owns scrolling even in shorter windows.
            let chrome = unit(184.);
            let max_height = crate::window_frame::dialog_height(
                unit(384.).to_pixels(window.rem_size()).min(
                    (window.viewport_size().height - chrome.to_pixels(window.rem_size()))
                        .max(px(52.)),
                ),
                chrome,
                window,
            );
            let bank = matches!(self.preview, BlueX7SysexPreview::Bank { .. });
            let max_height = if bank {
                // A single row needs its Body line, both insets and both borders.
                let row = unit(TextRole::Body.line_height() + 2. * 10.)
                    .to_pixels(window.rem_size())
                    + px(2.);
                max_height.max(row)
            } else {
                max_height
            };
            let header = bank.then(|| {
                div()
                    .text_color(rgb(palette::MUTED))
                    .font_weight(FontWeight::NORMAL)
                    .blue_text(TextRole::Subheadline)
                    .child("Choose one voice to replace the current voice and Csound post code.")
            });
            let list = content
                .id("sysex-list")
                .debug_selector(|| "sysex-list".into())
                .max_h(max_height)
                .overflow_y_scroll()
                .track_scroll(&focus.scroll);
            let body = div()
                .flex()
                .flex_col()
                .gap(unit(14.))
                .blue_text(TextRole::Body)
                .children(header)
                .child(list)
                .child(actions);
            let width = unit(width)
                .to_pixels(window.rem_size())
                .min(window.viewport_size().width * 0.92);
            crate::style::dialog(dialog)
                .centered()
                .w(width)
                .title(title)
                .close_button(crate::style::dialog_close_fits(title, width, window, cx))
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, _| close.done.set(true))
                .child(body)
        });
    }
}
