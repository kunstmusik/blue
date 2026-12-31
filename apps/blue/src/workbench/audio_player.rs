//! Independent file preview. One panel owns the staged media, request and
//! transport. It has no ProjectEditor or project audio grant.
mod view;

#[cfg(test)]
mod tests;

use crate::engine::Player;
use gpui_kit::*;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tempfile::TempDir;

pub(super) fn is_audio_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
}

struct Media {
    directory: TempDir,
    inspection: blue_host::AudioPreview,
}

impl Media {
    fn prepare(path: &Path, cancelled: Arc<AtomicBool>) -> Result<Self, String> {
        if !is_audio_path(path) {
            return Err("Choose a mono or stereo PCM or IEEE float WAV file.".into());
        }
        let mut builder = tempfile::Builder::new();
        builder.prefix("blue-audio-preview-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let directory = builder
            .tempdir()
            .map_err(|error| format!("Could not stage audio preview. {error}"))?;
        let inspection = blue_host::prepare_audio_preview(path, directory.path(), cancelled)
            .map_err(|error| format!("Could not open audio file. {error}"))?;
        Ok(Self {
            directory,
            inspection,
        })
    }

    fn duration(&self) -> f64 {
        self.inspection.waveform.duration_seconds
    }

    fn csd(&self, start: f64) -> String {
        playback_csd(
            self.inspection.waveform.channels.len(),
            start,
            self.duration(),
        )
    }
}

fn playback_csd(channels: usize, start: f64, duration: f64) -> String {
    // No selected path, filename or user-authored text enters the CSD. The
    // child's working directory selects the privately staged PCM/float WAV.
    let file = blue_host::AUDIO_PREVIEW_WAV;
    let (outputs, stereo) = match channels {
        1 => ("aLeft", "aLeft, aLeft"),
        2 => ("aLeft, aRight", "aLeft, aRight"),
        _ => unreachable!("audio preview validates the channel count"),
    };
    let remaining = duration - start;
    format!(
        r#"<CsoundSynthesizer>
<CsInstruments>
sr = 48000
ksmps = 16
nchnls = 2
0dbfs = 1
instr 1
  {outputs} diskin2 "./{file}", 1, {start:.12}, 0
  outs {stereo}
endin
</CsInstruments>
<CsScore>
i 1 0 {remaining:.12}
e
</CsScore>
</CsoundSynthesizer>
"#,
    )
}

pub(super) struct AudioFilePlayer {
    focus: FocusHandle,
    player: Entity<Player>,
    _observe_player: Subscription,
    _release: Subscription,
    path: Option<PathBuf>,
    pending: Option<Arc<AtomicBool>>,
    picker: Option<Arc<()>>,
    media: Option<Media>,
    error: Option<String>,
    looping: bool,
    playing: bool,
    position: f64,
    origin: f64,
}

impl Focusable for AudioFilePlayer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AudioFilePlayer {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let player = cx.new(|_| Player::default());
        let observe = cx.observe(&player, Self::player_changed);
        let release = cx.on_release(|this, cx| this.clear(cx));
        Self {
            focus: cx.focus_handle(),
            player,
            _observe_player: observe,
            _release: release,
            path: None,
            pending: None,
            picker: None,
            media: None,
            error: None,
            looping: false,
            playing: false,
            position: 0.,
            origin: 0.,
        }
    }

