use super::*;
use std::ffi::OsStr;

#[test]
fn starting_folder_resolution_canonicalizes_and_omits_missing() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("nested");
    std::fs::create_dir(&nested).unwrap();
    let file = nested.join("piece.blue");
    std::fs::write(&file, "").unwrap();
    let canonical_nested = conventional_path(&std::fs::canonicalize(&nested).unwrap());
    let missing = dir.path().join("does-not-exist");

    assert_eq!(
        resolve_open_starting_folder(Some(&missing), None, None),
        None
    );
    assert_eq!(
        resolve_open_starting_folder(Some(&file), None, None),
        Some(canonical_nested.clone())
    );
    assert_eq!(
        resolve_open_starting_folder(Some(&nested), None, None),
        Some(canonical_nested.clone())
    );

    let relative = nested.join("..").join("nested");
    assert_eq!(
        resolve_open_starting_folder(Some(&relative), None, None),
        Some(canonical_nested.clone())
    );

    #[cfg(unix)]
    {
        let link = dir.path().join("link-to-nested");
        std::os::unix::fs::symlink(&nested, &link).unwrap();
        assert_eq!(
            resolve_open_starting_folder(Some(&link), None, None),
            Some(canonical_nested.clone())
        );
    }

    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let last = dir.path().join("last");
    std::fs::create_dir(&last).unwrap();
    let canonical_project = conventional_path(&std::fs::canonicalize(&project).unwrap());
    let canonical_last = conventional_path(&std::fs::canonicalize(&last).unwrap());

    // Priority: explicit > last_used > project_folder > None
    assert_eq!(
        resolve_open_starting_folder(Some(&file), Some(&last), Some(&project)),
        Some(canonical_nested)
    );
    assert_eq!(
        resolve_open_starting_folder(Some(&missing), Some(&last), Some(&project)),
        Some(canonical_last)
    );
    assert_eq!(
        resolve_open_starting_folder(None, Some(&missing), Some(&project)),
        Some(canonical_project.clone())
    );
    assert_eq!(
        resolve_open_starting_folder(None, None, Some(&missing)),
        None
    );

    // Save dialogs only use explicit existing directory (never last/project).
    assert_eq!(resolve_save_starting_folder(Some(&missing)), None);
    assert_eq!(resolve_save_starting_folder(Some(&file)), None);
    assert_eq!(
        resolve_save_starting_folder(Some(&project)),
        Some(canonical_project)
    );
}

