//! Legacy Java XML import/export, automatic migration, and atomic export publication
//! matching `packages/blue-data/src/libraries/legacy-library-codec.ts`,
//! `packages/blue-app/src/main/unified-library/import-export-service.ts`,
//! and `rust/libraries/exchange.ts`.
use super::{
    payload::{
        MAX_XML_BYTES, MAX_XML_NODES, classify_element, iso_now, sha256_hex, stable_text_hash,
        uuid_v4,
    },
    recovery::companion_files,
    repository::{LegacyDocumentPlan, LegacyTreeNode, Repository},
    state::{MigrationStateStore, truncate_chars},
};
use crate::libraries::{
    Error, ExportOutput, ExportPreview, ExportScope, ImportDiagnostic, ImportFolderChoice,
    ImportFolderConflict, ImportPreview, ImportResult, ImportSource, ImportStatus, LibraryType,
    NodeKind, Profile, SupportStatus,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MANUAL_PREVIEW_TTL_MS: u64 = 5 * 60_000;
const SQLITE_HEADER: &[u8] = b"SQLite format 3\0";

#[derive(Clone, Copy)]
struct FormatDescriptor {
    library_type: LibraryType,
    file_name: &'static str,
    root_element: &'static str,
    category_element: &'static str,
    leaf_element: &'static str,
    categories_first: bool,
}

const FORMATS: [FormatDescriptor; 4] = [
    FormatDescriptor {
        library_type: LibraryType::Instrument,
        file_name: "userInstrumentLibrary.xml",
        root_element: "instrumentLibrary",
        category_element: "instrumentCategory",
        leaf_element: "instrument",
        categories_first: true,
    },
    FormatDescriptor {
        library_type: LibraryType::Udo,
        file_name: "udoLibrary.xml",
        root_element: "udoLibrary",
        category_element: "udoCategory",
        leaf_element: "udo",
        categories_first: true,
    },
    FormatDescriptor {
        library_type: LibraryType::SoundObject,
        file_name: "soundObjectLibrary.xml",
        root_element: "soundObjectLibrary",
        category_element: "category",
        leaf_element: "soundObject",
        categories_first: false,
    },
    FormatDescriptor {
        library_type: LibraryType::Effect,
        file_name: "effectsLibrary.xml",
        root_element: "effectsLibrary",
        category_element: "effectCategory",
        leaf_element: "effect",
        categories_first: true,
    },
];

fn descriptor_for_type(kind: LibraryType) -> FormatDescriptor {
    FORMATS
        .into_iter()
        .find(|f| f.library_type == kind)
        .expect("all library types registered")
}

fn descriptor_for_root(root_name: &str) -> Result<FormatDescriptor, Error> {
    FORMATS
        .into_iter()
        .find(|f| f.root_element == root_name)
        .ok_or_else(|| Error::Rejected(format!("Unsupported legacy library root: {root_name}")))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn read_regular_file(path: &Path) -> Result<Vec<u8>, Error> {
    let meta = fs::symlink_metadata(path)
        .map_err(|_| Error::Rejected("Library imports require regular source files.".into()))?;
    if !meta.file_type().is_file() {
        return Err(Error::Rejected(
            "Library imports require regular source files.".into(),
        ));
    }
    if meta.len() > MAX_XML_BYTES as u64 {
        return Err(Error::Rejected(
            "Library import file exceeds the 16 MiB limit.".into(),
        ));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    File::open(path)
        .map_err(Error::Io)?
        .take(MAX_XML_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::Io)?;
    if bytes.len() > MAX_XML_BYTES {
        return Err(Error::Rejected(
            "Library import file exceeds the 16 MiB limit.".into(),
        ));
    }
    Ok(bytes)
}

// Match String.trim() in Electron's XML shape and boolean checks.
fn trim_xml_token(text: &str) -> &str {
    text.trim_matches(|ch: char| ch == '\u{feff}' || (ch.is_whitespace() && ch != '\u{85}'))
}

fn validate_container_text(node: roxmltree::Node<'_, '_>) -> Result<(), Error> {
    if node.tag_name().namespace().is_some()
        || node.namespaces().next().is_some()
        || node.attributes().any(|a| a.namespace().is_some())
    {
        return Err(Error::Rejected(
            "Unexpected library container namespace.".into(),
        ));
    }
    if node
        .children()
        .filter(|child| child.is_text())
        .any(|child| {
            child
                .text()
                .is_some_and(|text| !trim_xml_token(text).is_empty())
        })
    {
        return Err(Error::Rejected(format!(
            "Container <{}> contains meaningful direct text.",
            node.tag_name().name()
        )));
    }
    Ok(())
}

fn parse_xml_bool(value: &str) -> Result<bool, Error> {
    match trim_xml_token(value) {
        token if token.eq_ignore_ascii_case("true") => Ok(true),
        token if token.eq_ignore_ascii_case("false") => Ok(false),
        other => Err(Error::Rejected(format!(
            "Invalid boolean value for @isRoot: {other}"
        ))),
    }
}

// Java Library.loadLibrary requires a category root. Only its recursive
// loadLibraryItem accepts these alternate folder names (3ca3f405).
fn nested_category(desc: FormatDescriptor, tag: &str) -> bool {
    tag == desc.category_element
        || (desc.library_type == LibraryType::SoundObject
            && matches!(tag, "instrumentCategory" | "effectCategory" | "udoCategory"))
}

fn check_category_depth(desc: FormatDescriptor, depth: usize) -> Result<(), Error> {
    // The XML node budget alone still permits a very deep chain. Keep the
    // import plan and export walk within the same recursive call budget.
    if desc.library_type == LibraryType::SoundObject && depth > 128 {
        return Err(Error::Rejected(
            "SoundObject category depth exceeds 128.".into(),
        ));
    }
    Ok(())
}

fn validate_category(
    node: roxmltree::Node<'_, '_>,
    desc: FormatDescriptor,
    depth: usize,
) -> Result<(), Error> {
    check_category_depth(desc, depth)?;
    for attr in node.attributes() {
        let name = attr.name();
        let allowed = if desc.library_type == LibraryType::SoundObject {
            name == "categoryName"
        } else {
            name == "categoryName" || name == "isRoot"
        };
        if !allowed {
            return Err(Error::Rejected(format!(
                "Unexpected attribute @{name} on <{}>.",
                node.tag_name().name()
            )));
        }
    }
    validate_container_text(node)?;
    let name = node
        .attribute("categoryName")
        .filter(|s| !trim_xml_token(s).is_empty())
        .ok_or_else(|| Error::Rejected("Library category requires a nonempty name.".into()))?;
    // SQLite display names trim whitespace. Refuse names either client
    // would change, before comparing them with existing merge targets.
    if depth > 1
        && desc.library_type == LibraryType::SoundObject
        && (super::payload::validate_display_name(name)? != name || trim_xml_token(name) != name)
    {
        return Err(Error::Rejected(
            "SoundObject folder name would change during import.".into(),
        ));
    }
    if let Some(flag) = node.attribute("isRoot")
        && parse_xml_bool(flag)? != (depth == 1)
    {
        return Err(Error::Rejected(
            "Category root flag disagrees with its structural position.".into(),
        ));
    }
    for child in node.children().filter(|c| c.is_element()) {
        let name = child.tag_name().name();
        if nested_category(desc, name) {
            validate_category(child, desc, depth + 1)?;
        } else if name == desc.leaf_element && child.tag_name().namespace().is_none() {
            // Leaf contents are owned by classify_element / retained verbatim.
        } else {
            return Err(Error::Rejected(format!(
                "Unexpected element <{name}> inside <{}>.",
                node.tag_name().name()
            )));
        }
    }
    Ok(())
}

fn parse_legacy_source(source_path: &Path) -> (String, Result<LegacyDocumentPlan, Error>) {
    let bytes = match read_regular_file(source_path) {
        Ok(b) => b,
        Err(err) => return (String::new(), Err(err)),
    };
    let source_hash = sha256_hex(&bytes);
    let text = match std::str::from_utf8(&bytes) {
        Ok(s) => s,
        Err(_) => {
            return (
                source_hash,
                Err(Error::Rejected(
                    "Library XML must contain valid UTF-8.".into(),
                )),
            );
        }
    };
    let label = source_path.to_string_lossy();
    let plan = parse_legacy_xml(text, &label, &source_hash);
    (source_hash, plan)
}

fn parse_legacy_xml(
    text: &str,
    source_label: &str,
    _file_sha256: &str,
) -> Result<LegacyDocumentPlan, Error> {
    if text.contains('\0') {
        return Err(Error::Rejected(
            "Library XML contains a null character.".into(),
        ));
    }
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES,
            ..Default::default()
        },
    )
    .map_err(|err| Error::Rejected(format!("Invalid XML at {}: {}", err.pos(), err)))?;
    let root = doc.root_element();
    let desc = descriptor_for_root(root.tag_name().name())?;
    if root.attributes().next().is_some() {
        return Err(Error::Rejected(format!(
            "Unexpected attribute on <{}>.",
            desc.root_element
        )));
    }
    validate_container_text(root)?;
    let mut root_categories = root
        .children()
        .filter(|c| c.is_element() && c.tag_name().name() == desc.category_element);
    let category = root_categories.next().ok_or_else(|| {
        Error::Rejected(format!("Missing {} root category", desc.category_element))
    })?;
    if root_categories.next().is_some()
        || root
            .children()
            .any(|c| c.is_element() && c.tag_name().name() != desc.category_element)
    {
        return Err(Error::Rejected(format!(
            "Unexpected elements under <{}>.",
            desc.root_element
        )));
    }
    validate_category(category, desc, 1)?;

    let mut diagnostics = Vec::new();
    let mut folder_count = 0u64;
    let mut item_count = 0u64;
    let mut unsupported_count = 0u64;

    #[allow(clippy::too_many_arguments)]
    fn parse_folder(
        desc: FormatDescriptor,
        source_text: &str,
        source_label: &str,
        node: roxmltree::Node<'_, '_>,
        path: &str,
        diagnostics: &mut Vec<Value>,
        folder_count: &mut u64,
        item_count: &mut u64,
        unsupported_count: &mut u64,
    ) -> Result<Vec<LegacyTreeNode>, Error> {
        let mut children = Vec::new();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for (source_index, child) in node.children().filter(|c| c.is_element()).enumerate() {
            let source_index = source_index as i64;
            let tag = child.tag_name().name();
            let count = counts.entry(tag).or_insert(0);
            *count += 1;
            let child_path = format!("{path}/{tag}[{count}]");
            if nested_category(desc, tag) {
                *folder_count += 1;
                let name = child
                    .attribute("categoryName")
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{} Library", desc.library_type.as_str()));
                let nested = parse_folder(
                    desc,
                    source_text,
                    source_label,
                    child,
                    &child_path,
                    diagnostics,
                    folder_count,
                    item_count,
                    unsupported_count,
                )?;
                children.push(LegacyTreeNode::Folder {
                    name,
                    source_index,
                    children: nested,
                });
            } else if tag == desc.leaf_element {
                *item_count += 1;
                let raw_xml = &source_text[child.range()];
                let payload =
                    classify_element(desc.library_type, child, raw_xml, source_label, &child_path)?;
                if payload.support_status == SupportStatus::Unsupported {
                    *unsupported_count += 1;
                }
                diagnostics.extend(payload.diagnostics.clone());
                let display_name = payload
                    .embedded_name
                    .clone()
                    .unwrap_or_else(|| format!("Unsupported {}", desc.library_type.as_str()));
                children.push(LegacyTreeNode::Item {
                    display_name,
                    source_index,
                    payload: Box::new(payload),
                });
            }
        }
        Ok(children)
    }

    let root_name = category
        .attribute("categoryName")
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} Library", desc.library_type.as_str()));
    let root_path = format!("/{}/{}[1]", desc.root_element, desc.category_element);
    let children = parse_folder(
        desc,
        text,
        source_label,
        category,
        &root_path,
        &mut diagnostics,
        &mut folder_count,
        &mut item_count,
        &mut unsupported_count,
    )?;

    Ok(LegacyDocumentPlan {
        library_type: desc.library_type,
        root_name,
        children,
        folder_count,
        item_count,
        unsupported_count,
        diagnostics,
        source_raw_hash: stable_text_hash(text),
    })
}