    pub(super) fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.load(path, true, cx);
    }

    #[cfg(test)]
    pub(super) fn requested_path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub(super) fn reset(&mut self, cx: &mut Context<Self>) {
        self.clear(cx);
        self.looping = false;
        cx.notify();
    }

    pub(super) fn cancel_picker(&mut self) {
        self.picker = None;
    }

    fn clear(&mut self, cx: &mut App) {
        self.cancel_picker();
        if let Some(pending) = self.pending.take() {
            pending.store(true, Ordering::Release);
        }
        // Retire the process before removing its private working directory.
        self.stop(cx);
        self.media = None;
        self.path = None;
        self.error = None;
        self.position = 0.;
        self.origin = 0.;
    }

    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker.is_some() {
            return;
        }
        let Some(owner) = crate::window_content_id(window, cx) else {
            return;
        };
        let host = window.window_handle();
        let token = Arc::new(());
        self.picker = Some(token.clone());
        let picker = crate::file_dialog::open_paths(
            crate::file_dialog::specs::AUDIO_PLAYER
                .request()
                .starting_folder(self.path.clone()),
            window,
            cx,
        );
        cx.spawn(async move |panel, cx| {
            let result = picker.await;
            let current_frame = host
                .update(cx, |_, window, cx| {
                    crate::window_content_id(window, cx) == Some(owner)
                })
                .unwrap_or(false);
            let _ = panel.update(cx, |panel, cx| {
                if !panel
                    .picker
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &token))
                {
                    return;
                }
                panel.cancel_picker();
                if !current_frame {
                    return;
                }
                match result {
                    Ok(Some(mut paths)) if paths.len() == 1 => {
                        panel.load(paths.remove(0), false, cx);
                    }
                    Err(error) => {
                        panel.error = Some(format!("Could not open audio picker. {error}"));
                        cx.notify();
                    }
                    _ => {}
                }
            });
        })
        .detach();
    }

    fn load(&mut self, path: PathBuf, autoplay: bool, cx: &mut Context<Self>) {
        self.clear(cx);
        self.path = Some(path.clone());
        let token = Arc::new(AtomicBool::new(false));
        self.pending = Some(token.clone());
        let cancelled = token.clone();
        let worker = cx
            .background_executor()
            .spawn(async move { Media::prepare(&path, cancelled) });
        cx.spawn(async move |panel, cx| {
            let result = worker.await;
            let _ = panel.update(cx, |panel, cx| {
                panel.finish_load(&token, result, autoplay, cx)
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_load(
        &mut self,
        token: &Arc<AtomicBool>,
        result: Result<Media, String>,
        autoplay: bool,
        cx: &mut Context<Self>,
    ) {
        if !self
            .pending
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, token))
        {
            return;
        }
        self.pending = None;
        match result {
            Ok(media) => {
                self.media = Some(media);
                if autoplay {
                    self.play(cx);
                }
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        if self.playing {
            self.stop(cx);
            cx.notify();
        } else {
            self.play(cx);
        }
    }

    fn stop(&mut self, cx: &mut App) {
        self.playing = false;
        self.player.update(cx, |player, _| player.stop());
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        let Some(media) = &self.media else { return };
        if self.position >= media.duration() {
            self.position = 0.;
        }
        self.origin = self.position;
        self.error = None;
        let source = media.csd(self.origin);
        self.player.update(cx, |player, cx| {
            player.start(&source, Some(media.directory.path()), cx)
        });
        self.playing = self.player.read(cx).active();
        if !self.playing {
            self.record_playback_error(cx);
        }
        cx.notify();
    }

    fn record_playback_error(&mut self, cx: &App) {
        let message = self.player.read(cx).messages();
        let detail = message.lines().rev().find(|line| !line.trim().is_empty());
        self.error = Some(detail.map_or_else(
            || "Could not play audio.".into(),
            |line| format!("Could not play audio. {line}"),
        ));
    }

    fn player_changed(&mut self, player: Entity<Player>, cx: &mut Context<Self>) {
        let Some(media) = self.media.as_ref().filter(|_| self.playing) else {
            return;
        };
        let duration = media.duration();
        let player = player.read(cx);
        if player.active() {
            if let Some(elapsed) = player.elapsed() {
                let position = (self.origin + elapsed).clamp(0., duration);
                if position != self.position {
                    self.position = position;
                    cx.notify();
                }
            }
            return;
        }
        self.playing = false;
        if player.failed {
            self.record_playback_error(cx);
        } else if !self.looping {
            self.position = duration;
        } else if player.finished_with_progress() {
            self.position = 0.;
            self.play(cx);
            return;
        } else {
            self.error = Some(
                "Could not loop audio. Blue Engine reported no complete playback clock.".into(),
            );
        }
        cx.notify();
    }

    fn seek(&mut self, fraction: f64, cx: &mut Context<Self>) {
        let Some(media) = &self.media else { return };
        let duration = media.duration();
        let restart = self.playing;
        self.stop(cx);
        self.position = fraction.clamp(0., 1.) * duration;
        if restart && self.position < duration {
            self.play(cx);
        }
        cx.notify();
    }
}
