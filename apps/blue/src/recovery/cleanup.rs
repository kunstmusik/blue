//! Older Blue releases wrote unmanaged temporary CSDs beside projects.
//! A name is only a candidate. Require an explicit decision for each list.
use crate::{audio_file_version::FileVersion, engine::snapshots, window_content_id};
use gpui_kit::{AsyncWindowContext, EntityId, PromptLevel};
use same_file::Handle;
use std::{
    fs::{self, File},
    io::{self, Read, Seek},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[cfg(test)]
mod tests;

const MIN_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const FILE_LIMIT: u64 = 32 * 1024 * 1024;
const PAGE: usize = 8;

struct Legacy {
    folder: Handle,
    path: PathBuf,
    file: FileVersion,
    digest: String,
}

fn generated(name: &str) -> bool {
    name.strip_prefix("tempCsd")
        .and_then(|s| s.strip_suffix(".csd"))
        .is_some_and(|id| {
            (13..=20).contains(&id.len())
                && !id.starts_with('0')
                && id.bytes().all(|c| c.is_ascii_digit())
                && id.parse::<u64>().is_ok()
        })
}

fn eligible(meta: &fs::Metadata) -> bool {
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(meta) != 1 {
        return false;
    }
    meta.is_file()
        && (1..=FILE_LIMIT).contains(&meta.len())
        && meta
            .modified()
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age >= MIN_AGE)
}

fn fingerprint(mut file: &File) -> io::Result<Option<String>> {
    file.rewind()?;
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Ok(None);
    }
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Ok(None);
    };
    let document = text.trim_start_matches('\u{feff}').trim();
    Ok(
        (document.contains("<CsoundSynthesizer>") && document.contains("</CsoundSynthesizer>"))
            .then(|| blue_host::sha256_hex(&bytes)),
    )
}

