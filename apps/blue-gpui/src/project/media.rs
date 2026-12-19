//! One editor owns one transient set of verified Track channel counts.
//! No file access occurs in render or project loading. Replacement, playback,
//! history changes and close revoke any outstanding observation token.
use super::ProjectEditor;
use gpui_kit::{AnyWindowHandle, Context, EntityId};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default)]
pub(super) struct MediaLayout {
    owner: Option<(AnyWindowHandle, EntityId)>,
    pending: Option<Arc<AtomicBool>>,
    channels: HashMap<String, u32>,
    paths: Vec<String>,
    mono: HashSet<String>,
    revision: u64,
}

impl MediaLayout {
    fn cancel(&mut self) {
        if let Some(token) = self.pending.take() {
            token.store(true, Ordering::Release);
        }
    }

    fn begin(&mut self) -> Arc<AtomicBool> {
        self.cancel();
        let token = Arc::new(AtomicBool::new(false));
        self.pending = Some(token.clone());
        token
    }
}

impl Drop for MediaLayout {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl ProjectEditor {
    pub(crate) fn bind_media(
        &mut self,
        window: AnyWindowHandle,
        root: EntityId,
        cx: &mut Context<Self>,
    ) {
        self.media.owner = Some((window, root));
        self.refresh_media(cx);
    }

    pub(crate) fn mono_track(&self, association: &str) -> bool {
        self.media.mono.contains(association)
    }

    pub(crate) fn media_revision(&self) -> u64 {
        self.media.revision
    }

    pub(crate) fn cancel_media_observation(&mut self) {
        self.media.cancel();
    }

    fn update_layout(&mut self, observations_changed: bool, cx: &mut Context<Self>) {
        let mono = self.session.document().map_or_else(HashSet::new, |doc| {
            doc.mono_track_associations(&self.media.channels)
        });
        if observations_changed || mono != self.media.mono {
            self.media.mono = mono;
            self.media.revision += 1;
            cx.notify();
        }
    }

    // A fresh render supersedes any earlier probe, including a probe that
    // completed on a worker and has yet to deliver its result to this window.
    pub(crate) fn accept_render_media(
        &mut self,
        channels: HashMap<String, u32>,
        cx: &mut Context<Self>,
    ) {
        self.media.cancel();
        if self.session.audio_root.is_some() {
            let changed = self.media.channels != channels;
            self.media.channels = channels;
            self.update_layout(changed, cx);
        }
    }

    fn finish_observation(
        &mut self,
        token: &Arc<AtomicBool>,
        channels: HashMap<String, u32>,
        cx: &mut Context<Self>,
    ) {
        if self
            .media
            .pending
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, token))
            && !token.load(Ordering::Acquire)
        {
            self.media.pending = None;
            self.accept_render_media(channels, cx);
        }
    }

    pub(super) fn media_edited(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self
            .session
            .document()
            .filter(|_| self.session.audio_root.is_some())
        else {
            self.media.cancel();
            self.media.channels.clear();
            self.media.paths.clear();
            if !self.media.mono.is_empty() {
                self.media.mono.clear();
                self.media.revision += 1;
            }
            return;
        };
        // Re-evaluate enabled effects against the current graph immediately.
        // Do not reopen every WAV for an ordinary fader step.
        let paths = doc.track_audio_paths();
        let inputs_changed = paths != self.media.paths;
        if inputs_changed {
            self.media.channels.clear();
        }
        self.update_layout(inputs_changed, cx);
        if inputs_changed || self.media.pending.is_some() {
            self.refresh_media(cx);
        }
    }

    pub(crate) fn refresh_media(&mut self, cx: &mut Context<Self>) {
        let Some((window, owner)) = self.media.owner else {
            return;
        };
        let Some(root) = self.session.audio_root.clone() else {
            return;
        };
        let Some(doc) = self.session.document() else {
            return;
        };
        self.media.cancel();
        self.media.paths = doc.track_audio_paths();
        if self.media.paths.is_empty() {
            return;
        }
        let paths = self.media.paths.clone();
        let token = self.media.begin();
        let options = blue_host::Options {
            audio_root: Some(root),
            cancelled: token.clone(),
            ..Default::default()
        };
        let worker = cx
            .background_executor()
            .spawn(async move { blue_host::observe_audio(&paths, &options) });
        cx.spawn(async move |editor, cx| {
            let channels = worker.await;
            let _ = window.update(cx, |_, window, cx| {
                if crate::window_content_id(window, cx) == Some(owner) {
                    let _ = editor.update(cx, |editor, cx| {
                        editor.finish_observation(&token, channels, cx);
                    });
                }
            });
        })
        .detach();
    }
}
