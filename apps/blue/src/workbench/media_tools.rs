//! Each workbench owns one set of media tools. Moving a tab retains the
//! active tool. Closing it releases the preview and cancels old file requests.
use super::{
    Pane, PaneFocus, PanelKey, Workbench,
    audio_player::AudioFilePlayer,
    file_manager::{FileManager, FileTarget},
    locations, pane,
    soundfont_viewer::SoundFontViewer,
};
use gpui_kit::{component::dock::PanelId, *};
use std::path::PathBuf;

pub(super) struct MediaTools {
    files: Entity<FileManager>,
    audio: Entity<AudioFilePlayer>,
    font: Entity<SoundFontViewer>,
    hosts: [Option<AnyWindowHandle>; 3],
}

impl MediaTools {
    pub(super) fn reset_splits(&self, cx: &mut App) {
        self.font.update(cx, |font, cx| font.reset_split(cx));
    }

    pub(super) fn install(
        right: &mut Vec<Entity<Pane>>,
        bottom: &mut Vec<Entity<Pane>>,
        main: AnyWindowHandle,
        cx: &mut Context<Workbench>,
    ) -> Self {
        let audio = cx.new(AudioFilePlayer::new);
        let font = cx.new(SoundFontViewer::new);
        let owner = cx.weak_entity();
        let files = cx.new(|cx| {
            FileManager::new(
                move |target, path, source, cx| {
                    let owner = owner.clone();
                    let host = source.window_handle();
                    let root = crate::window_content_id(source, cx);
                    // File Manager can be in a different native frame. Reveal the
                    // destination through the project window, like a Window command.
                    cx.defer(move |cx| {
                        let Some(source_root) = root else { return };
                        if host
                            .update(cx, |_, window, cx| crate::window_content_id(window, cx))
                            .ok()
                            .flatten()
                            != Some(source_root)
                        {
                            return;
                        }
                        let _ = main.update(cx, |_, window, cx| {
                            let _ = owner.update(cx, |owner, cx| {
                                owner.open_media(host, target, path, window, cx)
                            });
                        });
                    });
                },
                cx,
            )
        });
        bottom.push(pane(
            PanelKey::FileManager,
            files.clone(),
            PaneFocus::TrackContainer,
            cx,
        ));
        right.push(pane(
            PanelKey::AudioPlayer,
            audio.clone(),
            PaneFocus::TrackContainer,
            cx,
        ));
        right.push(pane(
            PanelKey::SoundFontViewer,
            font.clone(),
            PaneFocus::TrackContainer,
            cx,
        ));
        Self {
            files,
            audio,
            font,
            hosts: [None; 3],
        }
    }

    #[cfg(test)]
    pub(super) fn files(&self) -> &Entity<FileManager> {
        &self.files
    }

    pub(super) fn focus(&self, key: PanelKey, cx: &App) -> Option<FocusHandle> {
        match key {
            PanelKey::AudioPlayer => Some(self.audio.focus_handle(cx)),
            PanelKey::FileManager => Some(self.files.focus_handle(cx)),
            PanelKey::SoundFontViewer => Some(self.font.focus_handle(cx)),
            _ => None,
        }
    }
}

impl Workbench {
    fn open_media(
        &mut self,
        host: AnyWindowHandle,
        target: FileTarget,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.pane_for(PanelKey::FileManager, cx) else {
            return;
        };
        let id = PanelId::from(source.entity_id());
        if !Self::owns_window(window, cx)
            || self.panel_window(id, cx) != host
            || !self.active_panel(id, cx)
        {
            return;
        }
        let key = match target {
            FileTarget::Audio => PanelKey::AudioPlayer,
            FileTarget::SoundFont => PanelKey::SoundFontViewer,
        };

        self.activate_panel_with_file(key, Some(path), window, cx);
    }

    // Only the frame that successfully selected this tab may start the load.
    pub(super) fn load_panel_file(
        &self,
        id: PanelId,
        path: Option<PathBuf>,
        window: &Window,
        cx: &mut App,
    ) {
        let (Some(path), Some(tools), Some(pane)) = (path, &self.media_tools, self.pane_by_id(id))
        else {
            return;
        };
        if !self.active_panel(id, cx) || self.panel_window(id, cx) != window.window_handle() {
            return;
        }
        match pane.read(cx).key {
            PanelKey::AudioPlayer => tools
                .audio
                .update(cx, |player, cx| player.open_file(path, cx)),
            PanelKey::SoundFontViewer => tools
                .font
                .update(cx, |viewer, cx| viewer.open_file(path, cx)),
            _ => {}
        }
    }

    pub(super) fn reset_media_tools(&mut self, cx: &mut App) {
        for (_, view) in &self.consoles {
            view.update(cx, |view, cx| view.set_host(None, cx));
        }
        if let Some(tools) = &mut self.media_tools {
            tools.hosts = [None; 3];
            tools.audio.update(cx, AudioFilePlayer::reset);
            tools.font.update(cx, SoundFontViewer::reset);
            tools.files.update(cx, |files, _| files.reset_activations());
        }
    }

