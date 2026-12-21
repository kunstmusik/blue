CREATE TABLE IF NOT EXISTS code_repository_nodes (
  id TEXT PRIMARY KEY,
  parent_id TEXT REFERENCES code_repository_nodes(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK(kind IN ('root', 'group', 'snippet')),
  display_name TEXT NOT NULL,
  code_text TEXT,
  sort_order INTEGER NOT NULL CHECK(sort_order >= 0),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  CHECK ((kind = 'root' AND parent_id IS NULL AND code_text IS NULL)
         OR (kind = 'group' AND parent_id IS NOT NULL AND code_text IS NULL)
         OR (kind = 'snippet' AND parent_id IS NOT NULL AND code_text IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS code_repository_state (
  singleton_id INTEGER PRIMARY KEY CHECK(singleton_id = 1),
  content_revision INTEGER NOT NULL CHECK(content_revision >= 0),
  initialized INTEGER NOT NULL CHECK(initialized IN (0, 1)),
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS code_repository_imports (
  id TEXT PRIMARY KEY,
  source_path TEXT NOT NULL,
  source_hash TEXT NOT NULL,
  source_kind TEXT NOT NULL CHECK(source_kind IN ('automatic', 'explicit', 'defaultSeed')),
  status TEXT NOT NULL CHECK(status IN ('succeeded', 'failed', 'skipped')),
  node_count INTEGER,
  diagnostics TEXT,
  imported_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS code_repository_nodes_parent_order_idx
  ON code_repository_nodes(parent_id, sort_order, id);
DROP INDEX IF EXISTS code_repository_one_root_idx;
CREATE UNIQUE INDEX code_repository_one_root_idx
  ON code_repository_nodes(kind) WHERE kind = 'root';
CREATE INDEX IF NOT EXISTS code_repository_imports_hash_idx
  ON code_repository_imports(source_hash, status);
