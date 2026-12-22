CREATE TABLE IF NOT EXISTS import_batches (
  id TEXT PRIMARY KEY,
  mode TEXT NOT NULL CHECK (mode IN ('automatic', 'manualJavaFolder', 'manualXmlFiles')),
  status TEXT NOT NULL CHECK (status IN ('previewed', 'running', 'completed', 'partial', 'failed', 'undone')),
  started_at TEXT NOT NULL,
  completed_at TEXT,
  source_count INTEGER NOT NULL DEFAULT 0 CHECK (source_count >= 0),
  counts_json TEXT NOT NULL DEFAULT '{}',
  report_json TEXT NOT NULL DEFAULT '{}',
  undo_eligible INTEGER NOT NULL DEFAULT 0 CHECK (undo_eligible IN (0, 1)),
  undo_blocked_reason TEXT
);

CREATE TABLE IF NOT EXISTS library_nodes (
  id TEXT PRIMARY KEY,
  library_type TEXT NOT NULL CHECK (library_type IN ('instrument', 'udo', 'soundObject', 'effect')),
  node_kind TEXT NOT NULL CHECK (node_kind IN ('root', 'folder', 'item')),
  parent_id TEXT REFERENCES library_nodes(id) ON DELETE RESTRICT,
  display_name TEXT NOT NULL,
  search_name TEXT NOT NULL,
  sort_index INTEGER NOT NULL CHECK (sort_index >= 0),
  revision INTEGER NOT NULL CHECK (revision > 0),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  created_by_import_batch_id TEXT REFERENCES import_batches(id),
  CHECK ((node_kind = 'root' AND parent_id IS NULL) OR (node_kind <> 'root' AND parent_id IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS library_item_payloads (
  node_id TEXT PRIMARY KEY REFERENCES library_nodes(id) ON DELETE CASCADE,
  embedded_name TEXT,
  object_type TEXT NOT NULL,
  support_status TEXT NOT NULL CHECK (support_status IN ('supported', 'unsupported')),
  support_reason_code TEXT,
  support_message TEXT,
  payload_xml TEXT NOT NULL,
  raw_hash TEXT NOT NULL,
  canonical_content_hash TEXT NOT NULL,
  serializer_revision TEXT,
  preview_json TEXT NOT NULL,
  dependency_json TEXT NOT NULL,
  metadata_revision INTEGER NOT NULL CHECK (metadata_revision > 0)
);

CREATE TABLE IF NOT EXISTS library_store_state (
  singleton_id INTEGER PRIMARY KEY CHECK (singleton_id = 1),
  content_revision INTEGER NOT NULL CHECK (content_revision >= 0),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS import_sources (
  id TEXT PRIMARY KEY,
  batch_id TEXT NOT NULL REFERENCES import_batches(id) ON DELETE CASCADE,
  library_type TEXT CHECK (library_type IN ('instrument', 'udo', 'soundObject', 'effect')),
  source_kind TEXT NOT NULL CHECK (source_kind IN ('primary', 'backupCandidate', 'selectedFile')),
  source_path TEXT NOT NULL,
  source_raw_hash TEXT,
  status TEXT NOT NULL CHECK (status IN ('recognized', 'imported', 'skipped', 'failed', 'backupOffered')),
  counts_json TEXT NOT NULL DEFAULT '{}',
  diagnostics_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS import_changes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  source_id TEXT NOT NULL REFERENCES import_sources(id) ON DELETE CASCADE,
  node_id TEXT REFERENCES library_nodes(id) ON DELETE SET NULL,
  action TEXT NOT NULL CHECK (action IN ('created', 'exactDuplicateSkipped', 'aliasedConflictCreated', 'replaced', 'validationSkipped')),
  recorded_revision INTEGER,
  detail_json TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX IF NOT EXISTS library_nodes_parent_order_idx
  ON library_nodes(parent_id, library_type, node_kind, sort_index, id);
CREATE INDEX IF NOT EXISTS library_nodes_type_search_idx
  ON library_nodes(library_type, search_name, id);
CREATE INDEX IF NOT EXISTS library_payload_duplicate_idx
  ON library_item_payloads(canonical_content_hash, object_type, node_id);
CREATE INDEX IF NOT EXISTS import_batches_started_idx
  ON import_batches(started_at DESC, id);
CREATE INDEX IF NOT EXISTS import_sources_batch_idx
  ON import_sources(batch_id, id);
CREATE INDEX IF NOT EXISTS import_changes_source_idx
  ON import_changes(source_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS library_nodes_one_root_per_type_idx
  ON library_nodes(library_type) WHERE node_kind = 'root';
