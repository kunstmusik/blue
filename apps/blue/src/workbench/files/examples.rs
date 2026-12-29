//! Managed user copy of the bundled Blue examples.
//!
//! Pure filesystem logic with no UI dependencies: hashes, stages, copies, and
//! updates the bundled catalog in Blue's user configuration directory while
//! preserving user edits, additions, deletions, and refusing symlinks or
//! paths that leave the library.

use crate::{atomic_file, zoom::preferences::config_dir};
use blue_host::{sha256_file_hex, sha256_hex};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io,
    path::{Component, Path, PathBuf},
};

mod recovery;
pub(super) use recovery::Choice;

const EXAMPLE_CATALOG: &str = include_str!("../../../assets/examples.txt");
const NOTICE_FILE: &str = "THIRD_PARTY_NOTICES.md";
const STAGING_PREFIX: &str = ".examples.staging-";
const RECORD_VERSION: u32 = 1;

// The record is atomically replaced. Lock its stable sibling across processes.
fn lock_library(record: &Path) -> Result<File, String> {
    if let Some(parent) = record.parent() {
        validate_not_symlink(parent, "example library folder")?;
    }
    validate_not_symlink(&record.with_added_extension("lock"), "example library lock")?;
    crate::recents::lock(record)
        .map_err(|error| format!("Cannot lock example library {}: {error}", record.display()))
}

fn is_symlink_or_reparse_point(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Locations {
    pub(crate) bundled: Option<PathBuf>,
    pub(crate) library: PathBuf,
    pub(crate) record: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BundleManifest {
    pub(crate) root: PathBuf,
    pub(crate) bundle_hash: String,
    pub(crate) files: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LibraryRecord {
    pub(crate) version: u32,
    pub(crate) bundle_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) declined_bundle_hash: Option<String>,
    pub(crate) files: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingUpdate {
    pub(crate) library_dir: PathBuf,
    pub(crate) record_path: PathBuf,
    pub(crate) manifest: BundleManifest,
    pub(crate) record: LibraryRecord,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PrepareOutcome {
    Ready(PathBuf),
    UpdateAvailable(PendingUpdate),
    Missing(Box<recovery::Missing>),
}

pub(crate) fn catalog_entries() -> Vec<String> {
    let mut entries: Vec<String> = EXAMPLE_CATALOG
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    entries.push(NOTICE_FILE.to_owned());
    entries
}

pub(crate) fn default_locations() -> Result<Locations, String> {
    let dir = config_dir().ok_or("Cannot locate Blue's configuration directory.")?;
    let dir = dir.join("desktop");
    Ok(Locations {
        bundled: bundled_root(),
        library: dir.join("examples"),
        record: dir.join("examples-record.json"),
    })
}

fn in_app_bundle(exe: &Path) -> bool {
    let Some(macos) = exe.parent() else {
        return false;
    };
    let Some(contents) = macos.parent() else {
        return false;
    };
    let Some(bundle) = contents.parent() else {
        return false;
    };
    macos.file_name().is_some_and(|n| n == "MacOS")
        && contents.file_name().is_some_and(|n| n == "Contents")
        && bundle
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
}

fn is_bundled_examples_dir(candidate: &Path) -> bool {
    let dir_ok = fs::symlink_metadata(candidate)
        .is_ok_and(|meta| !is_symlink_or_reparse_point(&meta) && meta.file_type().is_dir());
    if !dir_ok {
        return false;
    }
    fs::symlink_metadata(candidate.join(NOTICE_FILE))
        .is_ok_and(|meta| !is_symlink_or_reparse_point(&meta) && meta.file_type().is_file())
}

fn bundled_root_from(exe: Option<&Path>, dev_fallback: Option<PathBuf>) -> Option<PathBuf> {
    let candidates = [
        exe.and_then(|path| Some(path.parent()?.parent()?.join("Resources").join("examples"))),
        exe.and_then(|path| Some(path.parent()?.join("examples"))),
        dev_fallback,
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|candidate| is_bundled_examples_dir(candidate))
}

pub(crate) fn bundled_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    let in_bundle = exe.as_deref().is_some_and(in_app_bundle);
    let dev_fallback = (cfg!(debug_assertions) && !in_bundle)
        .then(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples"));
    bundled_root_from(exe.as_deref(), dev_fallback)
}

pub(crate) fn validate_relative_path(entry: &str) -> Result<PathBuf, String> {
    if entry.is_empty() {
        return Err("Example path cannot be empty.".into());
    }
    if entry.contains('\0') {
        return Err(format!("Example path contains a NUL byte: {entry:?}"));
    }
    if entry.starts_with('/') || entry.starts_with('\\') || entry.contains('\\') {
        return Err(format!(
            "Example path must be a relative slash path: {entry:?}"
        ));
    }
    // Reject Windows drive-letter prefixes even when running on Unix.
    let bytes = entry.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!(
            "Example path must not include a drive prefix: {entry:?}"
        ));
    }
    let path = Path::new(entry);
    let mut normalized = PathBuf::new();
    let mut saw_component = false;
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                normalized.push(part);
                saw_component = true;
            }
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err(format!("Unsafe example path component in {entry:?}"));
            }
        }
    }
    if !saw_component {
        return Err(format!("Example path has no file component: {entry:?}"));
    }
    Ok(normalized)
}

fn validate_not_symlink(path: &Path, label: &str) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "Cannot inspect {label} {}: {error}",
            path.display()
        )),
        Ok(meta) if is_symlink_or_reparse_point(&meta) => {
            Err(format!("Refusing symlink for {label}: {}", path.display()))
        }
        Ok(meta) => Ok(Some(meta)),
    }
}

fn validate_record_path(record_path: &Path) -> Result<Option<fs::Metadata>, String> {
    let Some(meta) = validate_not_symlink(record_path, "example library record")? else {
        return Ok(None);
    };
    if !meta.file_type().is_file() {
        return Err(format!(
            "Example library record is not a regular file: {}",
            record_path.display()
        ));
    }
    Ok(Some(meta))
}

pub(crate) fn validate_library_tree(library_dir: &Path) -> Result<bool, String> {
    let Some(meta) = validate_not_symlink(library_dir, "example library")? else {
        return Ok(false);
    };
    if !meta.file_type().is_dir() {
        return Err(format!(
            "Example library path is not a directory: {}",
            library_dir.display()
        ));
    }
    walk_validate_dir(library_dir)?;
    Ok(true)
}