fn diagnostics_from_values(values: &[Value]) -> Vec<ImportDiagnostic> {
    values
        .iter()
        .filter_map(|v| serde_json::from_value::<ImportDiagnostic>(v.clone()).ok())
        .collect()
}

pub(super) fn run_automatic_migration(
    repo: &mut Repository,
    legacy_dir: &Path,
    state_store: &MigrationStateStore,
) -> Result<(), Error> {
    let started_at = iso_now();
    let (content_revision, counts) = repo.get_snapshot()?;
    let item_count = counts.instrument + counts.udo + counts.sound_object + counts.effect;
    let has_user_content = item_count > 0 || content_revision > 0;
    let state = state_store.load();

    if has_user_content && state.legacy_migration_state == "never" && state.attempt_status == "idle"
    {
        state_store.finish_attempt("skipped", "noSources", None, None, None)?;
        return Ok(());
    }
    if !state.should_run_automatic_migration(if has_user_content {
        item_count.max(1)
    } else {
        0
    }) {
        return Ok(());
    }

    let available: Vec<FormatDescriptor> = FORMATS
        .into_iter()
        .filter(|desc| legacy_dir.join(desc.file_name).exists())
        .collect();
    state_store.begin_attempt(&started_at)?;
    if available.is_empty() {
        state_store.finish_attempt("skipped", "noSources", None, None, None)?;
        return Ok(());
    }

    let batch_id = uuid_v4()?;
    repo.start_import_batch(&batch_id, "automatic", available.len(), &started_at, None)?;

    let mut imported_sources = 0u64;
    let mut failed_sources = 0u64;
    let mut folders = 0u64;
    let mut items = 0u64;
    let mut unsupported = 0u64;
    let mut source_reports = Vec::new();

    for desc in FORMATS {
        let source_path = legacy_dir.join(desc.file_name);
        let backup_path = {
            let mut os = source_path.as_os_str().to_owned();
            os.push("~");
            PathBuf::from(os)
        };
        let backup_available = backup_path.exists();
        let source_str = source_path.to_string_lossy().into_owned();
        if !source_path.exists() {
            source_reports.push(json!({
                "libraryType": desc.library_type.as_str(),
                "sourcePath": source_str,
                "status": "absent",
                "folderCount": 0,
                "itemCount": 0,
                "unsupportedCount": 0,
                "backupAvailable": backup_available,
            }));
            continue;
        }
        let source_id = uuid_v4()?;
        let (source_hash, parsed) = parse_legacy_source(&source_path);
        let import_outcome = parsed.and_then(|plan| {
            if plan.library_type != desc.library_type {
                return Err(Error::Rejected(
                    "Library type does not match the source filename".into(),
                ));
            }
            let res = repo.import_legacy_document(
                &batch_id,
                &source_id,
                &source_str,
                "primary",
                &plan,
                false,
                &HashMap::new(),
                None,
            )?;
            Ok((plan, res))
        });
        match import_outcome {
            Ok((plan, res)) => {
                imported_sources += 1;
                folders += res.folder_count;
                items += res.item_count;
                unsupported += res.unsupported_count;
                source_reports.push(json!({
                    "libraryType": desc.library_type.as_str(),
                    "sourcePath": source_str,
                    "status": "imported",
                    "diagnostics": plan.diagnostics,
                    "folderCount": res.folder_count,
                    "itemCount": res.item_count,
                    "unsupportedCount": res.unsupported_count,
                    "backupAvailable": backup_available,
                }));
            }
            Err(err) => {
                failed_sources += 1;
                let msg = truncate_chars(&err.to_string(), 1000);
                let hash_opt = (!source_hash.is_empty()).then_some(source_hash.as_str());
                let status = if backup_available {
                    "backupOffered"
                } else {
                    "failed"
                };
                repo.record_import_source_failure(
                    &batch_id,
                    &source_id,
                    &source_str,
                    "primary",
                    Some(desc.library_type),
                    hash_opt,
                    status,
                    &msg,
                )?;
                source_reports.push(json!({
                    "libraryType": desc.library_type.as_str(),
                    "sourcePath": source_str,
                    "status": "failed",
                    "folderCount": 0,
                    "itemCount": 0,
                    "unsupportedCount": 0,
                    "error": msg,
                    "backupAvailable": backup_available,
                }));
            }
        }
    }

    let (batch_status, result_kind, legacy_state) = if imported_sources > 0 {
        if failed_sources > 0 {
            ("partial", "partial", "completed")
        } else {
            ("completed", "complete", "completed")
        }
    } else {
        ("failed", "pipelineFailure", "failed")
    };
    let completed_at = iso_now();
    let counts_json = json!({
        "folders": folders,
        "items": items,
        "unsupported": unsupported,
        "importedSources": imported_sources,
        "failedSources": failed_sources,
    })
    .to_string();
    let report_json = json!({ "sources": source_reports }).to_string();
    repo.finish_import_batch(
        &batch_id,
        batch_status,
        &completed_at,
        &counts_json,
        &report_json,
    )?;
    let err_msg = if failed_sources > 0 {
        Some(format!(
            "{failed_sources} source{} failed.",
            if failed_sources == 1 { "" } else { "s" }
        ))
    } else {
        None
    };
    state_store.finish_attempt(
        legacy_state,
        result_kind,
        Some(&batch_id),
        err_msg.as_deref(),
        Some(&completed_at),
    )?;
    Ok(())
}