impl Legacy {
    fn inspect(path: PathBuf) -> io::Result<Option<Self>> {
        if !path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(generated)
            || !eligible(&path.symlink_metadata()?)
        {
            return Ok(None);
        }
        let folder = Handle::from_path(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let file = FileVersion::new(File::options().read(true).write(true).open(&path)?)?;
        if !eligible(&file.metadata)
            || !file.check_path(&path)?
            || file.identity.as_file().try_lock().is_err()
        {
            return Ok(None);
        }
        let Some(digest) = fingerprint(file.identity.as_file())? else {
            return Ok(None);
        };
        // Legacy producers have no lease protocol. Never hold a byte-range
        // lock on a user's file while the review is waiting for a decision.
        file.identity.as_file().unlock()?;
        Ok(Some(Self {
            path,
            folder,
            file,
            digest,
        }))
    }
    fn remove(self) -> io::Result<bool> {
        let parent = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        if self.file.identity.as_file().try_lock().is_err()
            || !parent.symlink_metadata()?.is_dir()
            || Handle::from_path(parent)? != self.folder
            || !self.file.check_path(&self.path)?
            || !eligible(&self.path.symlink_metadata()?)
            || fingerprint(self.file.identity.as_file())?.as_ref() != Some(&self.digest)
            || !self.file.check_path(&self.path)?
        {
            return Ok(false);
        }
        fs::remove_file(&self.path)?;
        Ok(true)
    }
}

enum Candidate {
    Private(snapshots::Candidate),
    Older(Legacy),
}
impl Candidate {
    fn path(&self) -> &Path {
        match self {
            Self::Older(item) => &item.path,
            Self::Private(item) => item.path(),
        }
    }
    fn remove(self) -> io::Result<snapshots::Removal> {
        match self {
            Self::Older(item) => item.remove().map(|deleted| {
                if deleted {
                    snapshots::Removal::Deleted
                } else {
                    snapshots::Removal::Skipped
                }
            }),
            Self::Private(item) => item.remove(),
        }
    }
}

fn project_folder(project: &Path) -> Option<PathBuf> {
    let dir = project.parent()?;
    if !project.is_absolute()
        || !project.extension()?.eq_ignore_ascii_case("blue")
        || !project.symlink_metadata().ok()?.is_file()
        || !dir.symlink_metadata().ok()?.is_dir()
    {
        return None;
    }
    let folder = dir.canonicalize().ok()?;
    (!temporary_root(&folder) && folder.parent().is_some()).then_some(folder)
}

fn temporary_root(folder: &Path) -> bool {
    let Ok(temp) = std::env::temp_dir().canonicalize() else {
        return true;
    };
    #[cfg(unix)]
    for path in ["/tmp", "/var/tmp"] {
        if fs::canonicalize(path).is_ok_and(|tmp| tmp == folder) {
            return true;
        }
    }
    temp == folder
}

fn legacy(dir: &Path) -> io::Result<Vec<Candidate>> {
    let mut result = Vec::new();
    let mut remaining = 128 * 1024 * 1024;
    for entry in fs::read_dir(dir)?.take(4096) {
        let entry = entry?;
        if !entry.file_name().to_str().is_some_and(generated) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = path.symlink_metadata() else {
            continue;
        };
        if !eligible(&meta) || meta.len() > remaining {
            continue;
        }
        remaining -= meta.len();
        if let Ok(Some(file)) = Legacy::inspect(path) {
            result.push(Candidate::Older(file));
        }
        if result.len() >= 64 {
            break;
        }
    }
    result.sort_by(|a, b| a.path().cmp(b.path()));
    Ok(result)
}

#[derive(Default)]
struct Outcome {
    deleted: usize,
    skipped: usize,
    failed: Vec<String>,
}

fn remove(
    files: Vec<Candidate>,
    delete: impl Fn(Candidate) -> io::Result<snapshots::Removal>,
) -> Outcome {
    let mut out = Outcome::default();
    for item in files {
        let path = item.path().to_owned();
        match delete(item) {
            Ok(snapshots::Removal::Deleted) => out.deleted += 1,
            Ok(snapshots::Removal::Skipped) => out.skipped += 1,
            Ok(snapshots::Removal::ManifestLeft(manifest, e)) => {
                out.deleted += 1;
                out.failed.push(format!("{} — {e}", manifest.display()));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => out.skipped += 1,
            Err(e) => out.failed.push(format!("{} — {e}", path.display())),
        }
    }
    out
}

// Return keeps this page, Escape stops review. Space on macOS activates
// the last non-cancel answer, which must also be non-destructive.
const CHOICES: [&str; 4] = [
    "Keep Files",
    "Delete Listed Files",
    "Show in Folder",
    "Cancel",
];

async fn ask(mut files: Vec<Candidate>, owner: Option<EntityId>, cx: &mut AsyncWindowContext) {
    if files.is_empty() {
        return;
    }
    let Ok(Some(_claim)) = cx.update(|window, cx| super::question::claim(owner, window, cx)) else {
        return;
    };
    while !files.is_empty() {
        let batch: Vec<_> = files.drain(..files.len().min(PAGE)).collect();
        let notice = match &batch[0] {
            Candidate::Private(_) => "These temporary CSD files belong to inactive Blue sessions.",
            Candidate::Older(_) => {
                "These names match older Blue temporary files. They are at least a day old. Keep any files you wrote, still use, or are unsure about. Older Blue versions do not record ownership."
            }
        };
        let paths = batch
            .iter()
            .map(|f| f.path().display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let detail = format!(
            "{notice}\n\n{} in this list\n{paths}",
            crate::style::count(batch.len(), "file")
        );
        loop {
            let Ok(Some(prompt)) = cx.update(|window, cx| {
                if window_content_id(window, cx) != owner {
                    return None;
                }
                Some(window.prompt(
                    PromptLevel::Warning,
                    "Review temporary CSD files",
                    Some(&detail),
                    &CHOICES,
                    cx,
                ))
            }) else {
                return;
            };
            match prompt.await {
                Ok(0) => break,
                Ok(2) => {
                    if !cx
                        .update(|window, cx| {
                            if window_content_id(window, cx) != owner {
                                return false;
                            }
                            cx.reveal_path(batch[0].path());
                            true
                        })
                        .unwrap_or(false)
                    {
                        return;
                    }
                    continue;
                }
                Ok(1) => {}
                _ => return,
            }
            if !cx
                .update(|window, cx| window_content_id(window, cx) == owner)
                .unwrap_or(false)
            {
                return;
            }
            let outcome = cx
                .background_executor()
                .spawn(async move { remove(batch, Candidate::remove) })
                .await;
            let mut detail = format!(
                "Deleted {} · Skipped {} · Failed {}",
                outcome.deleted,
                outcome.skipped,
                outcome.failed.len()
            );
            if outcome.skipped > 0 {
                detail.push_str("\nBlue left missing or changed files alone.");
            }
            if !outcome.failed.is_empty() {
                detail.push_str(
                    "\nCheck access to these files and try again after restarting Blue.\n",
                );
                detail.push_str(&outcome.failed.join("\n"));
            }
            let Ok(Some(prompt)) = cx.update(|window, cx| {
                if window_content_id(window, cx) != owner {
                    return None;
                }
                Some(window.prompt(
                    PromptLevel::Info,
                    "Temporary CSD cleanup",
                    Some(&detail),
                    &["OK"],
                    cx,
                ))
            }) else {
                return;
            };
            if prompt.await.is_err() {
                return;
            }
            break;
        }
    }
}

pub(super) async fn review(
    startup: bool,
    file: Option<PathBuf>,
    owner: Option<EntityId>,
    cx: &mut AsyncWindowContext,
) {
    if startup {
        let abandoned = cx
            .background_executor()
            .spawn(async { snapshots::abandoned() })
            .await;
        match abandoned {
            Ok(files) => {
                ask(
                    files.into_iter().map(Candidate::Private).collect(),
                    owner,
                    cx,
                )
                .await
            }
            Err(e) => eprintln!("Cannot check abandoned CSD snapshots: {e}"),
        }
    }
    let Some(file) = file else { return };
    let Some(folder) = cx
        .background_executor()
        .spawn(async move { project_folder(&file) })
        .await
    else {
        return;
    };
    if !cx
        .update(|window, cx| {
            window_content_id(window, cx) == owner
                && cx
                    .global_mut::<super::Location>()
                    .checked_folders
                    .insert(folder.clone())
        })
        .unwrap_or(false)
    {
        return;
    }
    match cx
        .background_executor()
        .spawn(async move { legacy(&folder) })
        .await
    {
        Ok(files) => ask(files, owner, cx).await,
        Err(e) => eprintln!("Cannot check temporary project CSD files: {e}"),
    }
}