#[test]
fn filter_policy_handles_macos_windows_linux_and_save_rotation() {
    // Open dialogs
    assert!(effective_filters(Kind::OpenFile, JAR_FILTERS, true, None, TargetOs::MacOs).is_empty());
    assert!(
        effective_filters(Kind::OpenFiles, SYSEX_FILTERS, true, None, TargetOs::MacOs).is_empty()
    );
    assert!(
        effective_filters(Kind::OpenFolder, JAR_FILTERS, false, None, TargetOs::Linux).is_empty()
    );
    // Empty filters + all_files omits wildcard filter on Windows and Linux.
    assert!(effective_filters(Kind::OpenFile, &[], true, None, TargetOs::Windows).is_empty());
    assert!(effective_filters(Kind::OpenFile, &[], true, None, TargetOs::Linux).is_empty());

    let strict = effective_filters(
        Kind::OpenFile,
        BLUE_PROJECT_FILTERS,
        false,
        None,
        TargetOs::MacOs,
    );
    assert_eq!(strict, BLUE_PROJECT_FILTERS);

    let non_macos_all = effective_filters(
        Kind::OpenFile,
        SOUNDFONT_FILTERS,
        true,
        None,
        TargetOs::Linux,
    );
    assert_eq!(non_macos_all.len(), 2);
    assert_eq!(non_macos_all[0].name, "SoundFont Files");
    assert_eq!(non_macos_all[1].name, "All Files");
    assert_eq!(non_macos_all[1].extensions, &["*"]);

    // macOS save with all_files uses empty extensions (not "*").
    let macos_save_flac = effective_filters(
        Kind::SaveFile,
        RENDER_DISK_FILTERS,
        true,
        Some("piece.flac"),
        TargetOs::MacOs,
    );
    assert_eq!(macos_save_flac[0].name, "FLAC");
    let macos_all = macos_save_flac
        .iter()
        .find(|f| f.name == "All Files")
        .unwrap();
    assert!(macos_all.extensions.is_empty());

    // .aiff and .aifc rotate AIFF to index 0.
    for name in ["out.aiff", "out.AIFC"] {
        let filters = effective_filters(
            Kind::SaveFile,
            RENDER_DISK_FILTERS,
            true,
            Some(name),
            TargetOs::Linux,
        );
        assert_eq!(filters[0].name, "AIFF", "{name}");
    }

    // Unknown extension with all_files:
    // - macOS puts ("All Files", &[]) at index 0.
    let macos_unknown = effective_filters(
        Kind::SaveFile,
        RENDER_DISK_FILTERS,
        true,
        Some("out.custom"),
        TargetOs::MacOs,
    );
    assert_eq!(macos_unknown[0].name, "All Files");
    assert!(macos_unknown[0].extensions.is_empty());
    // - Linux puts ("All Files", &["*"]) at index 0.
    let linux_unknown = effective_filters(
        Kind::SaveFile,
        RENDER_DISK_FILTERS,
        true,
        Some("out.custom"),
        TargetOs::Linux,
    );
    assert_eq!(linux_unknown[0].name, "All Files");
    assert_eq!(linux_unknown[0].extensions, &["*"]);
    // - Windows omits filters entirely so win_cid uses ("All Files", "*.*")
    //   without SetDefaultExtension("*").
    assert!(
        effective_filters(
            Kind::SaveFile,
            RENDER_DISK_FILTERS,
            true,
            Some("out.custom"),
            TargetOs::Windows,
        )
        .is_empty()
    );
    // - Windows with matched extension keeps that filter at index 0.
    let win_flac = effective_filters(
        Kind::SaveFile,
        RENDER_DISK_FILTERS,
        true,
        Some("out.flac"),
        TargetOs::Windows,
    );
    assert_eq!(win_flac[0].name, "FLAC");
    assert_eq!(win_flac.last().unwrap().name, "All Files");
}

#[test]
fn linux_extension_glob_is_case_insensitive() {
    assert_eq!(linux_case_insensitive_ext("wav"), "[wW][aA][vV]");
    assert_eq!(
        linux_case_insensitive_ext("blueUDO"),
        "[bB][lL][uU][eE][uU][dD][oO]"
    );
    assert_eq!(linux_case_insensitive_ext("sf2"), "[sS][fF]2");
    assert_eq!(linux_case_insensitive_ext("*"), "*");
    assert_eq!(linux_case_insensitive_ext(""), "*");
}

#[test]
fn linux_backend_preflight_requires_live_socket_or_zenity() {
    let missing = |_: &Path| false;
    // Neither dbus, runtime bus, nor zenity.
    assert!(!linux_dialog_backend_available(
        None, None, None, false, missing
    ));
    assert!(!linux_dialog_backend_available(
        Some(OsStr::new("")),
        Some(OsStr::new("")),
        Some(1000),
        false,
        missing
    ));
    // Missing unix:path socket is rejected; existing socket (with options) is accepted.
    assert!(!linux_dialog_backend_available(
        Some(OsStr::new("unix:path=/run/user/1000/missing,guid=abc")),
        None,
        None,
        false,
        missing
    ));
    assert!(linux_dialog_backend_available(
        Some(OsStr::new("unix:path=/run/user/1000/bus,guid=abc")),
        None,
        None,
        false,
        |p| p == Path::new("/run/user/1000/bus")
    ));
    // Empty XDG_RUNTIME_DIR falls back to /run/user/<uid>/bus.
    assert!(linux_dialog_backend_available(
        None,
        Some(OsStr::new("")),
        Some(1000),
        false,
        |p| p == Path::new("/run/user/1000/bus")
    ));
    // Non-empty XDG_RUNTIME_DIR checks <dir>/bus.
    assert!(linux_dialog_backend_available(
        None,
        Some(OsStr::new("/tmp/xdg-rt")),
        Some(1000),
        false,
        |p| p == Path::new("/tmp/xdg-rt/bus")
    ));
    // zenity on PATH is sufficient alone.
    assert!(linux_dialog_backend_available(
        None, None, None, true, missing
    ));
}