struct PendingImportSource {
    preview: ImportSource,
    plan: Option<LegacyDocumentPlan>,
    folder_resolution_keys: HashMap<String, String>,
}

struct ImportReview {
    preview_token: String,
    expires_at: u64,
    content_revision: u64,
    sources: Vec<PendingImportSource>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TargetState {
    resolved: PathBuf,
    fingerprint: Option<String>,
}

struct ExportReview {
    preview_token: String,
    content_revision: u64,
    scope: ExportScope,
    destination: PathBuf,
    outputs: Vec<ExportOutput>,
    targets: Vec<TargetState>,
    content_hashes: Vec<String>,
}

pub(super) struct ExchangeState {
    import_review: Option<ImportReview>,
    export_review: Option<ExportReview>,
}

impl ExchangeState {
    pub(super) fn new() -> Self {
        Self {
            import_review: None,
            export_review: None,
        }
    }

    pub(super) fn preview_import(
        &mut self,
        repo: &Repository,
        paths: &[PathBuf],
    ) -> Result<ImportPreview, Error> {
        self.import_review = None;
        if paths.is_empty() {
            return Err(Error::Rejected(
                "Choose at least one library source.".into(),
            ));
        }
        for path in paths {
            if !path.is_absolute() {
                return Err(Error::Configuration(
                    "Library file requires an absolute path".into(),
                ));
            }
            let meta = fs::symlink_metadata(path).map_err(|_| {
                Error::Rejected("Library imports require regular source files.".into())
            })?;
            if !meta.file_type().is_file() {
                return Err(Error::Rejected(
                    "Library imports require regular source files.".into(),
                ));
            }
        }
        let content_revision = repo.get_content_revision()?;
        let mut pending_sources = Vec::with_capacity(paths.len());
        for (source_index, source_path) in paths.iter().enumerate() {
            let (source_hash, parsed) = parse_legacy_source(source_path);
            match parsed.and_then(|plan| {
                let analysis = analyze_manual_plan(repo, &plan, source_index)?;
                Ok((plan, analysis))
            }) {
                Ok((plan, (exact_dup, alias_count, folder_conflicts, keys))) => {
                    let preview = ImportSource {
                        source_path: source_path.clone(),
                        source_hash,
                        library_type: Some(plan.library_type),
                        folder_count: plan.folder_count,
                        item_count: plan.item_count,
                        unsupported_count: plan.unsupported_count,
                        exact_duplicate_count: exact_dup,
                        alias_conflict_count: alias_count,
                        ambiguous_folder_count: folder_conflicts.len() as u64,
                        folder_conflicts,
                        diagnostics: diagnostics_from_values(&plan.diagnostics),
                        error: None,
                    };
                    pending_sources.push(PendingImportSource {
                        preview,
                        plan: Some(plan),
                        folder_resolution_keys: keys,
                    });
                }
                Err(err) => {
                    pending_sources.push(PendingImportSource {
                        preview: ImportSource {
                            source_path: source_path.clone(),
                            source_hash,
                            library_type: None,
                            folder_count: 0,
                            item_count: 0,
                            unsupported_count: 0,
                            exact_duplicate_count: 0,
                            alias_conflict_count: 0,
                            ambiguous_folder_count: 0,
                            folder_conflicts: Vec::new(),
                            diagnostics: Vec::new(),
                            error: Some(truncate_chars(&err.to_string(), 1000)),
                        },
                        plan: None,
                        folder_resolution_keys: HashMap::new(),
                    });
                }
            }
        }
        if repo.get_content_revision()? != content_revision {
            return Err(Error::Rejected("Stale library content revision.".into()));
        }
        let preview_token = uuid_v4()?;
        let expires_at = now_ms() + MANUAL_PREVIEW_TTL_MS;
        let out_sources = pending_sources.iter().map(|s| s.preview.clone()).collect();
        self.import_review = Some(ImportReview {
            preview_token: preview_token.clone(),
            expires_at,
            content_revision,
            sources: pending_sources,
        });
        Ok(ImportPreview {
            preview_token,
            expires_at,
            content_revision,
            sources: out_sources,
        })
    }

