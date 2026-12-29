//! Native storage for the ordered Electron Code Repository tree.
//! Calls may block. Send a profile and owned snapshots to a host worker.
mod exchange;
mod schema;
mod xml;

pub use exchange::Import;

use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::{
    collections::{HashMap, HashSet},
    fmt, fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const ROOT_ID: &str = "00000000-0000-4000-8000-000000000001";
const ROOT_NAME: &str = "Code Repository";
pub const MAX_DEPTH: usize = 64;
const MAX_REVISION: i64 = 9_007_199_254_740_991;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub content: Content,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Root(Vec<Node>),
    Group(Vec<Node>),
    Snippet(String),
}

impl Node {
    pub fn children(&self) -> &[Node] {
        match &self.content {
            Content::Root(children) | Content::Group(children) => children,
            Content::Snippet(_) => &[],
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Node>> {
        match &mut self.content {
            Content::Root(children) | Content::Group(children) => Some(children),
            Content::Snippet(_) => None,
        }
    }

    pub fn find(&self, id: &str) -> Option<&Self> {
        if self.id == id {
            return Some(self);
        }
        self.children().iter().find_map(|child| child.find(id))
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Self> {
        if self.id == id {
            return Some(self);
        }
        self.children_mut()?
            .iter_mut()
            .find_map(|child| child.find_mut(id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub root: Node,
    pub revision: i64,
    pub initialized: bool,
}

impl Snapshot {
    fn empty() -> Self {
        Self {
            root: Node {
                id: ROOT_ID.into(),
                name: ROOT_NAME.into(),
                content: Content::Root(Vec::new()),
            },
            revision: 0,
            initialized: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Profile {
    database: PathBuf,
    legacy_source: PathBuf,
}

#[derive(Debug)]
pub enum Error {
    Configuration(String),
    Io(io::Error),
    Storage(rusqlite::Error),
    Schema(i64),
    Invalid(&'static str),
    LegacySource,
    MigrationReview(&'static str),
    Xml(String),
    Conflict,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(message) => f.write_str(message),
            Self::Io(error) => write!(f, "Code Repository file error: {error}"),
            Self::Storage(error) => write!(f, "Code Repository database error: {error}"),
            Self::Schema(version) => write!(f, "Unsupported Code Repository database version {version}."),
            Self::Invalid(error) => write!(f, "Invalid Code Repository: {error}"),
            Self::LegacySource => f.write_str("Migrate the existing Code Repository XML before editing."),
            Self::MigrationReview(reason) => f.write_str(reason),
            Self::Xml(reason) => write!(f, "Code Repository XML: {reason}"),
            Self::Conflict => f.write_str("The Code Repository changed on disk. Copy any pending text before closing and reopening the editor."),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Storage(error)
    }
}

impl Profile {
    pub fn electron() -> Result<Self, Error> {
        let profile = crate::libraries::Profile::electron()
            .map_err(|error| Error::Configuration(error.to_string()))?;
        let home = std::env::home_dir()
            .filter(|path| path.is_absolute())
            .ok_or_else(|| Error::Configuration("Cannot locate the Blue home directory.".into()))?;
        Ok(Self {
            database: profile
                .database
                .with_file_name("blue_code_repository.sqlite"),
            legacy_source: home.join(".blue").join("codeRepository.xml"),
        })
    }

    pub fn at(user_data: &Path, legacy_source: &Path) -> Result<Self, Error> {
        if !user_data.is_absolute() || !legacy_source.is_absolute() {
            return Err(Error::Configuration(
                "Expected absolute Blue profile paths.".into(),
            ));
        }
        Ok(Self {
            database: user_data.join("blue_code_repository.sqlite"),
            legacy_source: legacy_source.to_owned(),
        })
    }

    /// The managed legacy source is never a destination for repository export.
    pub fn legacy_source_path(&self) -> &Path {
        &self.legacy_source
    }

    /// A missing database is an empty draft source. Opening the editor creates no file.
    pub fn load(&self) -> Result<Snapshot, Error> {
        let snapshot = self.load_for_import()?;
        self.ensure_no_legacy(&snapshot)?;
        Ok(snapshot)
    }

    /// Inspect the committed tree even if the first legacy migration is pending.
    /// A storage error still blocks import.
    pub fn load_for_import(&self) -> Result<Snapshot, Error> {
        if !self.database.try_exists()? {
            return Ok(Snapshot::empty());
        }
        let mut db = open(&self.database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let tx = db.transaction()?;
        let check: String = tx.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
        if check != "ok" {
            return Err(Error::Invalid("integrity check failed."));
        }
        read_current(&tx)
    }

    /// Revalidate the observed content inside BEGIN IMMEDIATE and commit the
    /// tree, revision and initialized flag together. Import history is preserved.
    pub fn save(&self, expected: &Snapshot, draft: &Node) -> Result<Snapshot, Error> {
        if *draft == expected.root {
            let current = self.load()?;
            return if &current == expected {
                Ok(current)
            } else {
                Err(Error::Conflict)
            };
        }
        self.ensure_no_legacy(expected)?;
        self.publish(expected, draft, None)
    }

    fn publish(
        &self,
        expected: &Snapshot,
        draft: &Node,
        import: Option<&exchange::Prepared>,
    ) -> Result<Snapshot, Error> {
        let ids = validate(draft)?;
        let exists = self.database.try_exists()?;
        if !exists && expected != &Snapshot::empty() {
            return Err(Error::Conflict);
        }
        if !exists && let Some(parent) = self.database.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE;
        if expected == &Snapshot::empty() {
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        }
        let mut db = open(&self.database, flags)?;
        // Inspect before changing journal mode, then validate again under the write lock.
        {
            let tx = db.transaction()?;
            if &read_current(&tx)? != expected {
                return Err(Error::Conflict);
            }
        }
        let journal: String = db.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        if journal != "wal" {
            return Err(Error::Invalid("WAL mode is unavailable."));
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = read_current(&tx)?;
        if &current != expected {
            return Err(Error::Conflict);
        }
        if import.is_none() {
            self.ensure_no_legacy(&current)?;
        }
        let revision = current.revision + 1;
        if revision > MAX_REVISION {
            return Err(Error::Invalid("revision limit reached."));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|time| i64::try_from(time.as_millis()).ok())
            .ok_or(Error::Invalid("system time is out of range."))?;
        if schema::version(&tx)? == 0 {
            schema::initialize(&tx, now)?;
        }
        if let Some(import) = import {
            // An exchange replaces every non-root row even when the portable
            // XML IDs coincide with rows from a previous import.
            import.record(&tx, &current, now)?;
            tx.execute("DELETE FROM code_repository_nodes WHERE kind <> 'root'", [])?;
        }
        write_tree(&tx, draft, &ids, now)?;
        if tx.execute(
            "UPDATE code_repository_state SET content_revision = ?, initialized = 1, updated_at = ? WHERE singleton_id = 1",
            params![revision, now],
        )? != 1 {
            return Err(Error::Invalid("single repository state row required."));
        }
        let saved = read_current(&tx)?;
        if saved.root != *draft || saved.revision != revision || !saved.initialized {
            return Err(Error::Invalid("the database changed the saved tree."));
        }
        tx.commit()?;
        Ok(saved)
    }

    fn ensure_no_legacy(&self, snapshot: &Snapshot) -> Result<(), Error> {
        if !snapshot.initialized && self.legacy_source.try_exists()? {
            return Err(Error::LegacySource);
        }
        Ok(())
    }
}

fn open(path: &Path, flags: OpenFlags) -> Result<Connection, Error> {
    let db = Connection::open_with_flags(path, flags)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL; PRAGMA trusted_schema = OFF;",
    )?;
    Ok(db)
}

fn validate(root: &Node) -> Result<HashSet<&str>, Error> {
    if root.id != ROOT_ID || root.name != ROOT_NAME || !matches!(root.content, Content::Root(_)) {
        return Err(Error::Invalid("the root is protected."));
    }
    let mut seen = HashSet::new();
    let mut pending = vec![(root, 0)];
    while let Some((node, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            return Err(Error::Invalid("tree nesting exceeds 64 levels."));
        }
        if depth != 0 && matches!(node.content, Content::Root(_)) {
            return Err(Error::Invalid("additional root."));
        }
        if node.id.is_empty() || !seen.insert(node.id.as_str()) {
            return Err(Error::Invalid("empty or duplicate node identifier."));
        }
        if node
            .name
            .trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}')
            .is_empty()
        {
            return Err(Error::Invalid("node names cannot be blank."));
        }
        pending.extend(node.children().iter().map(|child| (child, depth + 1)));
    }
    Ok(seen)
}

struct Row {
    id: String,
    kind: String,
    name: String,
    code: Option<String>,
    order: i64,
}

fn read_current(db: &Connection) -> Result<Snapshot, Error> {
    match schema::version(db)? {
        0 if db.query_row("SELECT count(*) FROM sqlite_schema", [], |row| {
            row.get::<_, i64>(0)
        })? == 0 =>
        {
            return Ok(Snapshot::empty());
        }
        1 => {}
        version => return Err(Error::Schema(version)),
    }
    let mut statement = db
        .prepare("SELECT singleton_id, content_revision, initialized FROM code_repository_state")?;
    let mut state = statement.query([])?;
    let entry = state
        .next()?
        .ok_or(Error::Invalid("repository state is missing."))?;
    let singleton: i64 = entry.get(0)?;
    let revision: i64 = entry.get(1)?;
    let initialized: i64 = entry.get(2)?;
    if singleton != 1
        || !(0..=MAX_REVISION).contains(&revision)
        || !(0..=1).contains(&initialized)
        || state.next()?.is_some()
    {
        return Err(Error::Invalid("invalid repository state."));
    }
    // Confirm the import history table belongs to this profile before accepting the schema.
    db.prepare("SELECT id, source_path, source_hash, source_kind, status, node_count, diagnostics, imported_at FROM code_repository_imports")?;
    let mut statement = db.prepare(
        "SELECT id, parent_id, kind, display_name, code_text, sort_order
         FROM code_repository_nodes ORDER BY sort_order, id",
    )?;
    let mut rows: HashMap<Option<String>, Vec<Row>> = HashMap::new();
    let mut records = statement.query([])?;
    while let Some(record) = records.next()? {
        rows.entry(record.get(1)?).or_default().push(Row {
            id: record.get(0)?,
            kind: record.get(2)?,
            name: record.get(3)?,
            code: record.get(4)?,
            order: record.get(5)?,
        });
    }
    let [root]: [Node; 1] = collect(None, &mut rows, 0)?
        .try_into()
        .map_err(|_| Error::Invalid("exactly one root is required."))?;
    if !rows.is_empty() {
        return Err(Error::Invalid("unreachable nodes."));
    }
    validate(&root)?;
    Ok(Snapshot {
        root,
        revision,
        initialized: initialized == 1,
    })
}

fn collect(
    parent: Option<String>,
    rows: &mut HashMap<Option<String>, Vec<Row>>,
    depth: usize,
) -> Result<Vec<Node>, Error> {
    let children = rows.remove(&parent).unwrap_or_default();
    if depth > MAX_DEPTH && !children.is_empty() {
        return Err(Error::Invalid("tree nesting exceeds 64 levels."));
    }
    children
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            if i64::try_from(index).ok() != Some(row.order) {
                return Err(Error::Invalid("sibling order is not contiguous."));
            }
            let content = match (row.kind.as_str(), row.code) {
                ("root", None) if depth == 0 => {
                    Content::Root(collect(Some(row.id.clone()), rows, depth + 1)?)
                }
                ("group", None) if depth > 0 => {
                    Content::Group(collect(Some(row.id.clone()), rows, depth + 1)?)
                }
                ("snippet", Some(code)) if depth > 0 => Content::Snippet(code),
                _ => return Err(Error::Invalid("node kind, parent and code disagree.")),
            };
            Ok(Node {
                id: row.id,
                name: row.name,
                content,
            })
        })
        .collect()
}

fn write_tree(db: &Connection, root: &Node, ids: &HashSet<&str>, now: i64) -> Result<(), Error> {
    let mut lookup = db.prepare("SELECT id FROM code_repository_nodes")?;
    let mut removed = Vec::new();
    let mut rows = lookup.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if !ids.contains(id.as_str()) {
            removed.push(id);
        }
    }
    let mut upsert = db.prepare(
        "INSERT INTO code_repository_nodes
         (id, parent_id, kind, display_name, code_text, sort_order, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET
             parent_id = excluded.parent_id, kind = excluded.kind, display_name = excluded.display_name,
             code_text = excluded.code_text, sort_order = excluded.sort_order, updated_at = excluded.updated_at
         WHERE parent_id IS NOT excluded.parent_id OR kind IS NOT excluded.kind
             OR display_name IS NOT excluded.display_name OR code_text IS NOT excluded.code_text
             OR sort_order IS NOT excluded.sort_order",
    )?;
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        for (order, child) in parent.children().iter().enumerate() {
            let (kind, code) = match &child.content {
                Content::Group(_) => ("group", None),
                Content::Snippet(code) => ("snippet", Some(code)),
                Content::Root(_) => return Err(Error::Invalid("additional root.")),
            };
            let order = i64::try_from(order)
                .map_err(|_| Error::Invalid("sibling order exceeds SQLite integer range."))?;
            upsert.execute(params![
                child.id, parent.id, kind, child.name, code, order, now, now
            ])?;
            pending.push(child);
        }
    }
    // Reparent live nodes first so a deleted group cannot cascade to one of them.
    let mut delete = db.prepare("DELETE FROM code_repository_nodes WHERE id = ?")?;
    for id in removed {
        delete.execute([id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