fn walk_validate_dir(dir: &Path) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("Cannot read example directory {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "Cannot read entry in example directory {}: {error}",
                dir.display()
            )
        })?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|error| format!("Cannot inspect {}: {error}", path.display()))?;
        let ft = meta.file_type();
        if is_symlink_or_reparse_point(&meta) {
            return Err(format!(
                "Refusing symlink inside example library: {}",
                path.display()
            ));
        }
        if ft.is_dir() {
            walk_validate_dir(&path)?;
        } else if !ft.is_file() {
            return Err(format!(
                "Refusing unsupported entry inside example library: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

fn verify_source_entry(
    canon_root: &Path,
    source_root: &Path,
    rel: &Path,
) -> Result<PathBuf, String> {
    let mut current = source_root.to_path_buf();
    let components: Vec<_> = rel.components().collect();
    for (index, component) in components.iter().enumerate() {
        current.push(component.as_os_str());
        let meta = fs::symlink_metadata(&current).map_err(|error| {
            format!(
                "Cannot inspect bundled example {}: {error}",
                current.display()
            )
        })?;
        let ft = meta.file_type();
        if is_symlink_or_reparse_point(&meta) {
            return Err(format!(
                "Refusing symlink in bundled examples: {}",
                current.display()
            ));
        }
        let is_last = index + 1 == components.len();
        if is_last {
            if !ft.is_file() {
                return Err(format!(
                    "Bundled example is not a regular file: {}",
                    current.display()
                ));
            }
        } else if !ft.is_dir() {
            return Err(format!(
                "Bundled example parent is not a directory: {}",
                current.display()
            ));
        }
    }
    let canon_file = current.canonicalize().map_err(|error| {
        format!(
            "Cannot resolve bundled example {}: {error}",
            current.display()
        )
    })?;
    if !canon_file.starts_with(canon_root) {
        return Err(format!(
            "Bundled example escapes source root: {}",
            current.display()
        ));
    }
    Ok(current)
}

fn verified_bundle_root(source_root: &Path) -> Result<PathBuf, String> {
    let Some(meta) = validate_not_symlink(source_root, "bundled examples")? else {
        return Err(format!(
            "Bundled examples directory not found: {}",
            source_root.display()
        ));
    };
    if !meta.file_type().is_dir() {
        return Err(format!(
            "Bundled examples path is not a directory: {}",
            source_root.display()
        ));
    }
    source_root.canonicalize().map_err(|error| {
        format!(
            "Cannot resolve bundled examples {}: {error}",
            source_root.display()
        )
    })
}

fn read_bundle_manifest_with_entries(
    source_root: &Path,
    entries: &[String],
) -> Result<BundleManifest, String> {
    let canon_root = verified_bundle_root(source_root)?;
    let mut files = BTreeMap::new();
    for entry in entries {
        let rel = validate_relative_path(entry)?;
        let full = verify_source_entry(&canon_root, source_root, &rel)?;
        let hash = sha256_file_hex(&full)
            .map_err(|error| format!("Cannot hash bundled example {}: {error}", full.display()))?;
        if files.insert(entry.clone(), hash).is_some() {
            return Err(format!("Duplicate entry in example catalog: {entry}"));
        }
    }
    let mut combined = Vec::new();
    for (rel_path, hash) in &files {
        combined.extend_from_slice(rel_path.as_bytes());
        combined.push(0);
        combined.extend_from_slice(hash.as_bytes());
        combined.push(b'\n');
    }
    Ok(BundleManifest {
        root: source_root.to_path_buf(),
        bundle_hash: sha256_hex(&combined),
        files,
    })
}

fn has_any_blue_file(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_symlink_or_reparse_point(&meta) {
            continue;
        }
        let ft = meta.file_type();
        if ft.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("blue"))
        {
            return true;
        }
        if ft.is_dir() && has_any_blue_file(&path) {
            return true;
        }
    }
    false
}

fn is_dir_empty(dir: &Path) -> Result<bool, String> {
    let mut entries = fs::read_dir(dir)
        .map_err(|error| format!("Cannot read example library {}: {error}", dir.display()))?;
    entries
        .next()
        .transpose()
        .map(|entry| entry.is_none())
        .map_err(|error| format!("Cannot read example library {}: {error}", dir.display()))
}

fn read_record(record_path: &Path) -> Result<Option<LibraryRecord>, String> {
    if validate_record_path(record_path)?.is_none() {
        return Ok(None);
    }
    let bytes = fs::read(record_path).map_err(|error| {
        format!(
            "Could not read example library record {}: {error}",
            record_path.display()
        )
    })?;
    let record: LibraryRecord = serde_json::from_slice(&bytes).map_err(|error| {
        format!(
            "Could not parse example library record {}: {error}",
            record_path.display()
        )
    })?;
    if record.version != RECORD_VERSION {
        return Err(format!(
            "Unsupported example library record version {} in {}",
            record.version,
            record_path.display()
        ));
    }
    Ok(Some(record))
}

fn stage_record(
    record_path: &Path,
    record: &LibraryRecord,
) -> Result<tempfile::NamedTempFile, String> {
    validate_record_path(record_path)?;
    let bytes = serde_json::to_vec_pretty(record)
        .map_err(|error| format!("Cannot encode example library record: {error}"))?;
    let parent = record_path
        .parent()
        .ok_or_else(|| format!("Invalid record path: {}", record_path.display()))?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "Cannot create directory for example record {}: {error}",
            parent.display()
        )
    })?;
    let staged = atomic_file::stage(record_path, |file| {
        use io::Write;
        file.write_all(&bytes)?;
        file.write_all(b"\n")
    })
    .map_err(|error| {
        format!(
            "Cannot stage example library record {}: {error}",
            record_path.display()
        )
    })?;
    Ok(staged)
}

fn write_record(record_path: &Path, record: &LibraryRecord) -> Result<(), String> {
    stage_record(record_path, record)?
        .persist(record_path)
        .map_err(|error| {
            format!(
                "Cannot write example library record {}: {}",
                record_path.display(),
                error.error
            )
        })?;
    Ok(())
}

fn stage_example(src: &Path, dest: &Path, hash: &str) -> io::Result<tempfile::NamedTempFile> {
    let staged = atomic_file::stage(dest, |out| {
        let mut input = File::open(src)?;
        io::copy(&mut input, out)?;
        Ok(())
    })?;
    if sha256_file_hex(staged.path())? != hash {
        return Err(io::Error::other("Bundled example changed during copy"));
    }
    Ok(staged)
}

fn replace_unchanged(
    staged: tempfile::NamedTempFile,
    root: &Path,
    dest: &Path,
    hash: &str,
) -> Result<(), String> {
    ensure_target_inside(root, dest)?;
    if !validate_not_symlink(dest, "example file")?.is_some_and(|meta| meta.is_file())
        || sha256_file_hex(dest)
            .map_err(|error| format!("Cannot hash {}: {error}", dest.display()))?
            != hash
    {
        return Err(format!(
            "Example changed during update: {}. Try Open Example Project again.",
            dest.display()
        ));
    }
    staged.persist(dest).map_err(|error| {
        format!(
            "Cannot update example file {}: {}",
            dest.display(),
            error.error
        )
    })?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Legacy {
    source: PathBuf,
    shared: bool,
    record: LibraryRecord,
}

fn legacy_records(blue: &Path) -> Result<Vec<Legacy>, String> {
    let mut records = Vec::new();
    for profile in [blue.to_path_buf(), blue.with_file_name("blue-gpui")] {
        validate_not_symlink(&profile, "previous profile")?;
        if let Some(record) = read_record(&profile.join("examples-record.json"))? {
            records.push(Legacy {
                source: profile.join("examples"),
                shared: profile == blue,
                record,
            });
        }
    }
    Ok(records)
}

// A GPUI record identifies an older flat library. Never move the originals or
// traverse Electron's generations in the shared profile.
fn migrate_flat_library(
    library: &Path,
    record: &Path,
    bundle: Option<&Path>,
    entries: &[String],
) -> Result<Option<recovery::Missing>, String> {
    if !library.ends_with("Blue/desktop/examples")
        || validate_not_symlink(library, "example library")?.is_some()
    {
        return Ok(None);
    }
    let Some(desktop) = library.parent() else {
        return Ok(None);
    };
    let Some(blue) = desktop.parent() else {
        return Ok(None);
    };
    // A conflict in either record requires consent, even if the usable
    // projects belong to the profile whose baseline still matches.
    let records = legacy_records(blue)?;
    if let Some(current) = read_record(record)?
        && records.iter().any(|legacy| current != legacy.record)
    {
        let locations = Locations {
            library: library.to_owned(),
            record: record.to_owned(),
            bundled: bundle.map(Path::to_owned),
        };
        return recovery::Missing::inspect(locations, current, records, entries).map(Some);
    }
    for Legacy {
        source,
        shared,
        record: previous,
    } in records
    {
        if validate_not_symlink(&source, "previous example library")?.is_none() {
            continue;
        }
        let stage = tempfile::Builder::new()
            .prefix(STAGING_PREFIX)
            .tempdir_in(desktop)
            .map_err(|error| format!("Cannot stage previous example library: {error}"))?;
        copy_flat_tree(&source, stage.path(), shared)?;
        // Publish the baseline first so interrupted migration can retry the copy.
        write_record(record, &previous)?;
        fs::rename(stage.path(), library).map_err(|error| {
            format!(
                "Cannot migrate example library {}: {error}",
                library.display()
            )
        })?;
        let _ = stage.keep();
        break;
    }
    Ok(None)
}

fn copy_flat_tree(source: &Path, dest: &Path, shared_root: bool) -> Result<(), String> {
    visit_flat_tree(source, shared_root, &mut |path, dir| {
        let target = dest.join(
            path.strip_prefix(source)
                .map_err(|error| error.to_string())?,
        );
        if dir {
            fs::create_dir(&target)
                .map_err(|error| format!("Cannot create {}: {error}", target.display()))?;
        } else {
            fs::copy(path, &target)
                .map_err(|error| format!("Cannot migrate {}: {error}", path.display()))?;
        }
        Ok(())
    })
}

fn visit_flat_tree(
    source: &Path,
    shared_root: bool,
    visit: &mut impl FnMut(&Path, bool) -> Result<(), String>,
) -> Result<(), String> {
    for entry in fs::read_dir(source)
        .map_err(|error| format!("Cannot read {}: {error}", source.display()))?
    {
        let entry = entry.map_err(|error| format!("Cannot read {}: {error}", source.display()))?;
        let name = entry.file_name();
        if shared_root {
            let key = name.to_string_lossy().to_ascii_lowercase();
            let generation = key
                .strip_prefix("backup-")
                .or_else(|| key.strip_prefix("staging-"))
                .is_some_and(|id| {
                    (6..=128).contains(&id.len())
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                });
            if key == "operation.json"
                || ((key == "current" || generation)
                    && entry.file_type().map_err(|e| e.to_string())?.is_dir())
            {
                continue;
            }
        }
        let path = entry.path();
        let meta = validate_not_symlink(&path, "previous example")?
            .ok_or_else(|| format!("Previous example disappeared: {}", path.display()))?;
        if meta.is_dir() {
            visit(&path, true)?;
            visit_flat_tree(&path, false, visit)?;
        } else if meta.is_file() {
            visit(&path, false)?;
        } else {
            return Err(format!("Unsupported previous example: {}", path.display()));
        }
    }
    Ok(())
}

fn stage_fresh_library(
    manifest: &BundleManifest,
    library_dir: &Path,
) -> Result<tempfile::TempDir, String> {
    let parent = library_dir
        .parent()
        .ok_or_else(|| format!("Invalid example library path: {}", library_dir.display()))?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "Cannot create example library folder {}: {error}",
            parent.display()
        )
    })?;
    let staging = tempfile::Builder::new()
        .prefix(STAGING_PREFIX)
        .tempdir_in(parent)
        .map_err(|error| {
            format!(
                "Cannot create temporary example folder in {}: {error}",
                parent.display()
            )
        })?;
    let canon_root = verified_bundle_root(&manifest.root)?;
    for rel_str in manifest.files.keys() {
        let rel = validate_relative_path(rel_str)?;
        let dest = staging.path().join(&rel);
        if let Some(dest_parent) = dest.parent() {
            fs::create_dir_all(dest_parent).map_err(|error| {
                format!(
                    "Cannot create example folder {}: {error}",
                    dest_parent.display()
                )
            })?;
        }
        let src = verify_source_entry(&canon_root, &manifest.root, &rel)?;
        let mut input = File::open(&src)
            .map_err(|error| format!("Cannot read bundled example {}: {error}", src.display()))?;
        let mut output = File::create(&dest)
            .map_err(|error| format!("Cannot write example file {}: {error}", dest.display()))?;
        io::copy(&mut input, &mut output)
            .map_err(|error| format!("Cannot copy example file {}: {error}", dest.display()))?;
        output
            .sync_all()
            .map_err(|error| format!("Cannot sync example file {}: {error}", dest.display()))?;
    }
    Ok(staging)
}