    pub(super) fn apply_import(
        &mut self,
        repo: &Repository,
        preview_token: &str,
        folder_selections: &BTreeMap<String, String>,
    ) -> Result<ImportResult, Error> {
        let Some(review) = self.import_review.take() else {
            return Err(Error::Rejected("Import review expired.".into()));
        };
        if review.preview_token != preview_token || review.expires_at <= now_ms() {
            return Err(Error::Rejected("Import review expired.".into()));
        }
        if repo.get_content_revision()? != review.content_revision {
            return Err(Error::Rejected("Stale library content revision.".into()));
        }

        let known_conflicts: HashSet<&str> = review
            .sources
            .iter()
            .flat_map(|s| {
                s.preview
                    .folder_conflicts
                    .iter()
                    .map(|c| c.conflict_id.as_str())
            })
            .collect();
        for conflict_id in folder_selections.keys() {
            if !known_conflicts.contains(conflict_id.as_str()) {
                return Err(Error::Rejected(
                    "Unknown import folder choice. Review the selected sources again.".into(),
                ));
            }
        }
        for source in &review.sources {
            let bytes = read_regular_file(&source.preview.source_path)?;
            if sha256_hex(&bytes) != source.preview.source_hash {
                return Err(Error::Rejected(format!(
                    "Import source changed after preview: {}",
                    source.preview.source_path.display()
                )));
            }
            for conflict in &source.preview.folder_conflicts {
                let selected = folder_selections
                    .get(&conflict.conflict_id)
                    .ok_or_else(|| {
                        Error::Rejected(format!(
                            "Choose a destination for {}",
                            conflict.source_breadcrumb.join(" / ")
                        ))
                    })?;
                if !conflict.candidates.iter().any(|c| &c.node_id == selected) {
                    return Err(Error::Rejected(format!(
                        "The selected destination for {} is no longer valid",
                        conflict.source_breadcrumb.join(" / ")
                    )));
                }
            }
        }

        let batch_id = uuid_v4()?;
        let started_at = iso_now();
        let mut expected_rev = review.content_revision;
        repo.start_import_batch(
            &batch_id,
            "manualXmlFiles",
            review.sources.len(),
            &started_at,
            Some(expected_rev),
        )?;

        let mut created_node_count = 0u64;
        let mut exact_duplicate_count = 0u64;
        let mut alias_count = 0u64;
        let mut successful_sources = 0u64;
        let mut failed_sources = 0u64;
        let mut all_diagnostics = Vec::new();

        for source in review.sources {
            let source_id = uuid_v4()?;
            let path_str = source.preview.source_path.to_string_lossy().into_owned();
            all_diagnostics.extend(source.preview.diagnostics.clone());
            let Some(plan) = source.plan else {
                failed_sources += 1;
                repo.record_import_source_failure(
                    &batch_id,
                    &source_id,
                    &path_str,
                    "selectedFile",
                    None,
                    Some(&source.preview.source_hash),
                    "failed",
                    source
                        .preview
                        .error
                        .as_deref()
                        .unwrap_or("Unrecognized source"),
                )?;
                continue;
            };
            let mut resolutions = HashMap::new();
            for (conflict_id, res_key) in &source.folder_resolution_keys {
                if let Some(selected) = folder_selections.get(conflict_id) {
                    resolutions.insert(res_key.clone(), selected.clone());
                }
            }
            match repo.import_legacy_document(
                &batch_id,
                &source_id,
                &path_str,
                "selectedFile",
                &plan,
                true,
                &resolutions,
                Some(expected_rev),
            ) {
                Ok(res) => {
                    expected_rev += 1;
                    created_node_count += res.created_node_ids.len() as u64;
                    exact_duplicate_count += res.exact_duplicate_count;
                    alias_count += res.alias_count;
                    successful_sources += 1;
                }
                Err(err) => {
                    failed_sources += 1;
                    let msg = truncate_chars(&err.to_string(), 1000);
                    repo.record_import_source_failure(
                        &batch_id,
                        &source_id,
                        &path_str,
                        "selectedFile",
                        Some(plan.library_type),
                        Some(&source.preview.source_hash),
                        "failed",
                        &msg,
                    )?;
                }
            }
        }

        let (status, status_str) = if successful_sources > 0 {
            if failed_sources > 0 {
                (ImportStatus::Partial, "partial")
            } else {
                (ImportStatus::Completed, "completed")
            }
        } else {
            (ImportStatus::Failed, "failed")
        };
        let counts_json = json!({
            "createdNodeCount": created_node_count,
            "exactDuplicateCount": exact_duplicate_count,
            "aliasCount": alias_count,
            "successfulSources": successful_sources,
            "failedSources": failed_sources,
        })
        .to_string();
        let report_json = json!({ "previewToken": preview_token }).to_string();
        repo.finish_import_batch(
            &batch_id,
            status_str,
            &iso_now(),
            &counts_json,
            &report_json,
        )?;
        Ok(ImportResult {
            batch_id,
            status,
            created_node_count,
            exact_duplicate_count,
            alias_count,
            diagnostics: all_diagnostics,
        })
    }

