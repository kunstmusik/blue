//! The Opcodes submenu and the opcode at the caret. Grouping and order follow
//! Electron's csound-opcode-menu.ts; forms come from the running Csound.
use super::super::InsertSnippet;
use blue_host::engine::audio_io::opcodes::Opcode;
use gpui_kit::{SharedString, component::native_menu::NativeMenu};
use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
    sync::{Arc, LazyLock},
};

/// Opcodes without a table entry are grouped by first letter above this count.
const FLAT_OTHER_ROWS: usize = 40;
const OTHER: &str = "Other";
/// A longer run of one type code is shortened. `slider64` has hundreds.
const LONGEST_RUN: usize = 8;

#[derive(Debug, PartialEq, Eq)]
pub(in super::super) enum Node {
    Group(SharedString, Vec<Node>),
    /// A row and the text it inserts.
    Insert(SharedString, SharedString),
}

/// Groups and rows keyed by their name without case.
#[derive(Default)]
struct Category {
    groups: BTreeMap<(String, String), Category>,
    rows: BTreeMap<(String, String), Node>,
}

fn key(name: &str) -> (String, String) {
    (name.to_ascii_lowercase(), name.to_owned())
}

impl Category {
    fn add(&mut self, path: &str, name: &str, node: Node) {
        let mut current = self;
        for part in path.split(':').map(str::trim).filter(|p| !p.is_empty()) {
            current = current.groups.entry(key(part)).or_default();
        }
        current.rows.insert(key(name), node);
    }

    /// Subcategories come before opcodes.
    fn into_nodes(self) -> Vec<Node> {
        let groups = self.groups.into_iter().map(|((_, name), mut category)| {
            if name == OTHER && category.rows.len() > FLAT_OTHER_ROWS {
                for (key_, node) in std::mem::take(&mut category.rows) {
                    let letter = key_.0[..1].to_ascii_uppercase();
                    let group = category.groups.entry(key(&letter)).or_default();
                    group.rows.insert(key_, node);
                }
            }
            Node::Group(name.into(), category.into_nodes())
        });
        groups.chain(self.rows.into_values()).collect()
    }
}

fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// Separates Csound's type codes. A code is a letter or symbol, or a `:Name;`
/// type, each with any `[]`. A run of `*` stands for any arguments, and a long
/// run of another code is written as `i, i, ...`.
fn types(codes: &str) -> String {
    if codes == "(null)" {
        return String::new();
    }
    let mut parts = Vec::<&str>::new();
    let mut rest = codes;
    while let Some(first) = rest.chars().next() {
        let mut end = first.len_utf8();
        if first == ':' {
            end = rest.find(';').map_or(rest.len(), |at| at + 1);
        }
        while rest[end..].starts_with("[]") {
            end += 2;
        }
        let (part, next) = rest.split_at(end);
        parts.push(part);
        rest = next;
    }
    let mut shown = Vec::new();
    for run in parts.chunk_by(|a, b| a == b) {
        if run[0] == "*" {
            shown.push("*");
        } else if run.len() > LONGEST_RUN {
            shown.extend([run[0], run[0], "..."]);
        } else {
            shown.extend(run);
        }
    }
    shown.join(", ")
}