#[test]
fn all_dialog_specs_have_titles_valid_filters_and_categories() {
    let all: &[(&str, Spec)] = &[
        ("settings/scripts.rs:14", specs::JAVA_HELPER),
        ("score_panel/sound_object.rs:446", specs::AUDIO_FILE_OBJECT),
        ("score_panel/scale.rs:61", specs::SCALE),
        ("offline.rs:582 (wave)", specs::RENDER_TO_DISK),
        ("offline.rs:582 (wave_and_play)", specs::RENDER_AND_PLAY),
        ("offline.rs:582 (wave_and_open)", specs::RENDER_AND_OPEN),
        ("offline.rs:582 (csd)", specs::EXPORT_CSD),
        ("midi/scale.rs:29", specs::SCALE),
        ("control_actions.rs:520", specs::MCP_RENDER_FOLDER),
        (
            "libraries/exchange.rs:390 (instrument)",
            specs::LIBRARY_EXPORT_INSTRUMENT,
        ),
        ("libraries/exchange.rs:390 (udo)", specs::LIBRARY_EXPORT_UDO),
        (
            "libraries/exchange.rs:390 (sound_object)",
            specs::LIBRARY_EXPORT_SOUND_OBJECT,
        ),
        (
            "libraries/exchange.rs:390 (effect)",
            specs::LIBRARY_EXPORT_EFFECT,
        ),
        ("libraries/exchange.rs:396 (import)", specs::LIBRARY_IMPORT),
        (
            "libraries/exchange.rs:396 (directory)",
            specs::LIBRARY_IMPORT_DIR,
        ),
        (
            "libraries/exchange.rs:396 (export_all)",
            specs::LIBRARY_EXPORT_ALL,
        ),
        (
            "libraries/exchange.rs:396 (restore)",
            specs::LIBRARY_RESTORE,
        ),
        ("tracker/columns/configuration.rs:235", specs::SCALE),
        ("orchestra/blue_x7/sysex.rs:81", specs::SYSEX_IMPORT),
        ("orchestra/menu/files.rs:300", specs::INSTRUMENT_IMPORT),
        ("orchestra/menu/files.rs:307", specs::INSTRUMENT_EXPORT),
        ("bsb/field.rs:705", specs::BSB_FILE),
        ("bsb/presets/files.rs:123", specs::PRESET_IMPORT),
        ("bsb/presets/files.rs:174", specs::PRESET_EXPORT),
        ("soundfont_viewer.rs:165", specs::SOUNDFONT),
        (
            "code_repository/exchange.rs:300",
            specs::CODE_REPOSITORY_IMPORT,
        ),
        (
            "code_repository/exchange.rs:397",
            specs::CODE_REPOSITORY_EXPORT,
        ),
        ("files.rs:98", specs::PROJECT_OPEN),
        ("files/sources.rs (example)", specs::EXAMPLE_OPEN),
        ("files.rs:451", specs::PROJECT_SAVE),
        ("midi_import.rs:21", specs::MIDI_IMPORT),
        ("missing_audio/folder.rs", specs::PROJECT_AUDIO_FOLDER),
        ("missing_audio.rs:366", specs::MISSING_AUDIO_REPLACE),
        ("files/sources.rs:164 (csd)", specs::IMPORT_CSD),
        ("files/sources.rs:164 (orc)", specs::IMPORT_ORC),
        ("files/sources.rs:164 (sco)", specs::IMPORT_SCO),
        ("audio_player.rs:175", specs::AUDIO_PLAYER),
        ("timeline/audio.rs:186 (add)", specs::TRACK_AUDIO_ADD),
        ("timeline/audio.rs:186 (relink)", specs::TRACK_AUDIO_RELINK),
        (
            "timeline/structure/transforms.rs:195",
            specs::SOUND_OBJECT_EXPORT,
        ),
        ("opcodes/files.rs:216 (blue)", specs::UDO_IMPORT_BLUE),
        ("opcodes/files.rs:216 (csound)", specs::UDO_IMPORT_CSOUND),
        ("opcodes/files.rs:255 (blue)", specs::UDO_EXPORT_BLUE),
        ("opcodes/files.rs:255 (csound)", specs::UDO_EXPORT_CSOUND),
    ];

    for (label, spec) in all {
        assert!(!spec.title.trim().is_empty(), "{label} has empty title");
        match spec.kind {
            Kind::OpenFolder => {
                assert!(spec.filters.is_empty(), "{label} folder dialog has filters");
                assert!(!spec.all_files, "{label} folder dialog sets all_files");
            }
            Kind::OpenFile | Kind::OpenFiles | Kind::SaveFile => {
                assert!(
                    !spec.filters.is_empty() || spec.all_files,
                    "{label} has neither filters nor all_files"
                );
                for filter in spec.filters {
                    assert!(!filter.name.is_empty(), "{label} filter has empty name");
                    assert!(
                        !filter.extensions.is_empty(),
                        "{label} filter {} has no extensions",
                        filter.name
                    );
                    for ext in filter.extensions {
                        assert!(
                            !ext.starts_with('.'),
                            "{label} filter ext {ext:?} must not start with dot"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn no_other_production_file_calls_gpui_prompts_or_rfd() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut violations = Vec::new();
    scan_production_sources(&root, &mut violations);
    assert!(
        violations.is_empty(),
        "Direct prompt or rfd usage outside file_dialog.rs:\n{}",
        violations.join("\n")
    );
}

#[test]
fn source_guard_catches_violations_after_early_cfg_test_items() {
    let sample = r#"
#[cfg(test)]
mod tests;

#[cfg(test)]
mod inline {
    fn helper() {
        let _braces = "} not closing";
        cx.prompt_for_paths(todo!());
    }
}

fn prod_after_tests() {
    use rfd::AsyncFileDialog;
    let _ = rfd :: AsyncFileDialog::new();
    extern crate rfd;
    let _ = cx.prompt_for_new_path(todo!(), None);
}
"#;
    let hits = find_dialog_violations(sample);
    let lines: Vec<usize> = hits.iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, vec![14, 15, 16, 17], "{hits:?}");
}

#[test]
fn resolve_current_and_existing_or_parent_helpers() {
    let dir = tempfile::tempdir().unwrap();
    let existing_dir = dir.path().join("media");
    std::fs::create_dir(&existing_dir).unwrap();
    let existing_file = existing_dir.join("clip.wav");
    std::fs::write(&existing_file, "").unwrap();
    let missing_in_existing = existing_dir.join("moved.wav");
    let missing_in_missing = dir.path().join("nope").join("moved.wav");

    assert_eq!(resolve_current_path("   ", Some(&existing_dir)), None);
    assert_eq!(
        resolve_current_path("clip.wav", Some(&existing_dir)),
        Some(existing_file.clone())
    );
    assert_eq!(
        resolve_current_path(existing_file.to_str().unwrap(), None),
        Some(existing_file.clone())
    );
    assert_eq!(resolve_current_path("clip.wav", None), None);

    assert_eq!(existing_or_parent_dir(existing_file.clone()), existing_file);
    assert_eq!(existing_or_parent_dir(missing_in_existing), existing_dir);
    assert_eq!(
        existing_or_parent_dir(missing_in_missing.clone()),
        missing_in_missing
    );
}

fn strip_cfg_test_items(source: &str) -> Vec<(usize, String)> {
    let bytes = source.as_bytes();
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let mut current = String::new();
    let mut in_test_item = false;
    let mut awaiting_body = false;
    let mut brace_depth: usize = 0;

    while i < bytes.len() {
        // Skip line comments
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            if !in_test_item {
                current.push_str(&source[start..i]);
            }
            continue;
        }
        // Skip block comments
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        if !in_test_item {
                            out.push((line, std::mem::take(&mut current)));
                        }
                        line += 1;
                    }
                    i += 1;
                }
            }
            let _ = start;
            continue;
        }
        // Skip normal/raw string literals
        if bytes[i] == b'"'
            || (bytes[i] == b'r'
                && i + 1 < bytes.len()
                && (bytes[i + 1] == b'"' || bytes[i + 1] == b'#'))
        {
            let start = i;
            if bytes[i] == b'r' {
                let mut hashes = 0;
                let mut j = i + 1;
                while j < bytes.len() && bytes[j] == b'#' {
                    hashes += 1;
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    j += 1;
                    while j < bytes.len() {
                        if bytes[j] == b'\n' {
                            if !in_test_item {
                                out.push((line, std::mem::take(&mut current)));
                            }
                            line += 1;
                            j += 1;
                            continue;
                        }
                        if bytes[j] == b'"'
                            && j + 1 + hashes <= bytes.len()
                            && bytes[j + 1..j + 1 + hashes].iter().all(|&b| b == b'#')
                        {
                            j += 1 + hashes;
                            break;
                        }
                        j += 1;
                    }
                    if !in_test_item {
                        current.push_str(&source[start..j]);
                    }
                    i = j;
                    continue;
                }
            } else {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[i] == b'\n' {
                        if !in_test_item {
                            out.push((line, std::mem::take(&mut current)));
                        }
                        line += 1;
                        i += 1;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                if !in_test_item {
                    current.push_str(&source[start..i]);
                }
                continue;
            }
        }
        // Detect #[cfg(test)] attribute at top level
        if !in_test_item && bytes[i] == b'#' && source[i..].starts_with("#[cfg(test)]") {
            in_test_item = true;
            awaiting_body = true;
            brace_depth = 0;
            i += "#[cfg(test)]".len();
            continue;
        }
        let ch = source[i..].chars().next().unwrap();
        if ch == '\n' {
            if !in_test_item {
                out.push((line, std::mem::take(&mut current)));
            }
            line += 1;
            i += 1;
            continue;
        }
        if in_test_item {
            if ch == '{' {
                awaiting_body = false;
                brace_depth += 1;
            } else if ch == '}' && brace_depth > 0 {
                brace_depth -= 1;
                if brace_depth == 0 {
                    in_test_item = false;
                }
            } else if ch == ';' && awaiting_body {
                awaiting_body = false;
                in_test_item = false;
            }
        } else {
            current.push(ch);
        }
        i += ch.len_utf8();
    }
    if !in_test_item && !current.is_empty() {
        out.push((line, current));
    }
    out
}

fn contains_rfd_reference(line: &str) -> bool {
    if line.contains("rfd::") {
        return true;
    }
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.contains("rfd::") {
        return true;
    }
    let tokens: Vec<&str> = line
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|t| !t.is_empty())
        .collect();
    tokens.windows(2).any(|w| w == ["use", "rfd"])
        || tokens.windows(3).any(|w| w == ["extern", "crate", "rfd"])
}