    pub(super) fn preview_export(
        &mut self,
        repo: &Repository,
        profile: &Profile,
        scope: ExportScope,
        destination: &Path,
    ) -> Result<ExportPreview, Error> {
        self.export_review = None;
        if !destination.is_absolute() {
            return Err(Error::Configuration(
                "Library file requires an absolute path".into(),
            ));
        }
        let content_revision = repo.get_content_revision()?;
        let built = build_export_outputs(repo, scope, destination)?;
        let mut targets = Vec::with_capacity(built.len());
        let mut outputs = Vec::with_capacity(built.len());
        let mut content_hashes = Vec::with_capacity(built.len());
        for (output, contents) in built {
            content_hashes.push(sha256_hex(contents.as_bytes()));
            targets.push(validate_export_target(&output.target_path, profile)?);
            outputs.push(output);
        }
        if repo.get_content_revision()? != content_revision {
            return Err(Error::Rejected("Stale library content revision.".into()));
        }
        let preview_token = uuid_v4()?;
        self.export_review = Some(ExportReview {
            preview_token: preview_token.clone(),
            content_revision,
            scope,
            destination: destination.to_owned(),
            outputs: outputs.clone(),
            targets,
            content_hashes,
        });
        Ok(ExportPreview {
            preview_token,
            content_revision,
            outputs,
            unrepresentable_count: 0,
        })
    }

