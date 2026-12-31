use super::*;
use crate::media::tests::Directory;
use crate::{
    compile, compile_playback_observed, inspect_project_audio, observe_audio, prepare_track_media,
    read_track_waveform, unresolved_audio_paths,
};
use blue_data::project::{CsdOptions, ProjectDocument};
use std::fs;

#[test]
fn local_uris_are_absolute_native_paths_decoded_once() {
    assert_eq!(
        local_uri("//localhost/Users/A%20B/%C3%A9%23%25%2520.wav", false).unwrap(),
        "/Users/A B/é#%%20.wav"
    );
    assert_eq!(
        local_uri("/tmp/one+two.wav", false).unwrap(),
        "/tmp/one+two.wav"
    );
    assert_eq!(
        local_uri("///C:/Audio%20Files/a.wav", true).unwrap(),
        "C:/Audio Files/a.wav"
    );
    assert!(local_uri("///C:/take.wav", false).is_err());
    assert!(local_uri("///tmp/take.wav", true).is_err());
    for text in [
        "//remote/share/file",
        "////server/file",
        "relative",
        "/a%00.wav",
        "/a%ff",
        "/a%",
        "/a%0",
        "/a%+1",
        "/x%2fy",
        "/x%5Cy",
        "/a?b",
        "/a#b",
        "/a\\b",
    ] {
        assert!(local_uri(text, false).is_err(), "{text}");
    }
}

#[test]
fn project_then_grant_then_media_then_sfdir_with_no_outside_fallback() {
    let root = Directory::new();
    let outside = Directory::new();
    let project = root.0.join("project");
    let media = project.join("media");
    let samples = root.0.join("samples");
    fs::create_dir_all(&media).unwrap();
    fs::create_dir(&samples).unwrap();
    let mut search = Search::new(&Options {
        audio_root: Some(root.0.clone()),
        project_dir: Some(project.clone()),
        ..Default::default()
    })
    .unwrap();
    search.sfdir = Some(samples.clone());
    let name = Path::new("take.wav");
    let bases = [&project, &root.0, &media, &samples, &outside.0];
    for base in bases {
        fs::write(base.join(name), []).unwrap();
    }
    for base in &bases[..4] {
        assert_eq!(search.resolve(name).unwrap(), base.join(name));
        fs::remove_file(base.join(name)).unwrap();
    }
    fs::write(samples.join(name), []).unwrap();
    for wrong in [
        "./take.wav",
        r".\take.wav",
        "sub/take.wav",
        "C:take.wav",
        "https://remote/take.wav",
    ] {
        assert!(search.resolve(Path::new(wrong)).is_err(), "{wrong}");
    }
    search.media = Some(outside.0.clone());
    search.sfdir = Some(outside.0.clone());
    assert!(search.resolve(name).is_err());
    assert!(search.resolve(&outside.0.join(name)).is_err());
    assert!(
        Search::new(&Options {
            project_dir: Some(outside.0.clone()),
            ..Default::default()
        })
        .is_none()
    );
}

#[cfg(unix)]
#[test]
fn replacement_links_do_not_redirect_the_grant_or_its_media_folder() {
    use std::os::unix::fs::symlink;
    let parent = Directory::new();
    let outside = Directory::new();
    let root = parent.0.join("original");
    fs::create_dir(&root).unwrap();
    fs::write(outside.0.join("take.wav"), []).unwrap();
    let options = Options {
        project_dir: Some(root.clone()),
        audio_root: Some(root.clone()),
        ..Default::default()
    };
    let paths = ["take.wav".to_owned()];
    symlink(&outside.0, root.join("media")).unwrap();
    assert_eq!(unresolved_audio_paths(&paths, &options).unwrap(), paths);
    fs::rename(&root, parent.0.join("moved")).unwrap();
    symlink(&outside.0, &root).unwrap();
    assert_eq!(unresolved_audio_paths(&paths, &options).unwrap(), paths);
}