fn copy_fresh_library(
    manifest: &BundleManifest,
    library_dir: &Path,
    record_path: &Path,
) -> Result<(), String> {
    let staging = stage_fresh_library(manifest, library_dir)?;
    if let Err(error) = fs::rename(staging.path(), library_dir) {
        return Err(format!(
            "Cannot place example library at {}: {error}",
            library_dir.display()
        ));
    }
    let _ = staging.keep();
    write_record(record_path, &bundle_record(manifest))
}

fn bundle_record(manifest: &BundleManifest) -> LibraryRecord {
    LibraryRecord {
        version: RECORD_VERSION,
        bundle_hash: manifest.bundle_hash.clone(),
        declined_bundle_hash: None,
        files: manifest.files.clone(),
    }
}

fn all_manifest_files_match(library_dir: &Path, manifest: &BundleManifest) -> Result<bool, String> {
    let canon_root = library_dir.canonicalize().map_err(|error| {
        format!(
            "Cannot resolve example library {}: {error}",
            library_dir.display()
        )
    })?;
    for (rel_str, expected_hash) in &manifest.files {
        let rel = validate_relative_path(rel_str)?;
        if matches!(
            inspect_existing_parent(library_dir, &rel)?,
            ParentState::BlockedByFile
        ) {
            return Ok(false);
        }
        let path = library_dir.join(&rel);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(false);
            }
            Err(error) => return Err(format!("Cannot inspect {}: {error}", path.display())),
        };
        if is_symlink_or_reparse_point(&meta) || !meta.file_type().is_file() {
            return Ok(false);
        }
        let canon_path = path
            .canonicalize()
            .map_err(|error| format!("Cannot resolve {}: {error}", path.display()))?;
        if !canon_path.starts_with(&canon_root) {
            return Err(format!(
                "Example file escapes library root: {}",
                path.display()
            ));
        }
        let actual_hash = sha256_file_hex(&path)
            .map_err(|error| format!("Cannot hash {}: {error}", path.display()))?;
        if actual_hash != *expected_hash {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn prepare(
    source_root: Option<&Path>,
    library_dir: &Path,
    record_path: &Path,
) -> Result<PrepareOutcome, String> {
    prepare_with_entries(source_root, library_dir, record_path, &catalog_entries())
}

fn prepare_with_entries(
    source_root: Option<&Path>,
    library_dir: &Path,
    record_path: &Path,
    entries: &[String],
) -> Result<PrepareOutcome, String> {
    let _guard = lock_library(record_path)?;
    validate_record_path(record_path)?;
    if let Some(missing) = migrate_flat_library(library_dir, record_path, source_root, entries)? {
        return Ok(PrepareOutcome::Missing(Box::new(missing)));
    }

    let Some(source_root) = source_root else {
        if validate_library_tree(library_dir)?
            && (has_any_blue_file(library_dir) || read_record(record_path)?.is_some())
        {
            return Ok(PrepareOutcome::Ready(library_dir.to_path_buf()));
        }
        return Err("No bundled Blue examples were found.".into());
    };

    let manifest = read_bundle_manifest_with_entries(source_root, entries)?;
    let library_exists = validate_library_tree(library_dir)?;
    if !library_exists {
        copy_fresh_library(&manifest, library_dir, record_path)?;
        return Ok(PrepareOutcome::Ready(library_dir.to_path_buf()));
    }

    let record = match read_record(record_path)? {
        Some(record) => record,
        None => {
            if is_dir_empty(library_dir)? {
                fs::remove_dir(library_dir).map_err(|error| {
                    format!(
                        "Cannot replace empty example library {}: {error}",
                        library_dir.display()
                    )
                })?;
                copy_fresh_library(&manifest, library_dir, record_path)?;
                return Ok(PrepareOutcome::Ready(library_dir.to_path_buf()));
            }
            if all_manifest_files_match(library_dir, &manifest)? {
                let recovered = LibraryRecord {
                    version: RECORD_VERSION,
                    bundle_hash: manifest.bundle_hash.clone(),
                    declined_bundle_hash: None,
                    files: manifest.files.clone(),
                };
                write_record(record_path, &recovered)?;
                return Ok(PrepareOutcome::Ready(library_dir.to_path_buf()));
            }
            LibraryRecord {
                version: RECORD_VERSION,
                bundle_hash: String::new(),
                declined_bundle_hash: None,
                files: BTreeMap::new(),
            }
        }
    };

    if record.bundle_hash == manifest.bundle_hash
        || record.declined_bundle_hash.as_deref() == Some(manifest.bundle_hash.as_str())
    {
        return Ok(PrepareOutcome::Ready(library_dir.to_path_buf()));
    }

    Ok(PrepareOutcome::UpdateAvailable(PendingUpdate {
        library_dir: library_dir.to_path_buf(),
        record_path: record_path.to_path_buf(),
        manifest,
        record,
    }))
}

/// Ensure parent directories exist inside `library_dir` without following symlinks.
/// Returns `Ok(false)` when a user file already occupies an ancestor path (collision).
fn ensure_real_parent_dirs(
    library_dir: &Path,
    canon_root: &Path,
    rel: &Path,
) -> Result<bool, String> {
    let Some(rel_parent) = rel.parent() else {
        return Ok(true);
    };
    let mut current = library_dir.to_path_buf();
    for component in rel_parent.components() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&current).map_err(|error| {
                    format!(
                        "Cannot create example folder {}: {error}",
                        current.display()
                    )
                })?;
            }
            Err(error) => {
                return Err(format!("Cannot inspect {}: {error}", current.display()));
            }
            Ok(meta) => {
                let ft = meta.file_type();
                if is_symlink_or_reparse_point(&meta) {
                    return Err(format!(
                        "Refusing symlink inside example library: {}",
                        current.display()
                    ));
                }
                if !ft.is_dir() {
                    return Ok(false);
                }
            }
        }
        let canon_dir = current
            .canonicalize()
            .map_err(|error| format!("Cannot resolve {}: {error}", current.display()))?;
        if !canon_dir.starts_with(canon_root) {
            return Err(format!(
                "Example directory escapes library root: {}",
                current.display()
            ));
        }
    }
    Ok(true)
}

/// Check existing ancestors for symlinks/files without creating directories.
enum ParentState {
    DirOrMissing,
    BlockedByFile,
}

fn inspect_existing_parent(library_dir: &Path, rel: &Path) -> Result<ParentState, String> {
    let Some(rel_parent) = rel.parent() else {
        return Ok(ParentState::DirOrMissing);
    };
    let mut current = library_dir.to_path_buf();
    for component in rel_parent.components() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(ParentState::DirOrMissing);
            }
            Err(error) => return Err(format!("Cannot inspect {}: {error}", current.display())),
            Ok(meta) => {
                let ft = meta.file_type();
                if is_symlink_or_reparse_point(&meta) {
                    return Err(format!(
                        "Refusing symlink inside example library: {}",
                        current.display()
                    ));
                }
                if !ft.is_dir() {
                    return Ok(ParentState::BlockedByFile);
                }
            }
        }
    }
    Ok(ParentState::DirOrMissing)
}