    pub(super) fn apply_export(
        &mut self,
        repo: &Repository,
        profile: &Profile,
        preview_token: &str,
    ) -> Result<(), Error> {
        let Some(review) = self.export_review.take() else {
            return Err(Error::Rejected("Export review expired.".into()));
        };
        if review.preview_token != preview_token {
            return Err(Error::Rejected("Export review expired.".into()));
        }
        if repo.get_content_revision()? != review.content_revision {
            return Err(Error::Rejected("Stale library content revision.".into()));
        }
        let built = build_export_outputs(repo, review.scope, &review.destination)?;
        if built.iter().map(|(output, _)| output).ne(&review.outputs)
            || built
                .iter()
                .map(|(_, xml)| sha256_hex(xml.as_bytes()))
                .ne(review.content_hashes)
        {
            return Err(Error::Rejected(
                "The export contents or destinations changed after review.".into(),
            ));
        }
        let verify_targets = || -> Result<(), Error> {
            // A peer can commit during the rebuild or while files are being staged.
            if repo.get_content_revision()? != review.content_revision {
                return Err(Error::Rejected("Stale library content revision.".into()));
            }
            for (output, expected) in review.outputs.iter().zip(&review.targets) {
                let actual = validate_export_target(&output.target_path, profile)?;
                if &actual != expected {
                    return Err(Error::Rejected(
                        "The export destination changed after review.".into(),
                    ));
                }
            }
            Ok(())
        };
        verify_targets()?;
        let files: Vec<(PathBuf, String)> = built
            .into_iter()
            .map(|(o, contents)| (o.target_path, contents))
            .collect();
        commit_atomic_export(&files, verify_targets)
    }
}

#[allow(clippy::type_complexity)]
fn analyze_manual_plan(
    repo: &Repository,
    plan: &LegacyDocumentPlan,
    source_index: usize,
) -> Result<(u64, u64, Vec<ImportFolderConflict>, HashMap<String, String>), Error> {
    let mut exact_dup = 0u64;
    let mut alias_count = 0u64;
    let mut folder_conflicts = Vec::new();
    let mut resolution_keys = HashMap::new();
    let root = repo.get_root(plan.library_type)?;

    #[allow(clippy::too_many_arguments)]
    fn walk(
        repo: &Repository,
        source_index: usize,
        parent_id: &str,
        children: &[LegacyTreeNode],
        breadcrumb: &[String],
        indices: &[usize],
        count_items: bool,
        exact_dup: &mut u64,
        alias_count: &mut u64,
        folder_conflicts: &mut Vec<ImportFolderConflict>,
        resolution_keys: &mut HashMap<String, String>,
    ) -> Result<(), Error> {
        let siblings = repo.list_children(parent_id)?;
        let mut item_hashes: Option<HashSet<String>> = None;
        let mut item_names: Option<HashSet<String>> = None;
        for (child_idx, child) in children.iter().enumerate() {
            let mut child_indices = indices.to_vec();
            child_indices.push(child_idx);
            match child {
                LegacyTreeNode::Folder {
                    name,
                    children: nested,
                    ..
                } => {
                    let matches: Vec<_> = siblings
                        .iter()
                        .filter(|c| c.node_kind == NodeKind::Folder && c.display_name == *name)
                        .collect();
                    let mut child_bc = breadcrumb.to_vec();
                    child_bc.push(name.clone());
                    if matches.len() > 1 {
                        let joined = child_indices
                            .iter()
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join(".");
                        let res_key = format!("{parent_id}:{joined}");
                        let conflict_id = format!("{source_index}:{res_key}");
                        resolution_keys.insert(conflict_id.clone(), res_key);
                        let mut candidates = Vec::with_capacity(matches.len());
                        for m in &matches {
                            candidates.push(ImportFolderChoice {
                                node_id: m.id.clone(),
                                breadcrumb: repo.get_breadcrumb(&m.id)?,
                            });
                        }
                        folder_conflicts.push(ImportFolderConflict {
                            conflict_id,
                            source_breadcrumb: child_bc.clone(),
                            candidates,
                        });
                    }
                    let single = matches.len() == 1;
                    for m in matches {
                        walk(
                            repo,
                            source_index,
                            &m.id,
                            nested,
                            &child_bc,
                            &child_indices,
                            count_items && single,
                            exact_dup,
                            alias_count,
                            folder_conflicts,
                            resolution_keys,
                        )?;
                    }
                }
                LegacyTreeNode::Item {
                    display_name,
                    payload,
                    ..
                } => {
                    if !count_items {
                        continue;
                    }
                    if item_hashes.is_none() {
                        item_hashes = Some(
                            repo.list_child_item_hashes(parent_id)?
                                .into_iter()
                                .collect(),
                        );
                        item_names = Some(
                            siblings
                                .iter()
                                .filter(|s| s.node_kind == NodeKind::Item)
                                .map(|s| s.display_name.clone())
                                .collect(),
                        );
                    }
                    if item_hashes
                        .as_ref()
                        .is_some_and(|h| h.contains(&payload.canonical_content_hash))
                    {
                        *exact_dup += 1;
                    } else if item_names
                        .as_ref()
                        .is_some_and(|n| n.contains(display_name))
                    {
                        *alias_count += 1;
                    }
                }
            }
        }
        Ok(())
    }

    walk(
        repo,
        source_index,
        &root.id,
        &plan.children,
        std::slice::from_ref(&plan.root_name),
        &[],
        true,
        &mut exact_dup,
        &mut alias_count,
        &mut folder_conflicts,
        &mut resolution_keys,
    )?;
    Ok((exact_dup, alias_count, folder_conflicts, resolution_keys))
}

fn escape_xml_attr(value: &str) -> Result<String, Error> {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        let code = ch as u32;
        if (code < 0x20 && code != 9 && code != 10 && code != 13)
            || code == 0xfffe
            || code == 0xffff
        {
            return Err(Error::Rejected(
                "A legacy library folder name contains an invalid XML character".into(),
            ));
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    Ok(out)
}

fn validate_export_fragment(xml: &str, expected_root: &str) -> Result<(), Error> {
    if xml.starts_with('\u{feff}') {
        return Err(Error::Rejected(
            "A library item cannot contain a leading byte order mark".into(),
        ));
    }
    if xml.trim_start().starts_with("<?xml") {
        return Err(Error::Rejected(
            "XML declarations are not allowed inside library items".into(),
        ));
    }
    let doc = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES,
            ..Default::default()
        },
    )
    .map_err(|err| Error::Rejected(format!("Invalid library item XML: {err}")))?;
    let root = doc.root_element();
    if root.tag_name().name() != expected_root || root.tag_name().namespace().is_some() {
        return Err(Error::Rejected(format!(
            "Expected an XML library item named {expected_root}"
        )));
    }
    for node in doc.descendants() {
        if node.is_element()
            && node.tag_name().name() == "soundObject"
            && matches!(
                node.attribute("type"),
                Some("Machine" | "blue.soundObject.Machine")
            )
        {
            return Err(Error::Rejected(
                "Java Blue libraries cannot load Machine resources.".into(),
            ));
        }
    }
    Ok(())
}