#[test]
fn committed_folder_and_uri_agree_across_discovery_waveform_csd_and_preparation() {
    let dir = Directory::new();
    let media = dir.0.join("custom");
    fs::create_dir(&media).unwrap();
    let file = media.join("take 1.wav");
    fs::write(&file, crate::audio_bin::stereo_take()).unwrap();
    let native = conventional_path(&file)
        .to_str()
        .unwrap()
        .replace('\\', "/");
    let uri = format!(
        "FILE://{}{}",
        if cfg!(windows) { "/" } else { "" },
        native.replace(' ', "%20")
    );
    for reference in ["take 1.wav", &uri] {
        let xml = include_str!("../../../../../fixtures/scheduled-track-media.blue")
            .replace(
                "<projectProperties>",
                "<projectProperties><mediaFolder>custom</mediaFolder>",
            )
            .replace("source.wav", reference);
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&xml, "media.blue", "test");
        assert!(report.ok, "{:?}", report.diagnostics);
        let saved = doc.project().unwrap().save_xml();
        assert!(doc.load_xml(&saved, "copy.blue", "test").ok);
        assert_eq!(doc.track_audio_paths(), [reference]);
        let grant = Options {
            audio_root: Some(dir.0.clone()),
            project_dir: Some(dir.0.clone()),
            ..Default::default()
        };
        let probe = grant.clone().with_project_media(&doc);
        let paths = doc.track_audio_paths();
        assert!(unresolved_audio_paths(&paths, &probe).unwrap().is_empty());
        assert_eq!(observe_audio(&paths, &probe)[reference], 2);
        assert_eq!(
            inspect_project_audio(reference, &probe).unwrap().channels,
            2
        );
        assert_eq!(
            read_track_waveform(reference, &probe)
                .unwrap()
                .channels
                .len(),
            2
        );
        let plan = compile_playback_observed(&doc, &grant, CsdOptions::default())
            .0
            .unwrap();
        assert!(plan.playback.csd_text.contains("custom/take 1.wav"));
        assert!(
            compile(&doc, true, &grant)
                .unwrap()
                .contains("custom/take 1.wav")
        );
        let prepared = prepare_track_media(&doc, &grant).unwrap();
        let shadow = dir.0.join("take 1.wav");
        fs::copy(&file, &shadow).unwrap();
        assert_eq!(prepared.verify_sources(|| Ok(())).is_ok(), reference == uri);
        fs::remove_file(shadow).unwrap();
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
}

#[test]
fn sibling_project_can_use_an_authorized_relative_media_folder() {
    let dir = Directory::new();
    let root = dir.0.join("samples");
    let drums = root.join("drums");
    fs::create_dir_all(&drums).unwrap();
    let file = drums.join("take.wav");
    fs::write(&file, []).unwrap();
    // The unrelated project base need not even be readable.
    let mut options = Options {
        project_dir: Some(dir.0.join("songs")),
        audio_root: Some(root),
        media_folder: "../samples/drums".into(),
        ..Default::default()
    };
    let name = Path::new("take.wav");
    assert_eq!(Search::new(&options).unwrap().resolve(name).unwrap(), file);
    options.media_folder = "../samples/../private".into();
    fs::create_dir(dir.0.join("private")).unwrap();
    fs::write(dir.0.join("private/take.wav"), []).unwrap();
    assert!(Search::new(&options).unwrap().resolve(name).is_err());
}

#[cfg(unix)]
#[test]
fn canonical_backslashes_are_never_published_and_ambiguous_picker_names_stay_absolute() {
    let dir = Directory::new();
    let options = Options {
        audio_root: Some(dir.0.clone()),
        ..Default::default()
    };
    let project = dir.0.join("test.blue");
    let wave = crate::audio_bin::stereo_take();
    let bad = dir.0.join(r"..\outside.wav");
    fs::write(&bad, &wave).unwrap();
    std::os::unix::fs::symlink(&bad, dir.0.join("alias.wav")).unwrap();
    let names = [r"..\outside.wav".into(), "alias.wav".into()];
    assert_eq!(unresolved_audio_paths(&names, &options).unwrap(), names);
    assert!(crate::select_track_audio(&bad, Some(&project), &options).is_err());
    for name in ["file:take.wav", "A:take.wav"] {
        let file = dir.0.join(name);
        fs::write(&file, &wave).unwrap();
        let picked = crate::select_track_audio(&file, Some(&project), &options).unwrap();
        assert_eq!(Path::new(&picked.path), file);
        assert!(read_track_waveform(&picked.path, &options).is_ok());
    }
}

#[test]
fn root_must_remain_a_directory_and_cancelled_lookups_cannot_open_files() {
    use std::sync::atomic::Ordering;
    let dir = Directory::new();
    let root = dir.0.join("samples");
    fs::create_dir(&root).unwrap();
    let options = Options {
        audio_root: Some(root.clone()),
        ..Default::default()
    };
    let search = Search::new(&options).unwrap();
    let file = root.join("test.wav");
    fs::write(&file, crate::audio_bin::stereo_take()).unwrap();
    options.audio_revoked.store(true, Ordering::Release);
    assert!(
        crate::resolve(&search, "test.wav", &options)
            .unwrap_err()
            .to_string()
            .contains("withdrawn")
    );
    fs::remove_file(file).unwrap();
    fs::remove_dir(&root).unwrap();
    fs::write(&root, crate::audio_bin::stereo_take()).unwrap();
    assert!(search.resolve(&root).is_err());
}