fn ensure_target_inside(canon_root: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        let canon_parent = parent
            .canonicalize()
            .map_err(|error| format!("Cannot resolve {}: {error}", parent.display()))?;
        if !canon_parent.starts_with(canon_root) {
            return Err(format!(
                "Example target escapes library root: {}",
                dest.display()
            ));
        }
    }
    if let Ok(meta) = fs::symlink_metadata(dest) {
        if is_symlink_or_reparse_point(&meta) {
            return Err(format!(
                "Refusing symlink inside example library: {}",
                dest.display()
            ));
        }
        let canon_dest = dest
            .canonicalize()
            .map_err(|error| format!("Cannot resolve {}: {error}", dest.display()))?;
        if !canon_dest.starts_with(canon_root) {
            return Err(format!(
                "Example target escapes library root: {}",
                dest.display()
            ));
        }
    }
    Ok(())
}

pub(crate) fn apply_update(pending: &PendingUpdate) -> Result<PathBuf, String> {
    let _guard = lock_library(&pending.record_path)?;
    if !validate_library_tree(&pending.library_dir)? {
        return Err(format!(
            "Example library is missing: {}",
            pending.library_dir.display()
        ));
    }
    let current_record = match read_record(&pending.record_path)? {
        Some(record) => {
            if record.bundle_hash == pending.manifest.bundle_hash {
                return Ok(pending.library_dir.clone());
            }
            if record.bundle_hash != pending.record.bundle_hash {
                return Err(
                    "The example library was updated by another window or version of Blue. Try Open Example Project again."
                        .into(),
                );
            }
            record
        }
        None => pending.record.clone(),
    };
    let canon_lib = pending.library_dir.canonicalize().map_err(|error| {
        format!(
            "Cannot resolve example library {}: {error}",
            pending.library_dir.display()
        )
    })?;
    let canon_src = pending.manifest.root.canonicalize().map_err(|error| {
        format!(
            "Cannot resolve bundled examples {}: {error}",
            pending.manifest.root.display()
        )
    })?;

    let mut next_files = BTreeMap::new();
    for (rel_str, new_hash) in &pending.manifest.files {
        let rel = validate_relative_path(rel_str)?;
        let src = verify_source_entry(&canon_src, &pending.manifest.root, &rel)?;
        let dest = pending.library_dir.join(&rel);
        let old_hash = current_record.files.get(rel_str);

        if matches!(
            inspect_existing_parent(&pending.library_dir, &rel)?,
            ParentState::BlockedByFile
        ) {
            if let Some(old_hash) = old_hash {
                next_files.insert(rel_str.clone(), old_hash.clone());
            }
            continue;
        }

        match fs::symlink_metadata(&dest) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let Some(old_hash) = old_hash {
                    // User deleted a previously recorded file: keep it deleted.
                    next_files.insert(rel_str.clone(), old_hash.clone());
                } else {
                    if !ensure_real_parent_dirs(&pending.library_dir, &canon_lib, &rel)? {
                        continue;
                    }
                    ensure_target_inside(&canon_lib, &dest)?;
                    let staged = stage_example(&src, &dest, new_hash)
                        .map_err(|error| format!("Cannot stage {}: {error}", dest.display()))?;
                    ensure_target_inside(&canon_lib, &dest)?;
                    match staged
                        .persist_noclobber(&dest)
                        .map(|_| ())
                        .map_err(|error| error.error)
                    {
                        Ok(()) => {
                            next_files.insert(rel_str.clone(), new_hash.clone());
                        }
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                            if let Ok(meta) = fs::symlink_metadata(&dest)
                                && !is_symlink_or_reparse_point(&meta)
                                && meta.file_type().is_file()
                                && sha256_file_hex(&dest).ok().as_deref() == Some(new_hash.as_str())
                            {
                                next_files.insert(rel_str.clone(), new_hash.clone());
                            }
                        }
                        Err(error) => {
                            return Err(format!(
                                "Cannot write example file {}: {error}",
                                dest.display()
                            ));
                        }
                    }
                }
            }
            Err(error) => {
                return Err(format!("Cannot inspect {}: {error}", dest.display()));
            }
            Ok(meta) => {
                let ft = meta.file_type();
                if is_symlink_or_reparse_point(&meta) {
                    return Err(format!(
                        "Refusing symlink inside example library: {}",
                        dest.display()
                    ));
                }
                if !ft.is_file() {
                    if let Some(old_hash) = old_hash {
                        next_files.insert(rel_str.clone(), old_hash.clone());
                    }
                    continue;
                }
                ensure_target_inside(&canon_lib, &dest)?;
                let disk_hash = sha256_file_hex(&dest)
                    .map_err(|error| format!("Cannot hash {}: {error}", dest.display()))?;
                match old_hash {
                    None => {
                        if disk_hash == *new_hash {
                            // Interrupted update already placed the bundled file.
                            next_files.insert(rel_str.clone(), new_hash.clone());
                        }
                        // Otherwise leave the colliding user file untouched and omit it.
                    }
                    Some(old_hash) => {
                        if disk_hash == *old_hash {
                            if new_hash != old_hash {
                                let staged =
                                    stage_example(&src, &dest, new_hash).map_err(|error| {
                                        format!(
                                            "Cannot update example file {}: {error}",
                                            dest.display()
                                        )
                                    })?;
                                replace_unchanged(staged, &canon_lib, &dest, old_hash)?;
                            }
                            next_files.insert(rel_str.clone(), new_hash.clone());
                        } else if disk_hash == *new_hash {
                            // Interrupted update already replaced this file.
                            next_files.insert(rel_str.clone(), new_hash.clone());
                        } else {
                            // User edited this file: leave it untouched.
                            next_files.insert(rel_str.clone(), old_hash.clone());
                        }
                    }
                }
            }
        }
    }

    let updated = LibraryRecord {
        version: RECORD_VERSION,
        bundle_hash: pending.manifest.bundle_hash.clone(),
        declined_bundle_hash: None,
        files: next_files,
    };
    write_record(&pending.record_path, &updated)?;
    Ok(pending.library_dir.clone())
}