/// A form such as `a oscili k, k, j, o`.
fn form(opcode: &Opcode) -> String {
    [
        types(&opcode.outputs),
        opcode.name.clone(),
        types(&opcode.inputs),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CatalogEntry {
    pub(crate) name: String,
    pub(crate) name_lower: String,
    pub(crate) forms: Vec<String>,
    pub(crate) category: &'static str,
    pub(crate) page: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub(crate) struct OpcodeCatalog {
    entries: Vec<CatalogEntry>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) scanned: bool,
}

impl OpcodeCatalog {
    pub(crate) fn bundled() -> Arc<Self> {
        static CATALOG: LazyLock<Arc<OpcodeCatalog>> = LazyLock::new(|| {
            let mut entries: Vec<CatalogEntry> = super::all()
                .iter()
                .filter(|entry| opcode_entry(entry))
                .map(|entry| CatalogEntry {
                    name: entry.name.to_owned(),
                    name_lower: entry.name.to_ascii_lowercase(),
                    forms: Vec::new(),
                    category: entry.category,
                    page: Some(entry.page),
                })
                .collect();
            entries.sort_by(|a, b| a.name_lower.cmp(&b.name_lower).then(a.name.cmp(&b.name)));
            Arc::new(OpcodeCatalog {
                entries,
                scanned: false,
            })
        });
        CATALOG.clone()
    }

    pub(crate) fn from_scanned(opcodes: &[Opcode]) -> Arc<Self> {
        let forms = collect_scanned(opcodes);
        let mut entries: Vec<CatalogEntry> = forms
            .into_iter()
            .map(|(name, forms)| {
                let entry = super::find(name);
                CatalogEntry {
                    name: name.to_owned(),
                    name_lower: name.to_ascii_lowercase(),
                    forms: forms.into_iter().map(|form| form.to_string()).collect(),
                    category: entry.map_or(OTHER, |entry| entry.category),
                    page: entry.map(|entry| entry.page),
                }
            })
            .collect();
        entries.sort_by(|a, b| a.name_lower.cmp(&b.name_lower).then(a.name.cmp(&b.name)));
        Arc::new(Self {
            entries,
            scanned: true,
        })
    }

    pub(crate) fn prefix_matches(&self, lower_prefix: &str) -> &[CatalogEntry] {
        let start = self
            .entries
            .partition_point(|entry| entry.name_lower.as_str() < lower_prefix);
        let end = start
            + self.entries[start..]
                .partition_point(|entry| entry.name_lower.starts_with(lower_prefix));
        &self.entries[start..end]
    }

    #[cfg(test)]
    pub(crate) fn prefix_matches_counted(&self, lower_prefix: &str) -> (&[CatalogEntry], usize) {
        let mut comparisons = 0usize;
        let start = self.entries.partition_point(|entry| {
            comparisons += 1;
            entry.name_lower.as_str() < lower_prefix
        });
        let end = start
            + self.entries[start..].partition_point(|entry| {
                comparisons += 1;
                entry.name_lower.starts_with(lower_prefix)
            });
        (&self.entries[start..end], comparisons)
    }

    pub(crate) fn find(&self, name: &str) -> Option<&CatalogEntry> {
        let lower = name.to_ascii_lowercase();
        let idx = self
            .entries
            .binary_search_by(|entry| entry.name_lower.cmp(&lower))
            .ok()?;
        Some(&self.entries[idx])
    }

    pub(crate) fn contains_exact(&self, name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        let start = self
            .entries
            .partition_point(|entry| entry.name_lower.as_str() < lower.as_str());
        self.entries[start..]
            .iter()
            .take_while(|entry| entry.name_lower == lower)
            .any(|entry| entry.name == name)
    }

    #[cfg(test)]
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

fn collect_scanned(opcodes: &[Opcode]) -> BTreeMap<&str, Vec<SharedString>> {
    let spelling = |name: &str| name.replace('_', "").to_ascii_lowercase();
    let current = || opcodes.iter().filter(|o| !o.deprecated);
    let names: HashSet<&str> = current().map(|o| o.name.as_str()).collect();
    let spellings: HashSet<String> = current().map(|o| spelling(&o.name)).collect();
    let mut forms = BTreeMap::<&str, Vec<SharedString>>::new();
    for opcode in opcodes {
        // A deprecated opcode stays when the manual documents it, such as
        // `outs`, unless it is an old spelling of a current name.
        let old_spelling =
            || !names.contains(opcode.name.as_str()) && spellings.contains(&spelling(&opcode.name));
        let hidden = opcode.deprecated && (super::find(&opcode.name).is_none() || old_spelling());
        if hidden || !identifier(&opcode.name) {
            continue;
        }
        let forms = forms.entry(&opcode.name).or_default();
        let form = SharedString::from(form(opcode));
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms
}

/// The menu for the opcodes of the installed Csound. The table only groups them.
pub(in super::super) fn scanned(opcodes: &[Opcode]) -> Vec<Node> {
    let forms = collect_scanned(opcodes);
    let mut root = Category::default();
    for (name, mut forms) in forms {
        let category = super::find(name).map_or(OTHER, |entry| entry.category);
        let node = if forms.len() == 1 {
            Node::Insert(name.to_owned().into(), forms.remove(0))
        } else {
            let rows = forms
                .into_iter()
                .map(|form| Node::Insert(form.clone(), form))
                .collect();
            Node::Group(name.to_owned().into(), rows)
        };
        root.add(category, name, node);
    }
    root.into_nodes()
}

/// Table names that are syntax or page titles rather than opcodes.
fn opcode_entry(entry: &super::Entry) -> bool {
    !entry.category.starts_with("Orchestra Syntax")
        && !matches!(
            entry.name,
            "break"
                | "chn"
                | "continue"
                | "else"
                | "elseif"
                | "endif"
                | "for"
                | "if"
                | "switch"
                | "tb"
                | "until"
                | "while"
        )
}

/// The menu used until Csound has been asked: the table's names alone.
pub(in super::super) fn bundled() -> Arc<Vec<Node>> {
    static MENU: LazyLock<Arc<Vec<Node>>> = LazyLock::new(|| {
        let mut root = Category::default();
        for entry in super::all().iter().filter(|entry| opcode_entry(entry)) {
            let node = Node::Insert(entry.name.into(), entry.name.into());
            root.add(entry.category, entry.name, node);
        }
        Arc::new(root.into_nodes())
    });
    MENU.clone()
}

pub(in super::super) fn native(nodes: &[Node], target: &InsertSnippet) -> NativeMenu {
    nodes
        .iter()
        .fold(NativeMenu::new(), |menu, node| match node {
            Node::Group(label, nodes) => menu.submenu(label.clone(), native(nodes, target)),
            Node::Insert(label, text) => {
                let mut insert = target.clone();
                insert.insert = Some(text.clone());
                menu.menu(label.clone(), Box::new(insert))
            }
        })
}

/// The selected identifier, or else the word around the caret.
fn word_at(text: &str, selection: Range<usize>, caret: usize) -> Option<&str> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let selected = text.get(selection)?.trim();
    if !selected.is_empty() && selected.chars().all(part) {
        return Some(selected);
    }
    let start = text.get(..caret)?.trim_end_matches(part).len();
    let end = text.len() - text[caret..].trim_start_matches(part).len();
    Some(&text[start..end]).filter(|word| !word.is_empty())
}

/// The manual page address of the opcode at the caret.
pub(in super::super) fn manual_url(
    text: &str,
    selection: Range<usize>,
    caret: usize,
    root: &str,
) -> Option<String> {
    let entry = super::find(word_at(text, selection, caret)?)?;
    crate::settings::manual_page_url(root, entry.page)
}

#[cfg(test)]
mod tests;
