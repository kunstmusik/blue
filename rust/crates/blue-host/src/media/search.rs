//! Search hints never grant access. Keep the captured root and the search
//! order together so prepared readers can recheck the exact same references.
#[cfg(test)]
mod tests;
use crate::{Options, conventional_path};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub(crate) struct Search {
    root: PathBuf,
    project: Option<PathBuf>,
    media: Option<PathBuf>,
    sfdir: Option<PathBuf>,
}

fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Expected a file inside the audio root",
    )
}

// Project mediaFolder uses lexical path.resolve semantics. Collapse parent
// components before deciding which locations we may probe, even if the
// project itself lives outside the selected audio folder.
fn normalized_folder(path: PathBuf) -> PathBuf {
    let mut folder = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                folder.pop();
            }
            _ => folder.push(part),
        }
    }
    folder
}

impl Search {
    pub(crate) fn new(options: &Options) -> Option<Self> {
        let root = options.audio_root.as_ref()?.clone();
        if !root.is_absolute() {
            return None;
        }
        let project = options.project_dir.clone().filter(|p| p.is_absolute());
        let folder = options.media_folder.trim();
        let media = project
            .as_ref()
            .map(|p| p.join(if folder.is_empty() { "media" } else { folder }))
            .map(normalized_folder);
        let sfdir = std::env::var_os("SFDIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
        Some(Self {
            root,
            project,
            media,
            sfdir,
        })
    }

    pub(crate) fn resolve(&self, reference: &Path) -> io::Result<PathBuf> {
        // Never let a moved root, replaced by a link, redirect an existing grant.
        if !self.root.is_dir() || self.root.canonicalize()? != self.root {
            return Err(denied());
        }
        if reference.is_absolute() {
            return self.file(reference);
        }
        let text = reference.to_str().ok_or_else(denied)?;
        if text
            .get(..5)
            .is_some_and(|s| s.eq_ignore_ascii_case("file:"))
        {
            return self.file(Path::new(&local_uri(&text[5..], cfg!(windows))?));
        }
        if text.trim().is_empty()
            || text.contains("://")
            || text.starts_with('\\')
            || text.as_bytes().get(1) == Some(&b':')
            || reference.has_root()
        {
            return Err(denied());
        }
        let bare = !text.contains(['/', '\\']);
        let mut error = io::Error::from(io::ErrorKind::NotFound);
        for base in [
            self.project.as_ref().filter(|p| *p != &self.root),
            Some(&self.root),
            self.media.as_ref().filter(|_| bare),
            self.sfdir.as_ref().filter(|_| bare),
        ]
        .into_iter()
        .flatten()
        {
            // A project may live outside the grant even when its media folder
            // is the selected root. Never use an outside base as permission.
            let candidate = base.join(reference);
            if !self.inside(&candidate) && base != &self.root {
                continue;
            }
            match self.file(&candidate) {
                Ok(file) => return Ok(file),
                Err(e) if e.kind() == io::ErrorKind::NotFound => error = e,
                Err(e) => return Err(e),
            }
        }
        Err(error)
    }

    fn inside(&self, candidate: &Path) -> bool {
        // macOS pickers and temporary roots often use /var and /tmp while
        // the canonical grant starts with /private. Still verify the actual
        // canonical target before opening it.
        #[cfg(target_os = "macos")]
        if (candidate.starts_with("/var") || candidate.starts_with("/tmp"))
            && let Ok(alias) = self.root.strip_prefix("/private")
            && candidate
                .strip_prefix("/")
                .is_ok_and(|p| p.starts_with(alias))
        {
            return true;
        }
        conventional_path(candidate).starts_with(conventional_path(&self.root))
    }

    fn file(&self, candidate: &Path) -> io::Result<PathBuf> {
        if !self.inside(candidate) {
            return Err(denied());
        }
        let file = candidate.canonicalize()?;
        // Csound paths convert backslashes to slashes. A literal Unix
        // backslash could therefore play a different, unauthorized file.
        #[cfg(unix)]
        if file.as_os_str().as_encoded_bytes().contains(&b'\\') {
            return Err(denied());
        }
        if !file.starts_with(&self.root) || !file.is_file() {
            return Err(denied());
        }
        Ok(file)
    }
}

// Decode only absolute local file URIs. Escaped path separators must never
// turn a single authored component into several components.
fn local_uri(rest: &str, windows: bool) -> io::Result<String> {
    let path = if let Some(pair) = rest.strip_prefix("//") {
        let (host, path) = pair.split_once('/').ok_or_else(denied)?;
        if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
            return Err(denied());
        }
        path
    } else {
        rest.strip_prefix('/').ok_or_else(denied)?
    };
    if path.starts_with('/') || path.contains(['?', '#', '\\']) {
        return Err(denied());
    }
    let mut bytes = Vec::with_capacity(path.len() + 1);
    if !windows {
        bytes.push(b'/');
    }
    let mut parts = path.split('%');
    bytes.extend_from_slice(parts.next().unwrap_or_default().as_bytes());
    for part in parts {
        let (hex, suffix) = part.split_at_checked(2).ok_or_else(denied)?;
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(denied());
        }
        let byte = u8::from_str_radix(hex, 16).map_err(|_| denied())?;
        if matches!(byte, b'/' | b'\\') {
            return Err(denied());
        }
        bytes.push(byte);
        bytes.extend_from_slice(suffix.as_bytes());
    }
    let path = String::from_utf8(bytes).map_err(|_| denied())?;
    let native = path.trim_start_matches('/');
    let drive =
        matches!(native.as_bytes(), [letter, b':', b'/', ..] if letter.is_ascii_alphabetic());
    if windows != drive || path.chars().any(char::is_control) {
        return Err(denied());
    }
    Ok(path)
}
