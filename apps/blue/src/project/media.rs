//! One editor owns one transient set of verified Track channel counts.
//! No file access occurs in render or project loading. Replacement, playback,
//! history changes and close revoke any outstanding observation token.
use super::ProjectEditor;
use gpui_kit::{AnyWindowHandle, Context, EntityId};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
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
    // Overview only. Never include wrappers in Track channel observations.
    frozen_paths: Vec<String>,
    media_folder: String,
    invalidated: bool,
    mono: HashSet<String>,
    revision: u64,
    wave_request: Option<Arc<AtomicBool>>,
    waveforms: HashMap<String, WaveformPreview>,
    detail: Option<Detail>,
}

struct Detail {
    path: String,
    token: Arc<AtomicBool>,
    preview: Option<WaveformPreview>,
}

impl Drop for Detail {
    fn drop(&mut self) {
        self.token.store(true, Ordering::Release);
    }
}

#[derive(Clone)]
pub(crate) enum WaveformPreview {
    Ready(Arc<blue_host::AudioWaveform>),
    Missing,
    Unavailable,
}

impl MediaLayout {
    fn cancel_waveforms(&mut self) {
        if let Some(token) = self.wave_request.take() {
            token.store(true, Ordering::Release);
        }
    }

    fn accept_waveforms(
        &mut self,
        token: &Arc<AtomicBool>,
        waveforms: Vec<(String, WaveformPreview)>,
    ) -> bool {
        if !self
            .wave_request
            .as_ref()
            .is_some_and(|pending| Arc::ptr_eq(pending, token))
            || token.load(Ordering::Acquire)
        {
            return false;
        }
        self.wave_request = None;
        self.waveforms.extend(waveforms);
        true
    }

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
        self.cancel_waveforms();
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
        self.refresh_waveforms(None, cx);
    }

    pub(crate) fn mono_track(&self, association: &str) -> bool {
        self.media.mono.contains(association)
    }

    pub(crate) fn media_revision(&self) -> u64 {
        self.media.revision
    }

    pub(crate) fn cancel_media_observation(&mut self) {
        self.media.cancel();
        self.media.cancel_waveforms();
        if self
            .media
            .detail
            .as_ref()
            .is_some_and(|detail| detail.preview.is_none())
        {
            self.media.detail = None;
        }
    }

    pub(crate) fn grant_audio_folder(&mut self, root: std::path::PathBuf, cx: &mut Context<Self>) {
        self.invalidate_repaired_media();
        self.session.grant_audio_folder(root);
        self.media_edited(None, cx);
        cx.notify();
    }

    /// Media probes share only the audio grant, never script permissions.
    pub(crate) fn audio_probe_options(&self) -> Option<blue_host::Options> {
        Some(
            blue_host::Options {
                audio_root: Some(self.session.audio_root.clone()?),
                audio_revoked: self.session.audio_revoked.clone(),
                project_dir: self.session.directory().map(Path::to_owned),
                ..Default::default()
            }
            .with_project_media(self.session.document()?),
        )
    }

    /// Save As retires this token even when the directory stays the same.
    pub(crate) fn audio_grant(&self) -> Option<&Arc<AtomicBool>> {
        self.session
            .audio_root
            .as_ref()
            .map(|_| &self.session.audio_revoked)
    }

    pub(crate) fn track_audio_root(&self) -> Option<&Path> {
        self.session.audio_root.as_deref()
    }

    pub(crate) fn set_frozen_paths(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        if self.media.frozen_paths != paths {
            self.media.frozen_paths = paths;
            self.refresh_waveforms(None, cx);
        }
    }

    pub(crate) fn waveform(&self, path: &str) -> Option<&WaveformPreview> {
        self.media.waveforms.get(path)
    }

    pub(crate) fn waveform_detail(&self, path: &str) -> Option<&WaveformPreview> {
        self.media
            .detail
            .as_ref()
            .filter(|detail| detail.path == path)?
            .preview
            .as_ref()
    }

    pub(crate) fn refresh_waveform_detail(
        &mut self,
        path: &str,
        reload: bool,
        cx: &mut Context<Self>,
    ) {
        if !reload
            && self
                .media
                .detail
                .as_ref()
                .is_some_and(|detail| detail.path == path)
        {
            return;
        }
        let Some((window, owner)) = self.media.owner else {
            return;
        };
        let Some(mut options) = self.audio_probe_options() else {
            return;
        };
        if !self.media.paths.iter().any(|source| source == path) {
            return;
        }
        let path = path.to_owned();
        let token = Arc::new(AtomicBool::new(false));
        self.media.detail = Some(Detail {
            path: path.clone(),
            token: token.clone(),
            preview: None,
        });
        options.cancelled = token.clone();
        options.timeout = std::time::Duration::from_secs(2);
        let worker = cx.background_executor().spawn(async move {
            waveform_result(blue_host::read_track_waveform_detail(&path, &options))
        });
        cx.spawn(async move |editor, cx| {
            let preview = worker.await;
            let _ = window.update(cx, |_, window, cx| {
                if crate::window_content_id(window, cx) == Some(owner) {
                    let _ = editor.update(cx, |editor, cx| {
                        if let Some(detail) = &mut editor.media.detail
                            && Arc::ptr_eq(&detail.token, &token)
                            && !token.load(Ordering::Acquire)
                        {
                            detail.preview = Some(preview);
                            cx.notify();
                        }
                    });
                }
            });
        })
        .detach();
        if reload {
            cx.notify();
        }
    }

    pub(crate) fn reload_waveform(&mut self, path: &str, cx: &mut Context<Self>) {
        if self
            .media
            .detail
            .as_ref()
            .is_some_and(|detail| detail.path == path)
        {
            self.refresh_waveform_detail(path, true, cx);
        }
        self.refresh_waveforms(Some(path), cx);
    }

    pub(crate) fn refresh_waveforms(&mut self, priority: Option<&str>, cx: &mut Context<Self>) {
        // Keep a bounded overview cache per document. Explicit refresh puts the
        // selected clip first even on scores with many distinct recordings.
        const MAX_SOURCES: usize = 32;
        self.media.cancel_waveforms();
        let Some((window, owner)) = self.media.owner else {
            return;
        };
        let Some(mut options) = self.audio_probe_options() else {
            self.media.waveforms.clear();
            return;
        };
        let mut seen = HashSet::new();
        let mut paths: Vec<_> = self
            .media
            .paths
            .iter()
            .chain(&self.media.frozen_paths)
            .filter(|path| !path.trim().is_empty() && seen.insert(path.as_str()))
            .cloned()
            .collect();
        if let Some(path) = priority
            && let Some(index) = paths.iter().position(|p| p == path)
        {
            paths.swap(0, index);
            self.media.waveforms.remove(path);
            cx.notify();
        }
        paths.truncate(MAX_SOURCES);
        self.media.waveforms.retain(|path, _| paths.contains(path));
        paths.retain(|path| !self.media.waveforms.contains_key(path));
        if paths.is_empty() {
            return;
        }

        let token = Arc::new(AtomicBool::new(false));
        self.media.wave_request = Some(token.clone());
        options.cancelled = token.clone();
        options.timeout = std::time::Duration::from_secs(2);
        let worker = cx.background_executor().spawn(async move {
            let mut waveforms = Vec::new();
            for path in paths {
                if options.cancelled.load(Ordering::Acquire) {
                    break;
                }
                let result = waveform_result(blue_host::read_track_waveform(&path, &options));
                waveforms.push((path, result));
            }
            waveforms
        });
        cx.spawn(async move |editor, cx| {
            let waveforms = worker.await;
            let _ = window.update(cx, |_, window, cx| {
                if crate::window_content_id(window, cx) == Some(owner) {
                    let _ = editor.update(cx, |editor, cx| {
                        if editor.media.accept_waveforms(&token, waveforms) {
                            cx.notify();
                        }
                    });
                }
            });
        })
        .detach();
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

    pub(super) fn invalidate_repaired_media(&mut self) {
        // A replacement can be referenced elsewhere already. Its cached peaks
        // or channel count may still reflect an earlier file at the same path.
        self.media.cancel();
        self.media.cancel_waveforms();
        self.media.waveforms.clear();
        self.media.detail = None;
        self.media.channels.clear();
        self.media.paths.clear();
        self.media.invalidated = true;
    }

    pub(super) fn media_edited(&mut self, relink: Option<[&str; 2]>, cx: &mut Context<Self>) {
        let Some(doc) = self
            .session
            .document()
            .filter(|_| self.session.audio_root.is_some())
        else {
            self.media.cancel();
            self.media.cancel_waveforms();
            self.media.waveforms.clear();
            self.media.detail = None;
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
        let folder_changed = (!paths.is_empty() || !self.media.frozen_paths.is_empty())
            && self
                .project_properties()
                .is_some_and(|p| p.media_folder != self.media.media_folder);
        if folder_changed {
            self.media.waveforms.clear();
            self.media.detail = None;
        }
        let inputs_changed = std::mem::take(&mut self.media.invalidated)
            || folder_changed
            || paths != self.media.paths;
        if inputs_changed {
            self.media.channels.clear();
        }
        if let Some(detail) = &self.media.detail
            && (!paths.contains(&detail.path)
                || relink.is_some_and(|changed| changed.contains(&detail.path.as_str())))
        {
            self.media.detail = None;
        }
        if let Some(paths) = relink {
            for path in paths {
                self.media.channels.remove(path);
                self.media.waveforms.remove(path);
            }
        }
        self.update_layout(inputs_changed || relink.is_some(), cx);
        if inputs_changed || relink.is_some() || self.media.pending.is_some() {
            self.refresh_media(cx);
        }
        if inputs_changed || relink.is_some() {
            self.refresh_waveforms(relink.map(|[_, current]| current), cx);
        }
    }

    pub(crate) fn refresh_media(&mut self, cx: &mut Context<Self>) {
        let Some((window, owner)) = self.media.owner else {
            return;
        };
        let Some(mut options) = self.audio_probe_options() else {
            return;
        };
        let Some(doc) = self.session.document() else {
            return;
        };
        self.media.cancel();
        self.media.paths = doc.track_audio_paths();
        self.media.media_folder.clone_from(&options.media_folder);
        if self.media.paths.is_empty() {
            return;
        }
        let paths = self.media.paths.clone();
        let token = self.media.begin();
        options.cancelled = token.clone();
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

fn waveform_result(result: std::io::Result<blue_host::AudioWaveform>) -> WaveformPreview {
    match result {
        Ok(waveform) => WaveformPreview::Ready(Arc::new(waveform)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => WaveformPreview::Missing,
        Err(_) => WaveformPreview::Unavailable,
    }
}

#[test]
fn frozen_waveform_rejects_superseded_results_at_the_same_path() {
    let mut media = MediaLayout::default();
    let old = media
        .wave_request
        .insert(Arc::new(AtomicBool::new(false)))
        .clone();
    media.cancel_waveforms();
    assert!(old.load(Ordering::Acquire));
    let new = Arc::new(AtomicBool::new(false));
    media.wave_request = Some(new.clone());
    let reply = || vec![("freeze.wav".to_owned(), WaveformPreview::Missing)];
    assert!(!media.accept_waveforms(&old, reply()));
    assert!(media.waveforms.is_empty());
    assert!(media.accept_waveforms(&new, reply()));
    assert!(!media.accept_waveforms(&new, reply()));
}
