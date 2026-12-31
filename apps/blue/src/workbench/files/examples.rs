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
mod tests;
