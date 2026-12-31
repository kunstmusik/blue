//! Effect windows belong to one Workbench, outside its restorable dock layout.
//! A window owns a performance surface, never a second document or Player.
pub(super) mod definition;
mod frame;
#[cfg(test)]
mod tests;
pub(super) use frame::EffectFrame;

use super::{
    EditOwner, Playback, Workbench, bsb::BsbSurface, files, frames, orchestra::FinishField,
};
use blue_data::project::{MixerEntryKind, ProjectOperation};
use gpui_kit::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Interfaces {
    pub(super) session_id: u64,
    pending: BTreeMap<String, u64>,
    next: u64,
    open: BTreeMap<String, Instance>,
}

struct Instance {
    handle: AnyWindowHandle,
    content: EntityId,
    surface: Entity<BsbSurface>,
    _listeners: Vec<Subscription>,
}

impl Interfaces {
    pub(super) fn set_session_id(&mut self, id: u64) {
        self.session_id = id;
    }

    pub(super) fn control_windows(&self) -> impl Iterator<Item = AnyWindowHandle> + '_ {
        self.open.values().map(|slot| slot.handle)
    }

    pub(super) fn contains(&self, handle: AnyWindowHandle, root: EntityId) -> bool {
        self.open
            .values()
            .any(|slot| slot.handle == handle && slot.content == root)
    }

    pub(super) fn reset_splits(&self, cx: &mut App) {
        for slot in self.open.values() {
            slot.surface
                .update(cx, |surface, cx| surface.reset_sheet_width(cx));
        }
    }

    pub(super) fn reset(&mut self, cx: &mut App) {
        self.pending.clear();
        if self.session_id != 0 {
            crate::window_layout::clear_session_editor_bounds(self.session_id, cx);
        }
        for (_, slot) in std::mem::take(&mut self.open) {
            slot.surface.update(cx, |surface, cx| surface.cancel(cx));
            frames::remove_frame(slot.handle, slot.content, cx);
        }
    }

    fn retire(&mut self, target: &str, cx: &mut App) {
        if let Some(slot) = self.open.remove(target) {
            slot.surface.update(cx, |surface, cx| surface.cancel(cx));
            let (handle, id) = (slot.handle, slot.content);
            cx.defer(move |cx| frames::remove_frame(handle, id, cx));
        }
    }
}

impl Workbench {
    #[cfg(test)]
    pub(super) fn effect_handle(&self, target: &str) -> Option<AnyWindowHandle> {
        Some(self.effects.open.get(target)?.handle)
    }

    pub(super) fn owns_effect(&self, target: &str, window: &Window, cx: &App) -> bool {
        self.effects.open.get(target).is_some_and(|slot| {
            slot.handle == window.window_handle()
                && crate::window_content_id(window, cx) == Some(slot.content)
        })
    }

    pub(super) fn effect_dirty(&self, cx: &App) -> bool {
        self.other_effect_dirty(None, cx)
    }

    pub(super) fn other_effect_dirty(&self, except: Option<&str>, cx: &App) -> bool {
        self.effects.open.iter().any(|(key, slot)| {
            Some(key.as_str()) != except && slot.surface.read(cx).pending_field(cx)
        })
    }

    pub(super) fn effect_editing(&self, cx: &App) -> bool {
        self.effects
            .open
            .values()
            .any(|slot| slot.surface.read(cx).field_id().is_some())
    }