pub(crate) fn record_decline(pending: &PendingUpdate) -> Result<PathBuf, String> {
    let _guard = lock_library(&pending.record_path)?;
    let mut record = match read_record(&pending.record_path)? {
        Some(record) => {
            if record.bundle_hash != pending.record.bundle_hash {
                return Ok(pending.library_dir.clone());
            }
            record
        }
        None => pending.record.clone(),
    };
    record.declined_bundle_hash = Some(pending.manifest.bundle_hash.clone());
    write_record(&pending.record_path, &record)?;
    Ok(pending.library_dir.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit as gpui;
    use std::collections::BTreeSet;

    fn write_bundle(root: &Path, files: &[(&str, &str)]) -> Vec<String> {
        let mut entries = Vec::new();
        for (rel, body) in files {
            let full = root.join(rel);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(&full, body).unwrap();
            entries.push((*rel).to_owned());
        }
        entries
    }

    fn read_saved_record(record_path: &Path) -> LibraryRecord {
        serde_json::from_slice(&fs::read(record_path).unwrap()).unwrap()
    }

    #[test]
    fn first_copy_writes_all_entries_and_record_and_second_use_is_ready() {
        let temp = tempfile::tempdir().unwrap();
        let bundle = temp.path().join("bundle");
        let library = temp.path().join("user/examples");
        let record = temp.path().join("user/examples-record.json");
        let entries = write_bundle(
            &bundle,
            &[
                ("a.blue", "v1-a"),
                ("pieces/sub/b.blue", "v1-b"),
                (NOTICE_FILE, "notices-v1"),
            ],
        );

        let PrepareOutcome::Ready(path) =
            prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap()
        else {
            panic!("expected Ready on first copy");
        };
        assert_eq!(path, library);
        assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v1-a");
        assert_eq!(
            fs::read_to_string(library.join("pieces/sub/b.blue")).unwrap(),
            "v1-b"
        );
        assert_eq!(
            fs::read_to_string(library.join(NOTICE_FILE)).unwrap(),
            "notices-v1"
        );
        let saved = read_saved_record(&record);
        assert_eq!(saved.version, 1);
        assert_eq!(saved.declined_bundle_hash, None);
        assert_eq!(saved.files.len(), 3);

        // Mutate timestamp or content? Simply re-run and verify Ready without rewriting.
        let before = fs::read(&record).unwrap();
        let PrepareOutcome::Ready(second) =
            prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap()
        else {
            panic!("expected Ready on unchanged second use");
        };
        assert_eq!(second, library);
        assert_eq!(fs::read(&record).unwrap(), before);
    }

    #[test]
    fn interrupted_copy_preserves_unowned_staging_heals_missing_record_and_reports_unwritable_parent()
     {
        let temp = tempfile::tempdir().unwrap();
        let bundle = temp.path().join("bundle");
        let parent = temp.path().join("user");
        let library = parent.join("examples");
        let record = parent.join("examples-record.json");
        let entries = write_bundle(&bundle, &[("a.blue", "v1-a"), (NOTICE_FILE, "notices")]);

        // A matching prefix does not establish ownership of a staging directory.
        let stale = parent.join(".examples.staging-stale123");
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join("partial"), "boom").unwrap();
        assert!(matches!(
            prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap(),
            PrepareOutcome::Ready(_)
        ));
        assert_eq!(fs::read(stale.join("partial")).unwrap(), b"boom");

        // Crash after directory rename before record write heals cleanly.
        fs::remove_file(&record).unwrap();
        assert!(matches!(
            prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap(),
            PrepareOutcome::Ready(_)
        ));
        assert!(record.is_file());
        assert_eq!(read_saved_record(&record).files.len(), 2);

        // Empty leftover library dir is replaced by a fresh copy.
        fs::remove_dir_all(&library).unwrap();
        fs::remove_file(&record).unwrap();
        fs::create_dir_all(&library).unwrap();
        assert!(matches!(
            prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap(),
            PrepareOutcome::Ready(_)
        ));
        assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v1-a");

        // Unwritable parent (a regular file standing in for parent) fails with path and no partial library.
        let blocked_parent = temp.path().join("blocked");
        fs::write(&blocked_parent, "not a dir").unwrap();
        let bad_lib = blocked_parent.join("examples");
        let bad_rec = blocked_parent.join("examples-record.json");
        let err = prepare_with_entries(Some(&bundle), &bad_lib, &bad_rec, &entries).unwrap_err();
        assert!(
            err.contains(&blocked_parent.to_string_lossy().into_owned()),
            "{err}"
        );
        assert!(!bad_lib.exists());
    }

    #[test]
    fn update_preserves_edits_deletions_collisions_and_removed_files_across_versions() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path().join("user/examples");
        let record = temp.path().join("user/examples-record.json");

        // v1
        let v1 = temp.path().join("v1");
        let v1_entries = write_bundle(
            &v1,
            &[
                ("unchanged.blue", "orig-unchanged"),
                ("edited.blue", "orig-edited"),
                ("deleted.blue", "orig-deleted"),
                ("removed.blue", "orig-removed"),
                (NOTICE_FILE, "notice-v1"),
            ],
        );
        assert!(matches!(
            prepare_with_entries(Some(&v1), &library, &record, &v1_entries).unwrap(),
            PrepareOutcome::Ready(_)
        ));

        // User changes
        fs::write(library.join("edited.blue"), "user-edit").unwrap();
        fs::remove_file(library.join("deleted.blue")).unwrap();
        fs::write(library.join("collision.blue"), "user-own").unwrap();
        fs::write(library.join("extra.blue"), "user-extra").unwrap();

        // v2
        let v2 = temp.path().join("v2");
        let v2_entries = write_bundle(
            &v2,
            &[
                ("unchanged.blue", "v2-unchanged"),
                ("edited.blue", "v2-edited"),
                ("deleted.blue", "v2-deleted"),
                ("new.blue", "v2-new"),
                ("collision.blue", "v2-collision"),
                (NOTICE_FILE, "notice-v2"),
            ],
        );
        let PrepareOutcome::UpdateAvailable(pending) =
            prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap()
        else {
            panic!("expected UpdateAvailable for v2");
        };

        // Keep Current remembers declined v2 hash.
        record_decline(&pending).unwrap();
        assert!(matches!(
            prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap(),
            PrepareOutcome::Ready(_)
        ));
        assert_eq!(
            fs::read_to_string(library.join("unchanged.blue")).unwrap(),
            "orig-unchanged"
        );

        // v3 prompts again even though v2 was declined.
        let v3 = temp.path().join("v3");
        let v3_entries = write_bundle(
            &v3,
            &[
                ("unchanged.blue", "v3-unchanged"),
                ("edited.blue", "v3-edited"),
                ("deleted.blue", "v3-deleted"),
                ("new.blue", "v3-new"),
                ("collision.blue", "v3-collision"),
                (NOTICE_FILE, "notice-v3"),
            ],
        );
        let PrepareOutcome::UpdateAvailable(pending_v3) =
            prepare_with_entries(Some(&v3), &library, &record, &v3_entries).unwrap()
        else {
            panic!("expected UpdateAvailable for v3");
        };
        apply_update(&pending_v3).unwrap();

        assert_eq!(
            fs::read_to_string(library.join("unchanged.blue")).unwrap(),
            "v3-unchanged"
        );
        assert_eq!(
            fs::read_to_string(library.join("edited.blue")).unwrap(),
            "user-edit"
        );
        assert!(!library.join("deleted.blue").exists());
        assert_eq!(
            fs::read_to_string(library.join("new.blue")).unwrap(),
            "v3-new"
        );
        assert_eq!(
            fs::read_to_string(library.join("collision.blue")).unwrap(),
            "user-own"
        );
        assert_eq!(
            fs::read_to_string(library.join("removed.blue")).unwrap(),
            "orig-removed"
        );
        assert_eq!(
            fs::read_to_string(library.join("extra.blue")).unwrap(),
            "user-extra"
        );
        assert_eq!(
            fs::read_to_string(library.join(NOTICE_FILE)).unwrap(),
            "notice-v3"
        );

        let rec = read_saved_record(&record);
        assert_eq!(rec.bundle_hash, pending_v3.manifest.bundle_hash);
        assert_eq!(rec.declined_bundle_hash, None);
        assert!(!rec.files.contains_key("collision.blue"));
        assert!(!rec.files.contains_key("removed.blue"));
        assert_eq!(
            rec.files.get("deleted.blue").map(String::as_str),
            Some(sha256_hex(b"orig-deleted").as_str())
        );
        assert_eq!(
            rec.files.get("edited.blue").map(String::as_str),
            Some(sha256_hex(b"orig-edited").as_str())
        );

        // v4 still keeps deleted.blue deleted and edited.blue untouched.
        let v4 = temp.path().join("v4");
        let v4_entries = write_bundle(
            &v4,
            &[
                ("unchanged.blue", "v4-unchanged"),
                ("edited.blue", "v4-edited"),
                ("deleted.blue", "v4-deleted"),
                ("new.blue", "v4-new"),
                ("collision.blue", "v4-collision"),
                (NOTICE_FILE, "notice-v4"),
            ],
        );
        let PrepareOutcome::UpdateAvailable(pending_v4) =
            prepare_with_entries(Some(&v4), &library, &record, &v4_entries).unwrap()
        else {
            panic!("expected UpdateAvailable for v4");
        };
        apply_update(&pending_v4).unwrap();
        assert!(!library.join("deleted.blue").exists());
        assert_eq!(
            fs::read_to_string(library.join("edited.blue")).unwrap(),
            "user-edit"
        );
        assert_eq!(
            fs::read_to_string(library.join("collision.blue")).unwrap(),
            "user-own"
        );
        assert_eq!(
            fs::read_to_string(library.join("unchanged.blue")).unwrap(),
            "v4-unchanged"
        );
    }

    #[test]
    fn interrupted_update_finishes_cleanly_without_losing_user_changes() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path().join("user/examples");
        let record = temp.path().join("user/examples-record.json");
        let v1 = temp.path().join("v1");
        let v1_entries = write_bundle(
            &v1,
            &[("a.blue", "v1"), ("b.blue", "v1"), (NOTICE_FILE, "n1")],
        );
        prepare_with_entries(Some(&v1), &library, &record, &v1_entries).unwrap();

        // Simulate crash halfway through updating to v2: a.blue replaced, c.blue written, record still v1.
        fs::write(library.join("a.blue"), "v2").unwrap();
        fs::write(library.join("c.blue"), "v2-new").unwrap();
        // User edited b.blue and had a colliding d.blue.
        fs::write(library.join("b.blue"), "user-b").unwrap();
        fs::write(library.join("d.blue"), "user-d").unwrap();

        let v2 = temp.path().join("v2");
        let v2_entries = write_bundle(
            &v2,
            &[
                ("a.blue", "v2"),
                ("b.blue", "v2"),
                ("c.blue", "v2-new"),
                ("d.blue", "v2-d"),
                (NOTICE_FILE, "n2"),
            ],
        );
        let PrepareOutcome::UpdateAvailable(pending) =
            prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap()
        else {
            panic!("expected UpdateAvailable");
        };
        apply_update(&pending).unwrap();

        assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v2");
        assert_eq!(
            fs::read_to_string(library.join("b.blue")).unwrap(),
            "user-b"
        );
        assert_eq!(
            fs::read_to_string(library.join("c.blue")).unwrap(),
            "v2-new"
        );
        assert_eq!(
            fs::read_to_string(library.join("d.blue")).unwrap(),
            "user-d"
        );
        let rec = read_saved_record(&record);
        assert_eq!(rec.files.get("a.blue").unwrap(), &sha256_hex(b"v2"));
        assert_eq!(rec.files.get("c.blue").unwrap(), &sha256_hex(b"v2-new"));
        assert_eq!(rec.files.get("b.blue").unwrap(), &sha256_hex(b"v1"));
        assert!(!rec.files.contains_key("d.blue"));
    }

    #[test]
    fn corrupt_record_errors_and_leaves_library_untouched() {
        let temp = tempfile::tempdir().unwrap();
        let bundle = temp.path().join("bundle");
        let library = temp.path().join("user/examples");
        let record = temp.path().join("user/examples-record.json");
        let entries = write_bundle(&bundle, &[("a.blue", "v1"), (NOTICE_FILE, "n1")]);
        prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap();
        fs::write(&record, "{corrupt json").unwrap();
        let err = prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap_err();
        assert!(
            err.contains(&record.to_string_lossy().into_owned()),
            "{err}"
        );
        assert_eq!(fs::read_to_string(&record).unwrap(), "{corrupt json");
        assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v1");
    }

    #[test]
    fn missing_bundle_opens_valid_existing_library_or_errors() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path().join("user/examples");
        let record = temp.path().join("user/examples-record.json");
        let err = prepare(None, &library, &record).unwrap_err();
        assert_eq!(err, "No bundled Blue examples were found.");

        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("mine.blue"), "xml").unwrap();
        let PrepareOutcome::Ready(path) = prepare(None, &library, &record).unwrap() else {
            panic!("expected Ready when existing library has .blue file");
        };
        assert_eq!(path, library);
    }

    #[test]
    fn unsafe_relative_paths_are_rejected() {
        for bad in [
            "",
            "/etc/passwd",
            "\\windows\\system32",
            "foo\\bar.blue",
            "../escape.blue",
            "sub/../escape.blue",
            "./dot.blue",
            "C:/temp/a.blue",
            "C:relative.blue",
            "bad\0name.blue",
        ] {
            assert!(validate_relative_path(bad).is_err(), "accepted {bad:?}");
        }
        assert!(validate_relative_path("pieces/daveSeidel/01/a.blue").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_in_library_record_or_source_are_rejected_without_changes() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let outside = temp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.blue"), "secret").unwrap();

        let bundle = temp.path().join("bundle");
        let entries = write_bundle(&bundle, &[("a.blue", "v1"), (NOTICE_FILE, "n1")]);

        // 1. Symlink inside library_dir
        let lib1 = temp.path().join("lib1");
        let rec1 = temp.path().join("rec1.json");
        prepare_with_entries(Some(&bundle), &lib1, &rec1, &entries).unwrap();
        let bad_link = lib1.join("evil.blue");
        symlink(outside.join("secret.blue"), &bad_link).unwrap();
        let err = prepare_with_entries(Some(&bundle), &lib1, &rec1, &entries).unwrap_err();
        assert!(
            err.contains(&bad_link.to_string_lossy().into_owned()),
            "{err}"
        );
        assert_eq!(
            fs::read_to_string(outside.join("secret.blue")).unwrap(),
            "secret"
        );

        // 2. Symlinked library_dir
        let lib2 = temp.path().join("lib2");
        let rec2 = temp.path().join("rec2.json");
        symlink(&outside, &lib2).unwrap();
        let err = prepare_with_entries(Some(&bundle), &lib2, &rec2, &entries).unwrap_err();
        assert!(err.contains(&lib2.to_string_lossy().into_owned()), "{err}");

        // 3. Symlinked record_path
        let lib3 = temp.path().join("lib3");
        let rec3 = temp.path().join("rec3.json");
        symlink(outside.join("secret.blue"), &rec3).unwrap();
        let err = prepare_with_entries(Some(&bundle), &lib3, &rec3, &entries).unwrap_err();
        assert!(err.contains(&rec3.to_string_lossy().into_owned()), "{err}");
        assert!(!lib3.exists());

        // 4. Symlink in source_root
        let bad_bundle = temp.path().join("bad_bundle");
        fs::create_dir_all(&bad_bundle).unwrap();
        symlink(outside.join("secret.blue"), bad_bundle.join("a.blue")).unwrap();
        fs::write(bad_bundle.join(NOTICE_FILE), "n1").unwrap();
        let lib4 = temp.path().join("lib4");
        let rec4 = temp.path().join("rec4.json");
        let err = prepare_with_entries(Some(&bad_bundle), &lib4, &rec4, &entries).unwrap_err();
        assert!(err.contains("a.blue"), "{err}");
        assert!(!lib4.exists());
    }

    #[test]
    fn stale_pending_update_does_not_revert_completed_v2_record() {
        let temp = tempfile::tempdir().unwrap();
        let library = temp.path().join("user/examples");
        let record = temp.path().join("user/examples-record.json");

        let v1 = temp.path().join("v1");
        let v1_entries = write_bundle(&v1, &[("a.blue", "v1-a"), (NOTICE_FILE, "n1")]);
        prepare_with_entries(Some(&v1), &library, &record, &v1_entries).unwrap();

        let v2 = temp.path().join("v2");
        let v2_entries = write_bundle(&v2, &[("a.blue", "v2-a"), (NOTICE_FILE, "n2")]);
        let PrepareOutcome::UpdateAvailable(pending_a) =
            prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap()
        else {
            panic!("expected UpdateAvailable for window A");
        };
        let PrepareOutcome::UpdateAvailable(stale_pending) =
            prepare_with_entries(Some(&v2), &library, &record, &v2_entries).unwrap()
        else {
            panic!("expected UpdateAvailable for window B");
        };

        // Window A upgrades V1 -> V2.
        apply_update(&pending_a).unwrap();
        let v2_bytes = fs::read(&record).unwrap();
        let v2_record = read_saved_record(&record);
        assert_eq!(v2_record.bundle_hash, pending_a.manifest.bundle_hash);
        assert_eq!(v2_record.files.get("a.blue").unwrap(), &sha256_hex(b"v2-a"));

        // Window B's stale decline and apply are no-ops against the completed V2 record.
        assert_eq!(record_decline(&stale_pending).unwrap(), library);
        assert_eq!(fs::read(&record).unwrap(), v2_bytes);
        assert_eq!(apply_update(&stale_pending).unwrap(), library);
        assert_eq!(fs::read(&record).unwrap(), v2_bytes);

        // If Window A subsequently upgraded to V3, a stale V2 decline is a no-op and
        // a stale V2 apply errors without touching V3 files or record.
        let v3 = temp.path().join("v3");
        let v3_entries = write_bundle(&v3, &[("a.blue", "v3-a"), (NOTICE_FILE, "n3")]);
        let PrepareOutcome::UpdateAvailable(pending_v3) =
            prepare_with_entries(Some(&v3), &library, &record, &v3_entries).unwrap()
        else {
            panic!("expected UpdateAvailable for v3");
        };
        apply_update(&pending_v3).unwrap();
        let v3_bytes = fs::read(&record).unwrap();
        assert_eq!(record_decline(&stale_pending).unwrap(), library);
        assert_eq!(fs::read(&record).unwrap(), v3_bytes);
        let err = apply_update(&stale_pending).unwrap_err();
        assert!(err.contains("updated by another window"), "{err}");
        assert_eq!(fs::read(&record).unwrap(), v3_bytes);
        assert_eq!(fs::read_to_string(library.join("a.blue")).unwrap(), "v3-a");
    }

    #[test]
    fn non_regular_record_path_fails_before_creating_library() {
        let temp = tempfile::tempdir().unwrap();
        let bundle = temp.path().join("bundle");
        let library = temp.path().join("user/examples");
        let record = temp.path().join("user/examples-record.json");
        let entries = write_bundle(&bundle, &[("a.blue", "v1"), (NOTICE_FILE, "n1")]);
        fs::create_dir_all(&record).unwrap();

        let err = prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");
        assert!(!library.exists());
    }

    #[test]
    fn missing_record_with_colliding_file_for_subdir_returns_update_available() {
        let temp = tempfile::tempdir().unwrap();
        let bundle = temp.path().join("bundle");
        let library = temp.path().join("user/examples");
        let record = temp.path().join("user/examples-record.json");
        let entries = write_bundle(
            &bundle,
            &[("features/mixer.blue", "v1"), (NOTICE_FILE, "n1")],
        );
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("features"), "user file").unwrap();

        let outcome = prepare_with_entries(Some(&bundle), &library, &record, &entries).unwrap();
        assert!(
            matches!(outcome, PrepareOutcome::UpdateAvailable(_)),
            "expected UpdateAvailable, got {outcome:?}"
        );
        assert_eq!(
            fs::read_to_string(library.join("features")).unwrap(),
            "user file"
        );
    }

    #[test]
    fn app_bundle_detection_matches_macos_bundle_layout() {
        assert!(in_app_bundle(Path::new(
            "/Applications/Blue.app/Contents/MacOS/Blue"
        )));
        assert!(!in_app_bundle(Path::new("/tmp/blue3/target/debug/Blue")));
    }

    #[test]
    fn factory_catalog_matches_examples_and_all_blue_files_load() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut actual = BTreeSet::new();
        fn collect(base: &Path, dir: &Path, out: &mut BTreeSet<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                let meta = fs::symlink_metadata(&path).unwrap();
                assert!(
                    !is_symlink_or_reparse_point(&meta),
                    "unexpected symlink {}",
                    path.display()
                );
                if meta.file_type().is_dir() {
                    collect(base, &path, out);
                } else {
                    assert!(
                        meta.file_type().is_file(),
                        "non-regular file {}",
                        path.display()
                    );
                    let rel = path
                        .strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    if rel != NOTICE_FILE {
                        out.insert(rel);
                    }
                }
            }
        }
        collect(&root, &root, &mut actual);

        let catalog_lines: Vec<String> = EXAMPLE_CATALOG
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        let catalog_set: BTreeSet<String> = catalog_lines.iter().cloned().collect();
        assert_eq!(
            catalog_lines.len(),
            catalog_set.len(),
            "duplicate catalog entry"
        );
        assert_eq!(
            catalog_set, actual,
            "assets/examples.txt does not match examples/"
        );
        assert_eq!(catalog_set.len(), 107);

        let notices = fs::read_to_string(root.join(NOTICE_FILE)).unwrap();
        assert!(notices.contains("Gyre"), "missing Gyre notice");
        assert!(notices.contains("CC BY-NC 3.0"), "missing Gyre license");
        assert!(notices.contains("Triune"), "missing Triune notice");
        assert!(
            notices.contains("CC BY-NC-SA 3.0"),
            "missing Triune license"
        );

        let mut loaded_blue = 0usize;
        for rel in &catalog_set {
            let rel_path = validate_relative_path(rel).unwrap();
            let full = root.join(&rel_path);
            assert!(
                fs::symlink_metadata(&full).unwrap().file_type().is_file(),
                "missing regular file {rel}"
            );
            if rel.ends_with(".blue") {
                let xml = fs::read_to_string(&full)
                    .unwrap_or_else(|e| panic!("failed to read {rel}: {e}"));
                let mut doc = blue_data::project::ProjectDocument::default();
                let report = doc.load_xml(&xml, rel, "example-test");
                assert!(report.ok, "failed to load {rel}: {:?}", report.diagnostics);
                loaded_blue += 1;
            }
        }
        assert_eq!(loaded_blue, 67);
    }

    #[test]
    fn bundled_root_skips_cargo_target_examples_dir_and_uses_dev_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let target_debug = dir.path().join("target").join("debug");
        let cargo_examples = target_debug.join("examples");
        fs::create_dir_all(&cargo_examples).unwrap();
        fs::write(cargo_examples.join("phase104_executor_probe"), b"bin").unwrap();
        let exe = target_debug.join("Blue");

        let fallback = dir.path().join("repo").join("examples");
        fs::create_dir_all(&fallback).unwrap();
        fs::write(fallback.join(NOTICE_FILE), b"notices").unwrap();

        assert_eq!(
            bundled_root_from(Some(&exe), Some(fallback.clone())),
            Some(fallback.clone())
        );

        // When adjacent examples/ actually contains THIRD_PARTY_NOTICES.md, prefer it.
        fs::write(cargo_examples.join(NOTICE_FILE), b"bundled").unwrap();
        assert_eq!(
            bundled_root_from(Some(&exe), Some(fallback)),
            Some(cargo_examples)
        );
    }

    #[test]
    fn migration_preserves_flat_edits_and_ignores_electron_generations() {
        for old in ["Blue", "blue-gpui", "none"] {
            let temp = tempfile::tempdir().unwrap();
            let blue = temp.path().join("Blue");
            let bundle = temp.path().join("bundle");
            let entries = write_bundle(&bundle, &[("a.blue", "original"), ("b.blue", "original")]);
            let legacy = temp.path().join(old);
            let flat = legacy.join("examples");
            if old != "none" {
                prepare_with_entries(
                    Some(&bundle),
                    &flat,
                    &legacy.join("examples-record.json"),
                    &entries,
                )
                .unwrap();
                fs::write(flat.join("a.blue"), "edited").unwrap();
                fs::remove_file(flat.join("b.blue")).unwrap();
                write_bundle(&flat, &[("mine/c.blue", "mine")]);
            }
            let electron = blue.join("examples");
            write_bundle(
                &electron,
                &[
                    ("current/content/a.blue", "beta example"),
                    ("backup-123456/a.blue", "backup"),
                    ("backup-mine.blue", "user"),
                    ("staging-mine.files/input.wav", "recording"),
                    ("operation.json", "journal"),
                ],
            );
            let lib = blue.join("desktop/examples");
            let record = blue.join("desktop/examples-record.json");
            prepare_with_entries(Some(&bundle), &lib, &record, &entries).unwrap();
            assert!(!lib.join("current").exists());
            assert!(!lib.join("backup-123456").exists());
            if old == "Blue" {
                assert!(lib.join("backup-mine.blue").is_file());
                assert!(lib.join("staging-mine.files/input.wav").is_file());
            }
            assert!(!lib.join("operation.json").exists());
            assert_eq!(
                fs::read(electron.join("current/content/a.blue")).unwrap(),
                b"beta example"
            );
            if old != "none" {
                assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"edited");
                assert_eq!(fs::read(lib.join("mine/c.blue")).unwrap(), b"mine");
                assert!(!lib.join("b.blue").exists());
                fs::write(lib.join("a.blue"), "new edit").unwrap();
                assert_eq!(fs::read(flat.join("a.blue")).unwrap(), b"edited");
                fs::rename(&lib, temp.path().join("moved")).unwrap();
                let mut updated = read_record(&record).unwrap().unwrap();
                updated.declined_bundle_hash = Some("a".repeat(64));
                write_record(&record, &updated).unwrap();
                assert!(matches!(
                    prepare_with_entries(Some(&bundle), &lib, &record, &entries).unwrap(),
                    PrepareOutcome::Missing(_)
                ));
                assert!(!lib.exists());
                assert_eq!(read_record(&record).unwrap(), Some(updated));
                let PrepareOutcome::Missing(missing) =
                    prepare_with_entries(Some(&bundle), &lib, &record, &entries).unwrap()
                else {
                    panic!()
                };
                assert_eq!(missing.previous_folder(), Some(flat.as_path()));
                assert!(missing.can_install());
                let choice = if old == "Blue" {
                    Choice::Restore
                } else {
                    Choice::Fresh
                };
                missing.stage(choice).unwrap().publish().unwrap();
                if old == "Blue" {
                    assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"edited");
                    assert_eq!(fs::read(lib.join("mine/c.blue")).unwrap(), b"mine");
                    assert!(!lib.join("b.blue").exists());
                } else {
                    assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"original");
                    assert_eq!(fs::read(lib.join("b.blue")).unwrap(), b"original");
                    assert!(!lib.join("mine/c.blue").exists());
                }
                fs::write(lib.join("a.blue"), "after recovery").unwrap();
                assert!(matches!(
                    prepare_with_entries(Some(&bundle), &lib, &record, &entries).unwrap(),
                    PrepareOutcome::Ready(_)
                ));
                assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"after recovery");
                assert_eq!(
                    fs::read(temp.path().join("moved/a.blue")).unwrap(),
                    b"new edit"
                );
                assert_eq!(fs::read(flat.join("a.blue")).unwrap(), b"edited");
                assert_eq!(
                    fs::read(electron.join("current/content/a.blue")).unwrap(),
                    b"beta example"
                );
                assert_eq!(
                    fs::read(electron.join("operation.json")).unwrap(),
                    b"journal"
                );
                assert!(!lib.join("current").exists());
                assert!(!lib.join("backup-123456").exists());
                assert!(!lib.join("operation.json").exists());
            } else {
                assert_eq!(fs::read(lib.join("a.blue")).unwrap(), b"original");
            }
        }
    }

    fn missing_example_locations(root: &Path) -> Locations {
        let blue = root.join("Blue");
        let locations = Locations {
            bundled: None,
            library: blue.join("desktop/examples"),
            record: blue.join("desktop/examples-record.json"),
        };
        let mut baseline = LibraryRecord {
            version: RECORD_VERSION,
            bundle_hash: "old".into(),
            declined_bundle_hash: None,
            files: BTreeMap::new(),
        };
        write_record(&blue.join("examples-record.json"), &baseline).unwrap();
        baseline.bundle_hash = "desktop".into();
        write_record(&locations.record, &baseline).unwrap();
        locations
    }

    #[test]
    fn missing_examples_only_offer_existing_sources_and_ignore_electron_content() {
        let temp = tempfile::tempdir().unwrap();
        let paths = missing_example_locations(temp.path());
        let before = fs::read(&paths.record).unwrap();
        let bundle = temp.path().join("bundle");
        let entries = write_bundle(&bundle, &[("a.blue", "fresh")]);
        let electron = temp.path().join("Blue/examples/current/content");
        for generation in [false, true] {
            if generation {
                write_bundle(&electron, &[("mine.blue", "previous")]);
            }
            assert!(prepare(None, &paths.library, &paths.record).is_err());
            let PrepareOutcome::Missing(missing) =
                prepare_with_entries(Some(&bundle), &paths.library, &paths.record, &entries)
                    .unwrap()
            else {
                panic!()
            };
            assert!(missing.previous_folder().is_none());
            assert!(missing.can_install());
            assert!(missing.clone().stage(Choice::Restore).is_err());
            assert!(!paths.library.exists());
            assert_eq!(fs::read(&paths.record).unwrap(), before);
            if generation {
                missing.stage(Choice::Fresh).unwrap().publish().unwrap();
                assert_eq!(fs::read(paths.library.join("a.blue")).unwrap(), b"fresh");
                assert_eq!(fs::read(electron.join("mine.blue")).unwrap(), b"previous");
                assert!(!paths.library.join("current").exists());
            }
        }
    }

    #[test]
    fn missing_examples_choose_the_usable_second_profile_but_require_consent_for_either_conflict() {
        for generation in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let paths = missing_example_locations(temp.path());
            let first = temp.path().join("Blue/examples-record.json");
            let electron = temp.path().join("Blue/examples/current/content");
            let second = temp.path().join("blue-gpui");
            let flat = second.join("examples");
            let mut previous = read_saved_record(&paths.record);
            if generation {
                write_bundle(&electron, &[("mine.blue", "previous")]);
                // The first record matches but the second conflicts.
                write_record(&first, &previous).unwrap();
                previous.bundle_hash = "second".into();
            }
            write_record(&second.join("examples-record.json"), &previous).unwrap();
            write_bundle(&flat, &[("mine.blue", "edited")]);
            let PrepareOutcome::Missing(missing) =
                prepare(None, &paths.library, &paths.record).unwrap()
            else {
                panic!()
            };
            assert_eq!(missing.previous_folder(), Some(flat.as_path()));
            assert!(!paths.library.exists());
            missing.stage(Choice::Restore).unwrap().publish().unwrap();
            assert_eq!(read_saved_record(&paths.record), previous);
            assert_eq!(
                fs::read(paths.library.join("mine.blue")).unwrap(),
                b"edited"
            );
            assert_eq!(fs::read(flat.join("mine.blue")).unwrap(), b"edited");
            if generation {
                assert_eq!(fs::read(electron.join("mine.blue")).unwrap(), b"previous");
                assert!(!paths.library.join("current").exists());
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn missing_examples_reject_bundle_symlink_swaps_even_with_the_same_bytes() {
        for rel in ["bundle", "bundle/group", "bundle/group/a.blue"] {
            let temp = tempfile::tempdir().unwrap();
            let paths = missing_example_locations(temp.path());
            let before = fs::read(&paths.record).unwrap();
            let bundle = temp.path().join("bundle");
            let entries = write_bundle(&bundle, &[("group/a.blue", "fresh")]);
            let PrepareOutcome::Missing(missing) =
                prepare_with_entries(Some(&bundle), &paths.library, &paths.record, &entries)
                    .unwrap()
            else {
                panic!()
            };
            let source = temp.path().join(rel);
            let moved = temp.path().join("moved");
            fs::rename(&source, &moved).unwrap();
            std::os::unix::fs::symlink(&moved, &source).unwrap();
            assert!(
                matches!(missing.stage(Choice::Fresh), Err(error) if error.contains("symlink"))
            );
            assert!(!paths.library.exists());
            assert_eq!(fs::read(&paths.record).unwrap(), before);
        }
    }

    #[test]
    fn missing_examples_refuse_stale_inputs_and_competing_destination() {
        let temp = tempfile::tempdir().unwrap();
        let paths = missing_example_locations(temp.path());
        let original = temp.path().join("Blue/examples/a.blue");
        write_bundle(original.parent().unwrap(), &[("a.blue", "user")]);
        let inspect = || {
            let PrepareOutcome::Missing(missing) =
                prepare(None, &paths.library, &paths.record).unwrap()
            else {
                panic!()
            };
            assert!(!missing.can_install());
            missing
        };
        let pending = inspect();
        fs::write(&original, "edited").unwrap();
        assert!(pending.stage(Choice::Restore).is_err());
        let staged = inspect().stage(Choice::Restore).unwrap();
        let mut changed = read_saved_record(&paths.record);
        changed.bundle_hash = "another window".into();
        write_record(&paths.record, &changed).unwrap();
        assert!(staged.publish().is_err());
        assert!(!paths.library.exists());

        let pending = inspect();
        let older = temp.path().join("Blue/examples-record.json");
        changed.declined_bundle_hash = Some("legacy change".into());
        write_record(&older, &changed).unwrap();
        assert!(pending.stage(Choice::Restore).is_err());
        let staged = inspect().stage(Choice::Restore).unwrap();
        write_bundle(&paths.library, &[("mine.blue", "competing save")]);
        assert!(staged.publish().is_err());
        assert_eq!(
            fs::read(paths.library.join("mine.blue")).unwrap(),
            b"competing save"
        );
        assert!(!paths.library.join("a.blue").exists());
        assert_eq!(fs::read(original).unwrap(), b"edited");
        assert_eq!(read_saved_record(&older), changed);
        assert_eq!(
            read_saved_record(&paths.record).bundle_hash,
            "another window"
        );
    }

    #[gpui::test]
    fn missing_examples_prompt_cancels_and_rejects_a_replaced_window(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::test_support::{init, open};
        use crate::workbench::files::{ExampleLibraryOverride, set_example_library_override};
        use gpui::{AppContext as _, component::Root};
        let temp = tempfile::tempdir().unwrap();
        let paths = missing_example_locations(temp.path());
        let before = fs::read(&paths.record).unwrap();
        write_bundle(&temp.path().join("Blue/examples"), &[("mine.blue", "user")]);
        init(cx);
        cx.update(|cx| {
            set_example_library_override(
                ExampleLibraryOverride {
                    bundled: None,
                    library: paths.library.clone(),
                    record: paths.record.clone(),
                },
                cx,
            )
        });
        let (_, mut view) = open(cx, crate::parse_input(std::iter::empty()).unwrap());
        view.dispatch_action(crate::OpenExample);
        view.run_until_parked();
        assert_eq!(cx.pending_prompt().unwrap().0, "Examples Folder Missing");
        cx.simulate_prompt_answer("Cancel");
        view.run_until_parked();
        assert!(!cx.did_prompt_for_paths());
        assert!(!paths.library.exists());
        assert_eq!(fs::read(&paths.record).unwrap(), before);
        view.dispatch_action(crate::OpenExample);
        view.run_until_parked();
        view.update(|window, cx| {
            let welcome = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
            window.replace_root(cx, |window, cx| Root::new(welcome, window, cx));
        });
        cx.simulate_prompt_answer("Restore Previous Examples");
        view.run_until_parked();
        assert!(!cx.did_prompt_for_paths());
        assert!(!paths.library.exists());
        assert_eq!(fs::read(&paths.record).unwrap(), before);
        let (_, mut next) = open(cx, crate::parse_input(std::iter::empty()).unwrap());
        next.dispatch_action(crate::OpenExample);
        next.run_until_parked();
        cx.simulate_prompt_answer("Restore Previous Examples");
        next.run_until_parked();
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| None);
        next.run_until_parked();
        assert_eq!(fs::read(paths.library.join("mine.blue")).unwrap(), b"user");
    }
    #[test]
    fn competing_lock_and_edits_during_staging_prevent_publication() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let record = root.join("record.json");
        let guard = lock_library(&record).unwrap();
        assert!(
            prepare(None, &root, &record)
                .unwrap_err()
                .contains("Cannot lock")
        );
        drop(guard);
        let src = root.join("bundle");
        let dest = root.join("a.blue");
        fs::write(&src, "update").unwrap();
        fs::write(&dest, "original").unwrap();
        for replacement in [Some("edited"), None] {
            let staged = stage_example(&src, &dest, &sha256_hex(b"update")).unwrap();
            match replacement {
                Some(text) => fs::write(&dest, text).unwrap(),
                None => fs::remove_file(&dest).unwrap(),
            }
            assert!(replace_unchanged(staged, &root, &dest, &sha256_hex(b"original")).is_err());
            assert_eq!(fs::read_to_string(&dest).ok().as_deref(), replacement);
        }
    }

    #[test]
    fn default_locations_use_blue_config_dir() {
        if config_dir().is_some() {
            let locations = default_locations().unwrap();
            assert!(
                locations
                    .library
                    .ends_with(Path::new("Blue/desktop/examples"))
            );
            assert!(
                locations
                    .record
                    .ends_with(Path::new("Blue/desktop/examples-record.json"))
            );
        }
    }
}