    pub(super) fn open_tool_window(&self, key: PanelKey, cx: &App) -> Option<AnyWindowHandle> {
        let id = PanelId::from(self.pane_for(key, cx)?.entity_id());
        if let Some((host, _)) = self.frames.host(id) {
            Some(host)
        } else {
            (locations::locate(self.area.read(cx), id).is_some()
                || self.rail_origins(cx).iter().any(|(panel, _)| *panel == id))
            .then_some(self.main_window)
        }
    }

    pub(super) fn sync_media_tools(&mut self, cx: &mut Context<Self>) {
        for (key, view) in &self.consoles {
            let host = self.open_tool_window(*key, cx);
            view.update(cx, |view, cx| view.set_host(host, cx));
        }
        if self.media_tools.is_none() {
            return;
        }
        let hosts = [
            PanelKey::AudioPlayer,
            PanelKey::SoundFontViewer,
            PanelKey::FileManager,
        ]
        .map(|key| self.open_tool_window(key, cx));
        if let Some(tools) = &mut self.media_tools {
            let previous = std::mem::replace(&mut tools.hosts, hosts);
            if previous[0].is_some() && previous[0] != hosts[0] {
                tools.audio.update(cx, |audio, cx| {
                    if hosts[0].is_none() {
                        audio.reset(cx)
                    } else {
                        audio.cancel_picker()
                    }
                });
            }
            if previous[1].is_some() && previous[1] != hosts[1] {
                tools.font.update(cx, |font, cx| {
                    if hosts[1].is_none() {
                        font.reset(cx)
                    } else {
                        font.cancel_picker(cx)
                    }
                });
            }
            if previous[2].is_some() && previous[2] != hosts[2] {
                tools.files.update(cx, |files, _| files.reset_activations());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FileTarget, PanelId, PanelKey};
    use crate::test_support::{SINE, open_score};
    use gpui_kit as gpui;
    use gpui_kit::{AppContext, TestAppContext, VisualTestContext};

    #[gpui::test]
    fn closing_a_media_slideout_releases_only_that_panel(cx: &mut TestAppContext) {
        let (dir, owner, mut main) = open_score(cx, SINE, true);
        main.dispatch_action(crate::ShowSoundFontViewer);
        main.run_until_parked();
        main.dispatch_action(crate::ShowAudioPlayer);
        main.run_until_parked();
        main.update(|window, cx| {
            owner.update(cx, |wb, cx| {
                let font = wb
                    .pane_for(PanelKey::SoundFontViewer, cx)
                    .unwrap()
                    .entity_id()
                    .into();
                let audio = wb
                    .pane_for(PanelKey::AudioPlayer, cx)
                    .unwrap()
                    .entity_id()
                    .into();
                let viewer = wb.media_tools.as_ref().unwrap().font.clone();
                viewer.update(cx, |v, cx| v.open_file(dir.path().join("test.sf2"), cx));
                wb.minimize(audio, false, window, cx);
                wb.minimize(font, false, window, cx);
                wb.toggle_slideout(font, window, cx);
                assert!(viewer.read(cx).requested_path().is_some());
                wb.close_slideout(font, window, cx);
                assert!(viewer.read(cx).requested_path().is_none());
                assert!(wb.rail_origins(cx).iter().any(|(id, _)| *id == audio));
            })
        });
    }

    #[gpui::test]
    fn media_tools_open_in_inactive_floating_tab_and_retire_with_shell(cx: &mut TestAppContext) {
        let (dir, owner, mut main) = open_score(cx, SINE, true);
        main.dispatch_action(crate::ShowSoundFontViewer);
        main.run_until_parked();
        main.dispatch_action(crate::ShowAudioPlayer);
        main.run_until_parked();
        main.dispatch_action(crate::ShowFileManager);
        main.run_until_parked();
        let (audio, font, viewer) = cx.read(|cx| {
            let wb = owner.read(cx);
            let id = |key| PanelId::from(wb.pane_for(key, cx).unwrap().entity_id());
            (
                id(PanelKey::AudioPlayer),
                id(PanelKey::SoundFontViewer),
                wb.media_tools.as_ref().unwrap().font.clone(),
            )
        });
        main.update(|window, cx| {
            owner.update(cx, |wb, cx| wb.float_panels(audio, true, window, cx))
        });
        main.run_until_parked();
        let host = cx.read(|cx| owner.read(cx).frames.host(font).unwrap().0);
        let mut child = VisualTestContext::from_window(host, cx);
        child.update(|window, _| window.refresh());
        child.run_until_parked();
        cx.read(|cx| assert!(!owner.read(cx).active_panel(font, cx)));
        let path = dir.path().join("invalid.sf2");
        std::fs::write(&path, b"invalid").unwrap();
        main.update(|window, cx| {
            owner.update(cx, |wb, cx| {
                wb.open_media(
                    window.window_handle(),
                    FileTarget::SoundFont,
                    path.clone(),
                    window,
                    cx,
                )
            })
        });
        main.run_until_parked();
        cx.read(|cx| {
            assert!(owner.read(cx).active_panel(font, cx));
            assert_eq!(viewer.read(cx).requested_path(), Some(&path));
        });
        main.update(|window, cx| {
            window.replace_root(cx, |window, cx| {
                let view = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
                gpui::component::Root::new(view, window, cx)
            });
        });
        main.run_until_parked();
        cx.read(|cx| assert_eq!(viewer.read(cx).requested_path(), None));
    }
}