    // The same guard runs on the main frame's Save/Undo and inside a click in
    // the child. Never reenter the window handling the original pointer event.
    pub(super) fn settle_effect(
        &mut self,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(slot) = self.effects.open.get(target) else {
            return false;
        };
        let surface = slot.surface.clone();
        let Some(id) = surface.read(cx).field_id() else {
            return true;
        };
        let owner = EditOwner::Effect(target);
        if surface.read(cx).pending_field(cx)
            && (!self.project_accepts_editor_edits(window, cx)
                || !self.allow_publication(owner, window, cx))
        {
            return false;
        }
        let handle = slot.handle;
        let prepare = |win: &mut Window, cx: &mut App| {
            self.owns_effect(target, win, cx)
                .then(|| surface.update(cx, |s, cx| s.prepare_field(win, cx)))
        };
        let attempt = if window.window_handle() == handle {
            prepare(window, cx)
        } else {
            handle
                .update(cx, |_, win, cx| prepare(win, cx))
                .ok()
                .flatten()
        };
        match attempt {
            Some(Ok(Some(op))) => {
                if !self.run_prepared_project_command(op.into(), owner, window, cx) {
                    return false;
                }
            }
            Some(Ok(None)) => {}
            Some(Err(message)) => {
                files::alert(message, window, cx);
                return false;
            }
            None => return false,
        }
        if surface.read(cx).field_id() == Some(id) {
            surface.update(cx, |s, cx| s.cancel_field(cx));
        }
        true
    }

    pub(super) fn settle_effects(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let editing = self
            .effects
            .open
            .iter()
            .filter(|(_, slot)| slot.surface.read(cx).field_id().is_some())
            .map(|(target, _)| target.clone())
            .collect::<Vec<_>>();
        editing
            .iter()
            .all(|target| self.settle_effect(target, window, cx))
    }

    pub(super) fn close_effect(
        &mut self,
        handle: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self
            .effects
            .open
            .iter()
            .find(|(_, slot)| slot.handle == handle)
            .map(|(k, _)| k.clone())
        else {
            return;
        };
        if self.settle_effect(&key, window, cx) {
            self.effects.retire(&key, cx);
            self.update_edited(window, cx);
        }
    }