fn find_dialog_violations(source: &str) -> Vec<(usize, String)> {
    let mut hits = Vec::new();
    for (line_no, text) in strip_cfg_test_items(source) {
        if text.contains("prompt_for_paths")
            || text.contains("prompt_for_new_path")
            || contains_rfd_reference(&text)
        {
            hits.push((line_no, text.trim().to_owned()));
        }
    }
    hits
}

fn scan_production_sources(dir: &Path, violations: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            let name = path.file_name().and_then(OsStr::to_str).unwrap_or("");
            if name == "tests" || name.ends_with("_test") {
                continue;
            }
            scan_production_sources(&path, violations);
            continue;
        }
        if path.extension().and_then(OsStr::to_str) != Some("rs") {
            continue;
        }
        let file_name = path.file_name().and_then(OsStr::to_str).unwrap_or("");
        if file_name == "file_dialog.rs"
            || file_name == "tests.rs"
            || file_name.ends_with("_test.rs")
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for (index, line) in find_dialog_violations(&text) {
            violations.push(format!("{}:{}: {}", path.display(), index, line));
        }
    }
}

#[gpui_kit::test]
fn work_directory_is_only_a_project_dialog_fallback(cx: &mut gpui_kit::TestAppContext) {
    crate::test_support::init(cx);
    let temp = tempfile::tempdir().unwrap();
    let directory = |name: &str| {
        let path = temp.path().join(name);
        std::fs::create_dir(&path).unwrap();
        clean_existing_dir(&path).unwrap()
    };
    cx.update(|cx| crate::settings::install_at(temp.path().join("settings.json"), cx));
    let preferred = directory("Preferred");
    let session = directory("Session");
    let source = directory("Original");
    cx.update(|cx| {
        let set = |path: &Path, cx: &mut App| {
            crate::settings::save_control(
                |d| d.work_directory = path.to_str().unwrap().to_owned(),
                cx,
            )
            .unwrap();
        };
        let open = specs::PROJECT_OPEN.request();
        let save = specs::PROJECT_SAVE.request();
        set(&temp.path().join("absent"), cx);
        assert_eq!(resolve_starting_folder(&open, cx), None);
        assert_eq!(
            resolve_starting_folder(&save, cx),
            std::env::home_dir().as_deref().and_then(clean_existing_dir)
        );
        set(&preferred, cx);
        assert_eq!(
            resolve_starting_folder(&specs::EXAMPLE_OPEN.request(), cx),
            None
        );
        for request in [&open, &save] {
            assert_eq!(
                resolve_starting_folder(request, cx).as_ref(),
                Some(&preferred)
            );
        }
        assert_eq!(
            resolve_starting_folder(&open.clone().project_folder(Some(source.clone())), cx)
                .as_ref(),
            Some(&source)
        );
        record_last_folder(
            Category::Project,
            Kind::OpenFiles,
            &[session.join("piece.blue")],
            cx,
        );
        for request in [open, save] {
            assert_eq!(
                resolve_starting_folder(&request, cx).as_ref(),
                Some(&session)
            );
            let request = request.starting_folder(Some(source.clone()));
            assert_eq!(
                resolve_starting_folder(&request, cx).as_ref(),
                Some(&source)
            );
        }
    });
}