fn serialize_export(
    repo: &Repository,
    desc: FormatDescriptor,
    target_path: &Path,
) -> Result<(ExportOutput, String), Error> {
    let root = repo.get_root(desc.library_type)?;
    let mut item_count = 0u64;
    let mut unsupported_count = 0u64;

    fn write_folder(
        repo: &Repository,
        desc: FormatDescriptor,
        folder_id: &str,
        name: &str,
        depth: usize,
        item_count: &mut u64,
        unsupported_count: &mut u64,
    ) -> Result<String, Error> {
        check_category_depth(desc, depth)?;
        let escaped = escape_xml_attr(name)?;
        let root_attr = if desc.categories_first {
            if depth == 1 {
                r#" isRoot="true""#
            } else {
                r#" isRoot="false""#
            }
        } else {
            ""
        };
        let mut out = format!(
            "<{} categoryName=\"{escaped}\"{root_attr}>",
            desc.category_element
        );
        // Browsing groups folders first. SoundObject XML interleaves folders
        // and leaves by source index. Keep browse order when indices tie.
        let mut children = repo.list_children(folder_id)?;
        if !desc.categories_first {
            children.sort_by_key(|child| child.sort_index);
        }
        for child in children {
            if child.node_kind == NodeKind::Folder {
                out.push_str(&write_folder(
                    repo,
                    desc,
                    &child.id,
                    &child.display_name,
                    depth + 1,
                    item_count,
                    unsupported_count,
                )?);
            } else if child.node_kind == NodeKind::Item {
                let payload = repo.get_item_payload(&child.id)?;
                validate_export_fragment(&payload.payload_xml, desc.leaf_element)?;
                *item_count += 1;
                if payload.support_status == SupportStatus::Unsupported {
                    *unsupported_count += 1;
                }
                out.push_str(&payload.payload_xml);
            }
        }
        out.push_str(&format!("</{}>", desc.category_element));
        Ok(out)
    }

    let body = write_folder(
        repo,
        desc,
        &root.id,
        &root.display_name,
        1,
        &mut item_count,
        &mut unsupported_count,
    )
    .map_err(|err| {
        Error::Rejected(format!(
            "Cannot export legacy library to {}: {err}",
            target_path.display()
        ))
    })?;
    let contents = format!("<{}>{body}</{}>", desc.root_element, desc.root_element);
    let overwrites_existing = target_path.exists();
    Ok((
        ExportOutput {
            library_type: desc.library_type,
            target_path: target_path.to_owned(),
            item_count,
            unsupported_preserved_count: unsupported_count,
            overwrites_existing,
        },
        contents,
    ))
}

fn build_export_outputs(
    repo: &Repository,
    scope: ExportScope,
    destination: &Path,
) -> Result<Vec<(ExportOutput, String)>, Error> {
    match scope {
        ExportScope::Current(kind) => Ok(vec![serialize_export(
            repo,
            descriptor_for_type(kind),
            destination,
        )?]),
        ExportScope::All => {
            let mut out = Vec::with_capacity(FORMATS.len());
            for desc in FORMATS {
                let target = destination.join(desc.file_name);
                out.push(serialize_export(repo, desc, &target)?);
            }
            Ok(out)
        }
    }
}

fn existing_canonical(path: &Path) -> PathBuf {
    if fs::symlink_metadata(path).is_ok()
        && let Ok(real) = fs::canonicalize(path)
    {
        return real;
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
        if parent == path {
            return path.to_owned();
        }
        return existing_canonical(parent).join(name);
    }
    path.to_owned()
}

fn comparable_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) || cfg!(target_os = "macos") {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = OsString::with_capacity(path.as_os_str().len() + suffix.len());
    os.push(path.as_os_str());
    os.push(suffix);
    PathBuf::from(os)
}

fn inspect_target(path: &Path) -> Result<TargetState, Error> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => Some(m),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(Error::Io(err)),
    };
    if let Some(ref m) = meta
        && !m.file_type().is_file()
    {
        return Err(Error::Rejected(
            "A library export requires a regular file path.".into(),
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| Error::Rejected("Export target requires a parent directory.".into()))?;
    let name = path
        .file_name()
        .ok_or_else(|| Error::Rejected("Export target requires a file name.".into()))?;
    let resolved_parent = fs::canonicalize(parent).map_err(Error::Io)?;
    let resolved = resolved_parent.join(name);
    let fingerprint = meta.map(|m| file_fingerprint(&m));
    Ok(TargetState {
        resolved,
        fingerprint,
    })
}

fn file_fingerprint(meta: &fs::Metadata) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        format!(
            "{}/{}/{}/{}/{}.{}",
            meta.dev(),
            meta.ino(),
            meta.len(),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime_nsec()
        )
    }
    #[cfg(not(unix))]
    {
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("{}/{}", meta.len(), modified)
    }
}

fn assert_not_sqlite(path: &Path) -> Result<(), Error> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(0x0000_0000); // keep portable; symlink checked via symlink_metadata
    }
    let mut file = opts.open(path).map_err(Error::Io)?;
    let meta = file.metadata().map_err(Error::Io)?;
    if !meta.file_type().is_file() {
        return Err(Error::Rejected(
            "A library export requires a regular file path.".into(),
        ));
    }
    let mut header = [0u8; 16];
    if file.read(&mut header).map_err(Error::Io)? == SQLITE_HEADER.len() && header == SQLITE_HEADER
    {
        return Err(Error::Rejected(
            "Library exports cannot replace a SQLite database.".into(),
        ));
    }
    Ok(())
}