    pub(super) fn sync_effects(&mut self, cx: &mut App) {
        let has_saved = crate::window_layout::has_session_editor_bounds(
            self.effects.session_id,
            crate::window_layout::SessionEditorKind::EffectInterface,
            cx,
        );
        if self.effects.open.is_empty() && self.effects.pending.is_empty() && !has_saved {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let Some(history) = project.read(cx).history() else {
            self.effects.reset(cx);
            return;
        };
        let snapshot = history.document().mixer_snapshot();
        let present = snapshot
            .channels
            .iter()
            .flat_map(|ch| ch.pre.iter().chain(&ch.post))
            .filter(|e| e.kind == MixerEntryKind::Effect)
            .map(|e| (&e.id, &e.name))
            .collect::<BTreeMap<_, _>>();
        if has_saved {
            crate::window_layout::retain_session_editor_targets(
                self.effects.session_id,
                crate::window_layout::SessionEditorKind::EffectInterface,
                |id| present.contains_key(&id.to_owned()),
                cx,
            );
        }
        self.effects
            .pending
            .retain(|id, _| present.contains_key(id));
        let mut retired = vec![];
        for (key, slot) in &self.effects.open {
            if let Some(name) = present.get(key) {
                let (content, handle) = (slot.content, slot.handle);
                let title = format!("{name} - Interface");
                cx.defer(move |cx| {
                    _ = handle.update(cx, |_, win, cx| {
                        if crate::window_content_id(win, cx) == Some(content) {
                            crate::window_frame::set_title(win, cx, &title)
                        }
                    });
                });
            } else {
                retired.push(key.clone())
            }
        }
        for key in retired {
            crate::window_layout::clear_session_editor_target(
                self.effects.session_id,
                crate::window_layout::SessionEditorKind::EffectInterface,
                &key,
                cx,
            );
            self.effects.retire(&key, cx);
        }
    }

    pub(super) fn open_effect(
        &mut self,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.effects.pending.contains_key(target) {
            return;
        }
        if let Some(slot) = self.effects.open.get(target) {
            let content = slot.content;
            if slot
                .handle
                .update(cx, |_, win, cx| {
                    if crate::window_content_id(win, cx) != Some(content) {
                        return false;
                    }
                    win.activate_window();
                    true
                })
                .unwrap_or(false)
            {
                return;
            }
            self.effects.open.remove(target);
        }
        let Playback::Project(p) = &self.playback else {
            return;
        };
        let Some(history) = p.read(cx).history() else {
            return;
        };
        let snapshot = match history.document().effect_snapshot(target) {
            Ok(snapshot) => snapshot,
            Err(e) => {
                files::alert(&e.to_string(), window, cx);
                return;
            }
        };
        let title = format!("{} - Interface", snapshot.name);
        let bar_title = title.clone();
        let display = window.display(cx).map(|d| d.id());
        let initial = frame::fit(
            BsbSurface::measure_effect(&snapshot.interface, cx),
            window,
            cx,
        );
        let session_id = self.effects.session_id;
        let (window_bounds, target_display) = crate::window_layout::session_editor_bounds(
            session_id,
            crate::window_layout::SessionEditorKind::EffectInterface,
            target,
            cx,
        )
        .map(|saved| {
            let (bounds, disp) = crate::window_layout::restore_session_editor_bounds(
                &saved,
                initial,
                frame::MIN_EFFECT_SIZE,
                cx,
            );
            (WindowBounds::Windowed(bounds), disp)
        })
        .unwrap_or_else(|| {
            (
                WindowBounds::Windowed(Bounds::centered(display, initial, cx)),
                display,
            )
        });
        let options = WindowOptions {
            kind: WindowKind::Floating,
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            window_bounds: Some(window_bounds),
            display_id: target_display,
            is_resizable: true,
            ..Default::default()
        };
        self.effects.next += 1;
        let token = self.effects.next;
        let key = target.to_owned();
        self.effects.pending.insert(key.clone(), token);
        let project = p.clone();
        let owner = cx.weak_entity();
        let main = self.main_window;
        let id = key.clone();
        let open = gpui_kit::open_window(options, cx, move |win, cx| {
            crate::window_frame::set_title(win, cx, &bar_title);
            cx.new(|cx| EffectFrame::new(owner, project, session_id, id, initial, win, cx))
        });
        cx.spawn(async move |owner, cx| {
            let result = open.await;
            cx.update(|cx| {
                let accepted = frames::with_main(&owner, main, cx, |this, window, cx| {
                    if this.effects.pending.get(&key) != Some(&token) {
                        return false;
                    }
                    this.effects.pending.remove(&key);
                    let (handle, frame) = match &result {
                        Ok(pair) => pair,
                        Err(e) => {
                            files::alert(&format!("Cannot open effect interface. {e}"), window, cx);
                            return false;
                        }
                    };
                    let content = frame.entity_id();
                    let surface = frame.read(cx).surface.clone();
                    let listeners = Self::listen_effect(&surface, window, cx);
                    this.effects.open.insert(
                        key.clone(),
                        Instance {
                            handle: *handle,
                            content,
                            surface,
                            _listeners: listeners,
                        },
                    );
                    this.sync_effects(cx);
                    cx.notify();
                    true
                });
                if accepted != Some(true)
                    && let Ok((handle, frame)) = result
                {
                    frames::remove_frame(handle, frame.entity_id(), cx);
                }
            })
        })
        .detach();
    }

    fn listen_effect(
        surface: &Entity<BsbSurface>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let mut dirty = false;
        vec![
            Self::subscribe_main(
                cx,
                surface,
                window,
                |this, source, op: &ProjectOperation, window, cx| {
                    if this
                        .effects
                        .open
                        .values()
                        .any(|slot| slot.surface == *source)
                        && this.project_accepts_editor_edits(window, cx)
                        && this.settle_timeline_edits(window, cx)
                    {
                        this.project_command(op.clone().into(), window, cx);
                    }
                },
            ),
            Self::subscribe_main(
                cx,
                surface,
                window,
                |this, source, request: &FinishField, window, cx| {
                    if source.read(cx).field_id() == Some(request.0)
                        && let Some(target) = this.effects.open.iter().find_map(|(target, slot)| {
                            (slot.surface == *source).then(|| target.clone())
                        })
                    {
                        this.settle_effect(&target, window, cx);
                    }
                },
            ),
            Self::observe_main(cx, surface, window, move |this, source, window, cx| {
                let next = source.read(cx).pending_field(cx);
                if dirty != next {
                    dirty = next;
                    this.update_edited(window, cx);
                    cx.notify();
                }
            }),
        ]
    }
}