#[gpui_kit::test]
fn session_last_folder_is_isolated_per_category(cx: &mut gpui_kit::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let audio_dir = dir.path().join("audio");
    let scale_dir = dir.path().join("scales");
    std::fs::create_dir(&audio_dir).unwrap();
    std::fs::create_dir(&scale_dir).unwrap();
    let audio_file = audio_dir.join("tone.wav");
    std::fs::write(&audio_file, "").unwrap();
    let canonical_audio = conventional_path(&std::fs::canonicalize(&audio_dir).unwrap());

    cx.update(|cx| {
        record_last_folder(Category::Audio, Kind::OpenFile, &[audio_file], cx);
        assert_eq!(last_folder(Category::Audio, cx), Some(canonical_audio));
        assert_eq!(last_folder(Category::Scale, cx), None);
    });
}

#[gpui_kit::test]
fn test_seam_records_requests_and_updates_session_folder_on_confirm(
    cx: &mut gpui_kit::TestAppContext,
) {
    use std::{cell::RefCell, rc::Rc};

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("projects");
    std::fs::create_dir(&folder).unwrap();
    let chosen = folder.join("study.blue");
    std::fs::write(&chosen, "").unwrap();
    let canonical = conventional_path(&std::fs::canonicalize(&folder).unwrap());

    let (_, cx) = cx.add_window_view(|_, _| gpui_kit::Empty);
    let open_result = Rc::new(RefCell::new(None));
    let open_slot = open_result.clone();
    let folder_for_open = folder.clone();
    cx.update(|window, cx| {
        let task = open_paths(
            specs::PROJECT_OPEN
                .request()
                .project_folder(Some(folder_for_open)),
            window,
            cx,
        );
        cx.spawn(async move |_| {
            *open_slot.borrow_mut() = Some(task.await);
        })
        .detach();
        let recorded = recorded_dialogs(cx);
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].kind, Kind::OpenFiles);
        assert_eq!(recorded[0].title, "Open Blue Project");
        assert_eq!(recorded[0].category, Category::Project);
        assert_eq!(recorded[0].filters[0].extensions, ["blue", "blue~"]);
        assert_eq!(specs::PROJECT_SAVE.filters[0].extensions, ["blue"]);
        assert!(!recorded[0].all_files);
        assert_eq!(recorded[0].starting_folder, Some(canonical.clone()));
    });
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![chosen]));
    cx.run_until_parked();
    assert_eq!(
        open_result
            .borrow()
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .as_ref()
            .map(Vec::len),
        Some(1)
    );
    cx.update(|_, cx| {
        assert_eq!(last_folder(Category::Project, cx), Some(canonical.clone()));
    });

    let save_result = Rc::new(RefCell::new(None));
    let save_slot = save_result.clone();
    cx.update(|window, cx| {
        let task = save_path(
            specs::EXPORT_CSD
                .request()
                .starting_folder(Some(folder))
                .suggested_name(Some("piece.csd")),
            window,
            cx,
        );
        cx.spawn(async move |_| {
            *save_slot.borrow_mut() = Some(task.await);
        })
        .detach();
        let recorded = recorded_dialogs(cx);
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[1].kind, Kind::SaveFile);
        assert_eq!(recorded[1].title, "Generate CSD to File");
        assert_eq!(recorded[1].suggested_name.as_deref(), Some("piece.csd"));
        assert_eq!(recorded[1].starting_folder, Some(canonical));
    });
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert_eq!(
        save_result.borrow().as_ref().unwrap().as_ref().unwrap(),
        &None
    );
}