fn validate_export_target(path: &Path, profile: &Profile) -> Result<TargetState, Error> {
    let target = inspect_target(path)?;
    let resolved_cmp = comparable_path(&target.resolved);
    let legacy = existing_canonical(&profile.legacy);
    let legacy_cmp = comparable_path(&legacy);
    let inside_legacy = resolved_cmp == legacy_cmp
        || resolved_cmp.starts_with(&format!(
            "{}{}",
            legacy_cmp.trim_end_matches(std::path::MAIN_SEPARATOR),
            std::path::MAIN_SEPARATOR
        ));

    let database = existing_canonical(&profile.database);
    let state = existing_canonical(&profile.state);
    let profile_dir = database
        .parent()
        .unwrap_or_else(|| Path::new("/"))
        .to_owned();
    let code_db = profile_dir.join("blue_code_repository.sqlite");
    let code_state = profile_dir.join("blue-code-repository-state.json");
    let preferences = [
        "program-settings.json",
        "desktop-settings.json",
        "window-layout.json",
        "workbench-project.json",
        "workbench-preview.json",
        "workbench-source.json",
        "file-manager.json",
        "zoom-percent",
        "recent-projects",
    ];

    let mut protected = Vec::new();
    for db in [
        database.clone(),
        append_suffix(&database, ".lease.sqlite"),
        append_suffix(&database, ".startup.sqlite"),
        code_db.clone(),
        append_suffix(&code_db, ".lease.sqlite"),
        append_suffix(&code_db, ".startup.sqlite"),
    ] {
        protected.extend(companion_files(&db));
    }
    for p in [
        state,
        code_state,
        profile_dir.join("desktop").join("examples-record.json"),
    ]
    .into_iter()
    .chain(preferences.map(|name| profile_dir.join(name)))
    {
        protected.push(append_suffix(&p, ".tmp"));
        protected.push(p);
    }

    let failed_prefix = comparable_path(&append_suffix(&database, ".failed-"));
    let restore_prefix = comparable_path(&append_suffix(&database, ".restore-"));

    if inside_legacy
        || protected.iter().any(|p| comparable_path(p) == resolved_cmp)
        || resolved_cmp.starts_with(&failed_prefix)
        || resolved_cmp.starts_with(&restore_prefix)
    {
        return Err(Error::Rejected(
            "Library exports cannot replace managed profile files.".into(),
        ));
    }

    if let Ok(meta) = fs::symlink_metadata(path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                return Err(Error::Rejected(
                    "Library exports cannot replace a multiply linked path.".into(),
                ));
            }
        }
        let _ = meta;
        assert_not_sqlite(path)?;
    }

    Ok(target)
}

fn commit_atomic_export(
    outputs: &[(PathBuf, String)],
    verify_targets: impl FnOnce() -> Result<(), Error>,
) -> Result<(), Error> {
    if outputs.is_empty() {
        return Ok(());
    }
    let tx_id = uuid_v4()?;
    let prepared: Vec<(PathBuf, PathBuf, PathBuf, bool, &str)> = outputs
        .iter()
        .map(|(target, contents)| {
            let staged = append_suffix(target, &format!(".{tx_id}.tmp"));
            let backup = append_suffix(target, &format!(".{tx_id}.bak"));
            let existed = target.exists();
            (target.clone(), staged, backup, existed, contents.as_str())
        })
        .collect();
    let journal_path = outputs[0]
        .0
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".blue-library-export-{tx_id}.json"));

    let mut backed_up: Vec<(&Path, &Path)> = Vec::new();
    let mut promoted: Vec<&Path> = Vec::new();

    let result = (|| -> Result<(), Error> {
        for (target, staged, _, _, contents) in &prepared {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(Error::Io)?;
            }
            let mut opts = OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut file = opts.open(staged).map_err(Error::Io)?;
            file.write_all(contents.as_bytes()).map_err(Error::Io)?;
            file.sync_all().map_err(Error::Io)?;
        }
        let journal = json!({
            "transactionId": tx_id,
            "outputs": prepared.iter().map(|(target, staged, backup, existed, _)| json!({
                "targetPath": target,
                "stagedPath": staged,
                "backupPath": backup,
                "existed": existed,
            })).collect::<Vec<_>>(),
        });
        fs::write(
            &journal_path,
            serde_json::to_string(&journal).unwrap_or_default(),
        )
        .map_err(Error::Io)?;
        verify_targets()?;
        for (target, _, backup, existed, _) in &prepared {
            if *existed {
                fs::rename(target, backup).map_err(Error::Io)?;
                backed_up.push((target.as_path(), backup.as_path()));
            }
        }
        for (target, staged, _, _, _) in &prepared {
            fs::rename(staged, target).map_err(Error::Io)?;
            promoted.push(target.as_path());
        }
        Ok(())
    })();

    if let Err(err) = result {
        for target in promoted.into_iter().rev() {
            if target.exists() {
                let _ = fs::remove_file(target);
            }
        }
        for (target, backup) in backed_up.into_iter().rev() {
            if backup.exists() {
                let _ = fs::rename(backup, target);
            }
        }
        for (_, staged, _, _, _) in &prepared {
            if staged.exists() {
                let _ = fs::remove_file(staged);
            }
        }
        let _ = fs::remove_file(&journal_path);
        return Err(err);
    }

    // All destinations published; cleanup errors must not roll back published files.
    for (_, backup) in backed_up {
        let _ = fs::remove_file(backup);
    }
    let _ = fs::remove_file(&journal_path);
    Ok(())
}
