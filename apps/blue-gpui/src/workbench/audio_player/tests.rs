use super::{AudioFilePlayer, Media, view};
use crate::{
    engine::offline::{Cancellation, Destination, stage_wave},
    test_support::{stereo_pcm16, write_track_wave},
};
use gpui_kit::{self as gpui, AppContext as _, TestAppContext};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[gpui::test]
fn replacement_and_reset_discard_late_preview_results(cx: &mut TestAppContext) {
    let panel = cx.new(AudioFilePlayer::new);
    let first = Arc::new(AtomicBool::new(false));
    let second = Arc::new(AtomicBool::new(false));
    panel.update(cx, |panel, cx| {
        panel.pending = Some(first.clone());
        panel.reset(cx);
        assert!(first.load(Ordering::Acquire));
        panel.pending = Some(second.clone());
        panel.finish_load(&first, Err("superseded".into()), true, cx);
        assert!(panel.error.is_none());
        assert!(Arc::ptr_eq(panel.pending.as_ref().unwrap(), &second));
        panel.finish_load(&second, Err("current failure".into()), true, cx);
        assert_eq!(panel.error.as_deref(), Some("current failure"));
        assert!(panel.pending.is_none());
        assert!(!panel.player.read(cx).active());
    });
}

#[gpui::test]
fn paused_seek_clamps_and_close_removes_the_decoded_preview(cx: &mut TestAppContext) {
    let source = tempfile::tempdir().unwrap();
    let path = source.path().join("clip.WAV");
    write_track_wave(&path, 8_192, -8_192);
    let media = Media::prepare(&path, Arc::default()).unwrap();
    let staged = media.directory.path().join(blue_host::AUDIO_PREVIEW_WAV);
    let panel = cx.new(AudioFilePlayer::new);
    panel.update(cx, |panel, cx| {
        assert!(staged.is_file());
        panel.media = Some(media);
        panel.seek(0.75, cx);
        assert_eq!(panel.position, 0.75);
        assert!(!panel.player.read(cx).active());
        panel.seek(2., cx);
        assert_eq!(panel.position, 1.);
        panel.looping = true;
        panel.reset(cx);
        assert_eq!(panel.position, 0.);
        assert!(!panel.looping);
        assert!(!staged.exists());
    });
    assert_eq!(view::audio_time(59.9996), "01:00.000");
}

#[gpui::test]
fn loop_stops_on_successful_exit_without_playback_progress(cx: &mut TestAppContext) {
    let source = tempfile::tempdir().unwrap();
    let path = source.path().join("clip.wav");
    write_track_wave(&path, 8_192, -8_192);
    let media = Media::prepare(&path, Arc::default()).unwrap();
    let panel = cx.new(AudioFilePlayer::new);
    panel.update(cx, |panel, cx| {
        panel.media = Some(media);
        panel.looping = true;
        panel.playing = true;
        panel.position = 0.5;
        let player = panel.player.clone();
        panel.player_changed(player, cx);
        assert!(!panel.playing);
        assert!(!panel.player.read(cx).active());
        assert_eq!(panel.position, 0.5);
        assert_eq!(
            panel.error.as_deref(),
            Some("Could not loop audio. Blue Engine reported no complete playback clock.")
        );
    });
}

#[gpui::test]
fn rehosting_cancels_picker_without_disturbing_transport(cx: &mut TestAppContext) {
    let panel = cx.new(AudioFilePlayer::new);
    panel.update(cx, |panel, cx| {
        let old_picker = Arc::new(());
        panel.picker = Some(old_picker.clone());
        let request = panel.player.update(cx, |player, _| player.watch_edits());
        panel.playing = true;
        panel.position = 0.5;
        panel.cancel_picker();
        assert!(panel.picker.is_none());
        assert!(panel.playing);
        assert_eq!(panel.position, 0.5);
        assert!(panel.player.read(cx).active());
        assert!(!request.load(Ordering::Acquire));
    });
}

#[test]
#[ignore = "requires the native Blue Engine with Csound 7, renders without an audio device"]
fn trusted_csd_plays_the_selected_samples_from_the_seek_point() {
    let source = tempfile::tempdir().unwrap();
    let path = source.path().join("clip with spaces 🎵.wav");
    write_track_wave(&path, 8_192, 8_192);
    let mut bytes = fs::read(&path).unwrap();
    for sample in bytes[44 + 24_000 * 4..].as_chunks_mut::<2>().0 {
        sample.copy_from_slice(&(-8_192_i16).to_le_bytes());
    }
    fs::write(&path, bytes).unwrap();
    let media = Media::prepare(&path, Arc::default()).unwrap();
    fs::remove_file(&path).unwrap();
    let csd = media.csd(0.5);
    assert!(!csd.contains("clip with spaces"));
    let output = source.path().join("result.wav");
    let cancel = Cancellation::default();
    let staged = stage_wave(
        &csd,
        media.directory.path(),
        Destination::new(&output).unwrap(),
        0,
        &cancel,
        Default::default(),
        |_| {},
    )
    .unwrap();
    assert_eq!(staged.metadata.unwrap().sample_rate, 48_000);
    assert_eq!(staged.metadata.unwrap().frames, 24_000);
    let output = staged.publish(&cancel).unwrap();
    let (_, samples) = stereo_pcm16(&fs::read(output).unwrap());
    assert!(
        samples[100..23_900]
            .iter()
            .all(|&sample| (-8_194..=-8_190).contains(&sample))
    );
}
