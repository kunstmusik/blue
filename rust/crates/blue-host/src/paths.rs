//! Canonical paths passed to native programs, dialogs and project audio references.
use std::path::{Path, PathBuf};

/// Some native consumers reject Windows extended drive and UNC paths.
/// Keep other namespaces (including volume GUIDs) and non-Unicode paths intact.
pub fn conventional_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(text) = path.to_str() {
        return PathBuf::from(strip_windows_verbatim_prefix(text).into_owned());
    }
    path.to_owned()
}

#[cfg(any(windows, test))]
pub(crate) fn windows_audio_reference(reference: &str) -> String {
    let path = strip_windows_verbatim_prefix(reference);
    // Verbatim namespaces require backslashes. They have no ordinary spelling.
    if path.starts_with(r"\\?\") {
        return path.into_owned();
    }
    path.replace('\\', "/")
}

/// Strip Windows extended-length verbatim prefixes (`\\?\C:\...` and
/// `\\?\UNC\server\share\...`) while leaving other paths untouched.
#[cfg(any(windows, test))]
fn strip_windows_verbatim_prefix(text: &str) -> std::borrow::Cow<'_, str> {
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return std::borrow::Cow::Owned(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/')
        {
            return std::borrow::Cow::Borrowed(rest);
        }
    }
    std::borrow::Cow::Borrowed(text)
}

#[test]
fn strips_windows_verbatim_prefixes_only() {
    assert_eq!(
        strip_windows_verbatim_prefix(r"\\?\C:\Temp\blue-123"),
        r"C:\Temp\blue-123"
    );
    assert_eq!(
        strip_windows_verbatim_prefix(r"\\?\c:/Temp/blue-123"),
        r"c:/Temp/blue-123"
    );
    assert_eq!(
        strip_windows_verbatim_prefix(r"\\?\UNC\srv\share\blue-123"),
        r"\\srv\share\blue-123"
    );
    assert_eq!(
        strip_windows_verbatim_prefix(r"\\?\Volume{abc}\foo"),
        r"\\?\Volume{abc}\foo"
    );
    assert_eq!(
        strip_windows_verbatim_prefix("/var/folders/tmp/blue-123"),
        "/var/folders/tmp/blue-123"
    );
}

#[test]
fn audio_references_convert_separators_only_for_ordinary_paths() {
    for (native, expected) in [
        (r"\\?\C:\My Audio\a.wav", "C:/My Audio/a.wav"),
        (r"\\?\UNC\server\share\a.wav", "//server/share/a.wav"),
        (r"\\server\share\a.wav", "//server/share/a.wav"),
        (r"D:\a.wav", "D:/a.wav"),
        (r"audio\a.wav", "audio/a.wav"),
        (r"\\?\Volume{abc}\a.wav", r"\\?\Volume{abc}\a.wav"),
    ] {
        assert_eq!(windows_audio_reference(native), expected);
    }
}

#[test]
fn conventional_paths_preserve_volume_names_and_only_convert_on_windows() {
    for (native, windows) in [
        (r"\\?\C:\My Audio\a.wav", r"C:\My Audio\a.wav"),
        (r"\\?\UNC\server\share\a.wav", r"\\server\share\a.wav"),
        (r"D:\a.wav", r"D:\a.wav"),
        (r"\\?\Volume{abc}\a.wav", r"\\?\Volume{abc}\a.wav"),
    ] {
        let expected = if cfg!(windows) { windows } else { native };
        assert_eq!(conventional_path(Path::new(native)).as_os_str(), expected);
    }
}
